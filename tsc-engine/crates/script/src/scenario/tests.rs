//! Tests of the scenario's state and of the `SysCall` functions of the managers.

use super::*;

#[test]
fn operational_errors_add_up_by_kind() {
    let mut state = ScenarioState::new();
    state.record_operational_error(2, 1.0);
    state.record_operational_error(2, 1.0);
    state.record_operational_error(7, 0.5);
    assert_eq!(state.operational_errors[&2], 2.0);
    assert_eq!(state.operational_error_kinds(), 2);
}

#[test]
fn a_signal_passed_at_danger_fails_the_scenario_once() {
    let mut state = ScenarioState::new();
    assert!(state.signal_passed_at_danger());
    assert_eq!(state.failed.as_deref(), Some("GameOverSPAD"));
    assert_eq!(state.messages.len(), 1);
    assert!(!state.signal_passed_at_danger());
    assert_eq!(state.messages.len(), 1);
}

#[test]
fn a_derailment_fails_the_scenario_once() {
    let mut state = ScenarioState::new();
    assert!(state.train_derailed("why"));
    assert_eq!(state.failed.as_deref(), Some("TRAINDERAILMENT"));
    assert!(!state.train_derailed("why"));
    assert!(!state.signal_passed_at_danger());
    assert_eq!(state.messages.len(), 1);
}

/// Calls `ScenarioManager:func` or another manager's, and gives the first result.
fn call(state: &mut ScenarioState, target: &str, args: &[Value]) -> Option<Value> {
    let (path, func) = target.split_once(':').unwrap();
    let results = state.syscall(path, func, args).unwrap().ok().unwrap();
    results.into_iter().next()
}

fn number(value: Option<Value>) -> Option<f32> {
    value.as_ref().and_then(Value::to_num)
}

#[test]
fn only_the_first_ending_counts() {
    let mut state = ScenarioState::new();
    let text = [Value::str("Well done")];
    call(&mut state, "ScenarioManager:TriggerScenarioComplete", &text);
    call(&mut state, "ScenarioManager:TriggerScenarioFailure", &text);
    assert!(state.complete && state.failed.is_none());
    assert_eq!(state.messages.len(), 1);
    assert_eq!(state.messages[0].text, "Well done");
}

#[test]
fn strings_are_filled_in_by_number() {
    let mut state = ScenarioState::new();
    state.localise = Some(Box::new(|text| {
        text.replace("KEY", "{1} of {0:x}{{}}{7}} {a}{1")
    }));
    let args = [Value::str("KEY"), Value::Num(3.0), Value::str("wagon")];
    let filled = call(&mut state, "ScenarioManager:FormatString", &args);
    assert_eq!(filled.unwrap().to_display(), "wagon of 3{}} 3");
    let words = call(&mut state, "ScenarioManager:GetLocalisedString", &args[2..]);
    assert_eq!(words.unwrap().to_display(), "wagon");
}

#[test]
fn a_recorded_message_stops_the_one_before() {
    let mut state = ScenarioState::new();
    let message = |name: &str, now| {
        let named = |what: &str| Value::str(&format!("{what}{name}"));
        [named("Play"), named("Stop"), Value::Num(now)]
    };
    let record = "ScenarioManager:RegisterRecordedMessage";
    call(&mut state, record, &message("A", 0.0));
    assert!(state.take_calls().is_empty());
    call(&mut state, record, &message("B", 1.0));
    assert_eq!(state.take_calls(), ["PlayB"]);
    state.play_recorded(0);
    assert_eq!(state.take_calls(), ["StopB", "PlayA"]);
    state.record(Recorded::Text("Title".into(), "Text".into()), true);
    assert_eq!(state.take_calls(), ["StopA"]);
    assert_eq!(state.messages[0].text, "Text");
}

#[test]
fn only_the_free_camera_jumps() {
    let mut state = ScenarioState::new();
    let to = [Value::Num(-1.25), Value::Num(51.7), Value::Num(20.0)];
    let jumped = call(&mut state, "CameraManager:JumpTo", &to);
    assert_eq!(number(jumped), Some(0.0));
    // The camera asked for just before is in use at once.
    let camera = [Value::str("FreeCamera"), Value::Num(1.5)];
    call(&mut state, "CameraManager:ActivateCamera", &camera);
    let jumped = call(&mut state, "CameraManager:JumpTo", &to);
    assert_eq!(number(jumped), Some(1.0));
    assert_eq!(state.requests.len(), 2);
    assert_eq!(state.requests[1], Request::JumpTo([-1.25, 51.7, 20.0]));
}

#[test]
fn looking_needs_something_known() {
    let mut state = ScenarioState::new();
    state.places.insert("Man".into());
    for (name, found) in [("Man", 1.0), ("Woman", 0.0)] {
        let looked = call(&mut state, "CameraManager:LookAt", &[Value::str(name)]);
        assert_eq!(number(looked), Some(found));
    }
    assert_eq!(state.requests, [Request::LookAt("Man".into())]);
}

#[test]
fn a_highlight_ends_by_itself() {
    let mut state = ScenarioState::new();
    let highlight = [Value::str("Horn"), Value::Num(2.0)];
    call(&mut state, "WindowsManager:HighlightControl", &highlight);
    state.advance(1.5);
    assert!(state.highlighted.contains_key("Horn"));
    state.advance(1.0);
    let stopped = call(
        &mut state,
        "WindowsManager:StopHighlightControl",
        &highlight,
    );
    assert_eq!(number(stopped), Some(0.0));
}

#[test]
fn a_service_is_at_its_destination() {
    let mut state = ScenarioState::new();
    let ask = |state: &mut ScenarioState, service: &str, place: &str| {
        let args = [Value::str(service), Value::str(place)];
        number(call(state, "ScenarioManager:IsAtDestination", &args))
    };
    assert_eq!(ask(&mut state, "1A00", "Town 1"), Some(0.0));
    state.is_there = Some(Box::new(|_, place| place != "Town 2"));
    assert_eq!(ask(&mut state, "1A00", "Town 1"), Some(1.0));
    assert_eq!(ask(&mut state, "1A00", "Town 2"), Some(0.0));
    assert_eq!(ask(&mut state, "", "Town 1"), Some(0.0));
}

#[test]
fn dialogue_plays_until_it_is_stopped() {
    let mut state = ScenarioState::new();
    let file = [Value::str("Hello.wav")];
    call(&mut state, "ScenarioManager:PlayDialogueSound", &file);
    let playing = |state: &mut ScenarioState| {
        let name = [Value::str("hello.WAV")];
        number(call(state, "ScenarioManager:IsDialogueSoundPlaying", &name))
    };
    assert_eq!(playing(&mut state), Some(1.0));
    call(&mut state, "ScenarioManager:StopDialogueSound", &file);
    assert_eq!(playing(&mut state), Some(0.0));
}

#[test]
fn what_the_script_has_set_going_goes_on_in_a_saved_game() {
    let mut state = ScenarioState::new();
    state.scenario_time = 61.5;
    state.simulation_time = 90.25;
    state.controls_locked = true;
    state.record_operational_error(5, 2.5);
    let recorded = |play: &str| [Value::str(play), Value::str("StopIt"), Value::Num(0.0)];
    for args in [recorded("PlayOne"), recorded("PlayTwo")] {
        call(&mut state, "ScenarioManager:RegisterRecordedMessage", &args);
    }
    let words = Recorded::Text("Title".into(), "Two\nlines".into());
    state.recorded.push((3.0, words));
    let begin = [Value::str("Stopped")];
    call(&mut state, "ScenarioManager:BeginConditionCheck", &begin);
    let event = [Value::str("Later"), Value::Num(30.0)];
    call(&mut state, "ScenarioManager:TriggerDeferredEvent", &event);
    state.condition_status.insert("Arrived".into(), 2);

    let mut loaded = ScenarioState::new();
    let (before, after) = saves::transfer(&mut state, &mut loaded, ScenarioState::keep);
    assert_eq!(before, after);
    assert_eq!(loaded.scenario_time, 61.5);
    assert!(loaded.controls_locked);
    assert_eq!(loaded.operational_errors[&5], 2.5);
    assert_eq!(loaded.recorded, state.recorded);
    assert_eq!(loaded.recorded.len(), 3);
    assert_eq!(loaded.conditions, ["Stopped"]);
    assert_eq!(loaded.deferred.len(), 1);
    assert_eq!(loaded.condition_status["Arrived"], 2);
}
