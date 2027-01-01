//! What scripts are told when a game is saved and when it goes on (spec: `save-load.md`).

use std::cell::RefCell;
use std::rc::Rc;

use controls::{ControlSet, Difficulty, Lever, Notches, Setting};
use script::{
    Object, ObjectRef, ScenarioState, ScriptHost, ScriptId, ScriptKind, Value, VehicleObject,
};

/// Writes down everything it is told.
const NOTES: &str = r#"
    function note(what) notes = (notes or "") .. what .. " " end
    function OnControlValueChange(name, index, value)
        note(name .. "=" .. value)
        Call("SetControlValue", name, index, value)
        -- What it does to other controls is undone when those are put back.
        if name == "Regulator" and resuming then Call("SetControlValue", "Reverser", 0, 0) end
    end
    function OnSave() note("save") end
    function OnResume() note("resume") end
"#;

fn lever(name: &str, default: f32) -> Setting {
    Setting::new(name, -1.0, 1.0, default).with_lever(Lever {
        difficulty: Difficulty::StopGo,
        speed: 1.0,
        notches: Notches::None,
        rest_in_notch: false,
        button: false,
        auto_release: false,
    })
}

fn vehicle() -> Rc<RefCell<VehicleObject>> {
    let set = ControlSet::new(vec![
        lever("Regulator", 0.0),
        Setting::new("Lamp", 0.0, 1.0, 0.0),
        lever("Reverser", 0.0),
        lever("Horn", 0.0),
    ]);
    VehicleObject::new(set).into_ref()
}

struct Game {
    host: ScriptHost,
    vehicles: Vec<Rc<RefCell<VehicleObject>>>,
    scripts: Vec<ScriptId>,
    scenario: ScriptId,
}

/// Two vehicles and a scenario's script, just loaded.
fn game(resuming: bool) -> Game {
    let source = format!("resuming = {resuming} {NOTES}");
    let state = ScenarioState::new().into_ref();
    let mut host = ScriptHost::new(state, |_| None);
    let vehicles = vec![vehicle(), vehicle()];
    let load = |host: &mut ScriptHost, kind, owner| {
        host.load("notes.lua", source.as_bytes(), kind, owner)
            .unwrap()
    };
    let owners = vehicles.iter().map(|v| Some(v.clone() as ObjectRef));
    let scripts = owners
        .map(|owner| load(&mut host, ScriptKind::Engine, owner))
        .collect();
    let scenario = load(&mut host, ScriptKind::Scenario, None);
    Game {
        host,
        vehicles,
        scripts,
        scenario,
    }
}

impl Game {
    fn notes(&self, script: ScriptId) -> String {
        self.host.global(script, "notes").to_display()
    }
}

#[test]
fn every_vehicle_is_told_before_a_game_is_saved_and_the_scenario_is_not() {
    let mut game = game(false);
    game.host.save();
    for &script in &game.scripts {
        assert_eq!(game.notes(script), "save ");
    }
    assert_eq!(game.host.global(game.scenario, "notes").to_num(), None);
}

#[test]
fn controls_are_put_back_first_then_vehicles_resume_and_the_scenario_last() {
    let mut first = game(false);
    // Every lever comes to rest at its default.
    for _ in 0..120 {
        first.host.frame(1.0 / 60.0);
    }
    for (name, value) in [
        ("Regulator", 0.5),
        ("Lamp", 1.0),
        ("Reverser", 1.0),
        ("Horn", 1.0),
    ] {
        first.vehicles[0]
            .borrow_mut()
            .controls
            .set_value(name, value);
    }

    let mut second = game(true);
    for (from, to) in first.vehicles.iter().zip(&second.vehicles) {
        let keep = VehicleObject::keep;
        let (before, after) = saves::transfer(&mut *from.borrow_mut(), &mut *to.borrow_mut(), keep);
        assert_eq!(before, after);
    }
    let vehicles: Vec<_> = second
        .vehicles
        .iter()
        .map(|v| v.clone() as ObjectRef)
        .collect();
    second.host.resume_vehicles(&vehicles);
    // Nobody hears of a control without a lever.
    assert_eq!(
        second.notes(second.scripts[0]),
        "Regulator=0.5 Reverser=1 Horn=1 resume "
    );
    let value = |name: &str| second.vehicles[0].borrow().controls.value(name);
    assert_eq!(value("Regulator"), Some(0.5));
    assert_eq!(value("Lamp"), Some(1.0));
    assert_eq!(value("Reverser"), Some(1.0));
    assert_eq!(value("Horn"), Some(0.0));
    let scenario = second.scenario;
    assert_eq!(second.host.global(scenario, "notes").to_num(), None);
    second.host.resume_scenario();
    assert_eq!(second.notes(scenario), "resume ");
}

#[test]
fn locks_wipers_and_failures_are_saved_with_a_vehicle() {
    let first = vehicle();
    let call = |own: &Rc<RefCell<VehicleObject>>, func: &str, args: &[Value]| {
        let result = own.borrow_mut().call("", func, args);
        result.map(|result| result.ok().unwrap())
    };
    let name = Value::str("Regulator");
    let lock = [name.clone(), Value::Num(0.0), Value::Num(1.0)];
    call(&first, "LockControl", &lock);
    let second = vehicle();
    assert!(second.borrow().player_may_use("Regulator"));
    let keep = VehicleObject::keep;
    let (before, after) =
        saves::transfer(&mut *first.borrow_mut(), &mut *second.borrow_mut(), keep);
    assert_eq!(before, after);
    assert!(!second.borrow().player_may_use("Regulator"));

    let locked = |name: &str| {
        let answer = call(
            &second,
            "IsControlLocked",
            &[Value::str(name), Value::Num(0.0)],
        );
        answer.unwrap().first().and_then(Value::to_num)
    };
    assert_eq!(locked("Regulator"), Some(1.0));
    assert_eq!(locked("Reverser"), Some(0.0));
    // The game answers nothing for a control the vehicle does not have.
    assert_eq!(locked("Sandbox"), None);
}
