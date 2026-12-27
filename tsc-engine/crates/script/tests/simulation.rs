//! What an engine simulation's script can call (spec: `lua-api/CheckOverspeed.md` and the others
//! registered by `cEngineSimComponent`).

use controls::{ControlSet, Setting};
use script::{ScenarioState, ScriptHost, ScriptKind, VehicleObject};

#[test]
fn a_simulation_without_parts_gets_no_answers() {
    let vehicle = VehicleObject::new(ControlSet::new(Vec::new())).into_ref();
    let mut host = ScriptHost::new(ScenarioState::new().into_ref(), |_| None);
    // The game never gives a simulation any parts, so each of these finds nothing to ask.
    let source = r#"
        function Setup()
            got = Call("Get", "Boiler", "Pressure")
            listed = Call("GetFromArray", "Table", "Curve", 1)
            first = Call("GetInitValue", "Mass")
            Call("Set", "Boiler", "Pressure", 1)
            Call("SubComponentUpdate", "Boiler", 0.1)
            Call("ApplyTorque", 10)
            Call("CheckOverspeed")
            done = 1
        end
    "#;
    let id = host
        .load(
            "sim.lua",
            source.as_bytes(),
            ScriptKind::EngineSim,
            Some(vehicle),
        )
        .unwrap();
    for name in ["got", "listed", "first"] {
        assert!(host.global(id, name).to_num().is_none(), "{name}");
    }
    assert_eq!(host.global(id, "done").to_num(), Some(1.0));
}

#[test]
fn check_overspeed_puts_the_emergency_brake_on() {
    let brake = Setting::new("EmergencyBrake", 0.0, 1.0, 0.0);
    let vehicle = VehicleObject::new(ControlSet::new(vec![brake])).into_ref();
    let mut host = ScriptHost::new(ScenarioState::new().into_ref(), |_| None);
    let source = r#"function Setup() end function Update() Call("CheckOverspeed") end"#;
    let kind = ScriptKind::EngineSim;
    host.load("sim.lua", source.as_bytes(), kind, Some(vehicle.clone()))
        .unwrap();
    let mut braked = |speed: f32, limit: Option<f32>| {
        {
            let mut vehicle = vehicle.borrow_mut();
            vehicle.state.speed = speed;
            vehicle.state.track_speed_limit = limit;
            vehicle.controls.set_value("EmergencyBrake", 0.0);
        }
        host.frame(0.1);
        let mut vehicle = vehicle.borrow_mut();
        let told = std::mem::take(&mut vehicle.stopped_for_speed);
        assert_eq!(told, vehicle.controls.value("EmergencyBrake") == Some(1.0));
        told
    };
    assert!(!braked(20.0, Some(20.0)));
    assert!(braked(20.1, Some(20.0)));
    assert!(!braked(-25.0, Some(20.0)));
    assert!(!braked(99.0, None));
    assert!(braked(101.0, None));
}
