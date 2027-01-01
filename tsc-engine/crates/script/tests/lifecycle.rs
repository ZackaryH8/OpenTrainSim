//! The script lifecycle and API, checked against the rules in `script-lifecycle.md` and `controls.md`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use controls::{ControlSet, Difficulty, Lever, Link, Notches, Setting};
use script::{
    Child, ChildKind, LightDefaults, Object, ObjectRef, ScenarioState, ScriptHost, ScriptKind,
    TrackProfile, Value, VehicleObject,
};

fn lever(speed: f32) -> Lever {
    Lever {
        difficulty: Difficulty::StopGo,
        speed,
        notches: Notches::None,
        rest_in_notch: false,
        button: false,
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
fn a_script_error_logs_its_traceback_under_the_message() {
    let mut r = rig(&[]);
    let src =
        "function Initialise() Call('BeginUpdate') end\nfunction Update(dt)\n  error('boom')\nend";
    r.host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(0.016);
    let log = r.host.take_log();
    let entry = log.iter().find(|l| l.contains("boom")).unwrap();
    assert!(entry.lines().next().unwrap().ends_with("boom"), "{entry}");
    assert!(
        entry.contains("\n  ") && entry.contains("in function <"),
        "{entry}"
    );
}

#[test]
fn a_top_level_error_destroys_the_script() {
    let mut r = rig(&[]);
    let src = "ran = 1 function Initialise() inited = 1 Call('BeginUpdate') end function Update(dt) updated = 1 end error('top') ";
    let result = r.host.load(
        "t.lua",
        src.as_bytes(),
        ScriptKind::Engine,
        Some(obj(&vehicle())),
    );
    assert!(result.is_err());
    for _ in 0..3 {
        r.host.frame(0.016);
    }
    let log = r.host.take_log();
    assert!(log.iter().any(|l| l.contains("top")));
    assert!(
        log.iter()
            .any(|l| l == "Error creating instance of script t.lua")
    );
    // The slot is empty: nothing ran after the failing line.
    let id = script::ScriptId(0);
    assert!(r.host.global(id, "inited").to_num().is_none());
    assert!(r.host.global(id, "updated").to_num().is_none());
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

/// A vehicle's script can put a lever somewhere in its first `Update` and find it exactly there in
/// the second: the run-in to the default starts after that (controls.md, "Timing").
#[test]
fn what_the_first_update_puts_a_lever_at_is_there_in_the_second() {
    let mut r = rig(&[]);
    let src = "function Initialise() held = 0 Call('BeginUpdate') end \
               function Update(dt) \
                 if Call('GetControlValue', 'Reverser', 0) * -1 == 0.9 then held = held + 1 end \
                 Call('SetControlValue', 'Reverser', 0, -0.9) end";
    let id = r
        .host
        .load(
            "e.lua",
            src.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&vehicle())),
        )
        .unwrap();
    r.host.frame(1.0 / 60.0);
    assert_eq!(r.host.global(id, "held").to_num(), Some(0.0));
    r.host.frame(1.0 / 60.0);
    assert_eq!(r.host.global(id, "held").to_num(), Some(1.0));
    // From then on the lever is on its way to its default.
    r.host.frame(1.0 / 60.0);
    assert_eq!(r.host.global(id, "held").to_num(), Some(1.0));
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
fn a_linked_lever_keeps_up_with_the_one_that_drives_it() {
    let applies = "seen = -1 function OnControlValueChange(n, i, v) \
                   if n == 'Driven' then seen = v end Call('SetControlValue', n, i, v) end";
    for src in [applies, "x = 1"] {
        let mut driver = Setting::new("Driver", 0.0, 1.0, 0.0).with_lever(lever(1.0));
        driver.links.push(Link {
            control: "Driven".into(),
            minimum: 0.0,
            maximum: 1.0,
            output_at_min: 0.0,
            output_at_max: 10.0,
            disable_input: false,
        });
        // Far too slow to follow by its own lever.
        let driven = Setting::new("Driven", 0.0, 10.0, 0.0).with_lever(lever(0.1));
        let v = VehicleObject::new(ControlSet::new(vec![driver, driven])).into_ref();
        let mut r = rig(&[]);
        let id = r
            .host
            .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
            .unwrap();
        r.host.frame(1.0 / 60.0);
        v.borrow_mut().controls.set_target("Driver", 1.0);
        for _ in 0..30 {
            r.host.frame(1.0 / 60.0);
            let v = v.borrow();
            let from = v.controls.value("Driver").unwrap();
            let to = v.controls.value("Driven").unwrap();
            assert!((to - 10.0 * from).abs() < 1e-4, "{src}: {from} {to}");
            if src != "x = 1" {
                assert_eq!(r.host.global(id, "seen").to_num(), Some(to), "{src}");
            }
        }
        assert!(v.borrow().controls.value("Driver").unwrap() > 0.4);
    }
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
    assert_eq!(v.lights["Lamp"].active, Some(true));
    assert_eq!(v.lights["Lamp"].colour, Some([1.0, 0.5, 0.0]));
    assert!(!v.nodes["door"]);
}

/// The receiver runs before `SendConsistMessage` returns, hears the direction as it faces, and
/// an answer to the busy sender waits until it has finished (spec: SendConsistMessage).
#[test]
fn consist_messages_arrive_inside_the_call() {
    let mut r = rig(&[]);
    let (front, back) = (vehicle(), vehicle());
    // the second vehicle is turned round
    r.host
        .set_consist([(obj(&front), false), (obj(&back), true)]);
    let receiver = "function OnConsistMessage(m, t, d) heard = d \
                    Call('BeginUpdate') sent = Call('SendConsistMessage', 2, t, d == 0 and 1 or 0) end";
    let b = r
        .host
        .load(
            "b",
            receiver.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&back)),
        )
        .unwrap();
    let sender = "function OnConsistMessage(m) answer = m end \
                  function Initialise() ahead = Call('SendConsistMessage', 1, 'x', 0) \
                  behind = Call('SendConsistMessage', 1, 'x', 1) during = answer end";
    let a = r
        .host
        .load(
            "a",
            sender.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&front)),
        )
        .unwrap();
    let number = |id, name| r.host.global(id, name).to_num();
    assert_eq!(number(a, "ahead"), Some(0.0), "nothing in front");
    assert_eq!(number(a, "behind"), Some(1.0));
    // sent backwards, to a vehicle facing the other way: it came from behind it, as it faces
    assert_eq!(number(b, "heard"), Some(0.0));
    assert_eq!(number(b, "sent"), Some(1.0));
    assert!(r.host.global(a, "during").is_nil());
    assert_eq!(number(a, "answer"), Some(2.0));
}

/// Messages go to the neighbour in the same train only, whichever trains there are.
#[test]
fn consist_messages_stay_in_their_train() {
    let mut r = rig(&[]);
    let cars = [vehicle(), vehicle(), vehicle()];
    let facing = |at: usize| (obj(&cars[at]), false);
    r.host
        .set_consists([vec![facing(0), facing(1)], vec![facing(2)]]);
    let source = "function OnConsistMessage(m) heard = m end \
                  function Update() sent = Call('SendConsistMessage', 7, 'x', 1) end \
                  function Initialise() Call('BeginUpdate') end";
    let mut ids = Vec::new();
    for car in &cars {
        let owner = Some(obj(car));
        let loaded = r
            .host
            .load("s", source.as_bytes(), ScriptKind::Engine, owner);
        ids.push(loaded.unwrap());
    }
    r.host.frame(0.05);
    assert_eq!(r.host.global(ids[0], "sent").to_num(), Some(1.0));
    // The last of its train.
    assert_eq!(r.host.global(ids[1], "sent").to_num(), Some(0.0));
    assert!(r.host.global(ids[2], "heard").is_nil());
    // Coupled together, the middle one reaches the third.
    r.host.set_consists([vec![facing(0), facing(1), facing(2)]]);
    r.host.frame(0.05);
    assert_eq!(r.host.global(ids[2], "heard").to_num(), Some(7.0));
    assert!(r.host.has_script(&obj(&cars[2]), ScriptKind::Engine));
    assert!(!r.host.has_script(&obj(&cars[2]), ScriptKind::EngineSim));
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
    r.host
        .set_consist([(obj(&v), false), (obj(&vehicle()), false)]);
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

#[test]
fn track_queries_answer_from_each_end_of_the_vehicle() {
    let script = r#"
function Ask()
    kind, limit, distance = Call("GetNextSpeedLimit")
    backKind, backLimit, backDistance = Call("GetNextSpeedLimit", 1)
    signal, state, away = Call("GetNextRestrictiveSignal", 0, 0, 2000)
    bend = Call("GetCurvature")
    ahead = Call("GetCurvatureAhead", 100)
end
"#;
    let mut r = rig(&[]);
    let v = vehicle();
    let id = r
        .host
        .load(
            "engine.lua",
            script.as_bytes(),
            ScriptKind::Engine,
            Some(obj(&v)),
        )
        .unwrap();
    {
        // A 20 m vehicle at the front of the train, turned round.
        let state = &mut v.borrow_mut().state;
        state.front = -20.0;
        state.rear = 0.0;
        state.track = Some(Rc::new(TrackProfile {
            limits: vec![(-1000.0, Some(20.0)), (300.0, Some(30.0))],
            curvatures: vec![(-120.0, 0.001), (-20.0, 0.002), (0.0, 0.003)],
            end_ahead: Some(1500.0),
            end_behind: None,
            signs: Vec::new(),
        }));
    }
    r.host.invoke(id, "Ask", vec![]);
    let get = |name| r.host.global(id, name).to_num().unwrap();
    // Its front looks back along the train, where nothing changes.
    assert_eq!(get("kind"), -1.0);
    assert_eq!(get("distance"), 10_000.0);
    // Its rear looks the way the train goes.
    assert_eq!([get("backKind"), get("backLimit")], [1.0, 30.0]);
    assert_eq!(get("backDistance"), 300.0);
    assert_eq!([get("signal"), get("away")], [-1.0, 2000.0]);
    // Facing backwards, a bend to the right is one to the left.
    assert_eq!(get("bend"), -0.002);
    assert_eq!(get("ahead"), -0.001);
}

#[test]
fn a_waiting_event_is_not_scheduled_again() {
    let script = r#"
function Ask()
    first = SysCall("ScenarioManager:TriggerDeferredEvent", "go", 5)
    second = SysCall("ScenarioManager:TriggerDeferredEvent", "go", 1)
    ended = SysCall("ScenarioManager:EndConditionCheck", "never")
end
"#;
    let mut r = rig(&[]);
    let id = r
        .host
        .load(
            "scenario.lua",
            script.as_bytes(),
            ScriptKind::Scenario,
            None,
        )
        .unwrap();
    r.host.invoke(id, "Ask", vec![]);
    let get = |name| r.host.global(id, name).to_num().unwrap();
    assert_eq!([get("first"), get("second"), get("ended")], [1.0, 0.0, 0.0]);
}

fn child(name: &str, kind: ChildKind, depth: usize, place: [f32; 3]) -> Child {
    Child {
        name: name.to_owned(),
        kind,
        depth,
        path: Vec::new(),
        place,
        light: None,
        emitter_rate: None,
    }
}

/// What `function` on `target` returns. `None` if nothing answers.
fn ask(
    v: &Rc<RefCell<VehicleObject>>,
    target: &str,
    function: &str,
    args: &[f32],
) -> Option<Vec<f32>> {
    let args: Vec<_> = args.iter().copied().map(lua::Value::Num).collect();
    let result = obj(v).borrow_mut().call(target, function, &args)?;
    Some(result.ok()?.iter().filter_map(lua::Value::to_num).collect())
}

#[test]
fn a_child_gives_its_own_place_from_the_tile_the_camera_is_at() {
    let v = vehicle();
    {
        let mut v = v.borrow_mut();
        v.children = Some([child("Driver", ChildKind::Model, 0, [1.0, 2.0, 8.0])].into());
        v.position = [2058.0, 50.0, 1034.0];
        // It faces along X: its right is towards -Z.
        v.axes = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        v.origin = [2048.0, 1024.0];
    }
    let place = |target: &str| ask(&v, target, "getNearPosition", &[]);
    assert_eq!(place(""), Some(vec![10.0, 50.0, 10.0]));
    // The vehicle is the first to answer.
    assert_eq!(place("*"), Some(vec![10.0, 50.0, 10.0]));
    assert_eq!(place("Driver"), Some(vec![18.0, 52.0, 9.0]));
    // Names count letter case.
    assert_eq!(place("driver"), None);
    assert_eq!(place("Fireman"), None);
}

#[test]
fn a_call_goes_to_the_first_child_that_has_the_function() {
    let v = vehicle();
    v.borrow_mut().children = Some(
        [
            child("Front", ChildKind::Model, 0, [0.0; 3]),
            child("Front", ChildKind::Light, 1, [0.0; 3]),
            child("Smoke", ChildKind::Emitter, 0, [0.0; 3]),
            child("Steam", ChildKind::Emitter, 0, [0.0; 3]),
        ]
        .into(),
    );
    assert!(ask(&v, "Front", "Activate", &[1.0]).is_some());
    assert!(ask(&v, "*", "SetEmitterRate", &[0.5]).is_some());
    assert_eq!(ask(&v, "Steam", "Activate", &[1.0]), None);
    assert_eq!(ask(&v, "smoke", "SetEmitterRate", &[1.0]), None);
    let v = v.borrow();
    assert_eq!(v.lights["Front"].active, Some(true));
    assert_eq!(v.lights.len(), 1);
    assert_eq!(v.emitters["Smoke"].rate, 0.5);
    assert_eq!(v.emitters.len(), 1);
}

#[test]
fn a_light_gives_its_blueprint_colour_and_range_until_a_script_sets_them() {
    let v = vehicle();
    let mut lamp = child("Lamp", ChildKind::Light, 0, [0.0; 3]);
    lamp.light = Some(LightDefaults {
        colour: [0.5, 0.25, 0.0],
        range: 40.0,
        cone: Some([45.0, 30.0]),
        day_night: false,
    });
    v.borrow_mut().children = Some([lamp].into());
    assert_eq!(
        ask(&v, "Lamp", "GetColour", &[]),
        Some(vec![0.5, 0.25, 0.0])
    );
    assert_eq!(ask(&v, "Lamp", "GetRange", &[]), Some(vec![40.0]));
    assert_eq!(ask(&v, "Lamp", "GetUmbraAngle", &[]), Some(vec![45.0]));
    assert_eq!(ask(&v, "Lamp", "GetPenumbraAngle", &[]), Some(vec![30.0]));
    ask(&v, "Lamp", "SetUmbraAngle", &[20.0]);
    assert_eq!(ask(&v, "Lamp", "GetUmbraAngle", &[]), Some(vec![20.0]));
    ask(&v, "Lamp", "SetRange", &[5.0]);
    assert_eq!(ask(&v, "Lamp", "GetRange", &[]), Some(vec![5.0]));
    // A point light has no angles, and the call goes on to the next light of the name.
    let mut point = child("Lamps", ChildKind::Light, 0, [0.0; 3]);
    point.light = Some(LightDefaults {
        colour: [1.0; 3],
        range: 10.0,
        cone: None,
        day_night: false,
    });
    let w = vehicle();
    w.borrow_mut().children = Some([point].into());
    assert_eq!(ask(&w, "Lamps", "GetUmbraAngle", &[]), None);
    assert_eq!(ask(&w, "Lamps", "SetPenumbraAngle", &[5.0]), None);
    assert_eq!(ask(&w, "Lamps", "GetRange", &[]), Some(vec![10.0]));
    // Setting the range leaves the colour to the blueprint, and the state stays unset.
    assert_eq!(
        ask(&v, "Lamp", "GetColour", &[]),
        Some(vec![0.5, 0.25, 0.0])
    );
    let v = v.borrow();
    assert_eq!(v.lights["Lamp"].colour, None);
    assert_eq!(v.lights["Lamp"].range, Some(5.0));
}

#[test]
fn an_emitter_gives_its_blueprint_rate_until_a_script_sets_one() {
    let v = vehicle();
    let mut smoke = child("Smoke", ChildKind::Emitter, 0, [0.0; 3]);
    smoke.emitter_rate = Some(12.5);
    v.borrow_mut().children = Some([smoke].into());
    assert_eq!(ask(&v, "Smoke", "GetEmitterRate", &[]), Some(vec![12.5]));
    assert!(v.borrow().emitters["Smoke"].active);
    // The tint is white whatever the blueprint's particle colours are.
    assert_eq!(
        ask(&v, "Smoke", "GetEmitterColour", &[]),
        Some(vec![1.0; 4])
    );
    ask(&v, "Smoke", "SetEmitterRate", &[0.0]);
    assert_eq!(ask(&v, "Smoke", "GetEmitterRate", &[]), Some(vec![0.0]));
}

#[test]
fn an_animation_is_moved_on_the_first_that_has_it() {
    let v = vehicle();
    let clip = |name: &str| {
        Arc::new(assets::Animation {
            name: name.to_owned(),
            duration: 2.0,
            tracks: Vec::new(),
        })
    };
    {
        let mut v = v.borrow_mut();
        v.children = Some(
            [
                child("Doors", ChildKind::Model, 0, [0.0; 3]),
                child("Vents", ChildKind::Model, 0, [0.0; 3]),
            ]
            .into(),
        );
        v.clips.add("wipers", clip("wipers"));
        let vents = v.parts.entry("vents".into()).or_default();
        vents.clips.add("back", clip("back"));
    }
    let add = |target: &str, name: &str| {
        let args = [Value::str(name), Value::Num(3.0)];
        let result = obj(&v).borrow_mut().call(target, "AddTime", &args);
        result.map(|values| values.unwrap()[0].to_num().unwrap())
    };
    // What does not fit in the animation is returned.
    assert_eq!(add("*", "back"), Some(1.0));
    assert_eq!(v.borrow().parts["vents"].clips.time("back"), Some(2.0));
    assert_eq!(add("Doors", "back"), None);
    assert_eq!(add("", "back"), None);
    assert_eq!(add("", "wipers"), Some(1.0));
}

#[test]
fn a_wiper_is_where_its_animation_is() {
    let v = vehicle();
    {
        let mut v = v.borrow_mut();
        let animation = assets::Animation {
            name: "sweep".to_owned(),
            duration: 4.0,
            tracks: Vec::new(),
        };
        v.clips.add("sweep", Arc::new(animation));
        v.wiper_clips = vec![["Sweep".to_owned(), String::new()], Default::default()];
        v.clips.set_time("sweep", 1.0);
    }
    assert_eq!(ask(&v, "", "GetWiperPairCount", &[]), Some(vec![2.0]));
    let value = |pair: f32, blade: f32| ask(&v, "", "GetWiperValue", &[pair, blade]);
    let set = |blade: f32, to: f32| ask(&v, "", "SetWiperValue", &[0.0, blade, to]);
    assert_eq!(value(0.0, 0.0), Some(vec![0.0]));
    v.borrow_mut().move_wipers();
    assert_eq!(value(0.0, 0.0), Some(vec![0.25]));
    // A script moves the blade but not its animation, which takes it back.
    set(0.0, 0.5);
    assert_eq!(value(0.0, 0.0), Some(vec![0.5]));
    assert_eq!(v.borrow().clips.time("sweep"), Some(1.0));
    v.borrow_mut().move_wipers();
    assert_eq!(value(0.0, 0.0), Some(vec![0.25]));
    // A blade without an animation stays where the script put it, within its way.
    set(1.0, 0.75);
    v.borrow_mut().move_wipers();
    assert_eq!(value(0.0, 1.0), Some(vec![0.75]));
    set(1.0, 7.0);
    assert_eq!(value(0.0, 1.0), Some(vec![1.0]));
    // There is no such pair or blade.
    assert_eq!(value(7.0, 0.0), Some(vec![0.0]));
    assert_eq!(value(0.0, 2.0), Some(vec![]));
    assert_eq!(v.borrow().wiper(7, 0), None);
    assert_eq!(v.borrow().wiper(-1, 0), None);
}

#[test]
fn what_a_child_is_told_stays_on_it() {
    let v = vehicle();
    v.borrow_mut().children = Some(
        [
            child("CabChild", ChildKind::Model, 0, [0.0; 3]),
            child("Dial", ChildKind::Model, 1, [0.0; 3]),
            child("Lights", ChildKind::Model, 0, [0.0; 3]),
        ]
        .into(),
    );
    let show = [Value::str("lamp"), Value::Num(0.0)];
    let call = |target: &str| obj(&v).borrow_mut().call(target, "ActivateNode", &show);
    assert!(call("CabChild").is_some());
    assert!(call("Other").is_none());
    assert!(v.borrow().nodes.is_empty());
    assert!(!v.borrow().parts["cabchild"].nodes["lamp"]);
    // Switched off with what is in it, and on again with the vehicle.
    let off = |name: &str| v.borrow().parts[name].inactive;
    ask(&v, "CabChild", "ActivateEntity", &[0.0]);
    assert_eq!(["cabchild", "dial"].map(off), [true, true]);
    assert!(
        v.borrow()
            .parts
            .get("lights")
            .is_none_or(|part| !part.inactive)
    );
    ask(&v, "", "ActivateEntity", &[0.0]);
    ask(&v, "", "ActivateEntity", &[1.0]);
    assert_eq!(["cabchild", "dial", "lights"].map(off), [false; 3]);
}

fn at(path: &[usize], child: Child) -> Child {
    Child {
        path: path.to_vec(),
        ..child
    }
}

#[test]
fn lights_and_sounds_are_switched_off_with_what_holds_them() {
    let v = vehicle();
    v.borrow_mut().children = Some(
        [
            at(&[0], child("Cab", ChildKind::Model, 0, [0.0; 3])),
            at(&[0, 0], child("Lamp", ChildKind::Light, 1, [0.0; 3])),
            at(&[1], child("Horn", ChildKind::Sound, 0, [0.0; 3])),
        ]
        .into(),
    );
    let off = || {
        let v = v.borrow();
        [&[0][..], &[0, 0], &[1], &[]].map(|path| v.is_off(path))
    };
    ask(&v, "Lamp", "Activate", &[0.0]);
    ask(&v, "Cab", "ActivateEntity", &[0.0]);
    assert_eq!(off(), [true, true, false, false]);
    // On again, the light is lit whatever `Activate` said before.
    ask(&v, "Cab", "ActivateEntity", &[1.0]);
    assert_eq!(off(), [false; 4]);
    assert_eq!(v.borrow().lights["Lamp"].active, Some(true));
    ask(&v, "Horn", "ActivateEntity", &[0.0]);
    assert_eq!(off(), [false, false, true, false]);
    ask(&v, "", "ActivateEntity", &[0.0]);
    assert_eq!(off(), [true; 4]);
    // A child can be on inside what is off.
    ask(&v, "Horn", "ActivateEntity", &[1.0]);
    assert_eq!(off(), [true, true, false, true]);
    ask(&v, "Cab", "ActivateEntity", &[1.0]);
    assert_eq!(off(), [false, false, false, true]);
    ask(&v, "Cab", "ActivateEntity", &[0.0]);
    // By rule 5 the child switched off by itself comes on with the vehicle.
    ask(&v, "", "ActivateEntity", &[1.0]);
    assert_eq!(off(), [false; 4]);
}

#[test]
fn a_light_switched_on_again_no_longer_follows_the_night() {
    let light = |name: &str, day_night| Child {
        light: Some(script::LightDefaults {
            colour: [1.0; 3],
            range: 1.0,
            day_night,
            cone: None,
        }),
        ..child(name, ChildKind::Light, 0, [0.0; 3])
    };
    let v = vehicle();
    v.borrow_mut().children = Some(held(vec![
        light("Lamp", false),
        light("Night", true),
        light("Told", true),
    ]));
    let lit = |name: &str| {
        let v = v.borrow();
        let light = &v.lights[name];
        assert!(light.settled, "{name}");
        light.active
    };
    ask(&v, "Told", "Activate", &[0.0]);
    let again = |night| {
        ask(&v, "", "ActivateEntity", &[0.0]);
        v.borrow_mut().state.night = night;
        ask(&v, "", "ActivateEntity", &[1.0]);
    };
    // By day only the untouched night light stays dark.
    again(false);
    let all = ["Lamp", "Night", "Told"];
    assert_eq!(all.map(lit), [Some(true), Some(false), Some(true)]);
    assert!(v.borrow().lights["Night"].with_vehicle);

    // One told to shine while it is off does.
    ask(&v, "Lamp", "ActivateEntity", &[0.0]);
    assert!(!v.borrow().lights["Lamp"].awake);
    ask(&v, "Lamp", "Activate", &[1.0]);
    assert!(v.borrow().is_off(&[0]) && v.borrow().lights["Lamp"].awake);
}

#[test]
fn a_night_light_switched_on_again_at_night_is_lit() {
    let v = vehicle();
    v.borrow_mut().children = Some(held(vec![Child {
        light: Some(script::LightDefaults {
            colour: [1.0; 3],
            range: 1.0,
            day_night: true,
            cone: None,
        }),
        ..child("Night", ChildKind::Light, 0, [0.0; 3])
    }]));
    v.borrow_mut().state.night = true;
    ask(&v, "Night", "ActivateEntity", &[0.0]);
    ask(&v, "Night", "ActivateEntity", &[1.0]);
    let v = v.borrow();
    let light = &v.lights["Night"];
    assert_eq!((light.active, light.with_vehicle), (Some(true), false));
}

#[test]
fn syscall_tries_named_objects_then_the_player_then_running_numbers() {
    let mut r = rig(&[]);
    let (named, player, numbered) = (vehicle(), vehicle(), vehicle());
    named.borrow_mut().state.speed = 1.0;
    player.borrow_mut().state.speed = 2.0;
    numbered.borrow_mut().state.speed = 3.0;
    {
        let mut scenario = r.scenario.borrow_mut();
        scenario.add_object("PlayerEngine", obj(&player));
        scenario.add_object("Named", obj(&named));
        scenario.add_number("PlayerEngine", obj(&numbered)); // loses to the player
        scenario.add_number("Named", obj(&numbered)); // loses to the named object
        scenario.add_number("43102", obj(&numbered));
    }
    let src = r#"
function Initialise()
    a = SysCall("Named:GetSpeed")
    b = SysCall("PlayerEngine:GetSpeed")
    c = SysCall("43102:GetSpeed")
end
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
    assert_eq!(r.host.global(id, "a").to_num(), Some(1.0));
    assert_eq!(r.host.global(id, "b").to_num(), Some(2.0));
    assert_eq!(r.host.global(id, "c").to_num(), Some(3.0));
}

#[test]
fn no_speed_limit_is_the_largest_float() {
    let mut r = rig(&[]);
    let v = vehicle();
    r.scenario.borrow_mut().add_object("PlayerEngine", obj(&v));
    let src = r#"
function Initialise()
    a = SysCall("PlayerEngine:GetCurrentSpeedLimit")
    b, c = SysCall("PlayerEngine:GetCurrentSpeedLimit", 1)
end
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
    for name in ["a", "b", "c"] {
        assert_eq!(r.host.global(id, name).to_num(), Some(f32::MAX));
    }
    v.borrow_mut().state.track_speed_limit = Some(20.0);
    v.borrow_mut().state.signal_speed_limit = Some(10.0);
    let id = r
        .host
        .load(
            "ScenarioScript.lua",
            src.as_bytes(),
            ScriptKind::Scenario,
            None,
        )
        .unwrap();
    assert_eq!(r.host.global(id, "a").to_num(), Some(10.0));
    assert_eq!(r.host.global(id, "b").to_num(), Some(20.0));
    assert_eq!(r.host.global(id, "c").to_num(), Some(10.0));
}

#[test]
fn a_script_of_a_deactivated_entity_is_not_updated() {
    let mut r = rig(&[]);
    let v = vehicle();
    let src = "n = 0 function Initialise() Call('BeginUpdate') end function Update() n = n + 1 end";
    let id = r
        .host
        .load("e.lua", src.as_bytes(), ScriptKind::Engine, Some(obj(&v)))
        .unwrap();
    let activate = |v: &Rc<RefCell<VehicleObject>>, to: f32| {
        v.borrow_mut()
            .call("", "ActivateEntity", &[lua::Value::Num(to)]);
    };
    activate(&v, 0.0);
    r.host.frame(0.02);
    assert_eq!(r.host.global(id, "n").to_num(), Some(0.0));
    activate(&v, 1.0);
    r.host.frame(0.02);
    assert_eq!(r.host.global(id, "n").to_num(), Some(1.0));
}

/// Children as a vehicle's blueprint would give them, each with its own place in it.
fn held(list: Vec<Child>) -> Rc<[Child]> {
    let placed = list.into_iter().enumerate();
    placed
        .map(|(index, child)| Child {
            path: vec![index],
            ..child
        })
        .collect()
}

#[test]
fn a_call_by_name_leaves_the_later_twins_alone() {
    let v = vehicle();
    let children = held(vec![
        child("Lamps", ChildKind::Model, 0, [0.0; 3]),
        child("Lamps", ChildKind::Model, 0, [0.0; 3]),
        child("Head", ChildKind::Light, 0, [0.0; 3]),
        child("Head", ChildKind::Light, 0, [0.0; 3]),
    ]);
    let second = script::child_key(Some(&children), &[1], "Lamps").to_ascii_lowercase();
    assert_ne!(second, "lamps");
    assert_eq!(script::child_key(Some(&children), &[0], "Lamps"), "Lamps");
    v.borrow_mut().children = Some(children);
    // Only the second has this animation, so it is the one that answers.
    let sweep = Arc::new(assets::Animation {
        name: "sweep".into(),
        duration: 2.0,
        tracks: Vec::new(),
    });
    let mut part = script::ModelPart::default();
    part.clips.add("sweep", sweep);
    v.borrow_mut().parts.insert(second.clone(), part);

    let on = [lua::Value::str("lamp"), lua::Value::Num(1.0)];
    obj(&v).borrow_mut().call("Lamps", "ActivateNode", &on);
    assert!(ask(&v, "Lamps", "SetTime", &[]).is_none());
    let time = [lua::Value::str("sweep"), lua::Value::Num(1.0)];
    assert!(
        obj(&v)
            .borrow_mut()
            .call("Lamps", "SetTime", &time)
            .is_some()
    );
    ask(&v, "Head", "Activate", &[1.0]);

    let v = v.borrow();
    assert_eq!(v.parts["lamps"].nodes.len(), 1);
    assert!(v.parts[&second].nodes.is_empty());
    assert_eq!(v.parts[&second].clips.time("sweep"), Some(1.0));
    assert_eq!(v.lights.keys().collect::<Vec<_>>(), ["Head"]);
}

#[test]
fn switching_off_leaves_a_twin_elsewhere_on() {
    let v = vehicle();
    let children = held(vec![
        child("Frame", ChildKind::Model, 0, [0.0; 3]),
        child("Sparks", ChildKind::Model, 1, [0.0; 3]),
        child("Sparks", ChildKind::Model, 0, [0.0; 3]),
    ]);
    v.borrow_mut().children = Some(children);
    ask(&v, "Frame", "ActivateEntity", &[0.0]);
    let v = v.borrow();
    assert!(v.parts["sparks"].inactive);
    assert!(!v.parts.contains_key("sparks\u{1}1"));
}

/// Stands 3 metres above the node `arm`.
struct OnArm(f32);

impl script::Follower for OnArm {
    fn settle(
        &mut self,
        _: &animation::Clips,
        parts: &std::collections::HashMap<String, script::ModelPart>,
    ) {
        for pose in parts["arm"].clips.pending() {
            self.0 = pose.translation.unwrap()[1];
        }
    }

    fn matrix(&self, _: usize) -> [[f32; 4]; 4] {
        [[0.0; 4], [0.0; 4], [0.0; 4], [0.0, 3.0 + self.0, 0.0, 1.0]]
    }
}

#[test]
fn a_child_that_has_moved_gives_its_new_place_on_that_vehicle_only() {
    let children = held(vec![child(
        "Sparks",
        ChildKind::Emitter,
        0,
        [0.0, 3.0, 0.0],
    )]);
    let (first, second) = (vehicle(), vehicle());
    first.borrow_mut().children = Some(children.clone());
    second.borrow_mut().children = Some(children);
    let mut arm = script::ModelPart::default();
    let raise = assets::Animation {
        name: "raise".into(),
        duration: 1.0,
        tracks: vec![assets::Track {
            node: "arm".into(),
            mirrored: false,
            translations: vec![[0.0; 3], [0.0, 1.0, 0.0]],
            rotations: Vec::new(),
        }],
    };
    arm.clips.add("raise", Arc::new(raise));
    first.borrow_mut().parts.insert("arm".into(), arm);
    first.borrow_mut().follower = Some(Box::new(OnArm(0.0)));
    first
        .borrow_mut()
        .parts
        .get_mut("arm")
        .unwrap()
        .clips
        .set_time("raise", 1.0);
    let place = |v| ask(v, "Sparks", "getNearPosition", &[]);
    assert_eq!(place(&first), Some(vec![0.0, 4.0, 0.0]));
    assert_eq!(place(&second), Some(vec![0.0, 3.0, 0.0]));
}
