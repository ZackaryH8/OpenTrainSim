//! The brakes against `cEngineSimBraking` as read in IDA (spec: brakes.md).

use super::*;

/// A vacuum brake as the game holds it, psi: 21 inches of mercury, full force at 1.
fn vacuum() -> crate::VacuumData {
    crate::VacuumData {
        max_release_rate: 2.0,
        max_application_rate: 5.0,
        max_cylinder_pressure: 21.0 * crate::PSI_PER_INCH,
        pressure_for_max_force: crate::PSI_PER_INCH,
        max_system_pressure: 21.0 * crate::PSI_PER_INCH,
        min_system_pressure: 0.0,
    }
}

/// [`class_166_gear`] without a valve, with full force at `pressure`.
fn full_force_at(pressure: f32) -> BrakeGear {
    let mut gear = class_166_gear(false);
    gear.air.as_mut().unwrap().data.pressure_for_max_force = pressure;
    gear
}

#[test]
fn the_handed_on_application_grows_when_full_force_comes_before_a_full_cylinder() {
    // IDA 0x180bea690 and 0x180bea720: cylinder / PressureForMaxForce, times MaxCylinderPressure.
    let mut gear = full_force_at(30.0);
    gear.set_cylinder(15.0);
    assert_eq!(gear.fraction(), 0.5);
    let mut next = full_force_at(30.0);
    next.set_fraction(gear.fraction());
    assert_eq!(next.cylinder(), 21.75);

    let mut train = air_braked(5);
    for car in &mut train.cars[1..] {
        car.brake_gear = Some(full_force_at(30.0));
    }
    train.cars[0]
        .brake_gear
        .as_mut()
        .unwrap()
        .air
        .as_mut()
        .unwrap()
        .data
        .pressure_for_max_force = 30.0;
    train.advance(8.0, direct(0.44), 0.0);
    // 16.5 psi on the lead grows by up to 43.5 / 30 a car, until the cylinder is full.
    for car in 1..4 {
        assert!(train.cylinder(car) > train.cylinder(car - 1), "{car}");
    }
    assert!(train.cylinder(0) < 17.0 && train.cylinder(4) > 43.0);
}

#[test]
fn fade_takes_the_hand_brake_too_but_not_the_lock() {
    let mut gear = class_166_gear(false);
    gear.hand_brake_force = 10_000.0;
    gear.hand_brake = 1.0;
    assert!((gear.force(40.0) - 44.482).abs() < 0.01);
    gear.fade = 0.5;
    assert!((gear.force(40.0) - 22.241).abs() < 0.01);
    gear.fade = 1.0;
    assert_eq!(gear.force(40.0), 0.0);
    gear.lock = 0.5;
    assert_eq!(gear.force(40.0), 14.0);
}

#[test]
fn every_vehicle_has_its_own_hand_brake() {
    let mut train = air_braked(2);
    for car in &mut train.cars {
        car.brake_gear.as_mut().unwrap().hand_brake_force = 10_000.0;
    }
    train.set_hand_brake(1, 1.0);
    assert!((train.brake_total(direct(0.0)) - 44.482).abs() < 0.01);
}

#[test]
fn cargo_adds_no_brake_force() {
    let mut train = air_braked(1);
    train.advance(8.0, direct(0.72), 0.0);
    let empty = train.brake_total(direct(0.72));
    train.cars[0].cargo = 40.0;
    assert!((train.brake_total(direct(0.72)) - empty).abs() < 0.01);
}

#[test]
fn a_released_dual_brake_on_vacuum_leaves_the_air_loco_brake_off() {
    let mut train = class_166_gear(true);
    train.add_vacuum(vacuum());
    train.use_air = false;
    let mut loco = class_166_gear(true);
    loco.is_loco = true;
    loco.follow_train_brake(&train, 140.0);
    assert_eq!(loco.cylinder(), 0.0);
    // The loco's own drop is scaled by the two valves' pressures and the larger kept.
    loco.valve.as_mut().unwrap().handle.pressure = 33.5;
    train.valve.as_mut().unwrap().handle.max_usable = 21.75;
    loco.follow_train_brake(&train, 140.0);
    assert_eq!(loco.cylinder(), 20.0);
}

#[test]
fn a_loco_brake_without_a_valve_is_left_alone() {
    let mut train = class_166_gear(true);
    train.set_cylinder(20.0);
    let mut loco = class_166_gear(false);
    loco.is_loco = true;
    loco.follow_train_brake(&train, 140.0);
    assert_eq!(loco.cylinder(), 0.0);
}

#[test]
fn a_dual_brake_on_vacuum_follows_the_air_only_with_a_vacuum_control() {
    for (has_control, applied) in [(true, true), (false, false)] {
        let mut gear = class_166_gear(false);
        gear.add_vacuum(vacuum());
        gear.use_air = false;
        gear.vacuum_has_control = has_control;
        gear.pipes.air = 0.0;
        for _ in 0..600 {
            gear.step(1.0 / 60.0, 40.0);
        }
        assert_eq!(gear.fraction() > 0.9, applied, "{has_control}");
    }
}

#[test]
fn a_dual_brake_uses_the_hand_brake_of_the_working_half() {
    let mut gear = class_166_gear(false);
    gear.add_vacuum(vacuum());
    gear.hand_brake = 1.0;
    gear.vacuum_hand_brake_force = 10_000.0;
    assert_eq!(gear.force(40.0), 0.0);
    gear.use_air = false;
    assert!((gear.force(40.0) - 44.482).abs() < 0.01);
}

#[test]
fn a_saved_train_goes_on_as_the_one_it_was_saved_from() {
    let slack = Coupler::new(0.0, 0.03, 0.015, 850.0, 800.0);
    let train = |speed: f64| {
        let mut train = air_braked(4);
        train.set_couplers(vec![slack; 3]);
        train.start_moving([speed; 4]);
        train
    };
    let mut first = train(20.0);
    first.cars[2].cargo = 12.5;
    first.advance(3.3, direct(0.5), 0.0);
    // The same vehicles, standing as they are when a game is loaded.
    let mut second = train(0.0);
    second.cars[2].cargo = 12.5;
    assert_ne!(first, second);
    let (before, after) = saves::transfer(&mut first, &mut second, Consist::keep);
    assert_eq!(before, after);
    for train in [&mut first, &mut second] {
        train.advance(2.0, direct(0.2), 0.001);
    }
    assert_eq!(first, second);
}

/// A lever that rests in the middle and only talks to the script, beside the control the script
/// works the valve with.
#[test]
fn the_valve_follows_the_control_the_blueprint_names() {
    let setting = |name: &str, notches: &[(&str, f32)]| {
        let mut setting = controls::Setting::new(name, 0.0, 1.0, 0.0);
        let notches = notches.iter();
        setting.identifiers = notches.map(|&(name, at)| (name.to_owned(), at)).collect();
        setting
    };
    let mut set = controls::ControlSet::new(vec![
        setting("TrainBrakeControl", &[("Fill", 0.0), ("Middle", 0.5)]),
        setting(
            "HiddenBrake",
            &[
                ("Release", 0.0),
                ("GraduatedSelfLap", 0.2),
                ("Emergency", 1.0),
            ],
        ),
    ]);
    set.set_value("TrainBrakeControl", 0.5);
    set.set_value("HiddenBrake", 0.6);

    let mut train = air_braked(2);
    let read =
        |train: &Consist, set: &controls::ControlSet| Controls::read(set, train.cars.first());
    let gear = train.cars[0].brake_gear.as_mut().unwrap();
    gear.control = Some("HiddenBrake".to_owned());
    let levers = read(&train, &set);
    assert_eq!(levers.brake, 0.6);
    let lever = levers.brake_lever.unwrap();
    assert_eq!(lever.state, 16);
    assert!((lever.fraction - 0.5).abs() < 1e-6);
    train.advance(8.0, levers, 0.0);
    assert!(train.cylinder(0) > 15.0, "{}", train.cylinder(0));
    assert!(train.cylinder(1) > 15.0, "{}", train.cylinder(1));

    set.set_value("HiddenBrake", 0.0);
    train.advance(8.0, read(&train, &set), 0.0);
    assert_eq!(train.cylinder(0), 0.0);

    // One the vehicle does not have leaves the brake off, whatever the other lever does.
    train.cars[0].brake_gear.as_mut().unwrap().control = Some("Nothing".to_owned());
    assert_eq!(read(&train, &set).brake_lever, None);
    assert_eq!(read(&train, &set).brake, 0.0);
    // A blueprint that names none means the usual one.
    train.cars[0].brake_gear.as_mut().unwrap().control = None;
    assert_eq!(read(&train, &set).brake, 0.5);
}
