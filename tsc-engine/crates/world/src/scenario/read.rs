//! Reading scenario files into the types of this module: consists, vehicles, drivers, instructions, junctions and spawn points.

use super::*;

impl ScenarioProperties {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let root = root.expect("cScenarioProperties")?;
            let text = |field| LocalisedText::read(root, field);
            let word = |field| root.find_text(field).unwrap_or_default().to_owned();
            Ok(Self {
                id: Guid::read(root, "ID")?,
                name: text("DisplayName"),
                description: text("Description"),
                briefing: text("Briefing"),
                start_location: text("StartLocation"),
                class: word("ScenarioClass"),
                start_time: root.f32("StartTime")?,
                duration_minutes: root.find_i32("DurationMins").unwrap_or_default(),
                date: Date {
                    year: root.i32("StartYYYY")?,
                    month: root.i32("StartMM")?,
                    day: root.i32("StartDD")?,
                },
                season: word("Season"),
                weather: BlueprintId::find(root, "WeatherBlueprint"),
                weather_extension: BlueprintId::find(root, "WeatherExtensionBlueprint"),
                rating: root.find_i32("Rating").unwrap_or_default(),
                engine_class: word("LocoClass"),
                tags: word("WorkshopTags"),
                trains: root
                    .objects("FrontEndDriverList")
                    .map(|train| ListedTrain {
                        service: LocalisedText::read(train, "ServiceName"),
                        engine_name: LocalisedText::read(train, "LocoName"),
                        engine: BlueprintId::find(train, "LocoBP"),
                        start_location: LocalisedText::read(train, "StartLocation"),
                        player: train.flag("PlayerDriver"),
                    })
                    .collect(),
                products: read_products(root),
                named: root
                    .objects("NamedEntity")
                    .filter_map(|of| {
                        let name = of.find_text("Name")?.to_owned();
                        Some((name, Guid::find(of, "Guid")?))
                    })
                    .collect(),
                rolling_start: root.flag("HasRollingStart"),
                career_rules: root.find("CareerRules").map(CareerRules::read),
            })
        })
    }
}

/// Reads `Scenario.bin`.
pub fn read_consists(bytes: &[u8]) -> Result<Vec<Consist>, Error> {
    read_records(bytes, |consist| read_consist(consist.expect("cConsist")?))
}

pub(super) fn read_consist(consist: View) -> Result<Consist, Error> {
    Ok(Consist {
        vehicles: consist
            .objects("RailVehicles")
            .map(read_vehicle)
            .collect::<Result<_, _>>()?,
        front: read_follower_field(consist, "FrontFollower")?,
        rear: read_follower_field(consist, "RearFollower")?,
        driver: consist.find("Driver").map(read_driver).transpose()?,
        direction: Direction::read(consist, "CurrentDirection")?,
        // -1 when there is no driver.
        driver_engine: consist
            .find_i32("DriverEngineIndex")
            .and_then(|index| index.try_into().ok()),
        portal: consist
            .find_text("InPortalName")
            .unwrap_or_default()
            .to_owned(),
    })
}

pub(super) fn read_vehicle(entity: View) -> Result<Vehicle, Error> {
    let find = |classes: &[&str]| {
        entity
            .objects("Component")
            .find(|component| classes.contains(&component.class()))
    };
    let component = find(&["cEngine", "cWagon", "cTender"])
        .ok_or_else(|| entity.missing("engine, wagon or tender component"))?;
    let kind = match component.class() {
        "cEngine" => VehicleKind::Engine,
        "cWagon" => VehicleKind::Wagon,
        _ => VehicleKind::Tender {
            coal: component.f32("CoalLevel")?,
            water: component.f32("WaterLevel")?,
        },
    };
    let cargo = find(&["cCargoComponent"]);
    Ok(Vehicle {
        entity: Entity::read(entity)?,
        kind,
        number: component.text("UniqueNumber")?.to_owned(),
        flipped: component.flag("Flipped"),
        disabled: component.flag("DisabledEngine"),
        mass: component.f32("TotalMass")?,
        speed: component.f32("Speed")?,
        followers: component
            .objects("Followers")
            .map(read_follower)
            .collect::<Result<_, _>>()?,
        loaded: cargo.is_some_and(|cargo| cargo.find_text("IsPreLoaded") == Some("eTrue")),
        cargo: cargo.map_or(Vec::new(), |cargo| cargo.float_list("InitialLevel")),
    })
}

pub(super) fn read_follower_field(view: View, field: &str) -> Result<Option<Follower>, Error> {
    view.find(field).map(read_follower).transpose()
}

pub(super) fn read_follower(follower: View) -> Result<Follower, Error> {
    Ok(Follower {
        ribbon: Guid::read(follower, "RibbonID")?,
        at: follower.f32("Position")?,
        direction: Direction::read(follower, "Direction")?,
    })
}

pub(super) fn read_driver(driver: View) -> Result<Driver, Error> {
    Ok(Driver {
        service: LocalisedText::read(driver, "ServiceName"),
        player: driver.flag("PlayerDriver"),
        start_time: driver.f32("StartTime")?,
        start_speed: driver.find_f32("StartSpeed").unwrap_or_default(),
        end_speed: driver.find_f32("EndSpeed").unwrap_or_default(),
        service_class: driver.find_i32("ServiceClass").unwrap_or_default(),
        vehicles: driver.text_list("InitialRV"),
        destination: driver
            .find("FinalDestination")
            .map(read_target)
            .transpose()?,
        instructions: driver
            .find("DriverInstructionContainer")
            .into_iter()
            .flat_map(|container| container.objects("DriverInstruction"))
            .map(read_instruction)
            .collect::<Result<_, _>>()?,
        unloaded: driver.flag("UnloadedAtStart"),
    })
}

pub(super) fn read_instruction(instruction: View) -> Result<Instruction, Error> {
    let kind = match instruction.class() {
        "cStopAtDestinations" => InstructionKind::StopAt,
        "cPickUpPassengers" => InstructionKind::PickUpPassengers,
        "cPickUpFuelOrFreight" => InstructionKind::PickUpFuelOrFreight,
        "cConsistOperations" => InstructionKind::ConsistOperations,
        "cTriggerInstruction" => InstructionKind::Trigger {
            start_time: instruction.f32("StartTime")?,
        },
        other => {
            return Err(Error::Unknown {
                field: "instruction",
                value: other.to_owned(),
            });
        }
    };
    let text = |field| LocalisedText::read(instruction, field);
    let word = |field| instruction.find_text(field).unwrap_or_default().to_owned();
    Ok(Instruction {
        kind,
        targets: instruction
            .objects("DeltaTarget")
            .map(read_target)
            .collect::<Result<_, _>>()?,
        text: text("DisplayText"),
        success_text: text("TriggeredText"),
        failure_text: text("UntriggeredText"),
        kept: ["DisplayText", "SuccessText", "FailureText"]
            .map(|name| instruction.flag(&format!("{name}ToBeSavedMessage"))),
        success_event: word("SuccessEvent"),
        failure_event: word("FailureEvent"),
        delay_seconds: instruction.find_i32("SecondsDelay").unwrap_or_default(),
        in_order: instruction.flag("OperationOrder"),
        active: instruction.flag("Active"),
        activation_level: instruction.find_i32("ActivationLevel").unwrap_or_default(),
        condition: word("Condition"),
        stops_train: instruction.flag("TriggerTrainStop"),
        arrive: read_time(instruction, "ArriveTime")?,
        depart: read_time(instruction, "DepartTime")?,
        unloads: instruction.flag("UnloadPassengers"),
    })
}

/// Seconds since midnight.
pub(super) fn read_time(view: View, field: &'static str) -> Result<i32, Error> {
    let time = view.object(field)?;
    let part = |field| Ok::<_, Error>(i64::from(time.i32(field)?));
    let seconds = part("_iHour")? * 3600 + part("_iMinute")? * 60 + part("_iSeconds")?;
    seconds.try_into().map_err(|_| Error::Unknown {
        field,
        value: seconds.to_string(),
    })
}

pub(super) fn read_target(target: View) -> Result<Target, Error> {
    Ok(Target {
        name: target.text("DisplayName")?.to_owned(),
        entity: target.text("EntityName")?.to_owned(),
        timetabled: target.flag("Timetabled"),
        waypoint: target.flag("Waypoint"),
        performance: target.i32("Performance")?,
        min_speed: target.find_i32("MinSpeed").unwrap_or_default(),
        duration: target.find_i32("Duration").unwrap_or_default(),
        duration_set: target.flag("DurationSet"),
        due: target.find_f32("DueTime").unwrap_or_default(),
        earliest_departure: target.find_f32("EarliestDepartureTime").unwrap_or_default(),
        operation: target.text("Operation")?.to_owned(),
        vehicles: target.text_list("RailVehicleNumber"),
        group: LocalisedText::read(target, "GroupName"),
        group_numbers: target.flag("ShowRVNumbersWithGroup"),
        hidden: target.flag("Hidden"),
        picking_up: target.flag("PickingUp"),
        reversing: target.flag("ReversingAllowed"),
        keep_to_way: target.flag("HandleOffPath"),
        train_order: target.flag("TrainOrder"),
    })
}

/// Reads `InitialSave.bin`.
pub fn read_junction_saves(bytes: &[u8]) -> Result<Vec<JunctionSave>, Error> {
    // The root is named after the scenario.
    read(bytes, |root| {
        root.direct_objects()
            .filter(|save| save.class() == "Network::cJunctionSave")
            .flat_map(|save| save.objects("Node"))
            .map(read_junction_save)
            .collect()
    })
}

pub(super) fn read_junction_save(save: View) -> Result<JunctionSave, Error> {
    let [x, y, z, _] = save.floats("Pos")?;
    let state = match save.class() {
        "Network::cTurntableSave" => SavedState::Turntable {
            rotation: save.f32("Rotation")?,
            flipped: save.flag("Flipped"),
        },
        "Network::cTraverserSave" => SavedState::Traverser {
            offset: save.f32("Position")?,
            flipped: save.flag("Flipped"),
        },
        "Network::cTurnoutPattern::cSave" => {
            let state = save.text("TurnoutState")?.to_owned();
            SavedState::Points {
                from: state.clone(),
                state,
            }
        }
        _ => SavedState::Points {
            state: save.text("State")?.to_owned(),
            from: save.text("FromState")?.to_owned(),
        },
    };
    Ok(JunctionSave {
        position: [x, y, z],
        state,
    })
}

/// `None` if the property is something other than a spawn point.
pub(super) fn read_spawn_point(property: View, ribbon: Guid) -> Result<Option<SpawnPoint>, Error> {
    let Some(entity) = property.find("Entity") else {
        return Ok(None);
    };
    let Some(component) = entity
        .objects("Component")
        .find(|component| component.class().ends_with("cSpawnPointComponent"))
    else {
        return Ok(None);
    };
    let entity_name = entity.find_text("Name").unwrap_or_default();
    let name = component
        .find_text("FriendlyStartName")
        .filter(|name| !name.is_empty())
        .unwrap_or(entity_name);
    // The game stores `eTrue` / `eFalse` here.
    let allowed = |field| component.find_text(field) == Some("eTrue");
    Ok(Some(SpawnPoint {
        ribbon,
        at: property.f32("_offset")?,
        direction: Direction::read(property, "_direction").unwrap_or(Direction::Forwards),
        name: name.to_owned(),
        offset: component
            .find_text("SpawnPointOffset")
            .unwrap_or_default()
            .to_owned(),
        overhead: allowed("AllowOverheadWireConsists"),
        third_rail: allowed("Allow3rdRailConsists"),
        fourth_rail: allowed("Allow4thRailConsists"),
        max_length: component
            .find_f32("MaximumConsistLength")
            .unwrap_or_default(),
        destinations: component
            .objects("Destination")
            .filter_map(|destination| destination.find_text("FriendlyName"))
            .map(str::to_owned)
            .collect(),
    }))
}

/// Reads `ScenarioNetworkProperties.bin`.
pub fn read_network_changes(bytes: &[u8]) -> Result<NetworkChanges, Error> {
    read(bytes, |root| {
        let mut changes = NetworkChanges::default();
        for record in root.expect("cRecordSet")?.objects("Record") {
            let record = record.expect("cScenarioNetworkProperties")?;
            for pair in record.objects("Property") {
                let view = pair.object("Property")?;
                let ribbon = Guid::read(pair, "ID")?;
                if let Some(spawn) = read_spawn_point(view, ribbon)? {
                    changes.spawn_points.push(spawn);
                }
                let property = read_property(view)?;
                changes.added.push((ribbon, property));
            }
            for ribbon in record.objects("SimpleValuePropertyReplacement") {
                let properties = ribbon
                    .objects("Property")
                    .map(read_property)
                    .collect::<Result<_, _>>()?;
                changes
                    .replaced
                    .push((Guid::read(ribbon, "ID")?, properties));
            }
        }
        Ok(changes)
    })
}
