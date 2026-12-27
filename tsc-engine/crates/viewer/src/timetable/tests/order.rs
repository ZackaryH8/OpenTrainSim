//! Which instruction comes next, what one says when it is over, and how the scenario ends.

use super::*;

#[test]
fn the_highest_level_goes_first() {
    let kind = InstructionKind::Trigger { start_time: 0.0 };
    let level = |event, level| Instruction {
        activation_level: level,
        delay_seconds: 0,
        ..instruction(kind, event, Vec::new())
    };
    let own = [level("a", 0), level("b", 2), level("c", 2)];
    let mut run = Run::new(&own, Setting::default());
    let expected: Vec<_> = ["b", "c", "a"]
        .iter()
        .flat_map(|name| event(name))
        .collect();
    assert_eq!(run.drive("", 0.0, 3), expected);
}

#[test]
fn a_failed_target_does_not_end_the_instruction() {
    let targets = vec![target("A"), target("B")];
    let stops = instruction(InstructionKind::StopAt, "done", targets);
    let setting = Setting {
        destination: Some(target("B")),
        ..Setting::default()
    };
    let mut run = Run::new(&[stops], setting);
    run.drive("A", 5.0, 1);
    run.drive("", 5.0, 1);
    assert_eq!(run.table.next(), Some((0, 1)));
    // The last one says how it went, but the scenario still fails for the first.
    let outcomes = run.drive("B", 0.0, 22);
    assert_eq!(outcomes[0], Outcome::Event("done".into()));
    let end = Outcome::Ended {
        success: false,
        text: LocalisedText::default(),
    };
    assert_eq!(outcomes[1..], [end]);
    assert!(run.drive("B", 0.0, 5).is_empty());
}

#[test]
fn the_destination_ends_the_scenario() {
    let mut stop = instruction(InstructionKind::StopAt, "done", vec![target("A")]);
    stop.success_text = text("Well done");
    let mut run = Run::new(
        &[stop],
        Setting {
            destination: Some(target("Z")),
            ..Setting::default()
        },
    );
    let outcomes = run.drive("A", 0.0, 30);
    let told = Outcome::Message {
        title: "Instruction complete",
        text: text("Well done"),
        keep: false,
    };
    assert_eq!(outcomes, [told, Outcome::Event("done".into())]);
    // It goes on to the destination, and ends with the last instruction's words.
    let end = Outcome::Ended {
        success: true,
        text: text("Well done"),
    };
    assert_eq!(run.drive("Z", 5.0, 1), [end]);
}

#[test]
fn a_message_can_be_kept_and_the_train_stopped() {
    let mut stop = instruction(InstructionKind::StopAt, "", vec![target("A")]);
    stop.text = text("Stop at A");
    stop.kept = [true, false, false];
    stop.stops_train = true;
    let mut run = Run::new(&[stop], Setting::default());
    let told = Outcome::Message {
        title: "Instruction complete",
        text: text("Stop at A"),
        keep: true,
    };
    assert_eq!(run.drive("A", 0.0, 30), [told, Outcome::StopTrain]);
}

#[test]
fn a_script_can_show_a_hidden_target() {
    let hidden = Target {
        hidden: true,
        ..target("B")
    };
    let own = [
        instruction(InstructionKind::StopAt, "", vec![target("A")]),
        instruction(InstructionKind::StopAt, "", vec![target("C"), hidden]),
    ];
    let mut table = Timetable::new(&own, Setting::default());
    assert!(table.unhide(2));
    assert!(!table.unhide(3));
    assert!(!table.progress().nth(1).unwrap().0.targets[1].hidden);
}

#[test]
fn only_a_timed_stop_is_due() {
    let mut late = timed("A", 300.0);
    late.duration = 60;
    let mut plain = target("B");
    plain.due = 300.0;
    let stops = instruction(InstructionKind::StopAt, "", vec![late, plain]);
    let table = Timetable::new(&[stops], Setting::default());
    assert_eq!(table.objective_at((0, 0), None).unwrap().due, Some(240.0));
    assert_eq!(table.objective_at((0, 1), None).unwrap().due, None);
    assert!(table.is_pending((0, 0)) && !table.is_pending((7, 0)));
}

#[test]
fn a_saved_stop_goes_on_where_it_was() {
    let instructions = [
        instruction(InstructionKind::StopAt, "one", vec![target("A")]),
        instruction(InstructionKind::PickUpPassengers, "two", vec![target("B")]),
        instruction(InstructionKind::StopAt, "three", vec![target("C")]),
    ];
    let mut first = Run::new(&instructions, Setting::default());
    first.drive("A", 0.0, 60);
    first.doors = Some(true);
    first.drive("B", 0.0, 5);
    assert_eq!(first.table.current().map(|at| at.2), Some(Stage::Loading));
    let mut second = Run::new(&instructions, Setting::default());
    let keep = Timetable::keep;
    let (before, after) = saves::transfer(&mut first.table, &mut second.table, keep);
    assert_eq!(before, after);
    (second.now, second.doors) = (first.now, first.doors);
    for on in ["B", "C"] {
        let [one, two] = [&mut first, &mut second].map(|run| run.drive(on, 0.0, 90));
        assert!(!one.is_empty(), "{on}");
        assert_eq!(one, two);
    }
}
