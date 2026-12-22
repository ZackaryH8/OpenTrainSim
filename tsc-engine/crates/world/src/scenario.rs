use std::path::PathBuf;

use crate::network::read_property;
use crate::route::{load, read_products};
use crate::types::BlueprintSet;
use crate::view::{View, read, read_records};
use crate::{BlueprintId, Direction, Entity, Error, Guid, LocalisedText, Property};

/// Everything a scenario sets up at its start, but for [extra objects](Self::scenery).
#[derive(Debug, Clone)]
pub struct Scenario {
    pub(crate) folder: PathBuf,
    pub properties: ScenarioProperties,
    pub consists: Vec<Consist>,
    pub junctions: Vec<JunctionSave>,
    pub network: NetworkChanges,
}

impl Scenario {
    /// Opens a scenario's folder. Files other than the properties may be absent.
    pub fn open(folder: impl Into<PathBuf>) -> Result<Self, Error> {
        let folder = folder.into();
        Ok(Self {
            properties: load(&folder, "ScenarioProperties", ScenarioProperties::read)?
                .ok_or_else(|| Error::NoFile("ScenarioProperties").in_file(&folder))?,
            consists: load(&folder, "Scenario", read_consists)?.unwrap_or_default(),
            junctions: load(&folder, "InitialSave", read_junction_saves)?.unwrap_or_default(),
            network: load(&folder, "ScenarioNetworkProperties", read_network_changes)?
                .unwrap_or_default(),
            folder,
        })
    }
}

impl Scenario {
    /// The player's train, if the scenario has placed one on the track.
    pub fn player(&self) -> Option<&Consist> {
        self.consists.iter().find(|consist| {
            consist.driver.as_ref().is_some_and(|driver| driver.player)
                && !consist.vehicles.is_empty()
                && consist.front.is_some_and(|front| !front.ribbon.is_null())
        })
    }
}

/// What `ScenarioProperties.xml` says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScenarioProperties {
    pub id: Guid,
    pub name: LocalisedText,
    pub description: LocalisedText,
    pub briefing: LocalisedText,
    pub start_location: LocalisedText,
    /// Such as `eCareerScenarioClass`.
    pub class: String,
    /// Seconds since midnight.
    pub start_time: f32,
    pub duration_minutes: i32,
    pub date: Date,
    /// Such as `SEASON_SUMMER`.
    pub season: String,
    pub weather: Option<BlueprintId>,
    /// The event chains scripts can start.
    pub weather_extension: Option<BlueprintId>,
    pub rating: i32,
    pub trains: Vec<ListedTrain>,
    /// The products whose files the scenario uses.
    pub products: Vec<BlueprintSet>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

/// A train as shown in the menu.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedTrain {
    pub service: LocalisedText,
    pub engine_name: LocalisedText,
    pub engine: Option<BlueprintId>,
    pub start_location: LocalisedText,
    pub player: bool,
}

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
            })
        })
    }
}

/// A train, or vehicles standing on their own. Some have no vehicles at all.
#[derive(Debug, Clone, PartialEq)]
pub struct Consist {
    pub vehicles: Vec<Vehicle>,
    pub front: Option<Follower>,
    pub rear: Option<Follower>,
    pub driver: Option<Driver>,
    pub direction: Direction,
    /// Which of the engines in `vehicles` is driven, from 0: see
    /// [`driven_vehicle`](Self::driven_vehicle).
    pub driver_engine: Option<usize>,
    /// The portal the train comes out of, or empty.
    pub portal: String,
}

impl Consist {
    /// Index into `vehicles` of the one the driver is in.
    pub fn driven_vehicle(&self) -> Option<usize> {
        let engines = self.vehicles.iter().enumerate();
        engines
            .filter(|(_, vehicle)| vehicle.kind == VehicleKind::Engine)
            .nth(self.driver_engine?)
            .map(|(index, _)| index)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vehicle {
    pub entity: Entity,
    pub kind: VehicleKind,
    /// The running number, with any other choices about its looks.
    pub number: String,
    pub flipped: bool,
    /// Tonnes.
    pub mass: f32,
    pub speed: f32,
    pub followers: Vec<Follower>,
    pub loaded: bool,
    /// How full each of its cargoes is.
    pub cargo: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VehicleKind {
    Engine,
    Wagon,
    Tender { coal: f32, water: f32 },
}

/// A point that moves along the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Follower {
    /// Null when not on the track.
    pub ribbon: Guid,
    /// Metres along the ribbon.
    pub at: f32,
    pub direction: Direction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Driver {
    pub service: LocalisedText,
    pub player: bool,
    /// Seconds since midnight.
    pub start_time: f32,
    pub start_speed: f32,
    pub end_speed: f32,
    pub service_class: i32,
    /// The numbers of the vehicles the train starts with.
    pub vehicles: Vec<String>,
    pub destination: Option<Target>,
    pub instructions: Vec<Instruction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Instruction {
    pub kind: InstructionKind,
    pub targets: Vec<Target>,
    /// What the player is told to do.
    pub text: LocalisedText,
    pub success_text: LocalisedText,
    pub failure_text: LocalisedText,
    /// Passed to the scenario script.
    pub success_event: String,
    pub failure_event: String,
    pub delay_seconds: i32,
    pub active: bool,
    /// Seconds since midnight. 0 if not set.
    pub arrive: i32,
    pub depart: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InstructionKind {
    StopAt,
    PickUpPassengers,
    PickUpFuelOrFreight,
    ConsistOperations,
    Trigger { start_time: f32 },
}

/// A place an instruction names.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub name: String,
    /// The marker, platform or siding.
    pub entity: String,
    pub timetabled: bool,
    /// Pass it without stopping.
    pub waypoint: bool,
    /// Percent.
    pub performance: i32,
    pub min_speed: i32,
    // ASSUMPTION(Q07): both in seconds.
    /// How long to stay.
    pub duration: i32,
    pub due: f32,
    /// `Default`, or the coupling job: `AddToBack`, `DropOffRailVehicle` or `Marshall`.
    pub operation: String,
    /// The numbers of the vehicles the job is about.
    pub vehicles: Vec<String>,
}

/// The state of a junction at the start, found by its place.
#[derive(Debug, Clone, PartialEq)]
pub struct JunctionSave {
    /// Metres from the route's origin.
    pub position: [f32; 3],
    pub state: SavedState,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SavedState {
    Points {
        state: String,
        /// The state it was in before. Same as `state` for plain turnouts.
        from: String,
    },
    Turntable {
        rotation: f32,
        flipped: bool,
    },
    Traverser {
        offset: f32,
        flipped: bool,
    },
}

/// What a scenario changes on the track. All keyed by ribbon.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NetworkChanges {
    pub added: Vec<(Guid, Property)>,
    /// The ribbon's speed limits, electrification and other plain values become these.
    pub replaced: Vec<(Guid, Vec<Property>)>,
    /// Where a player or the game puts a train on the track.
    pub spawn_points: Vec<SpawnPoint>,
}

/// A place on the track where a consist can be put.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPoint {
    pub ribbon: Guid,
    /// Metres along the ribbon.
    pub at: f32,
    pub direction: Direction,
    /// The name a menu shows, or the entity's own name if it has none.
    pub name: String,
    /// `eSpawnPointOffsetFront`, `...Rear` or similar: which end of the consist stands at `at`.
    pub offset: String,
    pub overhead: bool,
    pub third_rail: bool,
    pub fourth_rail: bool,
    /// Metres; 0 for no limit.
    pub max_length: f32,
    /// Friendly names of where trains from here may go.
    pub destinations: Vec<String>,
}

/// Reads `Scenario.bin`.
pub fn read_consists(bytes: &[u8]) -> Result<Vec<Consist>, Error> {
    read_records(bytes, |consist| {
        let consist = consist.expect("cConsist")?;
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
    })
}

fn read_vehicle(entity: View) -> Result<Vehicle, Error> {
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

fn read_follower_field(view: View, field: &str) -> Result<Option<Follower>, Error> {
    view.find(field).map(read_follower).transpose()
}

fn read_follower(follower: View) -> Result<Follower, Error> {
    Ok(Follower {
        ribbon: Guid::read(follower, "RibbonID")?,
        at: follower.f32("Position")?,
        direction: Direction::read(follower, "Direction")?,
    })
}

fn read_driver(driver: View) -> Result<Driver, Error> {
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
    })
}

fn read_instruction(instruction: View) -> Result<Instruction, Error> {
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
        success_event: word("SuccessEvent"),
        failure_event: word("FailureEvent"),
        delay_seconds: instruction.find_i32("SecondsDelay").unwrap_or_default(),
        active: instruction.flag("Active"),
        arrive: read_time(instruction, "ArriveTime")?,
        depart: read_time(instruction, "DepartTime")?,
    })
}

/// Seconds since midnight.
fn read_time(view: View, field: &'static str) -> Result<i32, Error> {
    let time = view.object(field)?;
    let part = |field| Ok::<_, Error>(i64::from(time.i32(field)?));
    let seconds = part("_iHour")? * 3600 + part("_iMinute")? * 60 + part("_iSeconds")?;
    seconds.try_into().map_err(|_| Error::Unknown {
        field,
        value: seconds.to_string(),
    })
}

fn read_target(target: View) -> Result<Target, Error> {
    Ok(Target {
        name: target.text("DisplayName")?.to_owned(),
        entity: target.text("EntityName")?.to_owned(),
        timetabled: target.flag("Timetabled"),
        waypoint: target.flag("Waypoint"),
        performance: target.i32("Performance")?,
        min_speed: target.find_i32("MinSpeed").unwrap_or_default(),
        duration: target.find_i32("Duration").unwrap_or_default(),
        due: target.find_f32("DueTime").unwrap_or_default(),
        operation: target.text("Operation")?.to_owned(),
        vehicles: target.text_list("RailVehicleNumber"),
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

fn read_junction_save(save: View) -> Result<JunctionSave, Error> {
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
fn read_spawn_point(property: View, ribbon: Guid) -> Result<Option<SpawnPoint>, Error> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PropertyKind;
    use crate::testing::{entity, guid, records};

    const TIME: &str = r#"<sTimeOfDay><_iHour d:type="sInt32">1</_iHour>
        <_iMinute d:type="sInt32">2</_iMinute><_iSeconds d:type="sInt32">3</_iSeconds></sTimeOfDay>"#;

    fn follower(at: &str) -> String {
        format!(
            r#"<Network-cTrackFollower><Position d:type="sFloat32">{at}</Position>
            <Direction><Network-cDirection><_dir>backwards</_dir></Network-cDirection></Direction>
            <RibbonID>{}</RibbonID></Network-cTrackFollower>"#,
            guid(7)
        )
    }

    fn consist(body: &str) -> String {
        records(&format!(
            "<cConsist>{body}<CurrentDirection><Network-cDirection><_dir>either</_dir>\
             </Network-cDirection></CurrentDirection></cConsist>"
        ))
    }

    #[test]
    fn vehicles() {
        let tender = entity(&format!(
            r#"<cTender><UniqueNumber>123</UniqueNumber><Flipped d:type="bool">1</Flipped>
            <TotalMass d:type="sFloat32">57.5</TotalMass><Speed d:type="sFloat32">0</Speed>
            <CoalLevel d:type="sFloat32">0.5</CoalLevel><WaterLevel d:type="sFloat32">1</WaterLevel>
            <Followers>{}{}</Followers></cTender>
            <cCargoComponent><IsPreLoaded>eTrue</IsPreLoaded>
            <InitialLevel><e d:type="sFloat32">9</e><e d:type="sFloat32">4000</e></InitialLevel>
            </cCargoComponent>"#,
            follower("12.5"),
            follower("20"),
        ));
        let xml = consist(&format!(
            r#"<RailVehicles>{tender}</RailVehicles><Driver><d:nil/></Driver>
            <DriverEngineIndex d:type="sInt32">-1</DriverEngineIndex>"#
        ));
        let consists = read_consists(xml.as_bytes()).unwrap();
        let [consist] = &consists[..] else { panic!() };
        assert_eq!(consist.driver, None);
        assert_eq!(consist.driver_engine, None);
        assert_eq!(consist.driven_vehicle(), None);
        assert_eq!(consist.direction, Direction::Either);
        let vehicle = &consist.vehicles[0];
        assert_eq!(
            vehicle.kind,
            VehicleKind::Tender {
                coal: 0.5,
                water: 1.0
            }
        );
        assert!(vehicle.flipped && vehicle.loaded);
        assert_eq!(vehicle.cargo, [9.0, 4000.0]);
        assert_eq!(vehicle.followers.len(), 2);
        assert_eq!(
            vehicle.followers[0],
            Follower {
                ribbon: Guid([7, 0]),
                at: 12.5,
                direction: Direction::Backwards,
            }
        );
    }

    #[test]
    fn the_driver_counts_engines() {
        let vehicle = |kind| {
            let class = if kind == "cEngine" {
                "cEngine"
            } else {
                "cWagon"
            };
            entity(&format!(
                r#"<{class}><UniqueNumber>1</UniqueNumber><TotalMass d:type="sFloat32">1</TotalMass>
                <Speed d:type="sFloat32">0</Speed></{class}>"#
            ))
        };
        let xml = consist(&format!(
            r#"<RailVehicles>{}{}{}</RailVehicles><DriverEngineIndex d:type="sInt32">1</DriverEngineIndex>"#,
            vehicle("cEngine"),
            vehicle("cWagon"),
            vehicle("cEngine"),
        ));
        let consists = read_consists(xml.as_bytes()).unwrap();
        assert_eq!(consists[0].driven_vehicle(), Some(2));
    }

    #[test]
    fn vehicles_need_a_vehicle_component() {
        let xml = consist(&format!("<RailVehicles>{}</RailVehicles>", entity("")));
        assert!(matches!(
            read_consists(xml.as_bytes()),
            Err(Error::Missing { .. })
        ));
    }

    #[test]
    fn timetables() {
        let target = r#"<cDriverInstructionTarget><DisplayName>Town</DisplayName>
            <EntityName>Town 1</EntityName><Performance d:type="sInt32">75</Performance>
            <Duration d:type="sUInt32">30</Duration><Operation>AddToBack</Operation>
            <RailVehicleNumber><e d:type="cDeltaString">350</e></RailVehicleNumber>
            </cDriverInstructionTarget>"#;
        let instruction = |class: &str, more: &str| {
            format!(
                "<{class}><ArriveTime>{TIME}</ArriveTime><DepartTime>{TIME}</DepartTime>\
                 <SuccessEvent>done</SuccessEvent>{more}</{class}>"
            )
        };
        let driver = |instructions: &str| {
            consist(&format!(
                r#"<Driver><cDriver><PlayerDriver d:type="bool">1</PlayerDriver>
                <StartTime d:type="sFloat32">55440</StartTime>
                <InitialRV><e d:type="cDeltaString">1</e></InitialRV>
                <DriverInstructionContainer><cDriverInstructionContainer><DriverInstruction>
                {instructions}</DriverInstruction></cDriverInstructionContainer>
                </DriverInstructionContainer></cDriver></Driver>"#
            ))
        };
        let xml = driver(&format!(
            "{}{}",
            instruction(
                "cConsistOperations",
                &format!("<DeltaTarget>{target}</DeltaTarget>")
            ),
            instruction(
                "cTriggerInstruction",
                r#"<StartTime d:type="sFloat32">60</StartTime>"#
            ),
        ));
        let consists = read_consists(xml.as_bytes()).unwrap();
        let driver_read = consists[0].driver.as_ref().unwrap();
        assert!(driver_read.player);
        assert_eq!(driver_read.start_time, 55440.0);
        assert_eq!(driver_read.vehicles, ["1"]);
        let [operations, trigger] = &driver_read.instructions[..] else {
            panic!()
        };
        assert_eq!(operations.kind, InstructionKind::ConsistOperations);
        assert_eq!(operations.arrive, 3723);
        assert_eq!(operations.success_event, "done");
        assert_eq!(operations.targets[0].vehicles, ["350"]);
        assert_eq!(operations.targets[0].duration, 30);
        assert_eq!(trigger.kind, InstructionKind::Trigger { start_time: 60.0 });
        assert!(trigger.targets.is_empty());

        assert!(matches!(
            read_consists(driver(&instruction("cDance", "")).as_bytes()),
            Err(Error::Unknown { .. })
        ));
    }

    #[test]
    fn junction_saves() {
        let pos = r#"<Pos d:numElements="4" d:elementType="sFloat32">1 2 3 1</Pos>"#;
        let xml = format!(
            r#"<Scenario_1-2 xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Network-cJunctionSave><Node>
            <Network-cTurnoutPattern-cSave>{pos}<TurnoutState>turnOutState</TurnoutState>
            </Network-cTurnoutPattern-cSave>
            <Network-cDoubleSlipPattern-cSave>{pos}<State>a</State><FromState>b</FromState>
            </Network-cDoubleSlipPattern-cSave>
            <Network-cTurntableSave>{pos}<Rotation d:type="sFloat32">0.5</Rotation>
            </Network-cTurntableSave></Node></Network-cJunctionSave></Scenario_1-2>"#
        );
        let saves = read_junction_saves(xml.as_bytes()).unwrap();
        assert_eq!(saves[0].position, [1.0, 2.0, 3.0]);
        let states: Vec<_> = saves.into_iter().map(|save| save.state).collect();
        assert_eq!(
            states,
            [
                SavedState::Points {
                    state: "turnOutState".into(),
                    from: "turnOutState".into()
                },
                SavedState::Points {
                    state: "a".into(),
                    from: "b".into()
                },
                SavedState::Turntable {
                    rotation: 0.5,
                    flipped: false
                },
            ]
        );
    }

    #[test]
    fn network_changes() {
        let property = r#"<Network-cTrackNetworkLineType><_start d:type="sFloat32">0</_start>
            <_end d:type="sFloat32">10</_end><Property><v><LineType>Yard</LineType></v></Property>
            </Network-cTrackNetworkLineType>"#;
        let xml = records(&format!(
            "<cScenarioNetworkProperties>
            <Property><pair><ID>{0}</ID><Property>{property}</Property></pair></Property>
            <SimpleValuePropertyReplacement><r><ID>{0}</ID><Property>{property}{property}</Property>
            </r></SimpleValuePropertyReplacement></cScenarioNetworkProperties>",
            guid(3)
        ));
        let changes = read_network_changes(xml.as_bytes()).unwrap();
        assert_eq!(changes.added[0].0, Guid([3, 0]));
        assert_eq!(
            changes.added[0].1.kind,
            PropertyKind::LineType("Yard".into())
        );
        assert_eq!(changes.replaced[0].1.len(), 2);
    }

    #[test]
    fn spawn_points() {
        let spawn = entity(
            r#"<Network-cSpawnPointComponent><FriendlyStartName>Oxford</FriendlyStartName>
            <SpawnPointOffset>eSpawnPointOffsetRear</SpawnPointOffset>
            <AllowOverheadWireConsists>eTrue</AllowOverheadWireConsists>
            <Allow3rdRailConsists>eFalse</Allow3rdRailConsists>
            <MaximumConsistLength d:type="sFloat32">200</MaximumConsistLength>
            <Destination><d><EntityTargetName>Radley 2</EntityTargetName>
            <FriendlyName>Radley</FriendlyName></d></Destination></Network-cSpawnPointComponent>"#,
        );
        let xml = records(&format!(
            r#"<cScenarioNetworkProperties><Property><pair><ID>{}</ID><Property>
            <Network-cSpawnPointProperty><Entity>{spawn}</Entity><_offset d:type="sFloat32">271.5</_offset>
            <_direction><Network-cDirection><_dir>backwards</_dir></Network-cDirection></_direction>
            </Network-cSpawnPointProperty></Property></pair></Property></cScenarioNetworkProperties>"#,
            guid(3)
        ));
        let changes = read_network_changes(xml.as_bytes()).unwrap();
        let [point] = &changes.spawn_points[..] else {
            panic!("{changes:?}")
        };
        assert_eq!((point.ribbon, point.at), (Guid([3, 0]), 271.5));
        assert_eq!(point.direction, Direction::Backwards);
        assert_eq!(point.name, "Oxford");
        assert_eq!(point.offset, "eSpawnPointOffsetRear");
        assert!(point.overhead && !point.third_rail && !point.fourth_rail);
        assert_eq!(point.max_length, 200.0);
        assert_eq!(point.destinations, ["Radley"]);
        // Other properties are not spawn points.
        let other = records(&format!(
            "<cScenarioNetworkProperties><Property><pair><ID>{}</ID><Property>
            <Network-cTrackNetworkLineType><_start d:type=\"sFloat32\">0</_start>
            <_end d:type=\"sFloat32\">1</_end><Property><v><LineType>Yard</LineType></v></Property>
            </Network-cTrackNetworkLineType></Property></pair></Property></cScenarioNetworkProperties>",
            guid(3)
        ));
        assert!(
            read_network_changes(other.as_bytes())
                .unwrap()
                .spawn_points
                .is_empty()
        );
    }

    #[test]
    fn empty_files_hold_nothing() {
        assert!(read_consists(b"").unwrap().is_empty());
        assert!(read_consists(records("").as_bytes()).unwrap().is_empty());
    }
}
