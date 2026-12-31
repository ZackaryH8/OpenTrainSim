use super::*;
use crate::ground::tests::line;
use crate::person::Clip;

const NOON: Conditions = Conditions {
    appear: true,
    detail: 2,
    season: 1,
    raining: false,
    time: 43_200.0,
};

fn someone(walk_speed: f32) -> Character {
    Character {
        share: 50.0,
        walk_speed,
        seasons: [true; 4],
        in_dry: true,
        in_rain: true,
        waits: vec![4.0, 6.0],
    }
}

/// 100 m going north, 6 m across.
fn setup() -> Setup {
    let row = PointRow {
        spacing: 20.0,
        offset: -2.0,
    };
    Setup {
        ground: Ground::new(line(100), 6.0, &[], Vec::new()),
        width: 6.0,
        characters: vec![someone(1.5), someone(1.0)],
        density: vec![DensityBand {
            from: 0.0,
            percent: 20.0,
        }],
        entrances: row,
        waiting: PointRow {
            spacing: 3.0,
            offset: -2.0,
        },
        exits: row,
        ..Setup::default()
    }
}

/// The doors of a train on the right, whose side is 3.2 m from the line.
fn doors(count: usize) -> Vec<Door> {
    (0..count)
        .map(|index| Door {
            at: Vec2::new(3.2, 15.0 + 10.0 * index as f32),
            out: -Vec2::X,
            wait: 3.0,
        })
        .collect()
}

/// Runs it at 30 frames per second. Returns when loading ended on the right.
fn run(platform: &mut Platform, seconds: f32, now: &Conditions) -> Option<f32> {
    let frames = (seconds * 30.0) as usize;
    let mut ended = None;
    for frame in 0..frames {
        if platform.update(1.0 / 30.0, now)[1] {
            ended = Some(frame as f32 / 30.0);
        }
    }
    ended
}

#[test]
fn a_platform_fills_one_by_one() {
    let mut platform = Platform::new(setup(), 1);
    run(&mut platform, 1.0, &NOON);
    assert_eq!(platform.people().len(), 1);
    run(&mut platform, 20.0, &NOON);
    assert_eq!(platform.people().len(), 3);
    run(&mut platform, 300.0, &NOON);
    assert_eq!(platform.people().len(), 20);
    let waits = |person: &&Person| person.state == State::Waiting;
    assert!(platform.people().iter().filter(waits).count() >= 18);
    for person in platform.people() {
        assert!(platform.ground().holds(person.place()), "{person:?}");
        assert_eq!(person.opacity, 1.0);
        if person.state == State::Waiting {
            assert_eq!(person.speed(), 0.0);
            assert!(matches!(person.playing.clip, Clip::Wait(_)));
        }
    }
    platform.empty();
    assert!(platform.people().is_empty());
}

#[test]
fn people_are_dressed_differently() {
    let mut platform = Platform::new(setup(), 1);
    run(&mut platform, 320.0, &NOON);
    let mut colours: Vec<_> = platform.people().iter().map(|p| p.palettes).collect();
    colours.sort_unstable();
    colours.dedup();
    assert!(colours.len() > 15, "{colours:?}");
}

#[test]
fn the_options_say_how_many() {
    for (detail, many) in [(0, 4), (1, 10), (2, 20)] {
        let now = Conditions { detail, ..NOON };
        let mut platform = Platform::new(setup(), 2);
        run(&mut platform, 260.0, &now);
        assert_eq!(platform.people().len(), many);
        // Those who are there stay.
        let off = Conditions {
            appear: false,
            ..now
        };
        run(&mut platform, 60.0, &off);
        assert_eq!(platform.people().len(), many);
    }
    let mut platform = Platform::new(setup(), 2);
    let off = Conditions {
        appear: false,
        ..NOON
    };
    run(&mut platform, 60.0, &off);
    assert!(platform.people().is_empty());
}

#[test]
fn the_time_of_day_says_how_full() {
    let mut setup = setup();
    setup.density = [(0.0, 0.0), (40_000.0, 5.0), (50_000.0, 80.0)]
        .map(|(from, percent)| DensityBand { from, percent })
        .to_vec();
    let mut platform = Platform::new(setup.clone(), 3);
    run(&mut platform, 200.0, &NOON);
    assert_eq!(platform.people().len(), 5);
    let night = Conditions { time: 60.0, ..NOON };
    let mut platform = Platform::new(setup, 3);
    run(&mut platform, 50.0, &night);
    assert!(platform.people().is_empty());
}

#[test]
fn those_who_wait_get_on() {
    let mut platform = Platform::new(setup(), 4);
    run(&mut platform, 250.0, &NOON);
    // Nobody new, so that only those who were there count.
    let still = Conditions {
        appear: false,
        ..NOON
    };
    platform.begin_loading(1, doors(6), 60.0, &still);
    assert!(platform.is_loading(1));
    let ended = run(&mut platform, 70.0, &still).unwrap();
    // 12 get off by 6 doors, which takes two seconds and a little.
    assert!((62.0..62.4).contains(&ended), "{ended}");
    assert!(!platform.is_loading(1));
    assert!(platform.people().len() <= 1, "{:?}", platform.people());
}

#[test]
fn nobody_gets_on_before_all_are_off() {
    let mut platform = Platform::new(setup(), 5);
    run(&mut platform, 250.0, &NOON);
    platform.begin_loading(1, doors(3), 0.0, &NOON);
    // 6 by 3 doors: three after a second, and three after two.
    run(&mut platform, 1.1, &NOON);
    assert!(platform.is_emptying(1));
    let count = |platform: &Platform, wanted: fn(&State) -> bool| {
        let people = platform.people().iter();
        people.filter(|person| wanted(&person.state)).count()
    };
    let leaving = |state: &State| *state == State::Leaving;
    let boarding = |state: &State| matches!(state, State::Boarding(_));
    assert_eq!(count(&platform, leaving), 3);
    assert_eq!(count(&platform, boarding), 0);
    run(&mut platform, 1.1, &NOON);
    assert!(!platform.is_emptying(1));
    assert_eq!(count(&platform, leaving), 6);
    // They go to an exit and are gone. Loading lasts 30 s where nothing says.
    let ended = run(&mut platform, 90.0, &NOON).unwrap();
    assert!((29.5..30.5).contains(&ended), "{ended}");
    assert_eq!(count(&platform, leaving), 0);
}

#[test]
fn a_second_train_does_not_begin_again() {
    let mut platform = Platform::new(setup(), 6);
    platform.begin_loading(1, Vec::new(), 5.0, &NOON);
    platform.begin_loading(1, doors(2), 50.0, &NOON);
    assert!(run(&mut platform, 6.0, &NOON).is_some());
    platform.begin_loading(0, doors(2), 50.0, &NOON);
    platform.end_loading(0);
    assert!(!platform.is_loading(0));
    // A side there is not.
    platform.begin_loading(7, doors(2), 50.0, &NOON);
    assert!(!platform.is_loading(7));
}

#[test]
fn characters_keep_to_their_season_and_weather() {
    let mut setup = setup();
    setup.characters[0].in_rain = false;
    setup.characters[1].seasons[1] = false;
    let kinds = |now: &Conditions| {
        let mut platform = Platform::new(setup.clone(), 7);
        run(&mut platform, 100.0, now);
        let people = platform.people().iter();
        let mut kinds: Vec<_> = people.map(|person| person.character).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    };
    assert_eq!(kinds(&NOON), [0]);
    let raining = true;
    assert_eq!(
        kinds(&Conditions {
            season: 3,
            raining,
            ..NOON
        }),
        [1]
    );
    // Nobody fits: the first.
    assert_eq!(kinds(&Conditions { raining, ..NOON }), [0]);
}

#[test]
fn gates_come_before_the_rows() {
    let mut setup = setup();
    setup.ways_in = vec![Vec2::new(1.0, 50.0)];
    let mut platform = Platform::new(setup, 8);
    platform.update(0.01, &NOON);
    let place = platform.people()[0].place();
    assert!(place.distance(Vec2::new(1.0, 50.0)) < 0.1);
}

#[test]
fn a_platform_without_anything_stays_empty() {
    let mut platform = Platform::new(Setup::default(), 9);
    platform.begin_loading(0, doors(4), 3.0, &NOON);
    run(&mut platform, 20.0, &NOON);
    assert!(platform.people().is_empty());
}
