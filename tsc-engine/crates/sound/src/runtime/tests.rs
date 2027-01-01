//! Tests of the sound runtime: triggers, loops, volumes, groups, ambients and panning.

use super::*;
use crate::Curve;
use crate::proxy::{Chain, Group, Loop, Modifier, Oneshot, PlayState};

struct Mem;
impl SampleSource for Mem {
    fn load(&self, _path: &str) -> Option<Arc<Sample>> {
        Some(Arc::new(Sample {
            rate: 1000,
            channels: 1,
            data: vec![16384; 1000],
            loop_points: None,
        }))
    }
}

fn sound(looped: bool) -> Sound {
    Sound {
        name: "s".into(),
        kind: SoundKind::Single,
        looped,
        priority: 50,
        volume: 1.0,
        volume_variation: 0.0,
        pitch: 1.0,
        pitch_variation: 0.0,
        start_distance: 50.0,
        end_distance: f32::MAX,
        group: None,
        samples: vec![(1.0, "a.dav".into())],
    }
}

fn control() -> ProxyControl {
    ProxyControl {
        class: "cGenericAudioControl".into(),
        revision: Revision::Version2,
        activation_distance: 100.0,
        chuff_spacing: None,
        sounds: vec![sound(true), sound(false)],
        curves: vec![Curve {
            name: "c".into(),
            points: vec![(0.0, 0.0), (1.0, 1.0)],
        }],
        chains: vec![Chain {
            name: "c".into(),
            modifiers: vec![Modifier {
                kind: ModifierKind::Volume,
                controller: "Vol".into(),
                global: false,
                curve: Some(0),
            }],
        }],
        groups: vec![Group {
            name: "g".into(),
            max_instances: 1,
            action: GroupAction::StopOldest,
        }],
        loops: vec![],
        oneshots: vec![],
        ambient_loops: vec![],
        ambient_oneshots: vec![],
    }
}

fn shot(trigger: Trigger, value: f32) -> Oneshot {
    Oneshot {
        name: "o".into(),
        play_state: PlayState::BOTH,
        sound: Some(1),
        chain: None,
        controller: "X".into(),
        trigger,
        value,
        gate_time: 0.0,
        group: None,
    }
}

fn system(c: ProxyControl) -> (SoundSystem, ProxyId) {
    let mut s = SoundSystem::new(Config::default(), Box::new(Mem));
    let id = s.add_proxy(Arc::new(c), SourceState::default());
    (s, id)
}

/// Steps `X` to each value and counts the sounds started at each step.
fn fires(trigger: Trigger, v: f32, path: &[f32]) -> Vec<usize> {
    let mut c = control();
    c.oneshots.push(shot(trigger, v));
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", path[0]);
    s.update(0.01);
    let mut out = Vec::new();
    for x in &path[1..] {
        let before = s.stats().instances;
        s.set_controller(id, "X", *x);
        s.update(0.01);
        out.push(s.stats().instances - before);
    }
    out
}

#[test]
fn oneshot_past_a_value() {
    assert_eq!(
        fires(Trigger::ValueIncreasePast, 1.0, &[0.0, 0.5, 1.0, 2.0]),
        [0, 1, 0]
    );
    assert_eq!(
        fires(Trigger::ValueDecreasePast, 1.0, &[2.0, 1.5, 1.0, 0.0]),
        [0, 1, 0]
    );
    assert_eq!(
        fires(Trigger::ValueMovesPast, 1.0, &[0.0, 2.0, 0.0]),
        [1, 1]
    );
}

#[test]
fn oneshot_every_multiple() {
    assert_eq!(
        fires(
            Trigger::EveryTriggerValueIncreasing,
            1.0,
            &[0.0, 0.5, 1.2, 1.5, 2.0]
        ),
        [0, 1, 0, 1]
    );
    assert_eq!(
        fires(
            Trigger::EveryTriggerValueMovingPast,
            1.0,
            &[0.0, 1.5, 2.0, 0.5]
        ),
        [1, 1, 1]
    );
    // The game's quirk, kept: going down from a value that is not a multiple skips the
    // nearest multiple below it (1.5 -> 0.5 passes 1.0 without a sound).
    assert_eq!(
        fires(Trigger::EveryTriggerValueDecreasing, 1.0, &[1.5, 0.5]),
        [0]
    );
}

#[test]
fn oneshot_changing_is_gated() {
    let mut c = control();
    let mut o = shot(Trigger::ValueIsChanging, 0.0);
    o.gate_time = 1.0;
    c.oneshots.push(o);
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.0);
    s.update(0.1);
    s.set_controller(id, "X", 1.0);
    s.update(0.1);
    assert_eq!(s.stats().instances, 1);
    s.set_controller(id, "X", 2.0);
    s.update(0.1);
    assert_eq!(s.stats().instances, 1, "inside the gate");
    s.set_controller(id, "X", 3.0);
    s.update(1.5);
    assert_eq!(s.stats().instances, 2);
}

#[test]
fn loop_in_range_starts_and_stops() {
    let mut c = control();
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::BOTH,
        sound: Some(0),
        chain: Some(0),
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.5,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0);
    s.set_controller(id, "X", 0.7);
    s.update(0.01);
    assert_eq!(s.stats().instances, 1);
    s.update(0.01);
    assert_eq!(s.stats().instances, 1, "keeps going");
    s.set_controller(id, "X", 1.5);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0);
}

#[test]
fn play_state_gates_and_cuts() {
    let mut c = control();
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::OUTSIDE_ONLY,
        sound: Some(0),
        chain: None,
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.0,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.5);
    s.update(0.01);
    assert_eq!(s.stats().instances, 1);
    s.set_in_cab(true);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0);
}

#[test]
fn modifier_chain_scales_volume() {
    let mut c = control();
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::BOTH,
        sound: Some(0),
        chain: Some(0),
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.0,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.5);
    s.set_controller_both(id, "Vol", 0.5);
    s.update(0.01);
    let g = s.instances[0].route.gains[0];
    // Source at the listener: full distance gain; volume 0.5; heard as from straight ahead.
    let expect = 0.5 * 0.595_66;
    assert!(
        (g[0] - expect).abs() < 1e-3 && (g[1] - expect).abs() < 1e-3,
        "{g:?}"
    );
}

#[test]
fn each_volume_factor_is_held_to_its_range_before_the_product() {
    let mut c = control();
    c.curves[0].points = vec![(0.0, 0.0), (1.0, 4.0)];
    c.chains[0].modifiers.push(Modifier {
        kind: ModifierKind::LinearVolume,
        controller: "Lin".into(),
        global: false,
        curve: None,
    });
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::BOTH,
        sound: Some(0),
        chain: Some(0),
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.0,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.5);
    // The curve gives 4, which counts as 1, not 4; and a linear 3 counts as 1 too.
    s.set_controller_both(id, "Vol", 1.0);
    s.set_controller_both(id, "Lin", 0.25);
    s.update(0.01);
    let quarter = s.instances[0].route.gains[0][0];
    s.set_controller_both(id, "Lin", 3.0);
    s.update(0.01);
    let full = s.instances[0].route.gains[0][0];
    assert!((quarter * 4.0 - full).abs() < 1e-3, "{quarter} {full}");
    assert!(full <= 0.595_66 + 1e-3, "{full}");
}

#[test]
fn groups_stop_the_oldest() {
    let mut c = control();
    c.sounds[1].group = Some(0);
    c.oneshots.push(shot(Trigger::ValueIsChanging, 0.0));
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.0);
    s.update(0.01);
    for k in 1..4 {
        s.set_controller(id, "X", k as f32);
        s.update(0.01);
        assert_eq!(s.stats().instances, 1);
    }
}

/// What a view change does: every sound of a vehicle goes at once.
#[test]
fn a_removed_proxy_does_not_click() {
    let mut c = control();
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::BOTH,
        sound: Some(0),
        chain: None,
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.0,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    s.set_controller(id, "X", 0.5);
    s.update(0.01);
    let mut before = vec![0.0; 960];
    s.render(&mut before);
    s.remove_proxy(id);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0);
    let mut after = vec![0.0; 960];
    s.render(&mut after);
    let mut last = before[958];
    assert!(last > 0.2);
    for frame in after.chunks(2) {
        assert!((frame[0] - last).abs() < 0.01, "{last} to {}", frame[0]);
        last = frame[0];
    }
    assert_eq!(last, 0.0);
}

#[test]
fn far_proxies_sleep() {
    let mut c = control();
    c.oneshots.push(shot(Trigger::ValueIsChanging, 0.0));
    let (mut s, id) = system(c);
    s.set_source(
        id,
        SourceState {
            position: [500.0, 0.0, 0.0],
            ..SourceState::default()
        },
    );
    s.set_controller_both(id, "X", 0.0);
    s.update(0.01);
    s.set_controller(id, "X", 1.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0);
    assert_eq!(s.stats().active_proxies, 0);
}

#[test]
fn random_numbers_follow_the_games_generator() {
    let mut s = SoundSystem::new(Config::default(), Box::new(Mem));
    // seed 0 -> 2531011 -> (seed >> 16) & 0x7fff = 38
    let r = s.random(0.0, 1.0);
    assert!((r - 38.0 * 0.000_030_518_51).abs() < 1e-9);
}

/// How loud a mono sound from a direction is in each ear.
fn ears(toward: [f32; 3]) -> [f32; 2] {
    decode(ambisonic(toward))
}

#[test]
fn panning_follows_openal_soft() {
    let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
    assert!(
        close(ears([1.0, 0.0, 0.0]), [0.0, 1.0]),
        "{:?}",
        ears([1.0, 0.0, 0.0])
    );
    assert!(close(ears([-1.0, 0.0, 0.0]), [1.0, 0.0]));
    assert!(close(ears([0.0, 0.0, 1.0]), [0.595_66, 0.595_66]));
    assert!(close(ears([0.0, 0.0, -1.0]), [0.404_34, 0.404_34]));
    // In front, the angle counts one and a half times: 30° as 45°, and from 60° on a full side.
    let at = |degrees: f32| {
        let (right, forward) = degrees.to_radians().sin_cos();
        ears([right, 0.0, forward])
    };
    assert!(close(at(30.0), [0.214_09, 0.921_20]), "{:?}", at(30.0));
    assert!(close(at(60.0), [0.0, 1.0]), "{:?}", at(60.0));
    assert!(close(at(135.0), [0.078_81, 0.785_91]), "{:?}", at(135.0));
}

#[test]
fn the_quietest_sound_loses_its_voice() {
    let mut s = SoundSystem::new(
        Config {
            max_voices: 1,
            ..Config::default()
        },
        Box::new(Mem),
    );
    assert!(s.play_direct("a.dav", 1.0).is_some());
    assert_eq!(s.stats().instances, 1);
    // Equal importance is allowed to replace.
    assert!(s.play_direct("b.dav", 1.0).is_some());
    assert_eq!(s.stats().instances, 1);
}

fn ambient(controller: &str, start: f32, end: f32) -> crate::Ambient {
    crate::Ambient {
        play_state: PlayState::BOTH,
        sound: Some(1),
        chain: None,
        weathers: [true; 4],
        seasons: [true; 4],
        delay: 5.0,
        delay_variation: 0.0,
        start_minute: 8 * 60,
        end_minute: 18 * 60,
        controller: controller.into(),
        start,
        end,
    }
}

#[test]
fn ambient_allows_by_clock_weather_and_season() {
    let mut a = ambient("", 0.0, 0.0);
    a.weathers = [true, false, false, false];
    a.seasons = [false, true, false, false];
    assert!(a.allows(480, 0, 1));
    assert!(a.allows(1080, 0, 1), "the end minute is included");
    assert!(!a.allows(479, 0, 1));
    assert!(!a.allows(1081, 0, 1));
    assert!(!a.allows(600, 1, 1));
    assert!(!a.allows(600, 0, 0));
    assert!(
        !a.allows(600, 4, 1),
        "a weather outside 0..3 allows nothing"
    );
    assert!(!a.allows(600, 0, 4));
}

#[test]
fn ambient_loop_follows_clock_and_controller() {
    let mut c = control();
    c.sounds[1].looped = true;
    c.ambient_loops.push(ambient("People", 1.0, 50.0));
    let (mut s, id) = system(c);
    s.set_time_of_day(12.0 * 3600.0);
    s.set_controller_both(id, "People", 10.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 1);
    s.set_controller(id, "People", 80.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0, "out of the controller's range");
    s.set_controller(id, "People", 10.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 1);
    s.set_time_of_day(20.0 * 3600.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0, "after the end hour");
}

#[test]
fn ambient_oneshot_waits_its_delay_then_repeats() {
    let mut c = control();
    c.ambient_oneshots.push(ambient("", 0.0, 0.0));
    let (mut s, _id) = system(c);
    s.set_time_of_day(9.0 * 3600.0);
    s.update(0.01);
    assert_eq!(s.stats().instances, 0);
    s.update(4.0);
    assert_eq!(s.stats().instances, 0, "not due before the delay");
    s.update(1.5);
    assert_eq!(s.stats().instances, 1);
}

#[test]
fn bank_volumes_follow_the_group_mask() {
    let mut c = control();
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::BOTH,
        sound: Some(0),
        chain: None,
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.0,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    s.set_controller_both(id, "X", 0.5);
    s.set_ambient_volume(0.5);
    s.update(0.01);
    let plain = s.instances[0].route.gains[0][0];
    s.set_group_mask(id, 7);
    s.update(0.01);
    let masked = s.instances[0].route.gains[0][0];
    assert!((masked - plain * 0.5).abs() < 1e-4, "{plain} {masked}");
}

#[test]
fn pause_fades_in_half_a_second() {
    let (mut s, _) = system(control());
    s.set_paused(true);
    s.update(0.25);
    assert!((s.globals.get("PauseVolume").unwrap() - 0.5).abs() < 1e-6);
    s.update(0.5);
    assert_eq!(s.globals.get("PauseVolume"), Some(0.0));
    s.set_paused(false);
    s.update(0.25);
    assert!((s.globals.get("PauseVolume").unwrap() - 0.5).abs() < 1e-6);
    s.update(0.5);
    assert_eq!(s.globals.get("PauseVolume"), Some(1.0));
}

#[test]
fn time_of_day_becomes_minutes() {
    let (mut s, _) = system(control());
    s.set_time_of_day(13.0 * 3600.0 + 7.0 * 60.0 + 59.0);
    assert_eq!(s.globals.get("Minutes_Since_Midnight"), Some(787.0));
}

#[test]
fn components_far_away_take_turns() {
    assert!(component_due(3, 0, 1, 1e6));
    assert!(component_due(3, 0, 4, 399.0));
    assert!(!component_due(3, 0, 4, 400.0));
    assert!(component_due(4, 0, 4, 400.0));
}

#[test]
fn a_loop_with_an_unlooped_sound_plays_once_each_time_it_starts() {
    let mut c = control();
    c.loops.push(Loop {
        name: "l".into(),
        play_state: PlayState::BOTH,
        sound: Some(1),
        chain: None,
        controller: "X".into(),
        condition: Condition::ValueInRange,
        start: 0.5,
        end: 1.0,
        gate_time: 0.0,
        group: None,
    });
    let (mut s, id) = system(c);
    let mut playing = |x: f32| {
        s.set_controller(id, "X", x);
        s.update(0.01);
        let n = s.stats().instances;
        // More than the sample's second.
        s.render(&mut vec![0.0; 2 * 96_000]);
        n
    };
    assert_eq!([1.0, 1.0, 1.0, 0.0, 1.0].map(&mut playing), [1, 0, 0, 0, 1]);
}

#[test]
fn oneshot_multiples_past_the_integer_range() {
    // Run on the game: the quotient does not fit, so no multiple is found.
    let every = Trigger::EveryTriggerValueDecreasing;
    assert_eq!(fires(every, -1.0, &[1e10, 3.0]), [0]);
    assert_eq!(fires(every, -1.0, &[3.0, 1.0]), [0]);
}

#[test]
fn a_stereo_sample_has_no_place() {
    struct Stereo;
    impl SampleSource for Stereo {
        fn load(&self, _path: &str) -> Option<Arc<Sample>> {
            Some(Arc::new(Sample {
                rate: 1000,
                channels: 2,
                data: vec![16384; 2000],
                loop_points: None,
            }))
        }
    }
    let mut c = control();
    c.activation_distance = 1000.0;
    c.oneshots.push(shot(Trigger::ValueIsChangingUp, 0.0));
    let mut s = SoundSystem::new(Config::default(), Box::new(Stereo));
    let source = SourceState {
        position: [500.0, 0.0, 0.0],
        velocity: [-40.0, 0.0, 0.0],
        ..SourceState::default()
    };
    let id = s.add_proxy(Arc::new(c), source);
    s.set_controller(id, "X", 1.0);
    s.update(0.01);
    for (got, want) in s.instances[0]
        .route
        .gains
        .iter()
        .flatten()
        .zip([1.0, 0.0, 0.0, 1.0])
    {
        assert!((got - want).abs() < 1e-6, "{got} for {want}");
    }
    assert_eq!(s.instances[0].pitch, 1.0);
}

/// What a system that is `set` up plays in its first second, with a sound 40 m ahead.
fn heard(set: impl FnOnce(&mut SoundSystem)) -> (SoundSystem, Vec<f32>) {
    let mut c = control();
    c.oneshots.push(shot(Trigger::ValueIsChangingUp, 0.0));
    let (mut s, id) = system(c);
    s.set_source(
        id,
        SourceState {
            position: [0.0, 0.0, 40.0],
            ..SourceState::default()
        },
    );
    set(&mut s);
    s.set_controller(id, "X", 1.0);
    s.update(0.01);
    let mut out = vec![0.0; 96_000];
    s.render(&mut out);
    (s, out)
}

fn hall() -> Reverb {
    crate::reverb::tests::OPENAL_DEFAULT
}

#[test]
fn effects_start_switched_off() {
    let muffled = Occlusion {
        occlusion: -3000,
        lf_ratio: 0.7,
        room_ratio: 0.75,
        direct_ratio: 1.0,
    };
    let all = |s: &mut SoundSystem| {
        s.set_reverb(Some(hall()));
        s.set_cab_occlusion(Some(muffled));
        s.set_in_cab(true);
    };
    let (_, plain) = heard(|s| s.set_in_cab(true));
    let (_, off) = heard(all);
    assert_eq!(plain, off);
    let (_, on) = heard(|s| {
        all(s);
        s.set_effects(true);
    });
    assert_ne!(plain, on);
}

#[test]
fn a_reverb_that_is_taken_away_rings_on() {
    let (mut s, _) = heard(|s| {
        s.set_effects(true);
        s.set_reverb(Some(hall()));
    });
    s.set_reverb(None);
    s.remove_proxy(ProxyId(0));
    s.update(0.01);
    let loudest = |s: &mut SoundSystem| {
        let mut out = vec![0.0; 9600];
        s.render(&mut out);
        out.iter().fold(0.0, |peak: f32, x| peak.max(x.abs()))
    };
    loudest(&mut s);
    assert!(loudest(&mut s) > 1e-3);
    for _ in 0..40 {
        loudest(&mut s);
    }
    assert!(loudest(&mut s) < 1e-8);
}
