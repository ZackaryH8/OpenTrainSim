//! Who has points set for it, the player's train or another.

use super::*;

/// The player's train on ribbon 3 of the loop, about to go out over the far points to ribbon 4.
/// The line there has its signal at 900 m.
fn player(front: f32, leaves: f64, class: i32) -> Player {
    let place = |at, forward| TrackFollower {
        ribbon: Guid([3, 0]),
        at,
        forward,
    };
    let leg = |ribbon| Leg {
        ribbon: Guid([ribbon, 0]),
        forward: true,
    };
    let mut stop = call(3, 0.0, front);
    stop.earliest = leaves;
    Player {
        under: vec![(Guid([3, 0]), front - LENGTH, front)],
        way: vec![leg(3), leg(4)],
        journey: Some(Journey {
            calls: vec![stop, call(4, 0.0, 900.0)],
            reached: vec![1, 2],
            ends: [place(front, true), place(front - LENGTH, false)],
            length: LENGTH,
            speed: 0.0,
            class,
            performance: service(Vec::new(), 3).performance,
        }),
        ..Player::default()
    }
}

/// A train that comes along ribbon 1 and by ribbon 2 past the player's to ribbon 4 and back out
/// of its way, or stays there.
fn world(start: f64) -> World {
    let mut world = World::new(loop_line());
    let portal = Call {
        portal: true,
        speed: 17.9,
        ..call(4, 900.0, 1000.0)
    };
    let mut passing = service(vec![call(2, 0.0, 800.0), portal], 3);
    passing.start = start;
    world.add(1, 200.0, true, passing);
    world
}

/// The far points of the loop.
const FAR: usize = 1;

#[test]
fn points_are_set_early_for_the_train_that_gets_there_first() {
    let mut world = world(0.0);
    // Set for the player's train, which is ready to leave but not before the other is past.
    world.graph.set_state(FAR, 1);
    let player = player(880.0, 90.0, 3);
    world.run(1, &player);
    assert!(world.dispatcher.goes_first(FAR));
    assert!(!world.dispatcher.holds(FAR));
    assert_eq!(world.graph.state(FAR), Some(0));
    // Once it is gone they are the player's.
    let mut seconds = 0;
    while world.dispatcher.state(1) != Some(State::Gone) {
        assert!(world.dispatcher.goes_first(FAR), "at {seconds}");
        world.run(1, &player);
        seconds += 1;
        assert!(seconds < 600);
    }
    world.run(1, &player);
    assert!(!world.dispatcher.goes_first(FAR));
}

#[test]
fn points_are_the_players_if_it_is_away_before_the_other_comes() {
    let mut world = world(1000.0);
    world.graph.set_state(FAR, 1);
    world.run(1, &player(880.0, 0.0, 3));
    assert!(!world.dispatcher.goes_first(FAR));
    assert_eq!(world.graph.state(FAR), Some(1));
}

#[test]
fn the_higher_class_goes_first_if_both_come_at_once() {
    for (class, other_first) in [(3, true), (0, false), (8, true)] {
        let mut world = world(0.0);
        world.graph.set_state(FAR, 1);
        // The other stands on ribbon 2 for a while and wants to go on.
        world.run(200, &player(880.0, 190.0, class));
        assert_eq!(world.dispatcher.goes_first(FAR), other_first, "{class}");
    }
}

#[test]
fn a_train_kept_waiting_too_long_goes_on() {
    let mut world = world(0.0);
    // The player's train could go but does not.
    let player = player(880.0, 0.0, 0);
    world.run(100, &player);
    assert!(!world.dispatcher.goes_first(FAR));
    world.run(200, &player);
    assert_ne!(world.dispatcher.state(1), Some(State::Gone));
    world.run(400, &player);
    assert_eq!(world.dispatcher.state(1), Some(State::Gone));
}

#[test]
fn points_stay_until_the_way_of_the_player_is_known() {
    let mut world = world(0.0);
    world.graph.set_state(FAR, 1);
    let player = Player {
        undecided: true,
        ..Player::default()
    };
    world.run(1, &player);
    assert_eq!(world.graph.state(FAR), Some(1));
}

#[test]
fn a_train_behind_the_players_does_not_go_first() {
    let mut world = World::new(line());
    world.add(1, 200.0, true, service(vec![call(4, 0.0, 700.0)], 0));
    let (graph, _) = loop_line();
    assert!(graph.state(FAR).is_some());
    let under = [(Guid([2, 0]), 400.0, 500.0)];
    world.run(1, &Player::default());
    assert!(world.dispatcher.is_behind(1, &under, 3));
    assert!(!world.dispatcher.is_behind(1, &under, 1));
    let passed = [(Guid([1, 0]), 50.0, 90.0)];
    assert!(!world.dispatcher.is_behind(1, &passed, 3));
}

#[test]
fn a_train_is_where_it_was_booked_to_be() {
    // Up over the near points and back over them to the other side of the loop.
    let mut world = World::new(loop_line());
    let mut back = call(3, 100.0, 900.0);
    back.reversing = true;
    world.add(
        2,
        500.0,
        false,
        service(vec![call(1, 100.0, 500.0), back], 3),
    );
    world.run(1, &Player::default());
    let bookings = world.dispatcher.trains[&1].bookings.clone();
    let sections: Vec<_> = bookings.iter().map(|b| (b.meeting, b.section)).collect();
    assert_eq!(sections, [(0, 0), (0, 1)]);
    for booking in bookings {
        let needs = |train: &Train| train.is_bound() && train.still_needs(&booking);
        while needs(&world.dispatcher.trains[&1]) {
            world.run(1, &Player::default());
            assert!(world.now < 600.0);
        }
        let late = world.now - booking.until;
        assert!(late.abs() < 12.0, "{late} {booking:?}");
    }
}

#[test]
fn a_train_in_front_of_the_players_goes_first_whatever_its_class() {
    // On ribbon 3 before the far points, with the player's train behind it.
    let mut world = World::new(loop_line());
    let mut leaving = service(vec![call(4, 0.0, 900.0)], 3);
    leaving.start = 5.0;
    world.add(3, 700.0, true, leaving);
    world.run(1, &player(400.0, 0.0, 0));
    assert!(world.dispatcher.goes_first(FAR));
    world.run(200, &player(400.0, 0.0, 0));
    assert_eq!(world.front(0).0, 4);
}

#[test]
fn the_players_train_is_told_when_it_gets_to_its_calls() {
    let (graph, track) = loop_line();
    let player = player(100.0, 0.0, 3);
    let journey = player.journey.unwrap();
    let arrivals = journey.arrivals(50.0, &player.way, &graph, &track);
    assert_eq!(arrivals.len(), 2);
    // It stands at the first already, and has the way to the second still to go.
    assert!((50.0..=54.0).contains(&arrivals[0]), "{arrivals:?}");
    assert!(arrivals[1] > arrivals[0] + 30.0, "{arrivals:?}");
    // From further off it takes longer, and without a way there is nothing to tell.
    let later = journey.arrivals(80.0, &player.way, &graph, &track);
    assert!((later[1] - arrivals[1] - 30.0).abs() < 0.01);
    assert!(journey.arrivals(50.0, &[], &graph, &track).is_empty());
}
