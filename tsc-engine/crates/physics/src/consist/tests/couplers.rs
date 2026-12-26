//! Tests of the couplers: slack, momentum, springs, and trains that stay put.

use super::*;

fn wagons(count: usize, mass: f32) -> Vec<Car> {
    vec![car(mass, None, false); count]
}

/// Wagons that nothing slows down.
fn free_wagons(count: usize, mass: f32) -> Vec<Car> {
    let mut cars = wagons(count, mass);
    for car in &mut cars {
        car.resistance = Resistance {
            drag: 0.0,
            rolling: 0.0,
        };
    }
    cars
}

fn joined(cars: Vec<Car>, coupler: Coupler) -> Consist {
    let count = cars.len() - 1;
    let mut train = Consist::new(cars);
    train.set_couplers(vec![coupler; count]);
    train
}

fn three_link() -> Coupler {
    Coupler::new(0.0, 0.05, 0.025, 0.0, 50.0)
}

fn german() -> Coupler {
    Coupler::new(0.0, 0.03, 0.015, 850.0, 800.0)
}

/// A strong electric locomotive ahead of `count` wagons.
fn hauled(count: usize, mass: f32, coupler: Coupler) -> Consist {
    let mut cars = vec![car(80.0, Some(Engine::Electric(engine())), false)];
    cars.extend(wagons(count, mass));
    joined(cars, coupler)
}

fn momentum(train: &Consist) -> f64 {
    train
        .cars
        .iter()
        .zip(&train.speeds)
        .map(|(car, speed)| f64::from(car.mass) * speed)
        .sum()
}

fn spread(train: &Consist) -> f64 {
    let top = train.speeds.iter().copied().fold(f64::MIN, f64::max);
    top - train.speeds.iter().copied().fold(f64::MAX, f64::min)
}

#[test]
fn cars_pulled_apart_meet_the_limit_and_keep_their_momentum() {
    let mut cars = free_wagons(2, 20.0);
    cars[1].mass = 60.0;
    let mut train = joined(cars, three_link());
    train.speeds = vec![2.0, 1.0];
    train.step(COAST, &[]);
    // Loose until the slack is out.
    assert!((train.speeds[0] - 2.0).abs() < 1e-9 && (train.speeds[1] - 1.0).abs() < 1e-9);
    for _ in 0..10 {
        train.step(COAST, &[]);
        assert!(train.gaps[0] < 0.05 + 1e-6);
        assert!((momentum(&train) - 100.0).abs() < 1e-6);
    }
    assert!((train.gaps[0] - 0.05).abs() < 1e-9);
    // Together, with no bounce: 100 t·m/s over 80 t.
    for speed in &train.speeds {
        assert!((speed - 1.25).abs() < 1e-9, "{speed}");
    }
}

#[test]
fn cars_run_together_meet_the_other_limit() {
    let mut train = joined(free_wagons(2, 30.0), three_link());
    train.gaps[0] = 0.04;
    train.speeds = vec![1.0, 2.0];
    for _ in 0..10 {
        train.step(COAST, &[]);
    }
    assert!(train.gaps[0].abs() < 1e-9);
    assert!((train.speeds[0] - 1.5).abs() < 1e-9);
    assert!((train.speeds[1] - 1.5).abs() < 1e-9);
}

#[test]
fn pulling_away_takes_up_the_slack_car_by_car() {
    let mut train = hauled(5, 20.0, three_link());
    let mut started = vec![None; train.cars.len()];
    for step in 0..600 {
        train.step(FULL, &[]);
        for (start, speed) in started.iter_mut().zip(&train.speeds) {
            if start.is_none() && *speed > 1e-6 {
                *start = Some(step);
            }
        }
    }
    let started: Vec<_> = started.into_iter().map(|start| start.unwrap()).collect();
    assert!(started.windows(2).all(|w| w[0] < w[1]), "{started:?}");
    assert!(train.gaps.iter().all(|gap| (gap - 0.05).abs() < 1e-9));
    assert!(spread(&train) < 1e-9);
}

#[test]
fn braking_the_locomotive_bunches_the_train_up() {
    let mut train = hauled(5, 20.0, three_link());
    train.gaps.fill(0.05);
    train.set_speed(10.0);
    for car in &mut train.cars[1..] {
        car.brake = 0.0;
    }
    train.advance(5.0, braking(1.0), 0.0);
    assert!(train.gaps.iter().all(|gap| gap.abs() < 1e-9));
    train.advance(120.0, braking(1.0), 0.0);
    assert!(train.speeds.iter().all(|&speed| speed == 0.0));
}

#[test]
fn a_strong_spring_between_light_wagons_is_stable() {
    let mut train = hauled(30, 12.0, german());
    train.advance(20.0, FULL, 0.0);
    // Steady: nothing swings, and the loads grow towards the front.
    assert!(spread(&train) < 0.01, "{}", spread(&train));
    assert!(train.gaps.windows(2).all(|w| w[0] >= w[1] - 1e-4));
    train.advance(60.0, braking(1.0), 0.0);
    assert!(train.speeds.iter().all(|&speed| speed == 0.0));
}

#[test]
fn a_spring_pulls_the_gap_to_its_target() {
    let mut train = joined(free_wagons(2, 20.0), german());
    train.speeds = vec![1.0, 1.0];
    for _ in 0..1200 {
        train.step(COAST, &[]);
    }
    assert!((train.gaps[0] - 0.015).abs() < 1e-5, "{}", train.gaps[0]);
    assert!((momentum(&train) - 40.0).abs() < 1e-6);
}

#[test]
fn damping_without_a_spring_does_nothing() {
    let mut damped = joined(free_wagons(2, 20.0), three_link());
    let mut plain = joined(
        free_wagons(2, 20.0),
        Coupler::new(0.0, 0.05, 0.025, 0.0, 0.0),
    );
    for train in [&mut damped, &mut plain] {
        train.speeds = vec![1.2, 1.0];
        train.step(COAST, &[]);
    }
    assert_eq!(damped.speeds, plain.speeds);
}

#[test]
fn a_parked_train_does_not_creep() {
    for coupler in [
        three_link(),
        german(),
        Coupler::new(0.0, 0.1, 0.05, 50.0, 25.0),
    ] {
        let mut train = hauled(10, 20.0, coupler);
        assert_eq!(train.advance(30.0, COAST, 0.0), 0.0);
        assert!(train.gaps.iter().all(|&gap| gap == 0.0));
        // Nor after a run, whatever its couplers were doing as it stopped.
        train.advance(10.0, FULL, 0.0);
        train.advance(60.0, braking(1.0), 0.0);
        let gaps = train.gaps.clone();
        assert_eq!(train.advance(30.0, COAST, 0.0), 0.0);
        assert!(train.speeds.iter().all(|&speed| speed == 0.0));
        assert_eq!(train.gaps, gaps);
    }
}

#[test]
fn the_speed_is_the_driven_cars() {
    let mut train = joined(free_wagons(2, 20.0), three_link());
    train.speeds = vec![1.1, 1.0];
    train.driver = 1;
    assert_eq!(train.speed(), 1.0);
}

#[test]
fn numbers_that_make_no_sense_are_put_right() {
    let odd = Coupler::new(0.1, 0.05, 3.0, f32::NAN, f32::INFINITY);
    assert_eq!(odd, Coupler::new(0.1, 0.1, 0.1, 0.0, 0.0));
}
