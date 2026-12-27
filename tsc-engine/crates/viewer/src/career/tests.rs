use super::*;

fn rules() -> CareerRules {
    CareerRules {
        arrival_points: 500.0,
        carriages_penalty: 10.0,
        ..CareerRules::default()
    }
}

fn stop(at: f64, due: f64) -> Task {
    Task::Stop {
        place: "A".into(),
        times: Some((at, due)),
        carriages: None,
        accuracy: None,
    }
}

fn points(career: &Career) -> Vec<i32> {
    career.entries().iter().map(|entry| entry.points).collect()
}

#[test]
fn on_time_lasts_to_the_end_of_the_minute() {
    assert!(!is_late(180.0, 125.0));
    assert!(is_late(180.5, 125.0));
    let mut career = Career::new(rules());
    career.task(180.0, &stop(180.0, 125.0));
    // 30 s late, a point a second; then 130 s, two minutes at twice each.
    career.task(210.0, &stop(210.0, 125.0));
    career.task(310.0, &stop(310.0, 125.0));
    assert_eq!(points(&career), [500, 470, 500 - 130 * 4]);
}

#[test]
fn a_score_is_never_above_1000_or_below_0() {
    let mut career = Career::new(rules());
    for _ in 0..3 {
        career.task(1.0, &stop(1.0, 125.0));
    }
    assert_eq!((career.score(), career.medal()), (1000, Some("Gold")));
    for _ in 0..6 {
        career.task(1.0, &Task::MissedStop { place: "A".into() });
    }
    assert_eq!((career.score(), career.medal()), (0, None));
    career.finish();
    career.task(1.0, &stop(1.0, 125.0));
    assert_eq!(career.score(), 0);
}

#[test]
fn stopping_exactly_is_worth_most() {
    let mut career = Career::new(rules());
    for accuracy in [0.0, 20.4, 5000.0] {
        let task = Task::Stop {
            place: "A".into(),
            times: None,
            carriages: Some((1, 9)),
            accuracy: Some(accuracy),
        };
        career.task(1.0, &task);
    }
    assert_eq!(points(&career), [200, 180, -300]);
}

#[test]
fn carriages_off_the_platform_cost_points() {
    let mut career = Career::new(rules());
    career.carriages(1.0, 6, 8, "A");
    career.carriages(1.0, 8, 8, "A");
    assert_eq!(points(&career), [-20]);
}

/// Rides for `seconds` in steps of a tenth.
fn ride(career: &mut Career, from: f64, seconds: f64, riding: &Riding) {
    for tenth in 1..=(seconds * 10.0) as i32 {
        career.ride(from + f64::from(tenth) / 10.0, riding);
    }
}

#[test]
fn speeding_costs_more_the_longer_it_lasts() {
    let mut career = Career::new(rules());
    let fast = Riding {
        over: Some((52.3, 50.0)),
        ..Riding::default()
    };
    ride(&mut career, 0.0, 5.05, &fast);
    // 3 a second, then doubled from 5 s of it (5 / 5 x 2).
    assert_eq!(points(&career), [-3, -3, -3, -3, -6]);
    // Slowing down starts it again.
    ride(&mut career, 5.0, 2.05, &Riding::default());
    let before = career.entries().len();
    ride(&mut career, 7.0, 1.05, &fast);
    assert_eq!(career.entries()[before].points, -3);
}

#[test]
fn rough_riding_counts_after_five_seconds() {
    let mut career = Career::new(rules());
    let rough = Riding {
        along_g: -0.1,
        lateral_g: 0.15,
        ..Riding::default()
    };
    ride(&mut career, 0.0, 4.5, &rough);
    assert!(career.entries().is_empty());
    // Once a second, and only what is over its limit.
    ride(&mut career, 5.0, 1.05, &rough);
    assert_eq!(points(&career), [-10, -10]);
}

#[test]
fn braking_slipping_and_fuel_count_by_the_second() {
    let mut career = Career::new(rules());
    let riding = Riding {
        speed: 5.0,
        emergency_brake: true,
        wheel_slip: true,
        fuel: 5.0,
        ..Riding::default()
    };
    ride(&mut career, 0.0, 1.05, &riding);
    assert_eq!(points(&career), [-1, -5]);
    // 500 units are free: 50 a second go over them in the eleventh.
    ride(&mut career, 1.0, 10.05, &riding);
    let fuel = career.entries().iter();
    let fuel: Vec<_> = fuel
        .filter(|entry| entry.reason == "Fuel use")
        .map(|entry| entry.points)
        .collect();
    assert_eq!(fuel, [-50]);
}

#[test]
fn a_score_goes_on_in_a_saved_game() {
    let mut first = Career::new(rules());
    first.task(210.0, &stop(210.0, 125.0));
    first.carriages(1.0, 6, 8, "A");
    ride(&mut first, 0.0, 2.0, &Riding::default());
    let mut second = Career::new(rules());
    let (before, after) = saves::transfer(&mut first, &mut second, Career::keep);
    assert_eq!(before, after);
    assert_eq!(points(&second), [470, -20]);
    first.emergency_button(5.0);
    second.emergency_button(5.0);
    assert_eq!(first.score(), second.score());
}
