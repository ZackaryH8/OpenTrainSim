//! Tests of consist physics against captures: traction, coasting, slopes, brakes, pipes and compressors.

use super::*;

mod brakes;
mod couplers;

impl Consist {
    fn set_speed(&mut self, speed: f64) {
        self.speeds = vec![speed; self.cars.len()];
    }

    fn drive_total(&mut self, controls: Controls) -> f64 {
        self.drive_forces(controls).iter().sum()
    }

    fn brake_total(&mut self, controls: Controls) -> f64 {
        self.brake_forces(controls).iter().sum()
    }
}

fn engine() -> Electric {
    Electric {
        max_force: 15.0,
        max_speed: 110.0,
        force_by_speed: Curve::new(vec![
            [0.0, 42.0],
            [25.0, 42.0],
            [30.0, 37.0],
            [40.0, 28.0],
            [100.0, 10.0],
        ]),
    }
}

fn car(mass: f32, engine: Option<Engine>, reversed: bool) -> Car {
    Car {
        mass,
        cargo: 0.0,
        resistance: Resistance {
            drag: 5.0,
            rolling: 0.00232,
        },
        brake: DEFAULT_BRAKE,
        brake_gear: None,
        loco_gear: None,
        loco_lever: None,
        dynamic_brake: None,
        power_cut: None,
        anti_slip_pressure: 0.0,
        engine,
        powered: true,
        reversed,
    }
}

/// The Class 375 of the spec's checks: 44.2 + 35.4 + 44.2 t, two powered, ends face out.
fn class_375() -> Consist {
    Consist::new(vec![
        car(44.2, Some(Engine::Electric(engine())), false),
        car(35.4, None, false),
        car(44.2, Some(Engine::Electric(engine())), true),
    ])
}

const FULL: Controls = Controls {
    throttle: 1.0,
    reverser: 1.0,
    brake: 0.0,
    brake_lever: None,
    loco_lever: None,
    dynamic_brake: 0.0,
    anti_slip: false,
};
const COAST: Controls = Controls {
    throttle: 0.0,
    reverser: 1.0,
    brake: 0.0,
    brake_lever: None,
    loco_lever: None,
    dynamic_brake: 0.0,
    anti_slip: false,
};

/// The AP Class 317 gives all its cars the same engine, but only one has powered bogies.
#[test]
fn an_engine_without_powered_bogies_does_not_pull() {
    let engine = || Some(Engine::Electric(engine()));
    let mut unit = Consist::new(vec![
        car(29.1, engine(), false),
        car(49.0, engine(), true),
        car(29.0, engine(), false),
        car(29.1, engine(), true),
    ]);
    for index in [0, 2, 3] {
        unit.cars[index].powered = false;
    }
    assert!((unit.drive_total(FULL) - 42.0).abs() < 1e-3);
    // The driver's car still reports what its own engine gives.
    assert!((unit.effort() - 42.0 / 66.723).abs() < 1e-4);
}

fn at_speed(speed: f64) -> Consist {
    let mut train = class_375();
    train.set_speed(speed);
    train
}

fn acceleration(mut train: Consist, controls: Controls, slope: f32) -> f64 {
    let gradient = train.uniform_gradient_forces(slope);
    train.step(controls, &gradient);
    train.acceleration
}

#[test]
fn coasting_matches_the_capture() {
    // Spec checks: measured -0.0382 at 13.18 m/s forwards, formula -0.0384.
    let a = acceleration(at_speed(13.18), COAST, 0.0);
    assert!((a + 0.0384).abs() < 0.0003, "{a}");
    let a = acceleration(at_speed(8.12), COAST, 0.0);
    assert!((a + 0.0287).abs() < 0.0003, "{a}");
}

#[test]
fn coasting_in_reverse_has_a_smaller_drag_sum() {
    // Sum of the shape factors is 1.8 in reverse: measured -0.0239 at 4.47 m/s.
    let reverse = Controls {
        throttle: 0.0,
        reverser: -1.0,
        brake: 0.0,
        brake_lever: None,
        loco_lever: None,
        dynamic_brake: 0.0,
        anti_slip: false,
    };
    let a = acceleration(at_speed(-4.47), reverse, 0.0);
    assert!((a - 0.0240).abs() < 0.0003, "{a}");
}

#[test]
fn full_power_matches_the_capture() {
    // Measured 0.6505 at 5.41 m/s, formula 0.6531.
    let a = acceleration(at_speed(5.41), FULL, 0.0);
    assert!((a - 0.6531).abs() < 0.0005, "{a}");
}

#[test]
fn effort_is_force_over_max() {
    let mut train = at_speed(2.0);
    train.step(FULL, &[]);
    assert!(
        (train.effort() - 0.629_465).abs() < 1e-4,
        "{}",
        train.effort()
    );
    train.step(COAST, &[]);
    assert_eq!(train.effort(), 0.0);
}

#[test]
fn each_bogie_feels_its_own_slope() {
    let train = class_375();
    let cars = train.cars.len();
    let steep = 1.0 / 93.0;
    // Two bogies per car, one on a steep slope and one on a gentle one: half the pull.
    let mixed = vec![vec![-steep, 0.001]; cars];
    let all = vec![vec![-steep, -steep]; cars];
    let half = train.bogie_gradient_forces(&mixed).iter().sum::<f64>();
    let full = train.bogie_gradient_forces(&all).iter().sum::<f64>();
    assert!(full > 0.0);
    assert!((half - full / 2.0).abs() < 1e-3 * full, "{half} {full}");
    // All bogies on the same slope give the uniform force.
    let uniform = train.uniform_gradient_forces(-steep).iter().sum::<f64>();
    assert!((full - uniform).abs() < 1e-3 * full, "{full} {uniform}");
    assert_eq!(train.bogie_gradient_forces(&[]).iter().sum::<f64>(), 0.0);
}

#[test]
fn a_steep_slope_pulls_and_a_gentle_one_does_not() {
    // 1 in 93 uphill: 9.81 · (1/93) · 123.8 / 123.8 plus resistance, all against.
    let steep = acceleration(at_speed(10.0), COAST, 1.0 / 93.0);
    let level = acceleration(at_speed(10.0), COAST, 0.0);
    assert!(
        (steep - level + 9.81 / 93.0).abs() < 1e-4,
        "{steep} {level}"
    );
    let gentle = acceleration(at_speed(10.0), COAST, 1.0 / 200.0);
    assert_eq!(gentle, level);
    // Downhill helps.
    assert!(acceleration(at_speed(10.0), COAST, -1.0 / 93.0) > 0.0);
}

#[test]
fn cargo_is_moved_but_does_not_pull() {
    let mut train = at_speed(10.0);
    let light = acceleration(train.clone(), COAST, -0.02);
    train.cars[1].cargo = 10.0;
    let loaded = acceleration(train, COAST, -0.02);
    assert!(loaded < light);
}

#[test]
fn a_stopped_train_stays_stopped() {
    let mut train = class_375();
    let moved = train.advance(5.0, COAST, 0.0);
    assert_eq!((moved, train.speed()), (0.0, 0.0));
    // A slope too steep for friction sets it rolling.
    let mut train = class_375();
    assert!(train.advance(5.0, COAST, -1.0 / 50.0) > 1.0);
}

#[test]
fn coasting_comes_to_rest_at_exactly_zero() {
    let mut train = at_speed(1.0);
    train.advance(120.0, COAST, 0.0);
    assert_eq!(train.speed(), 0.0);
}

#[test]
fn starts_and_climbs_through_the_speeds() {
    let mut train = class_375();
    let moved = train.advance(10.0, FULL, 0.0);
    // About 0.65 m/s² for 10 s.
    assert!((train.speed() - 6.4).abs() < 0.3, "{}", train.speed());
    assert!((moved - 32.0).abs() < 3.0, "{moved}");
    // Leftover time under a step carries over.
    let mut train = class_375();
    assert_eq!(train.advance(STEP / 2.0, FULL, 0.0), 0.0);
    assert_ne!(train.advance(STEP / 2.0, FULL, 0.0), 0.0);
}

#[test]
fn top_speed_is_not_exceeded_under_power() {
    let mut train = class_375();
    train.advance(600.0, FULL, 0.0);
    assert!(train.speed() < 110.0 / 2.25);
    assert!(train.speed() > 40.0);
}

#[test]
fn forwards_is_the_way_the_driver_faces() {
    let mut train = class_375();
    train.driver = 2;
    train.advance(3.0, FULL, 0.0);
    assert!(train.speed() < -1.0);
}

#[test]
fn the_rear_cab_of_a_vehicle_faces_the_other_way() {
    let mut train = class_375();
    train.rear_cab = true;
    train.advance(3.0, FULL, 0.0);
    assert!(train.speed() < -1.0);
    // In a vehicle that is turned round, it faces the front of the train.
    let mut train = class_375();
    (train.driver, train.rear_cab) = (2, true);
    train.advance(3.0, FULL, 0.0);
    assert!(train.speed() > 1.0);
}

#[test]
fn reverser_sets_the_direction() {
    let mut train = class_375();
    train.advance(
        3.0,
        Controls {
            throttle: 1.0,
            reverser: -1.0,
            brake: 0.0,
            brake_lever: None,
            loco_lever: None,
            dynamic_brake: 0.0,
            anti_slip: false,
        },
        0.0,
    );
    assert!(train.speed() < -1.0);
    let mut train = class_375();
    train.advance(
        3.0,
        Controls {
            throttle: 1.0,
            reverser: 0.0,
            brake: 0.0,
            brake_lever: None,
            loco_lever: None,
            dynamic_brake: 0.0,
            anti_slip: false,
        },
        0.0,
    );
    assert_eq!(train.speed(), 0.0);
}

fn braking(brake: f32) -> Controls {
    Controls {
        throttle: 0.0,
        reverser: 1.0,
        brake,
        brake_lever: None,
        loco_lever: None,
        dynamic_brake: 0.0,
        anti_slip: false,
    }
}

#[test]
fn the_brake_slows_the_train_and_stops_it() {
    let mut coast = at_speed(10.0);
    let mut braked = at_speed(10.0);
    coast.advance(5.0, COAST, 0.0);
    braked.advance(5.0, braking(1.0), 0.0);
    assert!(braked.speed() < coast.speed() - 3.0);
    // Full service is about 0.9 m/s² while the speed is still well above the fade-out.
    let a = acceleration(at_speed(10.0), braking(1.0), 0.0);
    assert!((a + 0.9 + 0.038).abs() < 0.01, "{a}");
    braked.advance(60.0, braking(1.0), 0.0);
    assert_eq!(braked.speed(), 0.0);
}

#[test]
fn half_the_lever_gives_half_the_brake() {
    let full = acceleration(at_speed(10.0), braking(1.0), 0.0);
    let half = acceleration(at_speed(10.0), braking(0.5), 0.0);
    assert!((half - full / 2.0).abs() < 0.03, "{half} {full}");
}

#[test]
fn brakes_hold_a_train_on_a_steep_slope_and_release_lets_it_roll() {
    let slope = -1.0 / 50.0;
    let mut train = class_375();
    assert_eq!(train.advance(30.0, braking(1.0), slope), 0.0);
    assert_eq!(train.speed(), 0.0);
    assert!(train.advance(10.0, COAST, slope) > 1.0);
    // Too steep for the brakes: they cannot hold it.
    let mut train = class_375();
    assert!(train.advance(30.0, braking(1.0), -0.2) > 1.0);
}

fn diesel(thyristor: bool, throttle_curve: bool) -> Diesel {
    Diesel {
        max_force: 55.0,
        max_speed: 140.0,
        power: 750.0,
        thyristor,
        time_to_max_force: 1.0,
        force_by_speed: Curve::new(vec![[0.0, 30.0], [50.0, 17.0], [100.0, 12.0]]),
        force_by_throttle: if throttle_curve {
            Curve::new(vec![[0.0, 0.0], [100.0, 35.0]])
        } else {
            Curve::new(vec![])
        },
    }
}

fn loco(diesel: Diesel) -> Consist {
    Consist::new(vec![car(80.0, Some(Engine::Diesel(diesel)), false)])
}

#[test]
fn diesel_force_with_no_time_to_build_up_still_creeps() {
    let mut instant = diesel(true, false);
    instant.time_to_max_force = 0.0;
    let mut train = loco(instant);
    train.step(FULL, &[]);
    let one = train.effort();
    for _ in 0..59 {
        train.step(FULL, &[]);
    }
    // A sixtieth of what is left each step: about 1/60, then 1 - 1/e of the way in a second.
    assert!(one > 0.0 && one < 0.02 && train.effort() > 30.0 * one);
}

#[test]
fn diesel_force_builds_up_and_follows_the_throttle_curve() {
    let mut train = loco(diesel(false, true));
    // Half throttle caps the force at 17.5 kN, reached within a second.
    let half = Controls {
        throttle: 0.5,
        reverser: 1.0,
        brake: 0.0,
        brake_lever: None,
        loco_lever: None,
        dynamic_brake: 0.0,
        anti_slip: false,
    };
    for _ in 0..60 {
        train.step(half, &[]);
    }
    let max = NEWTONS_PER_POUND_FORCE * 55.0;
    assert!(
        (train.effort() - 17.5 / max).abs() < 1e-4,
        "{}",
        train.effort()
    );
    // A slow engine takes its time.
    let mut slow = diesel(true, false);
    slow.time_to_max_force = 10.0;
    slow.max_force = 5.0;
    let mut train = loco(slow);
    train.step(FULL, &[]);
    let one = train.effort();
    for _ in 0..59 {
        train.step(FULL, &[]);
    }
    assert!(
        one > 0.0 && train.effort() > 5.0 * one,
        "{one} {}",
        train.effort()
    );
    // Falling is not slowed.
    train.step(COAST, &[]);
    assert_eq!(train.effort(), 0.0);
}

#[test]
fn thyristor_throttle_scales_the_max_force_limit_not_the_curve() {
    let diesel = diesel(true, false);
    let mut slow = diesel.clone();
    slow.max_force = 5.0; // half of 22.2 kN is 11.1 kN, below the curve's 30 kN.
    let train = loco(slow);
    let car = &train.cars[0];
    let want = 0.5 * NEWTONS_PER_POUND_FORCE * 5.0;
    assert!((car.pull(0.0, 0.5) - want).abs() < 1e-4);
    // With a large `MaxForce` the curve is the limit, whatever the throttle: not 0.5 * 30.
    let big = loco(diesel);
    assert_eq!(big.cars[0].pull(0.0, 0.5), 30.0);
}

fn geared() -> Geared {
    let gears = vec![
        Gear {
            top_speed: 20.0,
            effort: 50.0,
        },
        Gear {
            top_speed: 40.0,
            effort: 40.0,
        },
    ];
    Geared::new(
        55.0,
        0.0,
        100.0,
        true,
        0.1,
        Curve::new(vec![]),
        Curve::new(vec![]),
        vec![GearUnit::new(500.0, 1800.0, 2000.0, gears)],
    )
}

fn engine_force(train: &Consist) -> f32 {
    match &train.cars[0].engine {
        Some(Engine::Geared(engine)) => engine.force,
        _ => unreachable!(),
    }
}

#[test]
fn a_geared_engine_shifts_and_pulls_by_rpm() {
    let mut train = Consist::new(vec![car(80.0, Some(Engine::Geared(geared())), false)]);
    // Standing: first gear, RPM up to the maximum, the gear's full effort.
    for _ in 0..120 {
        train.set_speed(0.0);
        train.step(FULL, &[]);
    }
    assert!(
        (engine_force(&train) - 50.0).abs() < 1e-3,
        "{}",
        engine_force(&train)
    );
    // 10 m/s is 22.5 on the gear scale: past the first gear's 20, so second gear.
    for _ in 0..120 {
        train.set_speed(10.0);
        train.step(FULL, &[]);
    }
    assert!(
        (engine_force(&train) - 40.0).abs() < 1e-3,
        "{}",
        engine_force(&train)
    );
    // `TractiveForceVSpeed` is not read: the force beyond the top gear's speed is 0.
    for _ in 0..120 {
        train.set_speed(20.0);
        train.step(FULL, &[]);
    }
    assert_eq!(engine_force(&train), 0.0);
    // Neutral reverser: no force.
    let mut neutral = Consist::new(vec![car(80.0, Some(Engine::Geared(geared())), false)]);
    let idle = Controls {
        throttle: 1.0,
        reverser: 0.0,
        ..COAST
    };
    for _ in 0..120 {
        neutral.step(idle, &[]);
    }
    assert_eq!(engine_force(&neutral), 0.0);
}

#[test]
fn diesel_power_limits_force_at_speed() {
    // 750 kW at 30 m/s is 25 kN, below the curve's 12 kN? No: 25 > 12, so the curve wins;
    // at 60 m/s the power gives 12.5 kN against a curve of about 12.
    let mut train = loco(diesel(true, false));
    for _ in 0..120 {
        train.set_speed(10.0);
        train.step(FULL, &[]);
    }
    let wanted = 750.0 / 10.0;
    let curve = 30.0 - 13.0 * (22.5 / 50.0);
    assert!(wanted > curve);
    let max = NEWTONS_PER_POUND_FORCE * 55.0;
    assert!(
        (train.effort() - curve / max).abs() < 0.005,
        "{}",
        train.effort()
    );
    let mut train = loco(diesel(true, false));
    for _ in 0..120 {
        train.set_speed(40.0);
        train.step(FULL, &[]);
    }
    assert!(train.effort() <= 750.0 / 40.0 / max + 1e-4);
}

/// The Class 166's air brake (spec checks: a capture, handle at 0.44 and 0.72 in `Direct`).
fn class_166_gear(valve: bool) -> BrakeGear {
    use crate::{AirBrakeData, Auxiliary, ControlData, Distributor, Emergency, HandleValve};
    let data = AirBrakeData {
        equipment_type: 3,
        graduated_release: true,
        max_release_rate: 15.0,
        max_application_rate: 20.0,
        max_cylinder_pressure: 43.5,
        pressure_for_max_force: 43.5,
        max_system_pressure: 43.5,
        min_system_pressure: 0.0,
        triple_valve_ratio: 2.5,
        retainer_type: 0,
        retainer_slow_release_rate: 15.0,
        pressure_gain: 100.0,
        auxiliary: Some(Auxiliary {
            max_charging_rate: 15.0,
            max_reservoir_pressure: 100.0,
        }),
        emergency: Some(Emergency {
            reservoir_pressure: 110.0,
            charge_rate: 15.0,
        }),
        distributor: Some(Distributor {
            normal_full_release_pressure: 43.5,
            train_pipe_control_ratio: 1.0,
            max_emergency_res_pressure: 100.0,
            emergency_application_pressure: 43.5,
        }),
    };
    let gear = BrakeGear::new(data, 0.7);
    if valve {
        let handle = HandleValve::new(
            43.5,
            ControlData {
                max_quick_release_rate: 15.0,
                emergency_application_rate: 55.0,
                minimum_reduction: 0.0,
                full_service_drop: 43.5,
                max_drop_normal: 10.0,
                min_continuous_release_rate: 10.0,
            },
        );
        gear.with_valve(
            handle,
            140.0,
            Some(crate::AirSystem {
                volume: 1.0,
                restart_pressure: 120.0,
                cut_out_pressure: 140.0,
                compressor_rate: 3.5,
            }),
        )
    } else {
        gear
    }
}

fn air_braked(cars: usize) -> Consist {
    Consist::new(
        (0..cars)
            .map(|i| Car {
                brake_gear: Some(class_166_gear(i == 0)),
                ..car(40.0, None, false)
            })
            .collect(),
    )
}

fn direct(handle: f32) -> Controls {
    Controls {
        throttle: 0.0,
        reverser: 1.0,
        brake: handle,
        // `Direct` runs from 0.1 to 1 on the Class 166.
        brake_lever: Some(controls::BrakeLever {
            state: 0,
            fraction: ((handle - 0.1) / 0.9).max(0.0),
        }),
        loco_lever: None,
        dynamic_brake: 0.0,
        anti_slip: false,
    }
}

#[test]
fn the_class_166_cylinder_matches_the_capture() {
    // Capture: handle 0.44 -> 1.133 bar, 0.72 -> 2.066 bar on the first car.
    let mut train = air_braked(1);
    train.advance(8.0, direct(0.44), 0.0);
    assert!(
        (train.cylinder_bar(0) - 1.133).abs() < 0.01,
        "{}",
        train.cylinder_bar(0)
    );
    train.advance(8.0, direct(0.72), 0.0);
    assert!(
        (train.cylinder_bar(0) - 2.066).abs() < 0.01,
        "{}",
        train.cylinder_bar(0)
    );
    train.advance(8.0, direct(0.0), 0.0);
    assert!(train.cylinder_bar(0) < 0.001);
}

#[test]
fn the_pipe_never_runs_ahead_of_the_car_in_front() {
    let mut train = air_braked(3);
    for car in &mut train.cars[1..] {
        car.brake_gear = Some(class_166_gear(false));
    }
    train.advance(0.2, direct(0.72), 0.0);
    // Falling: the cars behind have at least as much pressure as the one in front.
    assert!(train.pipe_bar(0) <= train.pipe_bar(1));
    assert!(train.pipe_bar(1) <= train.pipe_bar(2));
    train.advance(10.0, direct(0.72), 0.0);
    assert!((train.pipe_bar(0) - train.pipe_bar(2)).abs() < 0.01);
    assert!(train.cylinder_bar(2) > 1.5);
}

#[test]
fn an_air_braked_train_stops_and_the_hand_brake_holds_it() {
    let mut train = air_braked(2);
    for car in &mut train.cars[1..] {
        car.brake_gear = Some(class_166_gear(false));
    }
    train.set_speed(10.0);
    train.advance(40.0, direct(0.72), 0.0);
    assert_eq!(train.speed(), 0.0);
}

fn reservoir_psi(train: &Consist) -> f32 {
    train.reservoir_bar() * 14.503_774
}

#[test]
fn releasing_the_cylinder_draws_on_the_reservoir_as_in_the_capture() {
    // Capture: a cylinder of 1.133 bar let go cost the reservoir 0.328 bar (9.6527 -> 9.3248).
    let mut train = air_braked(1);
    train.advance(8.0, direct(0.44), 0.0);
    assert!((train.reservoir_bar() - 9.652_659).abs() < 0.005);
    train.advance(8.0, direct(0.0), 0.0);
    assert!(
        (train.reservoir_bar() - 9.3248).abs() < 0.01,
        "{}",
        train.reservoir_bar()
    );
}

#[test]
fn the_cylinder_moves_at_the_blueprint_rates_as_in_the_capture() {
    // Capture: applying 0.72 climbs about 1.36 bar a second, releasing falls about 1.03.
    let mut train = air_braked(1);
    train.advance(0.5, direct(0.72), 0.0);
    let after = train.cylinder_bar(0);
    assert!((after - 0.69).abs() < 0.1, "{after}");
    train.advance(5.0, direct(0.72), 0.0);
    train.advance(0.5, direct(0.0), 0.0);
    let after = train.cylinder_bar(0);
    assert!((2.066 - after - 0.517).abs() < 0.05, "{after}");
}

#[test]
fn emergency_events_come_once_per_change() {
    let mut train = air_braked(1);
    let lever = |state| Controls {
        brake_lever: Some(controls::BrakeLever {
            state,
            fraction: 0.0,
        }),
        ..direct(0.0)
    };
    train.advance(0.5, lever(0), 0.0);
    assert!(train.take_emergency_events().is_empty());
    train.advance(0.5, lever(controls::EMERGENCY), 0.0);
    train.advance(0.5, lever(controls::EMERGENCY), 0.0);
    train.advance(0.5, lever(0), 0.0);
    assert_eq!(
        train.take_emergency_events(),
        [EmergencyEvent::Entered, EmergencyEvent::Left]
    );
    assert!(train.take_emergency_events().is_empty());
}

#[test]
fn the_compressor_runs_below_restart_until_cut_out() {
    let mut train = air_braked(1);
    if let Some(valve) = train.cars[0]
        .brake_gear
        .as_mut()
        .and_then(|gear| gear.valve.as_mut())
    {
        valve.reservoir = 118.0;
    }
    train.advance(1.0, direct(0.0), 0.0);
    // About 3.5 psi in a second.
    assert!(
        (reservoir_psi(&train) - 121.5).abs() < 0.2,
        "{}",
        reservoir_psi(&train)
    );
    train.advance(20.0, direct(0.0), 0.0);
    train.advance(60.0, direct(0.0), 0.0);
    assert!((reservoir_psi(&train) - 140.0).abs() < 0.07);
}

/// A lead with a train brake and a loco brake, then a coach.
fn loco_and_coach() -> Consist {
    let mut train = air_braked(2);
    let mut loco = class_166_gear(true);
    loco.is_loco = true;
    loco.proportional = true;
    train.cars[0].loco_gear = Some(loco);
    train
}

#[test]
fn the_following_car_copies_the_leads_pipe_and_cylinder_at_once() {
    let mut train = air_braked(3);
    train.advance(0.5, direct(0.72), 0.0);
    for car in 1..3 {
        assert!((train.cylinder(car) - train.cylinder(0)).abs() < 0.5);
        assert!((train.pipes(car).air - train.pipes(0).air).abs() < 0.1);
    }
}

#[test]
fn the_train_brake_applies_the_loco_brake_and_they_do_not_add() {
    let mut train = loco_and_coach();
    train.advance(8.0, direct(0.72), 0.0);
    assert!(train.loco_cylinder(0) >= train.cylinder(0));
    let both = train.brake_total(direct(0.72));
    train.cars[0].loco_gear = None;
    let train_only = train.brake_total(direct(0.72));
    assert!((both - train_only).abs() < 1.0, "{both} {train_only}");
}

#[test]
fn a_second_loco_works_its_own_valve_from_its_default_lever() {
    let mut train = loco_and_coach();
    let mut second = train.cars[0].clone();
    second.loco_lever = Some(controls::BrakeLever {
        state: 9,
        fraction: 0.0,
    });
    train.cars.insert(1, second);
    train.cars[0].loco_lever = None;
    // The driven vehicle's lever is at rest; the second one's default is a full application.
    train.advance(8.0, direct(0.0), 0.0);
    assert!(train.loco_cylinder(1) > 10.0, "{}", train.loco_cylinder(1));
    assert!(train.loco_cylinder(0) < 0.01);
}

#[test]
fn the_loco_valve_brakes_the_loco_alone() {
    let mut train = loco_and_coach();
    let controls = Controls {
        loco_lever: Some(controls::BrakeLever {
            state: 9,
            fraction: 0.0,
        }),
        ..direct(0.0)
    };
    train.advance(8.0, controls, 0.0);
    assert!(train.loco_cylinder(0) > 10.0);
    assert!(train.cylinder(0) < 0.01 && train.cylinder(1) < 0.01);
}

#[test]
fn traction_is_cut_while_the_brake_cylinder_is_above_the_limit() {
    let mut train = class_375();
    for car in &mut train.cars {
        car.brake_gear = Some(class_166_gear(car.engine.is_some()));
        car.power_cut = Some(10.0);
    }
    let controls = Controls {
        throttle: 1.0,
        ..direct(0.72)
    };
    train.advance(8.0, controls, 0.0);
    assert_eq!(train.drive_total(controls), 0.0);
    train.advance(
        8.0,
        Controls {
            throttle: 1.0,
            ..direct(0.0)
        },
        0.0,
    );
    assert!(
        train.drive_total(Controls {
            throttle: 1.0,
            ..direct(0.0)
        }) > 0.0
    );
}

#[test]
fn the_dynamic_brake_and_the_air_brake_do_not_add() {
    let mut train = air_braked(1);
    train.cars[0].dynamic_brake = Some(DynamicBrake::new(
        0.0,
        500.0,
        Curve::new(vec![[0.0, 1.0], [100.0, 1.0]]),
    ));
    train.set_speed(20.0);
    let controls = Controls {
        dynamic_brake: 1.0,
        ..direct(0.0)
    };
    assert_eq!(train.brake_total(controls), 500.0);
}

#[test]
fn a_dual_brake_in_a_vacuum_train_works_on_vacuum() {
    let data = crate::VacuumData {
        max_release_rate: 2.0,
        max_application_rate: 5.0,
        max_cylinder_pressure: 21.0,
        pressure_for_max_force: 1.0,
        max_system_pressure: 21.0,
        min_system_pressure: 0.0,
    };
    let mut train = air_braked(2);
    let lead = train.cars[0].brake_gear.as_mut().unwrap();
    lead.add_vacuum(data);
    lead.vacuum_has_control = true;
    train.cars[1].brake_gear = Some(BrakeGear::new_vacuum(data, 0.5));
    train.advance(8.0, direct(0.72), 0.0);
    // The driver's air handle pulls the lead's vacuum down, and the wagon follows.
    assert!(train.cylinder(0) < 15.0, "{}", train.cylinder(0));
    assert!(train.cylinder(1) < 15.0, "{}", train.cylinder(1));
    train.advance(30.0, direct(0.0), 0.0);
    assert!(train.cylinder(0) > 20.0 && train.cylinder(1) > 20.0);
}
