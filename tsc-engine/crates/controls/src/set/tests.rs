//! Hand-made controls: moved, let go, locked, linked and saved.

fn named(name: &str, min: f32, max: f32, notches: &[(&str, f32)]) -> Setting {
    let mut setting = Setting::new(name, min, max, min);
    setting.identifiers = notches.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
    setting
}

/// A control with a plain lever that takes a second.
fn plain(name: &str, default: f32) -> Setting {
    Setting::new(name, 0.0, 1.0, default).with_lever(lever(1.0, Notches::None, false, false))
}

#[test]
fn a_new_control_with_a_lever_runs_in_to_its_default() {
    let flag = Setting::new("Active", 0.0, 1.0, 0.0);
    let mut set = ControlSet::new(vec![
        plain("Lamp", 1.0),
        plain("Brake", 0.0),
        flag,
        Setting::new("RPM", 0.0, 900.0, 600.0),
    ]);
    // Starts at 0 and nothing moves until the first update.
    assert_eq!(set.value("Lamp"), Some(0.0));
    assert!(!set.moving("Lamp"));
    // A script sets both before then: the lever goes back to its default, the flag stays.
    set.apply("Brake", 0.5);
    set.apply("Active", 1.0);
    let told = |set: &mut ControlSet| -> Vec<String> {
        let proposed = set.propose(0.01).into_iter();
        proposed.map(|(name, _)| name).collect()
    };
    // The first update only sends them off.
    assert!(told(&mut set).is_empty());
    assert!(set.moving("Lamp") && set.moving("Brake"));
    // The scripts hear of a lever that is at its default already, and of no other control.
    assert_eq!(told(&mut set), ["Lamp", "Brake"]);
    run(&mut set, 1.1);
    assert_eq!(set.value("Brake"), Some(0.0));
    assert_eq!(set.value("Active"), Some(1.0));
    assert_eq!(set.value("RPM"), Some(0.0));
    assert!(told(&mut set).is_empty());
}

#[test]
fn a_control_put_somewhere_first_is_told_once_and_stays() {
    let mut set = ControlSet::new(vec![plain("Other", 0.5)]);
    set.set_value("Other", 0.25);
    assert!(set.propose(0.01).is_empty());
    assert_eq!(set.propose(0.01), [("Other".to_owned(), 0.25)]);
    run(&mut set, 1.0);
    assert_eq!(set.value("Other"), Some(0.25));
}

#[test]
fn a_games_save_is_taken_over_by_order() {
    let horns = vec![plain("Horn", 0.0), plain("Horn", 0.0), plain("Brake", 0.5)];
    let mut set = ControlSet::new(horns);
    set.take_over([(0.0, None), (1.0, None), (7.0, Some(0.25))]);
    // The brake was on its way, so that only the first horn is told.
    let horn = ("Horn".to_owned(), 0.0, true);
    assert_eq!(set.restored(), [horn, ("Brake".to_owned(), 1.0, false)]);
    run(&mut set, 1.0);
    assert_eq!(set.value("Brake"), Some(0.25));
}

#[test]
fn a_lever_can_be_left_to_its_default_again() {
    let mut set = ControlSet::new(vec![plain("Reverser", 0.0)]);
    set.set_value("Reverser", 1.0);
    set.start_at_default("Reverser");
    run(&mut set, 0.1);
    assert_eq!(set.value("Reverser"), Some(0.0));
}

#[test]
fn two_levers_move_a_control_twice_as_far() {
    let both = plain("DRA", 0.0).with_lever(lever(1.0, Notches::None, false, false));
    let mut set = ControlSet::new(vec![both]);
    run(&mut set, 0.1);
    set.set_target("DRA", 1.0);
    run(&mut set, 0.25);
    assert!((set.value("DRA").unwrap() - 0.5).abs() < 1e-3);
}

#[test]
fn a_control_without_a_lever_never_gets_to_its_target() {
    let mut set = ControlSet::new(vec![Setting::new("RPM", 0.0, 900.0, 600.0)]);
    set.set_target("RPM", 300.0);
    run(&mut set, 1.0);
    assert_eq!(set.value("RPM"), Some(0.0));
    assert_eq!(set.target("RPM"), Some(300.0));
}

#[test]
fn saved_controls_come_back_and_those_at_rest_are_told() {
    let make = || {
        ControlSet::new(vec![
            plain("Brake", 0.0),
            plain("Horn", 0.0),
            plain("Horn", 1.0),
            Setting::new("Active", 0.0, 1.0, 0.0),
        ])
    };
    let mut set = make();
    run(&mut set, 1.1);
    set.set_value("Brake", 0.25);
    set.set_target("Horn", 1.0);
    set.set_value("Active", 1.0);
    let mut archive = saves::Archive::writer();
    set.keep(&mut archive);
    let text = archive.into_text();
    let mut back = make();
    back.keep(&mut saves::Archive::read(&text).unwrap());
    let brake = ("Brake".to_owned(), 0.25, true);
    let horn = ("Horn".to_owned(), 0.0, false);
    let active = ("Active".to_owned(), 1.0, false);
    assert_eq!(back.restored(), [brake, horn, active]);
    // The horn goes on to where it was being sent, and nothing starts again.
    run(&mut back, 1.1);
    assert_eq!(back.value("Horn"), Some(1.0));
    assert_eq!(back.value("Brake"), Some(0.25));
    assert_eq!(back.value("Active"), Some(1.0));
}

#[test]
fn apply_clamps_and_leaves_the_movement_alone() {
    let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0)]);
    set.set_target("A", 1.0);
    set.apply("A", 7.0);
    assert_eq!(set.value("A"), Some(1.0));
    assert!(set.moving("A"));
    set.apply("A", -0.5);
    assert_eq!(set.value("A"), Some(0.0));
    assert_eq!(set.target("A"), Some(1.0));
}

#[test]
fn regulator_is_value_over_maximum() {
    let mut set = ControlSet::new(vec![Setting::new("Regulator", 0.0, 2.0, 0.0)]);
    set.set_value("Regulator", 0.5);
    assert_eq!(set.throttle_fraction(), 0.25);
    let mut set = ControlSet::new(vec![Setting::new("Regulator", -1.0, 1.0, -1.0)]);
    set.set_value("Regulator", -0.5);
    assert_eq!(set.throttle_fraction(), 0.0);
}

#[test]
fn a_combined_lever_alone_gives_no_power() {
    // Only a script turns `ThrottleAndBrake` into `Regulator`.
    let mut set = ControlSet::new(vec![Setting::new("ThrottleAndBrake", 0.0, 1.0, 0.0)]);
    set.set_value("ThrottleAndBrake", 1.0);
    assert_eq!(set.throttle_fraction(), 0.0);
}

#[test]
fn combined_throttle_brake_reads_its_throttle_notch() {
    let lever = named(
        "CombinedThrottleBrake",
        0.0,
        1.0,
        &[("Apply", 0.0), ("Release", 0.4), ("Throttle", 0.5)],
    );
    let mut set = ControlSet::new(vec![lever]);
    // The last notch runs from 0.5 to the maximum 1: a quarter of the way through is 0.625.
    set.set_value("CombinedThrottleBrake", 0.625);
    assert_eq!(set.throttle_fraction(), 0.75);
    set.set_value("CombinedThrottleBrake", 0.25);
    assert_eq!(set.throttle_fraction(), 0.0);
}

#[test]
fn asking_for_power_puts_the_lever_in_the_throttle_notch() {
    let lever = named(
        "CombinedThrottleBrake",
        0.0,
        1.0,
        &[("Apply", 0.0), ("Throttle", 0.5)],
    );
    let mut set = ControlSet::new(vec![lever]);
    assert!(set.set_combined_throttle(0.75));
    // 1 - 0.75 = a quarter of the way through the notch: 0.5 + 0.25 * 0.5.
    assert_eq!(set.value("CombinedThrottleBrake"), Some(0.625));
    assert!(!ControlSet::new(Vec::new()).set_combined_throttle(1.0));
}

#[test]
fn a_value_below_the_first_notch_reads_as_the_last() {
    let lever = named("C", 0.0, 1.0, &[("A", 0.2), ("B", 0.6)]);
    assert_eq!(lever.current_notch(0.1).map(|(n, _)| n), Some("B"));
    let (name, within) = lever.current_notch(0.4).unwrap();
    assert_eq!(name, "A");
    assert!((within - 0.5).abs() < 1e-5);
}

use super::*;
use crate::setting::tests::class_166;
use crate::{Lever, Link, Notch, Notches};

fn lever(speed: f32, notches: Notches, rest: bool, auto: bool) -> Lever {
    Lever {
        difficulty: Difficulty::StopGo,
        speed,
        notches,
        rest_in_notch: rest,
        button: auto,
        auto_release: auto,
    }
}

fn run(set: &mut ControlSet, seconds: f64) {
    for _ in 0..(seconds * 60.0).round() as usize {
        set.update(1.0 / 60.0);
    }
}

#[test]
fn reverser_takes_a_second() {
    // Range -1 to 1, speed 1 (spec rule 5).
    let mut set = ControlSet::new(vec![
        Setting::new("Reverser", -1.0, 1.0, 0.0).with_lever(lever(
            1.0,
            Notches::None,
            false,
            false,
        )),
    ]);
    assert!(set.hold("Reverser", 1.0));
    run(&mut set, 0.5);
    assert!((set.value("Reverser").unwrap() - 0.5).abs() < 1e-3);
    run(&mut set, 0.6);
    assert_eq!(set.value("Reverser"), Some(1.0));
    assert!(!set.moving("Reverser"));
}

#[test]
fn a_lever_without_notches_stays_where_let_go() {
    let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0).with_lever(lever(
        1.0,
        Notches::None,
        false,
        false,
    ))]);
    set.hold("A", 1.0);
    run(&mut set, 0.3);
    set.release("A");
    run(&mut set, 1.0);
    assert!((set.value("A").unwrap() - 0.3).abs() < 1e-3);
}

#[test]
fn a_notched_lever_settles_in_a_notch() {
    let mut set = ControlSet::new(vec![class_166()]);
    set.set_value("ThrottleAndBrake", 0.25);
    set.hold("ThrottleAndBrake", 1.0);
    run(&mut set, 0.5); // 0.25 + 0.5 = 0.75 on the way up
    set.release("ThrottleAndBrake");
    run(&mut set, 1.0);
    assert_eq!(set.value("ThrottleAndBrake"), Some(0.75));
}

#[test]
fn a_spring_button_goes_back() {
    let mut set = ControlSet::new(vec![Setting::new("Horn", 0.0, 1.0, 0.0).with_lever(lever(
        4.0,
        Notches::None,
        false,
        true,
    ))]);
    set.hold("Horn", 1.0);
    run(&mut set, 1.0);
    assert_eq!(set.value("Horn"), Some(1.0));
    set.release("Horn");
    run(&mut set, 1.0);
    assert_eq!(set.value("Horn"), Some(0.0));
}

#[test]
fn speed_zero_jumps() {
    let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0).with_lever(lever(
        0.0,
        Notches::None,
        false,
        false,
    ))]);
    set.hold("A", 1.0);
    set.update(0.001);
    assert_eq!(set.value("A"), Some(1.0));
}

#[test]
fn a_slow_frame_is_capped() {
    let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 100.0, 0.0).with_lever(lever(
        1.0,
        Notches::None,
        false,
        false,
    ))]);
    set.hold("A", 1.0);
    set.update(5.0);
    assert!((set.value("A").unwrap() - 1.0 / 15.0).abs() < 1e-6);
}

#[test]
fn values_are_limited_and_unknown_names_are_quiet() {
    let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 5.0)]);
    assert_eq!(set.value("A"), Some(0.0));
    set.set_value("A", 3.0);
    assert_eq!(set.value("A"), Some(1.0));
    set.set_value("A", -3.0);
    assert_eq!(set.value("A"), Some(0.0));
    set.set_value("Nope", 1.0);
    assert_eq!(set.value("Nope"), None);
    assert!(!set.hold("A", 1.0), "no lever, so the player cannot use it");
}

#[test]
fn a_lever_placed_is_there_at_once_and_is_told_of() {
    let lever = Lever {
        difficulty: Difficulty::StopGo,
        speed: 0.1,
        notches: Notches::None,
        rest_in_notch: false,
        button: false,
        auto_release: false,
    };
    let setting = Setting::new("Brake", 0.0, 1.0, 0.0).with_lever(lever);
    let mut set = ControlSet::new(vec![setting]);
    set.place("Brake", 0.7);
    assert_eq!(set.value("Brake"), Some(0.7));
    assert_eq!(set.propose(0.1), [("Brake".to_owned(), 0.7)]);
    assert!(set.propose(0.1).is_empty());
    set.place("Brake", 3.0);
    assert_eq!(set.value("Brake"), Some(1.0));
}

/// A lever that drives another over the upper half of its range.
fn linked(name: &str, to: &str) -> Setting {
    let mut setting = plain(name, 0.0);
    setting.links.push(Link {
        control: to.to_owned(),
        minimum: 0.5,
        maximum: 1.0,
        output_at_min: 0.0,
        output_at_max: 10.0,
        disable_input: false,
    });
    setting
}

#[test]
fn a_linked_control_follows_every_setting_of_its_lever() {
    let driven = Setting::new("R", 0.0, 8.0, 0.0);
    let mut set = ControlSet::new(vec![linked("L", "R"), driven]);
    // The lever's run-in to its default is over.
    run(&mut set, 0.1);
    for (at, value, target) in [(0.2, 0.0, 0.0), (0.75, 5.0, 5.0), (1.0, 8.0, 10.0)] {
        set.apply("L", at);
        assert_eq!(set.value("R"), Some(value), "{at}");
        assert_eq!(set.target("R"), Some(target), "{at}");
        assert!(set.moving("R"), "{at}");
    }
    // A script's own setting of the driven control holds until the lever is set again.
    set.set_value("R", 2.0);
    set.update(0.01);
    assert_eq!(set.value("R"), Some(2.0));
    set.set_value("L", 0.75);
    assert_eq!(set.value("R"), Some(5.0));
}

#[test]
fn a_moving_lever_takes_its_links_with_it_and_the_scripts_hear_of_both() {
    let mut set = ControlSet::new(vec![linked("L", "R"), plain("R", 0.0)]);
    run(&mut set, 0.1);
    set.set_target("L", 1.0);
    run(&mut set, 2.0);
    assert_eq!(set.value("R"), Some(1.0));
    set.apply("L", 0.55);
    let told = set.propose(0.01);
    assert!(told.iter().any(|(name, _)| name == "R"), "{told:?}");
}

#[test]
fn links_go_on_and_a_circle_of_them_ends() {
    let mut set = ControlSet::new(vec![linked("A", "B"), linked("B", "C"), linked("C", "A")]);
    set.apply("A", 1.0);
    assert_eq!(set.value("B"), Some(1.0));
    assert_eq!(set.value("C"), Some(1.0));
    assert_eq!(set.value("A"), Some(1.0));
}

#[test]
fn a_link_can_take_its_control_from_the_player() {
    let mut lever = linked("L", "R");
    lever.links[0].disable_input = true;
    let set = ControlSet::new(vec![lever, plain("R", 0.0)]);
    assert!(set.taken("R") && !set.taken("L"));
}

#[test]
fn a_control_sent_out_of_its_range_never_arrives() {
    let mut set = ControlSet::new(vec![plain("R", 0.0)]);
    run(&mut set, 0.1);
    set.set_target("R", 1.5);
    run(&mut set, 3.0);
    assert_eq!(set.value("R"), Some(1.0));
    for _ in 0..3 {
        // The script is told the value past the end.
        let told = set.propose(0.01);
        assert!(told[0].1 > 1.0, "{told:?}");
        set.apply("R", told[0].1);
        assert!(set.moving("R"));
        assert_eq!(set.value("R"), Some(1.0));
    }
}

#[test]
fn a_linked_lever_settles_in_the_notches_of_what_it_drives() {
    let mut lever_setting = linked("L", "R");
    lever_setting.lending = 1;
    let mut driven = Setting::new("R", 0.0, 10.0, 0.0).with_lever(lever(
        1.0,
        Notches::Listed(vec![0.0, 0.6, 1.0]),
        true,
        false,
    ));
    driven.shown = [("Off", 0.0), ("Low", 0.6), ("High", 1.0)]
        .map(|(name, value)| Notch {
            name: name.to_owned(),
            value,
            colour: [0.0; 4],
        })
        .to_vec();
    let mut set = ControlSet::new(vec![lever_setting, driven]);
    run(&mut set, 0.1);
    // Within the link's range the lever's own value is held against the other's notches.
    set.set_value("L", 0.7);
    set.release("L");
    assert_eq!(set.target("L"), Some(0.6));
    // Its readout is a name of the other's too, and none outside the range.
    assert_eq!(set.shown_notch("L").map(|n| n.name.as_str()), Some("Low"));
    set.set_value("L", 0.3);
    assert_eq!(set.shown_notch("L"), None);
    // Outside it the lever has none, and stays.
    set.set_value("L", 0.3);
    set.release("L");
    assert!(!set.moving("L"));
}

#[test]
fn the_first_push_button_decides_how_it_stops() {
    let button = |auto_release| Lever {
        button: true,
        auto_release,
        ..lever(1.0, Notches::None, false, false)
    };
    for (first, end) in [(true, 0.0), (false, 1.0)] {
        // The plain lever before them has no say.
        let setting = Setting::new("A", 0.0, 1.0, 0.0)
            .with_lever(lever(1.0, Notches::None, false, false))
            .with_lever(button(first))
            .with_lever(button(!first));
        let mut set = ControlSet::new(vec![setting]);
        set.hold("A", 1.0);
        run(&mut set, 0.1);
        set.release("A");
        assert_eq!(set.target("A"), Some(end));
    }
}
