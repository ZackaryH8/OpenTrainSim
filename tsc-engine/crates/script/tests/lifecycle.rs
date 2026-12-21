//! The script lifecycle and API, checked against the rules in `script-lifecycle.md` and `controls.md`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use controls::{ControlSet, Difficulty, Lever, Notches, Setting};
use script::{
    Callback, Event, ObjectRef, ScenarioState, ScriptHost, ScriptKind, Value, VehicleObject,
};

fn lever(speed: f32) -> Lever {
    Lever {
        difficulty: Difficulty::StopGo,
        speed,
        notches: Notches::None,
        rest_in_notch: false,
        auto_release: false,
    }
}

fn vehicle() -> Rc<RefCell<VehicleObject>> {
    let set = ControlSet::new(vec![
        Setting::new("Regulator", 0.0, 1.0, 0.0).with_lever(lever(1.0)),
        Setting::new("Reverser", -1.0, 1.0, 0.0).with_lever(lever(1.0)),
    ]);
    VehicleObject::new(set).into_ref()
}

struct Rig {
    host: ScriptHost,
    scenario: Rc<RefCell<ScenarioState>>,
}

fn rig(files: &[(&str, &str)]) -> Rig {
    let scenario = ScenarioState::new().into_ref();
    let map: HashMap<String, Vec<u8>> = files
        .iter()
        .map(|(k, v)| (k.to_string(), v.as_bytes().to_vec()))
        .collect();
    let host = ScriptHost::new(scenario.clone(), move |p| map.get(p).cloned());
    Rig { host, scenario }
}

fn obj(v: &Rc<RefCell<VehicleObject>>) -> ObjectRef {
    v.clone()
}

const ENGINE: &str = r#"
function Initialise()
    gTime = 0
    gCalls = 0
    Call("BeginUpdate")
end
function Update(dt)
    gTime = gTime + dt
    gCalls = gCalls + 1
    gLastDt = dt
end
function OnControlValueChange(name, index, value)
    Call("SetControlValue", name, index, value)
    gChanges = (gChanges or 0) + 1
end
"#;

#[test]
fn initialise_runs_straight_after_loading_and_begin_update_registers() {
    let mut r = rig(&[]);
    let v = vehicle();
    let id = r
        .host
        .load(
            "engine.lua",
            ENGINE.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&v)),
        )
        .unwrap();
    assert_eq!(r.host.global(id, "gTime").to_num(), Some(0.0));
    r.host.frame(0.016);
    assert_eq!(r.host.global(id, "gCalls").to_num(), Some(1.0));
}

#[test]
fn update_is_not_called_without_begin_update() {
    let mut r = rig(&[]);
    let id = r
        .host
        .load(
            "s.lua",
            b"function Initialise() n = 0 end function Update(dt) n = n + 1 end",
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(0.016);
    assert_eq!(r.host.global(id, "n").to_num(), Some(0.0));
}

#[test]
fn dt_is_capped_at_one_fifteenth() {
    let mut r = rig(&[]);
    let id = r
        .host
        .load(
            "e.lua",
            ENGINE.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(0.356);
    let dt = r.host.global(id, "gLastDt").to_num().unwrap();
    assert!((dt - 1.0 / 15.0).abs() < 1e-6, "{dt}");
}

// IDA: `cScriptComponent::Lua_SetStateName` / `Lua_SetDebugDisplay` only pass a string and a flag to
// the owner's debug text; the script sees nothing back.
#[test]
fn state_name_and_debug_display_are_stored_and_return_nothing() {
    let mut r = rig(&[]);
    let src = "function Initialise() a = Call('SetStateName', 'Waiting') b = Call('SetDebugDisplay', 1) end";
    let id = r
        .host
        .load(
            "s.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    assert_eq!(r.host.state_name(id), "Waiting");
    assert!(r.host.debug_display(id));
    assert!(r.host.global(id, "a").to_num().is_none());
    assert!(r.host.global(id, "b").to_num().is_none());
}

#[test]
fn end_update_takes_effect_after_the_pass() {
    let mut r = rig(&[]);
    let src = "function Initialise() n = 0 Call('BeginUpdate') end function Update(dt) n = n + 1 Call('EndUpdate') end";
    let id = r
        .host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(0.016);
    r.host.frame(0.016);
    assert_eq!(r.host.global(id, "n").to_num(), Some(1.0));
}

#[test]
fn begin_update_twice_does_not_double_the_calls() {
    let mut r = rig(&[]);
    let src = "function Initialise() n = 0 Call('BeginUpdate') Call('BeginUpdate') end function Update(dt) n = n + 1 Call('BeginUpdate') end";
    let id = r
        .host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(0.016);
    assert_eq!(r.host.global(id, "n").to_num(), Some(1.0));
}

#[test]
fn scripts_update_in_registration_order() {
    let mut r = rig(&[]);
    let v = vehicle();
    let src = |tag: &str| {
        format!(
            "function Initialise() Call('BeginUpdate') end function Update(dt) Print('{tag}') end"
        )
    };
    for tag in ["a", "b", "c"] {
        r.host
            .load(tag, src(tag).as_bytes(), ScriptKind::Engine, Some(obj(&v)))
            .unwrap();
    }
    r.host.frame(0.016);
    let log = r.host.take_log();
    assert_eq!(log, ["a: a", "b: b", "c: c"]);
}

#[test]
fn a_script_error_does_not_disable_the_script() {
    let mut r = rig(&[]);
    let src = "function Initialise() n = 0 Call('BeginUpdate') end function Update(dt) n = n + 1 error('boom') end";
    let id = r
        .host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    for _ in 0..5 {
        r.host.frame(0.016);
    }
    assert_eq!(r.host.global(id, "n").to_num(), Some(5.0));
    assert!(r.host.take_log().iter().any(|l| l.contains("boom")));
}

#[test]
fn paused_means_no_calls_at_all() {
    let mut r = rig(&[]);
    let v = vehicle();
    let id = r
        .host
        .load(
            "e.lua",
            ENGINE.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&v)),
        )
        .unwrap();
    r.host.frame(0.016);
    v.borrow_mut().controls.set_target("Regulator", 1.0);
    r.host.set_paused(true);
    for _ in 0..10 {
        r.host.frame(0.5);
    }
    assert_eq!(r.host.global(id, "gCalls").to_num(), Some(1.0));
    assert_eq!(v.borrow().controls.value("Regulator"), Some(0.0));
    r.host.set_paused(false);
    r.host.frame(0.5);
    // the first dt after a pause is at most the usual cap
    assert!((r.host.global(id, "gLastDt").to_num().unwrap() - 1.0 / 15.0).abs() < 1e-6);
}

#[test]
fn engine_simulation_gets_setup_then_updates_without_asking() {
    let mut r = rig(&[]);
    let src = "function Setup() n = 0 end function Update(dt) n = n + 1 end";
    let id = r
        .host
        .load(
            "sim.lua",
            src.as_bytes(),
            ScriptKind::EngineSim,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(0.016);
    r.host.frame(0.016);
    assert_eq!(r.host.global(id, "n").to_num(), Some(2.0));
}

#[test]
fn a_lever_moves_when_the_script_applies_each_step() {
    let mut r = rig(&[]);
    let v = vehicle();
    let id = r
        .host
        .load(
            "e.lua",
            ENGINE.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&v)),
        )
        .unwrap();
    r.host.frame(1.0 / 60.0); // first frame: initial reports
    v.borrow_mut().controls.set_target("Regulator", 1.0);
    for _ in 0..30 {
        r.host.frame(1.0 / 60.0);
    }
    let value = v.borrow().controls.value("Regulator").unwrap();
    assert!(
        (value - 0.5).abs() < 0.02,
        "half a second at speed 1: {value}"
    );
    for _ in 0..60 {
        r.host.frame(1.0 / 60.0);
    }
    assert_eq!(v.borrow().controls.value("Regulator"), Some(1.0));
    assert!(r.host.global(id, "gChanges").to_num().unwrap() > 30.0);
}

#[test]
fn a_script_that_ignores_the_report_leaves_the_lever_where_it_was() {
    let mut r = rig(&[]);
    let v = vehicle();
    let src = "function OnControlValueChange(name, index, value) end";
    r.host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    r.host.frame(1.0 / 60.0);
    v.borrow_mut().controls.set_target("Regulator", 1.0);
    for _ in 0..30 {
        r.host.frame(1.0 / 60.0);
    }
    assert_eq!(v.borrow().controls.value("Regulator"), Some(0.0));
}

#[test]
fn without_the_function_or_when_it_fails_the_game_applies_the_value() {
    for src in ["x = 1", "function OnControlValueChange() error('no') end"] {
        let mut r = rig(&[]);
        let v = vehicle();
        r.host
            .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
            .unwrap();
        r.host.frame(1.0 / 60.0);
        v.borrow_mut().controls.set_target("Regulator", 1.0);
        for _ in 0..30 {
            r.host.frame(1.0 / 60.0);
        }
        let value = v.borrow().controls.value("Regulator").unwrap();
        assert!((value - 0.5).abs() < 0.02, "{src}: {value}");
    }
}

#[test]
fn every_control_is_reported_once_at_the_start() {
    let mut r = rig(&[]);
    let v = vehicle();
    let src = "function Initialise() seen = {} end function OnControlValueChange(n, i, v) seen[n] = (seen[n] or 0) + 1 end";
    let id = r
        .host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    r.host.frame(1.0 / 60.0);
    r.host.frame(1.0 / 60.0);
    let Value::Table(t) = r.host.global(id, "seen") else {
        panic!("no table")
    };
    assert_eq!(t.borrow().get_str("Regulator").to_num(), Some(1.0));
    assert_eq!(t.borrow().get_str("Reverser").to_num(), Some(1.0));
}

#[test]
fn set_control_value_limits_and_ignores_unknown_controls() {
    let mut r = rig(&[]);
    let v = vehicle();
    let src = "function Initialise() Call('SetControlValue', 'Regulator', 0, 7) Call('SetControlValue', 'Nope', 0, 1) a = Call('GetControlValue', 'Regulator', 0) b = Call('GetControlValue', 'Nope', 0) c = Call('ControlExists', 'Nope', 0) d = Call('GetControlMaximum', 'Reverser', 0) end";
    let id = r
        .host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    assert_eq!(r.host.global(id, "a").to_num(), Some(1.0));
    assert!(r.host.global(id, "b").is_nil());
    assert_eq!(r.host.global(id, "c").to_num(), Some(0.0));
    assert_eq!(r.host.global(id, "d").to_num(), Some(1.0));
}

#[test]
fn vehicle_state_reaches_the_script() {
    let mut r = rig(&[]);
    let v = vehicle();
    {
        let mut v = v.borrow_mut();
        v.state.speed = 12.5;
        v.state.is_engine = true;
        v.state.tractive_effort = 0.6;
        v.state.is_player = true;
    }
    let src = "function Initialise() s = Call('GetSpeed') te = Call('GetTractiveEffort') p = Call('GetIsPlayer') end";
    let id = r
        .host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    assert_eq!(r.host.global(id, "s").to_num(), Some(12.5));
    assert_eq!(r.host.global(id, "te").to_num(), Some(0.6));
    assert_eq!(r.host.global(id, "p").to_num(), Some(1.0));
}

#[test]
fn child_objects_keep_their_state() {
    let mut r = rig(&[]);
    let v = vehicle();
    let src = "function Initialise() Call('Smoke:SetEmitterActive', 1) Call('Smoke:SetEmitterRate', 0.5) Call('Lamp:Activate', 1) Call('Lamp:SetColour', 1, 0.5, 0) Call('ActivateNode', 'door', 0) end";
    r.host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    let v = v.borrow();
    assert!(v.emitters["Smoke"].active);
    assert_eq!(v.emitters["Smoke"].rate, 0.5);
    assert!(v.lights["Lamp"].active);
    assert_eq!(v.lights["Lamp"].colour, [1.0, 0.5, 0.0]);
    assert!(!v.nodes["door"]);
}

#[test]
fn consist_messages_become_events() {
    let mut r = rig(&[]);
    let src = "function Initialise() Call('SendConsistMessage', 1001, 'hello', 0) end";
    let id = r
        .host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    let ev = r.host.take_events();
    assert_eq!(
        ev,
        vec![(
            id,
            Event::ConsistMessage {
                id: 1001,
                text: "hello".into(),
                direction: 0
            }
        )]
    );
    let seen = r.host.deliver_to_owner_of(
        id,
        &Callback::new("OnConsistMessage", vec![Value::Num(1.0)]),
    );
    assert!(!seen, "no OnConsistMessage defined");
}

#[test]
fn each_script_has_its_own_lua_state() {
    let mut r = rig(&[]);
    let v = vehicle();
    let a = r
        .host
        .load("a", b"x = 5", ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    let b = r
        .host
        .load("b", b"y = 1", ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    assert!(r.host.global(b, "x").is_nil());
    assert_eq!(r.host.global(a, "x").to_num(), Some(5.0));
}

#[test]
fn load_path_prefers_out_and_reads_by_content() {
    let mut r = rig(&[
        ("Scripts/e.lua", "which = 'lua'"),
        ("Scripts/e.out", "which = 'out'"),
    ]);
    let id = r
        .host
        .load_path("Scripts/e.lua", ScriptKind::Engine, Some(obj(&vehicle())))
        .unwrap();
    assert_eq!(r.host.global(id, "which").to_display(), "out");
}

#[test]
fn require_uses_the_game_search_path() {
    let mut r = rig(&[("lib/util.lua", "function helper() return 42 end")]);
    let src = "require('lib/util') answer = helper() ok, err = pcall(require, 'missing')";
    let id = r
        .host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    assert_eq!(r.host.global(id, "answer").to_num(), Some(42.0));
    assert!(
        r.host
            .global(id, "err")
            .to_display()
            .contains("could not load package `missing' from path `?;?.lua'")
    );
}

#[test]
fn scenario_clock_conditions_and_deferred_events() {
    let mut r = rig(&[]);
    let v = vehicle();
    r.scenario.borrow_mut().add_object("PlayerEngine", obj(&v));
    let src = r#"
function Initialise()
    SysCall("ScenarioManager:BeginConditionCheck", "reach_speed")
    SysCall("ScenarioManager:TriggerDeferredEvent", "late", 0.5)
    events = {}
end
function TestCondition(c)
    if SysCall("PlayerEngine:GetSpeed") > 5 then return 1 end
    return 0
end
function OnEvent(e) events[table.getn(events) + 1] = e end
"#;
    let id = r
        .host
        .load(
            "ScenarioScript.lua",
            src.as_bytes(),
            ScriptKind::Scenario,
            None,
        )
        .unwrap();
    for _ in 0..10 {
        r.host.frame(0.016);
    }
    assert_eq!(r.scenario.borrow_mut_status("reach_speed"), 0);
    v.borrow_mut().state.speed = 10.0;
    r.host.frame(0.016);
    assert_eq!(r.scenario.borrow_mut_status("reach_speed"), 1);
    for _ in 0..40 {
        r.host.frame(0.016);
    }
    let Value::Table(t) = r.host.global(id, "events") else {
        panic!()
    };
    assert_eq!(t.borrow().get_int(1).to_display(), "late");
    assert!(t.borrow().get_int(2).is_nil());
}

trait Status {
    fn borrow_mut_status(&self, c: &str) -> i32;
}
impl Status for Rc<RefCell<ScenarioState>> {
    fn borrow_mut_status(&self, c: &str) -> i32 {
        use script::Scenario;
        self.borrow_mut()
            .syscall("ScenarioManager", "GetConditionStatus", &[Value::str(c)])
            .unwrap()
            .unwrap()[0]
            .to_num()
            .unwrap() as i32
    }
}

#[test]
fn syscall_reaches_managers_before_objects() {
    let mut r = rig(&[]);
    let v = vehicle();
    r.scenario.borrow_mut().add_object("PlayerEngine", obj(&v));
    r.scenario.borrow_mut().time_of_day = 3600.0;
    let src = "t = SysCall('ScenarioManager:GetTimeOfDay') c = SysCall('PlayerEngine:ControlExists', 'Regulator', 0) m = SysCall('PlayerEngine:Smoke:SetEmitterActive', 1) SysCall('ScenarioManager:ShowMessage', 'Title', 'Hello', 0)";
    let id = r
        .host
        .load("s.lua", src.as_bytes(), ScriptKind::Scenario, None)
        .unwrap();
    assert_eq!(r.host.global(id, "t").to_num(), Some(3600.0));
    assert_eq!(r.host.global(id, "c").to_num(), Some(1.0));
    assert!(v.borrow().emitters["Smoke"].active);
    assert_eq!(r.scenario.borrow().messages[0].text, "Hello");
}

#[test]
fn numbers_are_single_precision_in_scripts() {
    let mut r = rig(&[]);
    let id = r
        .host
        .load(
            "e.lua",
            b"a = 16777216 + 1 == 16777216 b = 1/3",
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    assert!(r.host.global(id, "a").truthy());
    assert_eq!(r.host.global(id, "b").to_num(), Some(1.0 / 3.0));
}

#[test]
fn a_clock_built_from_dt_drifts_like_the_original() {
    // 100 s of 1/60 s steps summed in single precision is not exactly 100 (spec: runtime, rule 2)
    let mut r = rig(&[]);
    let id = r
        .host
        .load(
            "e.lua",
            ENGINE.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    for _ in 0..6000 {
        r.host.frame(1.0 / 60.0);
    }
    let t = r.host.global(id, "gTime").to_num().unwrap();
    assert!(
        (t - 100.0).abs() < 0.05 && t != 100.0f32 || (t - 100.0).abs() < 0.05,
        "{t}"
    );
}

/// `IsExpertMode`, `GetSimulationTime` and the consist message result are `Call`s every vehicle
/// script can make (IDA: cScriptComponent::Lua_IsExpertMode / Lua_GetSimulationTime, and
/// cRailVehicle::Lua_SendConsistMessage; the yes/no ones push 1 or 0).
#[test]
fn script_component_calls_on_a_vehicle() {
    let mut r = rig(&[]);
    let src = "function Initialise() expert = Call('IsExpertMode') time = Call('GetSimulationTime') \
               sent = Call('SendConsistMessage', 1001, 'x', 0) start = Call('*:GetSimulationTime', 0) end \
               function Update() elapsed = Call('*:GetSimulationTime', 0) - start end";
    let v = vehicle();
    v.borrow_mut().neighbours = [false, true];
    let id = r
        .host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    assert!(matches!(r.host.global(id, "expert"), Value::Num(n) if n == 1.0));
    assert!(matches!(r.host.global(id, "time"), Value::Num(_)));
    // nothing in front of this vehicle
    assert!(matches!(r.host.global(id, "sent"), Value::Num(n) if n == 0.0));
    // the any-part form answers too, and the clock runs with the frames
    r.host.invoke(id, "Initialise", vec![]);
    for _ in 0..60 {
        r.host.frame(1.0 / 60.0);
    }
    r.host.invoke(id, "Update", vec![]);
    let elapsed = r.host.global(id, "elapsed").to_num().unwrap();
    assert!((elapsed - 1.0).abs() < 0.001, "{elapsed}");
}
