//! Hand-made timetables, run a second at a time.

use super::*;

mod order;

fn target(name: &str) -> Target {
    Target {
        name: name.into(),
        entity: name.into(),
        operation: "Default".into(),
        duration: 10,
        ..Target::default()
    }
}

/// Due so many seconds after the start.
fn timed(name: &str, due: f32) -> Target {
    Target {
        timetabled: true,
        due,
        ..target(name)
    }
}

fn instruction(kind: InstructionKind, event: &str, targets: Vec<Target>) -> Instruction {
    Instruction {
        kind,
        targets,
        text: LocalisedText::default(),
        success_text: LocalisedText::default(),
        failure_text: LocalisedText::default(),
        kept: [false; 3],
        success_event: event.into(),
        failure_event: "failed".into(),
        delay_seconds: 2,
        in_order: true,
        active: true,
        activation_level: 0,
        condition: String::new(),
        stops_train: false,
        arrive: 0,
        depart: 0,
        unloads: false,
    }
}

fn event(name: &str) -> Vec<Outcome> {
    vec![Outcome::Event(name.into())]
}

fn text(words: &str) -> LocalisedText {
    LocalisedText {
        texts: vec![("English".into(), words.into())],
        ..LocalisedText::default()
    }
}

/// A train, and the timetable it follows.
struct Run {
    table: Timetable,
    now: f64,
    speed: f32,
    /// The marker it is on.
    on: &'static str,
    doors: Option<bool>,
    /// The targets of a coupling job that are as asked.
    coupled: &'static [&'static str],
    condition: i32,
    /// People are still getting off.
    emptying: bool,
    platform_time: Option<f64>,
    accuracy: Option<f32>,
    served: Vec<String>,
}

impl Run {
    fn new(instructions: &[Instruction], setting: Setting) -> Self {
        Self {
            table: Timetable::new(instructions, setting),
            now: 0.0,
            speed: 10.0,
            on: "",
            doors: Some(false),
            coupled: &[],
            condition: 1,
            emptying: false,
            platform_time: None,
            accuracy: None,
            served: Vec::new(),
        }
    }

    /// Drives at a speed on a marker for so many seconds.
    fn drive(&mut self, on: &'static str, speed: f32, seconds: u32) -> Vec<Outcome> {
        (self.on, self.speed) = (on, speed);
        let mut outcomes = Vec::new();
        for _ in 0..seconds {
            self.now += 1.0;
            let see = Observation {
                speed: self.speed,
                now: self.now,
                on: &|name| name == self.on,
                emptying: self.emptying,
                platform_time: self.platform_time,
                doors_open: self.doors,
                coupled: &|target, _| {
                    if self.coupled.contains(&target.entity.as_str()) {
                        Progress::Done
                    } else {
                        Progress::NotYet
                    }
                },
                condition: &|_| self.condition,
                accuracy: &|_| self.accuracy,
                carriages: (3, 4),
                transferring: &|_| self.served.clone(),
            };
            outcomes.extend(self.table.update(1.0, &see));
        }
        outcomes
    }
}

fn run(kind: InstructionKind, target: Target) -> Run {
    Run::new(
        &[instruction(kind, "done", vec![target])],
        Setting::default(),
    )
}

fn career() -> Setting {
    Setting {
        career: true,
        ..Setting::default()
    }
}

#[test]
fn a_trigger_waits_and_a_waypoint_does_not() {
    let trigger = InstructionKind::Trigger { start_time: 0.0 };
    let waypoint = Target {
        waypoint: true,
        ..target("A")
    };
    let mut run = Run::new(
        &[
            instruction(trigger, "go", Vec::new()),
            instruction(
                InstructionKind::StopAt,
                "stopped",
                vec![waypoint, target("B")],
            ),
        ],
        Setting::default(),
    );
    assert_eq!(run.table.next(), Some((1, 0)));
    assert!(run.drive("", 10.0, 2).is_empty());
    assert_eq!(run.drive("", 10.0, 1), event("go"));
    // The player need not go through A.
    assert!(run.drive("", 10.0, 1).is_empty());
    let results: Vec<_> = run.table.progress().map(|(_, r)| r.to_vec()).collect();
    assert_eq!(results, [vec![], vec![Some(true), None]]);
    assert_eq!(
        run.table
            .objective_at(run.table.next().unwrap(), None)
            .unwrap()
            .place,
        "B"
    );
}

#[test]
fn standing_at_a_stop_takes_twenty_seconds() {
    let mut run = run(InstructionKind::StopAt, target("A"));
    assert!(run.drive("A", 5.0, 3).is_empty());
    assert_eq!(run.table.current().unwrap().2, Stage::Arrived);
    assert!(run.drive("A", 0.0, 20).is_empty());
    assert_eq!(run.table.current().unwrap().2, Stage::Loading);
    assert_eq!(run.drive("A", 0.0, 1), event("done"));
    assert_eq!(run.table.next(), None);
}

#[test]
fn a_stop_at_speed_is_done_in_passing() {
    let passing = |min_speed| {
        let target = Target {
            min_speed,
            ..target("A")
        };
        run(InstructionKind::StopAt, target)
    };
    // 1 is any speed, more is miles an hour: 10 m/s is 22 mph.
    assert_eq!(passing(1).drive("A", 0.5, 1), event("done"));
    assert_eq!(passing(20).drive("A", 10.0, 1), event("done"));
    let mut slow = passing(30);
    assert!(slow.drive("A", 10.0, 1).is_empty());
    assert_eq!(slow.drive("", 10.0, 1).last(), event("failed").last());
}

#[test]
fn leaving_too_soon_fails_the_stop() {
    let missed = Outcome::Score(Task::MissedStop { place: "A".into() });
    let early = Outcome::Score(Task::LeftEarly { place: "A".into() });
    let failed = Outcome::Event("failed".into());
    for kind in [InstructionKind::StopAt, InstructionKind::PickUpPassengers] {
        // Elsewhere before it gets there is no failure.
        let mut run = run(kind, target("A"));
        assert!(run.drive("", 10.0, 1).is_empty());
        assert!(run.drive("A", 10.0, 1).is_empty());
        assert_eq!(run.drive("", 10.0, 1), [missed.clone(), failed.clone()]);
        assert_eq!(run.table.progress().next().unwrap().1, [Some(false)]);
    }
    let mut stop = run(InstructionKind::PickUpPassengers, target("A"));
    stop.doors = Some(true);
    assert!(stop.drive("A", 0.0, 5).is_empty());
    assert_eq!(stop.drive("", 3.0, 1), [early.clone(), failed.clone()]);
    let mut stand = run(InstructionKind::StopAt, target("A"));
    assert!(stand.drive("A", 0.0, 5).is_empty());
    assert_eq!(stand.drive("A", 3.0, 1), [early, failed]);
}

#[test]
fn a_late_stop_fails_unless_it_is_scored() {
    let arrive_at = |second: u32, setting| {
        let stop = instruction(InstructionKind::StopAt, "done", vec![timed("A", 90.0)]);
        let mut run = Run::new(&[stop], setting);
        run.drive("", 10.0, second - 1);
        run.drive("A", 0.0, 21)
    };
    // Due in the second minute: in time until 120.
    assert_eq!(
        arrive_at(120, Setting::default()).last(),
        event("done").last()
    );
    assert_eq!(
        arrive_at(121, Setting::default()).last(),
        event("failed").last()
    );
    let scored = Task::Stop {
        place: "A".into(),
        // Standing takes 20 s, so it was due 20 s before.
        times: Some((121.0, 70.0)),
        carriages: None,
        accuracy: None,
    };
    let done = Outcome::Event("done".into());
    assert_eq!(arrive_at(121, career()), [Outcome::Score(scored), done]);
}

#[test]
fn stopping_points_are_scored_for_accuracy() {
    let mut run = run(InstructionKind::StopAt, target("A"));
    run.accuracy = Some(2.5);
    let outcomes = run.drive("A", 0.0, 21);
    let Outcome::Score(Task::Stop {
        times, accuracy, ..
    }) = &outcomes[0]
    else {
        panic!("{outcomes:?}")
    };
    assert_eq!((*times, *accuracy), (None, Some(2.5)));
}

#[test]
fn passengers_load_once_a_door_opens() {
    let mut run = run(InstructionKind::PickUpPassengers, target("A"));
    // Standing with the doors shut for a long time does not load.
    assert!(run.drive("A", 0.0, 100).is_empty());
    assert_eq!(run.table.current().unwrap().2, Stage::Stopped);
    run.doors = Some(true);
    // The game shuts the doors itself after 30 s.
    assert!(run.drive("A", 0.0, 29).is_empty());
    let done = Outcome::Event("done".into());
    let seated = Outcome::Seated(true);
    assert_eq!(run.drive("A", 0.0, 1), [Outcome::ShutDoors, seated, done]);
}

#[test]
fn loading_waits_until_everyone_is_off() {
    let mut stop = instruction(InstructionKind::PickUpPassengers, "done", vec![target("A")]);
    stop.unloads = true;
    let mut run = Run::new(&[stop], Setting::default());
    run.doors = Some(true);
    run.emptying = true;
    assert!(run.drive("A", 0.0, 100).is_empty());
    assert_eq!(run.table.current().unwrap().2, Stage::Loading);
    run.emptying = false;
    assert!(run.drive("A", 0.0, 29).is_empty());
    // The train is empty afterwards.
    let done = Outcome::Event("done".into());
    let seated = Outcome::Seated(false);
    assert_eq!(run.drive("A", 0.0, 1), [Outcome::ShutDoors, seated, done]);
}

#[test]
fn a_timetabled_stop_loads_until_shortly_before_it_leaves() {
    let time = |timetabled, due, platform_time| {
        let stop = Target {
            timetabled,
            due,
            ..target("A")
        };
        let stop = instruction(InstructionKind::PickUpPassengers, "", vec![stop]);
        let mut run = Run::new(&[stop], Setting::default());
        run.doors = Some(true);
        run.platform_time = platform_time;
        let shuts = |_: &u32| run.drive("A", 0.0, 1).contains(&Outcome::ShutDoors);
        (1..200).find(shuts)
    };
    // Loading begins in the first second.
    assert_eq!(time(true, 101.0, None), Some(95));
    assert_eq!(time(true, 20.0, None), Some(30));
    // Without a time to keep to, the platform's own counts.
    assert_eq!(time(false, 101.0, None), Some(30));
    assert_eq!(time(false, 101.0, Some(50.0)), Some(50));
}

#[test]
fn a_train_with_no_doors_loads_once_it_stops() {
    let mut run = run(InstructionKind::PickUpPassengers, target("A"));
    run.doors = None;
    let outcomes = run.drive("A", 0.0, 35);
    assert_eq!(outcomes.last(), event("done").last());
}

#[test]
fn loading_takes_the_duration_only_over_35_seconds() {
    let time = |duration, wait| {
        let stop = Target {
            duration,
            ..target("A")
        };
        let stop = instruction(InstructionKind::PickUpPassengers, "", vec![stop]);
        let marker = Marker {
            wait,
            plain_length: None,
        };
        let setting = Setting {
            markers: HashMap::from([("A".to_owned(), marker)]),
            ..Setting::default()
        };
        Timetable::new(&[stop], setting).loading_time()
    };
    assert_eq!(
        [0, 20, 35, 90].map(|d| time(d, 0)),
        [35.0, 35.0, 35.0, 90.0]
    );
    // Else the marker's own time, if it has one.
    assert_eq!([0, 20, 90].map(|d| time(d, 50)), [50.0, 50.0, 90.0]);
}

#[test]
fn a_plain_marker_takes_the_time_to_walk_its_length() {
    let marker = Marker {
        wait: 5,
        plain_length: Some(179.0),
    };
    let setting = Setting {
        markers: HashMap::from([("A".to_owned(), marker)]),
        ..Setting::default()
    };
    let table = Timetable::new(&[], setting);
    assert_eq!(table.standing_time(&target("A")), 25.0);
    assert_eq!(table.standing_time(&target("B")), 20.0);
    let set = Target {
        duration_set: true,
        ..target("B")
    };
    assert_eq!(table.standing_time(&set), 10.0);
}

#[test]
fn a_condition_holds_a_stop_or_fails_it() {
    let mut stop = instruction(InstructionKind::PickUpPassengers, "done", vec![target("A")]);
    stop.condition = "ready".into();
    for (result, expected) in [(1, "done"), (2, "failed")] {
        let mut run = Run::new(std::slice::from_ref(&stop), Setting::default());
        run.doors = Some(true);
        run.condition = 0;
        assert_eq!(run.drive("A", 0.0, 100), [Outcome::ShutDoors]);
        run.condition = result;
        let mut wanted = event(expected);
        if expected == "done" {
            wanted.insert(0, Outcome::Seated(true));
        }
        assert_eq!(run.drive("A", 0.0, 1), wanted);
    }
}

#[test]
fn freight_is_done_when_no_vehicle_is_served() {
    let mut run = run(InstructionKind::PickUpFuelOrFreight, target("A"));
    assert!(run.drive("A", 0.0, 50).is_empty());
    assert_eq!(run.table.current().unwrap().2, Stage::Stopped);
    run.served = vec!["1001".into()];
    assert!(run.drive("A", 0.0, 50).is_empty());
    assert_eq!(run.table.current().unwrap().2, Stage::Loading);
    run.served = vec!["1001".into(), "1002".into()];
    assert!(run.drive("A", 0.0, 50).is_empty());
    run.served.clear();
    assert_eq!(run.drive("A", 0.0, 1), event("done"));
}

#[test]
fn leaving_with_half_the_freight_succeeds() {
    let mut run = run(InstructionKind::PickUpFuelOrFreight, target("A"));
    run.served = vec!["1001".into()];
    assert!(run.drive("A", 0.0, 5).is_empty());
    let early = Outcome::Score(Task::LeftEarly { place: "A".into() });
    let done = Outcome::Event("done".into());
    assert_eq!(run.drive("", 1.0, 1), [early, done]);
}

#[test]
fn a_vehicle_counts_once_for_all_places_of_an_instruction() {
    let targets = vec![target("A"), target("B")];
    let kind = InstructionKind::PickUpFuelOrFreight;
    let mut run = Run::new(&[instruction(kind, "done", targets)], Setting::default());
    run.served = vec!["1001".into()];
    run.drive("A", 0.0, 5);
    run.served.clear();
    run.drive("A", 0.0, 1);
    assert_eq!(run.table.next(), Some((0, 1)));
    // The same wagon again does not begin the work at B; another does.
    run.served = vec!["1001".into()];
    run.drive("B", 0.0, 5);
    assert_eq!(run.table.current().unwrap().2, Stage::Stopped);
    run.served.push("1002".into());
    run.drive("B", 0.0, 1);
    assert_eq!(run.table.current().unwrap().2, Stage::Loading);
}

#[test]
fn coupling_jobs_need_the_vehicles_where_they_belong() {
    let targets = vec![target("A"), target("B")];
    let mut job = instruction(InstructionKind::ConsistOperations, "done", targets);
    let mut run = Run::new(std::slice::from_ref(&job), Setting::default());
    // Standing there is not enough, and B has to wait for A.
    assert!(run.drive("A", 0.0, 2).is_empty());
    run.coupled = &["B"];
    assert!(run.drive("B", 0.0, 2).is_empty());
    assert!(run.table.is_pending((0, 1)));
    // They have to stay so for over a second.
    run.coupled = &["A"];
    run.drive("A", 0.0, 1);
    assert!(run.table.is_pending((0, 0)));
    run.drive("A", 0.0, 1);
    assert!(!run.table.is_pending((0, 0)));
    run.coupled = &["B"];
    assert_eq!(run.drive("B", 0.0, 2), event("done"));
    // In any order.
    job.in_order = false;
    let mut run = Run::new(&[job], Setting::default());
    run.coupled = &["B"];
    assert!(run.drive("B", 0.0, 2).is_empty());
    assert!(!run.table.is_pending((0, 1)));
    assert_eq!(run.table.next(), Some((0, 0)));
    run.coupled = &["A"];
    assert_eq!(run.drive("A", 0.0, 2), event("done"));
}
