//! Tests of reading scenario files: vehicles, timetables, junction saves, network changes and spawn points.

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
        <SimpleValuePropertyReplacement><r><ID>{0}</ID>
        <SimpleValuePropertyEditFlag d:type=\"sUInt32\">29</SimpleValuePropertyEditFlag>
        <RibbonLength d:type=\"sFloat32\">18.5</RibbonLength><RibbonExplicitDirection>
        <Network-cDirection><_dir>backwards</_dir></Network-cDirection></RibbonExplicitDirection>
        <Property>{property}{property}</Property>
        </r></SimpleValuePropertyReplacement></cScenarioNetworkProperties>",
        guid(3)
    ));
    let changes = read_network_changes(xml.as_bytes()).unwrap();
    assert_eq!(changes.added[0].0, Guid([3, 0]));
    assert_eq!(
        changes.added[0].1.kind,
        PropertyKind::LineType("Yard".into())
    );
    let [replaced] = &changes.replaced[..] else {
        panic!("{changes:?}")
    };
    assert_eq!((replaced.ribbon, replaced.edits), (Guid([3, 0]), 29));
    assert_eq!((replaced.length, replaced.one_way), (18.5, Some(false)));
    assert_eq!(replaced.properties.len(), 2);
}

#[test]
fn spawn_points() {
    let spawn = entity(
        r#"<Network-cSpawnPointComponent><FriendlyStartName>Oxford</FriendlyStartName>
        <SpawnPointOffset>eSpawnPointOffsetBack</SpawnPointOffset>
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
    assert_eq!(point.offset, "eSpawnPointOffsetBack");
    assert_eq!(point.front_ahead(80.0), 80.0);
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

#[test]
fn spawn_offsets() {
    let point = |offset: &str| SpawnPoint {
        ribbon: Guid([1, 0]),
        at: 0.0,
        direction: Direction::Forwards,
        name: String::new(),
        offset: offset.to_owned(),
        overhead: false,
        third_rail: false,
        fourth_rail: false,
        max_length: 0.0,
        destinations: Vec::new(),
    };
    assert_eq!(point("eSpawnPointOffsetFront").front_ahead(84.0), 0.0);
    assert_eq!(point("eSpawnPointOffsetMiddle").front_ahead(84.0), 42.0);
    assert_eq!(point("eSpawnPointOffsetBack").front_ahead(84.0), 84.0);
    assert_eq!(point("").front_ahead(84.0), 0.0);
}

#[test]
fn a_rolling_start() {
    let engine = |flipped: u8, speed: f32| {
        entity(&format!(
            r#"<cEngine><UniqueNumber>1</UniqueNumber><Flipped d:type="bool">{flipped}</Flipped>
            <TotalMass d:type="sFloat32">40</TotalMass><Speed d:type="sFloat32">{speed}</Speed>
            </cEngine>"#
        ))
    };
    let control = |value: f32, target: f32, moving: u8| {
        format!(
            r#"<cControlContainer-cChildControl>
            <CurrentValue d:type="sFloat32">{value}</CurrentValue>
            <Target d:type="sFloat32">{target}</Target>
            <Animating d:type="bool">{moving}</Animating></cControlContainer-cChildControl>"#
        )
    };
    let file = |controls: &str| {
        let ns = "http://www.kuju.com/TnT/2003/Delta";
        format!(
            r#"<Scenario_1-2 xmlns:d="{ns}"><cConsist><RailVehicles>{}{}</RailVehicles>
            <CurrentDirection><Network-cDirection><_dir>forwards</_dir></Network-cDirection>
            </CurrentDirection><DriverEngineIndex d:type="sInt32">1</DriverEngineIndex></cConsist>
            {controls}<cControlContainer/><cCargoComponent-cCargoComponentSave><Cargo>
            <cCargo-cCargoSave><Level d:type="sFloat32">1029.5</Level></cCargo-cCargoSave></Cargo>
            </cCargoComponent-cCargoComponentSave><cCameraManager/></Scenario_1-2>"#,
            engine(0, -18.5),
            engine(1, 18.5),
        )
    };
    let controls = format!(
        "<cControlContainer/>{}{}",
        control(0.5, 0.25, 0),
        control(0.5, 1.0, 1)
    );
    let start = RollingStart::read(file(&controls).as_bytes()).unwrap();
    // The second vehicle leads, with the driver in it.
    assert_eq!(start.consist.driven_vehicle(), Some(1));
    assert_eq!(start.speeds().collect::<Vec<_>>(), [-18.5, -18.5]);
    let saved = |value, target| SavedControl { value, target };
    let first = vec![saved(0.5, None), saved(0.5, Some(1.0))];
    assert_eq!(start.controls, [first, vec![]]);
    assert_eq!(start.cargo, [[1029.5]]);
    // Neither a control of no vehicle nor an empty file is a rolling start.
    assert!(RollingStart::read(file(&control(0.0, 0.0, 0)).as_bytes()).is_err());
    assert!(RollingStart::read(b"").is_err());
}
