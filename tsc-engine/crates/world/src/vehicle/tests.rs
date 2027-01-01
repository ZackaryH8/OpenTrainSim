//! Tests of reading vehicle blueprints: brakes, bogies, cameras, controls, animations and engines.

use super::*;
use crate::AnimStyle;

/// Reads the Class 166's real engine simulation: `cargo test -p world class_166_brake -- --ignored`.
#[test]
#[ignore = "needs the game's files"]
fn class_166_brake() {
    let path = crate::install_dir().join("Assets/Kuju/RailSimulator/RailVehicles/Diesel/Class166/Default/Simulation/Class166 Engine Simulation.bin");
    let simulation = EngineSimBlueprint::read(&std::fs::read(path).unwrap()).unwrap();
    let brake = simulation.brakes.air.expect("an air brake");
    assert_eq!(brake.equipment_type, 3);
    assert_eq!(brake.max_system_pressure, 43.5);
    assert_eq!(
        brake.control.as_ref().unwrap().cab_control,
        "TrainBrakeControl"
    );
    assert_eq!(brake.control.unwrap().full_service_pressure_drop, 43.5);
    assert_eq!(brake.hand_brake_force, 10000.0);
    assert!(brake.graduated_release);
    assert_eq!(brake.auxiliary, Some((15.0, 100.0)));
    assert_eq!(
        brake.distributor.unwrap().emergency_application_pressure,
        43.5
    );
    assert_eq!(
        simulation.air_system.unwrap().main_res_max_air_pressure,
        140.0
    );
}

#[test]
fn reads_dual_loco_and_dynamic_brakes() {
    let data = |kind: &str, percent: &str| {
        format!(
            r#"<cData><EquipmentType d:type="cDeltaString">{kind}</EquipmentType>
            <MaxForcePercentOfVehicleWeight d:type="sFloat32">{percent}</MaxForcePercentOfVehicleWeight>
            <ProportionalBrake d:type="cDeltaString">eTrue</ProportionalBrake>
            <MaxSystemPressure d:type="sFloat32">21</MaxSystemPressure></cData>"#
        )
    };
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint><EngineSimComponent>
        <cComponent><SubSystem><cOther>
          <TrainBrakeAssembly><cDual>
            <VacuumBrake>{}</VacuumBrake><AirBrake>{}</AirBrake>
          </cDual></TrainBrakeAssembly>
          <LocoBrakeAssembly><cLoco><BrakeType>{}</BrakeType></cLoco></LocoBrakeAssembly>
          <DynamicBrakesSystem><cDynamic>
            <DelayBeforeEngaging d:type="sFloat32">2</DelayBeforeEngaging>
            <MaxForce d:type="sFloat32">80</MaxForce>
            <BrakeEffortVsSpeed><cCSVContainer><CsvFile d:type="cDeltaString">a\b</CsvFile>
            </cCSVContainer></BrakeEffortVsSpeed>
          </cDynamic></DynamicBrakesSystem>
          <CylinderPressureForBrakeToCutPower d:type="sFloat32">30</CylinderPressureForBrakeToCutPower>
        </cOther></SubSystem></cComponent></EngineSimComponent></cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#,
        data("eVacuumSinglePipe", "50"),
        data("eAirSinglePipe", "66.5"),
        data("eAirSinglePipe", "70"),
    );
    let simulation = EngineSimBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(simulation.brakes.vacuum.unwrap().max_force_percent, 66.5);
    assert_eq!(simulation.brakes.air.unwrap().equipment_type, 2);
    let loco = simulation.brakes.loco.unwrap();
    assert_eq!(loco.max_force_percent, 70.0);
    assert!(loco.proportional);
    let dynamic = simulation.dynamic_brake.unwrap();
    assert_eq!((dynamic.delay, dynamic.max_force), (2.0, 80.0));
    assert_eq!(dynamic.effort_by_speed, r"a\b");
    assert_eq!(simulation.power_cut_pressure, 30.0);
    assert_eq!(simulation.brake_percent, Some(66.5));
}

#[test]
fn a_vacuum_brake_is_known_by_its_class() {
    // The 7F tender's vacuum brake calls itself `eAirSinglePipe`.
    let read = |class: &str| {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint><EngineSimComponent>
            <cComponent><SubSystem><cOther><TrainBrakeAssembly><cTrain><BrakeType><{class}>
              <EquipmentType d:type="cDeltaString">eAirSinglePipe</EquipmentType>
              <MaxSystemPressure d:type="sFloat32">21</MaxSystemPressure>
            </{class}></BrakeType></cTrain></TrainBrakeAssembly></cOther></SubSystem></cComponent>
            </EngineSimComponent></cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#
        );
        EngineSimBlueprint::read(xml.as_bytes()).unwrap().brakes
    };
    let vacuum = read("cTrainVacuumBrakeDataBlueprint");
    assert!(vacuum.air.is_none() && vacuum.vacuum.is_some());
    let air = read("cTrainAirBrakeDataBlueprint");
    assert!(air.air.is_some() && air.vacuum.is_none());
}

#[test]
fn reads_a_bogie() {
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><cBlueprintLoader {HEADER}><Blueprint><cBogeyBlueprint>
        <Geometry d:type="cDeltaString">bo02</Geometry>
        <Powered d:type="cDeltaString">eTrue</Powered>
        <Axle>
          <cBogeyBlueprint-tag_sAxle><Radius d:type="sFloat32">0.582</Radius>
            <HorizontalOffset d:type="sFloat32">-1.25</HorizontalOffset>
            <NodeId d:type="cDeltaString">bo02wh01</NodeId></cBogeyBlueprint-tag_sAxle>
          <cBogeyBlueprint-tag_sAxle><Radius d:type="sFloat32">0.5</Radius>
            <NodeId d:type="cDeltaString"></NodeId></cBogeyBlueprint-tag_sAxle>
        </Axle></cBogeyBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let bogie = BogieBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(bogie.geometry, "bo02");
    assert_eq!(bogie.axles.len(), 2);
    assert_eq!(bogie.axles[0].offset, -1.25);
    assert_eq!(bogie.axles[0].node, "bo02wh01");
    assert_eq!(bogie.axles[0].radius, 0.582);
    assert_eq!(bogie.pivot_offset, 0.0);
    assert!(bogie.powered);
    let trailer = xml.replace("eTrue", "eFalse");
    assert!(!BogieBlueprint::read(trailer.as_bytes()).unwrap().powered);
}

const HEADER: &str = r#"xmlns:d="http://www.kuju.com/TnT/2003/Delta""#;

#[test]
fn reads_a_vehicle() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
        <RailVehicleComponent><cEngineComponentBlueprint>
          <Mass d:type="sFloat32">44.2</Mass>
          <DragCoefficient d:type="sFloat32">5</DragCoefficient>
          <RollingFrictionCoefficient d:type="sFloat32">0.00232</RollingFrictionCoefficient>
          <AnimatedBodyNodeName d:type="cDeltaString">seat</AnimatedBodyNodeName>
        </cEngineComponentBlueprint></RailVehicleComponent>
        <EngineSimulationContainer><cEngineSimContainerBlueprint><EngineSimFile>
          <iBlueprintLibrary-cAbsoluteBlueprintID><BlueprintSetID>
            <iBlueprintLibrary-cBlueprintSetID><Provider>P</Provider><Product>Q</Product>
            </iBlueprintLibrary-cBlueprintSetID></BlueprintSetID>
            <BlueprintID>a\b.xml</BlueprintID></iBlueprintLibrary-cAbsoluteBlueprintID>
        </EngineSimFile></cEngineSimContainerBlueprint></EngineSimulationContainer>
        </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(vehicle.mass, 44.2);
    assert_eq!(vehicle.rolling_friction, 0.00232);
    assert_eq!(vehicle.body_node, "seat");
    assert_eq!(vehicle.engine_simulation.unwrap().path, r"a\b.xml");
}

#[test]
fn reads_scripts_and_mappers() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
        <RailVehicleComponent><cEngineComponentBlueprint>
          <Mass d:type="sFloat32">1</Mass>
          <DragCoefficient d:type="sFloat32">1</DragCoefficient>
          <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
          <StopgoRemapper d:type="cDeltaString"></StopgoRemapper>
          <IntermediateRemapper d:type="cDeltaString">Cl166</IntermediateRemapper>
          <ExpertRemapper d:type="cDeltaString">Cl167</ExpertRemapper>
        </cEngineComponentBlueprint></RailVehicleComponent>
        <ScriptComponent><cScriptComponentBlueprint>
          <Name d:type="cDeltaString">K\P\Engine</Name>
        </cScriptComponentBlueprint></ScriptComponent>
        </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(vehicle.mappers, ["", "Cl166", "Cl167"]);
    assert_eq!(vehicle.script.as_deref(), Some(r"K\P\Engine"));
}

#[test]
fn reads_a_cab_camera() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cCabCameraBlueprint>
        <UpdateComponent><cCabCameraUpdateBlueprint>
          <cameraOffset><cRVector3>
            <X d:type="sFloat32">-0.785</X><Y d:type="sFloat32">2.6</Y><Z d:type="sFloat32">8.8</Z>
          </cRVector3></cameraOffset>
          <cameraDirection><cRVector3>
            <X d:type="sFloat32">0</X><Y d:type="sFloat32">0</Y><Z d:type="sFloat32">1</Z>
          </cRVector3></cameraDirection>
          <horizontalDirectionalFreedom d:type="sFloat32">1.75</horizontalDirectionalFreedom>
          <MinFOV d:type="sFloat32">0.4</MinFOV>
        </cCabCameraUpdateBlueprint></UpdateComponent>
        </cCabCameraBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let camera = CabCamera::read(xml.as_bytes()).unwrap();
    let [camera] = camera.viewpoints[..] else {
        panic!("{camera:?}");
    };
    assert_eq!(camera.offset, [-0.785, 2.6, 8.8]);
    assert_eq!(camera.direction, [0.0, 0.0, 1.0]);
    assert_eq!(camera.turn, [1.75, 0.0]);
    assert_eq!(camera.fov, [0.4, 1.0]);

    let none = xml.replace(">1</Z>", ">0</Z>");
    let camera = CabCamera::read(none.as_bytes()).unwrap();
    assert_eq!(camera.viewpoints[0].direction, [0.0, 0.0, 1.0]);

    // Extra positions, as the Class 317's cab has.
    let vector = |field: &str, x: f32| {
        format!(
            r#"<{field}><cRVector3><X d:type="sFloat32">{x}</X><Y d:type="sFloat32">2.5</Y>
            <Z d:type="sFloat32">9</Z></cRVector3></{field}>"#
        )
    };
    let position = |x: f32, out: &str| {
        format!(
            r#"<cCabCameraPosition>{}{}
            <HorizontalDirectionalFreedom d:type="sFloat32">4</HorizontalDirectionalFreedom>
            <TransitionIn d:type="cDeltaString">eTrue</TransitionIn>
            <TransitionOut d:type="cDeltaString">{out}</TransitionOut>
            <MinFOV d:type="sFloat32">0.6</MinFOV></cCabCameraPosition>"#,
            vector("CameraOffset", x),
            vector("CameraDirection", x),
        )
    };
    let more = xml.replace(
        "</cCabCameraUpdateBlueprint>",
        &format!(
            "<TimelineEntry>{}{}</TimelineEntry></cCabCameraUpdateBlueprint>",
            position(0.75, "eTrue"),
            position(-0.5, "eFalse")
        ),
    );
    let camera = CabCamera::read(more.as_bytes()).unwrap().shifted(1.0);
    let [seat, right, left] = camera.viewpoints[..] else {
        panic!("{camera:?}");
    };
    assert_eq!(seat.offset, [-0.785, 2.6, 9.8]);
    assert_eq!(right.offset, [0.75, 2.5, 10.0]);
    assert_eq!((right.turn, right.fov), ([4.0, 0.0], [0.6, 1.0]));
    assert_eq!((right.glides, left.glides), ([true; 2], [true, false]));
    assert_eq!(right.direction, [0.75, 2.5, 9.0]);

    // The Class 156's passenger camera has another name for the direction: straight ahead then.
    let misnamed = more.replace("CameraDirection>", "windowCameraDirection>");
    let camera = CabCamera::read(misnamed.as_bytes());
    let viewpoints = camera.map(|camera| camera.viewpoints).unwrap_or_default();
    assert_eq!(viewpoints.len(), 3);
    assert_eq!(viewpoints[1].direction, [0.0, 0.0, 1.0]);
}

#[test]
fn reads_the_controls() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
        <RailVehicleComponent><cEngineComponentBlueprint>
          <Mass d:type="sFloat32">1</Mass>
          <DragCoefficient d:type="sFloat32">1</DragCoefficient>
          <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
        </cEngineComponentBlueprint></RailVehicleComponent>
        <ControlContainerComponent><cControlContainerBlueprint><ControlValues>
          <cControlContainerBlueprint-cControlValue>
            <ControlName d:type="cDeltaString">ThrottleAndBrake</ControlName>
            <DefaultValue d:type="sFloat32">-0.5</DefaultValue>
            <MinimumValue d:type="sFloat32">-1</MinimumValue>
            <MaximumValue d:type="sFloat32">1</MaximumValue>
            <InterfaceElements><cControlContainerBlueprint-cInteriorIrregularNotchedLever>
              <DifficultyType d:type="cDeltaString">Expert</DifficultyType>
              <DigitalInputSensitivity d:type="sFloat32">1</DigitalInputSensitivity>
              <RestInNotchedPosition d:type="cDeltaString">eTrue</RestInNotchedPosition>
              <Notch>
                <cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                  <Value d:type="sFloat32">0</Value>
                </cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                <cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                  <Value d:type="sFloat32">1</Value>
                </cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
              </Notch>
            </cControlContainerBlueprint-cInteriorIrregularNotchedLever></InterfaceElements>
          </cControlContainerBlueprint-cControlValue>
          <cControlContainerBlueprint-cControlValue>
            <ControlName d:type="cDeltaString">Speedo</ControlName>
            <MinimumValue d:type="sFloat32">0</MinimumValue>
            <MaximumValue d:type="sFloat32">150</MaximumValue>
          </cControlContainerBlueprint-cControlValue>
        </ControlValues></cControlContainerBlueprint></ControlContainerComponent>
        </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(vehicle.controls.len(), 2);
    let lever = &vehicle.controls[0];
    assert_eq!(
        (lever.name.as_str(), lever.default),
        ("ThrottleAndBrake", -0.5)
    );
    assert_eq!(lever.levers.len(), 1);
    assert_eq!(lever.levers[0].notches, Notches::Listed(vec![0.0, 1.0]));
    assert!(lever.levers[0].rest_in_notch && !lever.levers[0].auto_release);
    assert!(vehicle.controls[1].levers.is_empty());
}

#[test]
fn reads_animations_and_what_moves_them() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
        <RailVehicleComponent><cEngineComponentBlueprint>
          <Mass d:type="sFloat32">1</Mass>
          <DragCoefficient d:type="sFloat32">1</DragCoefficient>
          <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
        </cEngineComponentBlueprint></RailVehicleComponent>
        <RenderComponent><cAnimObjectRenderBlueprint><AnimSet>
          <iAnimObjectRenderBlueprint-cAnimation>
            <AnimationID d:type="cDeltaString">doors_l</AnimationID>
            <AnimationName d:type="cDeltaString">P\Q\doors_left</AnimationName>
          </iAnimObjectRenderBlueprint-cAnimation>
        </AnimSet></cAnimObjectRenderBlueprint></RenderComponent>
        <ControlContainerComponent><cControlContainerBlueprint><ControlValues>
          <cControlContainerBlueprint-cControlValue>
            <ControlName d:type="cDeltaString">DoorsLeft</ControlName>
            <MinimumValue d:type="sFloat32">0</MinimumValue>
            <MaximumValue d:type="sFloat32">1</MaximumValue>
            <InterfaceElements>
              <cControlContainerBlueprint-cExteriorAnimation>
                <DifficultyType d:type="cDeltaString">Intermediate</DifficultyType>
                <AnimationID d:type="cDeltaString">doors_l</AnimationID>
                <AnimStyle d:type="cDeltaString">Toggle</AnimStyle>
              </cControlContainerBlueprint-cExteriorAnimation>
              <cControlContainerBlueprint-cInteriorLever>
                <DifficultyType d:type="cDeltaString">StopGo</DifficultyType>
                <AnimationName d:type="cDeltaString">P\Q\lever</AnimationName>
              </cControlContainerBlueprint-cInteriorLever>
              <cControlContainerBlueprint-cInteriorVisibilityObject>
                <DifficultyType d:type="cDeltaString">StopGo</DifficultyType>
                <LowerVisibilityThreshold d:type="sFloat32">1</LowerVisibilityThreshold>
                <UpperVisibilityThreshold d:type="sFloat32">2</UpperVisibilityThreshold>
                <TransformName d:type="cDeltaString">lamp</TransformName>
                <ThresholdType d:type="cDeltaString">Target</ThresholdType>
              </cControlContainerBlueprint-cInteriorVisibilityObject>
            </InterfaceElements>
          </cControlContainerBlueprint-cControlValue>
        </ControlValues><WiperPairs>
          <cControlContainerBlueprint-cWiperPair>
            <TextureID d:type="cDeltaString">P\Q\mask</TextureID>
            <SlaveToAnimationA d:type="cDeltaString">wiper</SlaveToAnimationA>
            <SlaveToAnimationB d:type="cDeltaString"></SlaveToAnimationB>
          </cControlContainerBlueprint-cWiperPair>
        </WiperPairs></cControlContainerBlueprint></ControlContainerComponent>
        </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let animations = VehicleBlueprint::read(xml.as_bytes()).unwrap().animations;
    assert_eq!(animations.named[0].id, "doors_l");
    assert_eq!(animations.named[0].path, r"P\Q\doors_left");
    let exterior = &animations.exterior[0];
    assert_eq!(
        (
            exterior.control.as_str(),
            exterior.style,
            exterior.difficulty
        ),
        ("DoorsLeft", AnimStyle::Toggle, Difficulty::Intermediate)
    );
    assert_eq!(animations.cab[0].path, r"P\Q\lever");
    let lamp = &animations.visibility[0];
    assert_eq!(
        (lamp.node.as_str(), lamp.lower, lamp.upper),
        ("lamp", 1.0, 2.0)
    );
    assert!(lamp.by_target);
    let [wipers] = animations.wipers.as_slice() else {
        panic!("one pair");
    };
    assert_eq!(wipers.animations, ["wiper", ""]);
    assert_eq!(
        (wipers.mask.as_str(), wipers.normals.as_str()),
        (r"P\Q\mask", "")
    );
}

#[test]
fn reads_an_electric_engine_and_its_curve() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint>
        <EngineSimComponent><cEngineSimComponentBlueprint><SubSystem>
          <EngineSimulation-cElectricSubSystemBlueprint>
            <MaxForce d:type="sFloat32">15</MaxForce>
            <MaxSpeed d:type="sFloat32">110</MaxSpeed>
            <TractiveForceVSpeed><cCSVContainer>
              <CsvFile d:type="cDeltaString">P\Q\Curve</CsvFile>
            </cCSVContainer></TractiveForceVSpeed>
          </EngineSimulation-cElectricSubSystemBlueprint>
        </SubSystem></cEngineSimComponentBlueprint></EngineSimComponent>
        </cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let simulation = EngineSimBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(
        simulation.traction,
        Traction::Electric {
            max_force: 15.0,
            max_speed: 110.0,
            force_by_speed: r"P\Q\Curve".to_owned()
        }
    );

    let csv = format!(
        r#"<cCSVArray {HEADER}><CSVItem>
        <cCSVItem><X d:type="sFloat32">0</X><Y d:type="sFloat32">42</Y></cCSVItem>
        <cCSVItem><X d:type="sFloat32">25</X><Y d:type="sFloat32">40</Y></cCSVItem>
        </CSVItem></cCSVArray>"#
    );
    assert_eq!(
        read_curve(csv.as_bytes()).unwrap(),
        [[0.0, 42.0], [25.0, 40.0]]
    );
}

#[test]
fn reads_a_diesel_engine() {
    let xml = format!(
        r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint>
        <EngineSimComponent><cEngineSimComponentBlueprint><SubSystem>
          <EngineSimulation-cDieselElectricSubSystemBlueprint>
            <MaxForce d:type="sFloat32">55</MaxForce>
            <MaxSpeed d:type="sFloat32">140</MaxSpeed>
            <HasThyristorControl d:type="cDeltaString">eFalse</HasThyristorControl>
            <TimeToGetToMaxForce d:type="sFloat32">1</TimeToGetToMaxForce>
            <TractiveForceVSpeed><cCSVContainer>
              <CsvFile d:type="cDeltaString">P\Q\Speed</CsvFile>
            </cCSVContainer></TractiveForceVSpeed>
            <TractiveEffortVThrottle><cCSVContainer>
              <CsvFile d:type="cDeltaString">P\Q\Throttle</CsvFile>
            </cCSVContainer></TractiveEffortVThrottle>
            <PowerUnit><EngineSimulation-cDieselElectricPowerUnitBlueprint>
              <MaxPowerAtRail d:type="sFloat32">750</MaxPowerAtRail>
            </EngineSimulation-cDieselElectricPowerUnitBlueprint></PowerUnit>
          </EngineSimulation-cDieselElectricSubSystemBlueprint>
        </SubSystem></cEngineSimComponentBlueprint></EngineSimComponent>
        </cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#
    );
    let simulation = EngineSimBlueprint::read(xml.as_bytes()).unwrap();
    assert_eq!(
        simulation.traction,
        Traction::Diesel {
            max_force: 55.0,
            max_speed: 140.0,
            power: 750.0,
            has_thyristor_control: false,
            time_to_max_force: 1.0,
            force_by_speed: r"P\Q\Speed".to_owned(),
            force_by_throttle: r"P\Q\Throttle".to_owned(),
        }
    );
}

#[test]
fn reads_from_where_the_model_is_seen() {
    let seen = |view: &str| {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
            <RailVehicleComponent><cEngineComponentBlueprint>
              <Mass d:type="sFloat32">1</Mass>
              <DragCoefficient d:type="sFloat32">1</DragCoefficient>
              <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
            </cEngineComponentBlueprint></RailVehicleComponent>
            <RenderComponent><cAnimObjectRenderBlueprint>
              {view}
            </cAnimObjectRenderBlueprint></RenderComponent>
            </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
        [true, false].map(|inside| vehicle.body_view.drawn(inside))
    };
    for (view, drawn) in [
        ("AllViews", [true, true]),
        ("InternalView", [true, false]),
        ("ExternalView", [false, true]),
    ] {
        let field = format!(r#"<ViewType d:type="cDeltaString">{view}</ViewType>"#);
        assert_eq!(seen(&field), drawn, "{view}");
    }
    assert_eq!(seen(""), [false, true]);
}
