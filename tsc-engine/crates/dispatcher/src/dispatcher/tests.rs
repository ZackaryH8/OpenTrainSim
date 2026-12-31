use super::*;
use crate::holds::tests::{call, line, loop_line};
use crate::{Call, Job, Performance};
use world::Guid;

const LENGTH: f32 = 100.0;

fn service(calls: Vec<Call>, class: i32) -> Service {
    Service {
        calls,
        start: 0.0,
        start_speed: 0.0,
        class,
        electric: false,
        performance: Performance {
            acceleration: 0.5,
            deceleration: 0.5,
            top_speed: 40.0,
        },
    }
}

/// Trains on some track, moved as the viewer does it.
struct World {
    graph: TrackGraph,
    dispatcher: Dispatcher,
    /// Their fronts.
    trains: Vec<TrackFollower>,
    now: f64,
    /// One of them is to run into another, to couple.
    coupling: bool,
}

impl World {
    fn new((graph, track): (TrackGraph, Track)) -> Self {
        Self {
            graph,
            dispatcher: Dispatcher::new(track),
            trains: Vec::new(),
            now: 0.0,
            coupling: false,
        }
    }

    fn add(&mut self, ribbon: u64, at: f32, forward: bool, service: Service) {
        self.trains.push(TrackFollower {
            ribbon: Guid([ribbon, 0]),
            at,
            forward,
        });
        self.dispatcher.add(self.trains.len(), service);
    }

    /// Vehicles nobody drives.
    fn stand(&mut self, ribbon: u64, at: f32) {
        self.trains.push(TrackFollower {
            ribbon: Guid([ribbon, 0]),
            at,
            forward: true,
        });
    }

    fn seen(&self) -> Vec<Seen> {
        let seen = self.trains.iter().zip(1..).map(|(&front, number)| {
            let mut back = front;
            back.advance(&self.graph, -LENGTH);
            let mut under = vec![(front.ribbon, front.at.min(back.at), front.at.max(back.at))];
            if back.ribbon != front.ribbon {
                let rest = |place: TrackFollower, ahead: bool| {
                    if place.forward == ahead {
                        (place.ribbon, place.at, 1000.0)
                    } else {
                        (place.ribbon, 0.0, place.at)
                    }
                };
                under = vec![rest(front, false), rest(back, true)];
            }
            back.turn_round();
            Seen {
                number,
                ends: [front, back],
                length: LENGTH,
                under,
                vehicles: vec![format!("car {number}")],
            }
        });
        seen.collect()
    }

    /// Runs for so many seconds. The trains never stand on the same track.
    fn run(&mut self, seconds: usize, player: &Player) {
        for _ in 0..seconds {
            let seen = self.seen();
            for (index, one) in seen.iter().enumerate() {
                let own = Holds::under(&self.graph, &one.under);
                for other in &seen[index + 1..] {
                    let theirs = Holds::under(&self.graph, &other.under);
                    let apart = self.coupling || !own.clashes(&theirs);
                    assert!(apart, "{one:?} {other:?} at {}", self.now);
                }
            }
            let points = self.dispatcher.plan(self.now, &self.graph, &seen, player);
            for (junction, states) in points {
                self.graph.set_state(junction, states[0]);
            }
            for _ in 0..10 {
                self.now += 0.1;
                for (index, place) in self.seen().iter().enumerate() {
                    let motion = self.dispatcher.drive(index + 1, self.now, 0.1, place.ends);
                    let left = self.trains[index].advance(&self.graph, motion.metres);
                    assert_eq!(left, 0.0);
                }
            }
        }
    }

    fn front(&self, train: usize) -> (u64, i32) {
        let front = self.trains[train];
        (front.ribbon.0[0], front.at.round() as i32)
    }
}

#[test]
fn a_train_makes_its_calls_and_stays_at_the_last() {
    let mut world = World::new(line());
    let mut first = call(2, 0.0, 500.0);
    first.earliest = 400.0;
    world.add(1, 200.0, true, service(vec![first, call(4, 0.0, 700.0)], 3));
    world.run(300, &Player::default());
    assert_eq!(world.front(0), (2, 500));
    assert_eq!(
        world.dispatcher.state(1),
        Some(State::Standing { until: 400.0 })
    );
    world.run(500, &Player::default());
    assert_eq!(world.front(0), (4, 700));
    assert_eq!(world.dispatcher.state(1), Some(State::Finished));
}

#[test]
fn a_last_call_passed_at_speed_is_come_to_at_that_speed() {
    let mut world = World::new(line());
    let mut last = call(4, 0.0, 700.0);
    last.speed = 10.0;
    world.add(1, 200.0, true, service(vec![last], 3));
    let mut before = 0.0;
    while world.dispatcher.state(1) != Some(State::Finished) {
        before = world.front(0).1 as f32 + 1000.0 * (world.front(0).0 - 1) as f32;
        world.run(1, &Player::default());
        assert!(world.now < 600.0);
    }
    assert_eq!(world.front(0), (4, 700));
    // Ten metres a second to the very end, not braked to a stop.
    assert!(3700.0 - before <= 10.0 && 3700.0 - before > 4.0, "{before}");
}

#[test]
fn a_train_follows_another_signal_to_signal() {
    let mut world = World::new(line());
    world.add(2, 200.0, true, service(vec![call(3, 0.0, 500.0)], 3));
    world.add(1, 200.0, true, service(vec![call(4, 0.0, 700.0)], 2));
    world.run(400, &Player::default());
    // The first stands in the block from signal 2 to signal 3.
    assert_eq!(world.front(0), (3, 500));
    assert_eq!(world.front(1), (2, 890));
}

#[test]
fn trains_that_meet_on_a_single_line_pass_at_the_loop() {
    let mut world = World::new(loop_line());
    let up = vec![call(2, 0.0, 800.0), call(4, 0.0, 800.0)];
    let down = vec![call(3, 200.0, 1000.0), call(1, 200.0, 1000.0)];
    world.add(1, 300.0, true, service(up, 3));
    world.add(4, 700.0, false, service(down, 3));
    world.run(900, &Player::default());
    assert_eq!(world.front(0), (4, 800));
    assert_eq!(world.front(1), (1, 200));
}

#[test]
fn a_train_turns_round_behind_the_points() {
    let mut world = World::new(loop_line());
    let mut back = call(3, 100.0, 900.0);
    back.reversing = true;
    world.add(2, 500.0, true, service(vec![back], 1));
    // The other way round the loop is one way up.
    let mut network = world.dispatcher.track.clone();
    network.lines.get_mut(&Guid([1, 0])).unwrap().passenger = false;
    world.dispatcher.track = network;
    world.dispatcher.trains.get_mut(&1).unwrap().service.class = 3;
    world.run(1, &Player::default());
    // It turns at the far end of ribbon 4, until it has done so.
    assert_eq!(
        world.dispatcher.turns(),
        [Leg {
            ribbon: Guid([4, 0]),
            forward: true
        }]
    );
    world.run(600, &Player::default());
    assert_eq!(world.dispatcher.turns(), []);
    // It goes back rear first: its front is behind by its length.
    assert_eq!(world.front(0), (3, 200));
    assert!(!world.dispatcher.front_leads(1));
}

#[test]
fn no_train_goes_onto_what_the_player_needs() {
    let mut world = World::new(line());
    world.add(1, 200.0, true, service(vec![call(4, 0.0, 700.0)], 3));
    let player = Player {
        ahead: vec![(Guid([3, 0]), 100.0, 300.0)],
        ..Player::default()
    };
    world.run(300, &player);
    assert_eq!(world.front(0), (2, 890));
    world.run(300, &Player::default());
    assert_eq!(world.front(0), (4, 700));
}

#[test]
fn a_train_goes_into_its_portal_at_speed() {
    let mut world = World::new(line());
    let portal = Call {
        portal: true,
        speed: 17.9,
        ..call(3, 500.0, 500.0)
    };
    world.add(1, 200.0, true, service(vec![portal], 3));
    let mut fastest: f32 = 0.0;
    for _ in 0..400 {
        world.run(1, &Player::default());
        fastest = fastest.max(world.dispatcher.trains[&1].speed);
    }
    assert_eq!(world.dispatcher.state(1), Some(State::Gone));
    assert!(fastest > 15.0);
}

#[test]
fn a_train_goes_up_to_what_it_is_to_pick_up() {
    for job in [false, true] {
        let mut world = World::new(line());
        let mut stop = call(3, 0.0, 500.0);
        stop.job = job.then(|| Job {
            drop: false,
            vehicles: vec!["car 2".into()],
        });
        world.add(1, 200.0, true, service(vec![stop], 3));
        world.stand(3, 550.0);
        world.coupling = true;
        world.run(400, &Player::default());
        if job {
            assert_eq!(world.front(0), (3, 500));
            assert!(world.dispatcher.take_job(1).is_some_and(|job| !job.drop));
            assert_eq!(world.dispatcher.take_job(1), None);
        } else {
            assert_eq!(world.front(0), (2, 890));
        }
    }
}

#[test]
fn a_train_goes_up_to_pick_up_the_players() {
    for job in [false, true] {
        let mut world = World::new(line());
        let mut stop = call(3, 0.0, 500.0);
        stop.job = job.then(|| Job {
            drop: false,
            vehicles: vec!["car 2".into()],
        });
        world.add(1, 200.0, true, service(vec![stop], 3));
        let player = Player {
            under: vec![(Guid([3, 0]), 450.0, 550.0)],
            vehicles: vec!["car 2".into()],
            ..Player::default()
        };
        world.run(400, &player);
        let front = if job { (3, 500) } else { (2, 890) };
        assert_eq!(world.front(0), front);
    }
}

#[test]
fn a_train_made_up_anew_finds_its_way_again() {
    let mut world = World::new(line());
    let mut drop = call(2, 0.0, 500.0);
    drop.job = Some(Job {
        drop: true,
        vehicles: vec!["a".into()],
    });
    world.add(1, 200.0, true, service(vec![drop, call(4, 0.0, 700.0)], 3));
    world.run(250, &Player::default());
    assert!(world.dispatcher.take_job(1).is_some());
    let performance = service(Vec::new(), 3).performance;
    world.dispatcher.remade(1, performance, false);
    world.run(400, &Player::default());
    assert_eq!(world.front(0), (4, 700));
}

#[test]
fn a_driver_with_nothing_to_do_stays_put_and_is_kept_in_a_saved_game() {
    let mut world = World::new(line());
    world.stand(1, 500.0);
    world.dispatcher.man(1);
    world.run(60, &Player::default());
    assert_eq!(world.front(0), (1, 500));
    assert_eq!(world.dispatcher.state(1), Some(State::Finished));
    let progress = world.dispatcher.progress(1).unwrap();
    let mut loaded = World::new(line());
    loaded.dispatcher.restore(1, progress);
    assert_eq!(loaded.dispatcher.state(1), Some(State::Finished));
}

mod rights;
