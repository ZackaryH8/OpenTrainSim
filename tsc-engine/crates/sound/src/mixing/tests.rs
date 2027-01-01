//! Tests of the mixer and its link.

use super::*;
use crate::dav::Sample;
use crate::efx::LowPass;

const RATE: u32 = 48_000;

fn start(link: &mut Link, id: InstanceId, frames: usize, looped: bool) -> Arc<AtomicBool> {
    let sample = Arc::new(Sample {
        rate: RATE,
        channels: 1,
        data: vec![16384; frames],
        loop_points: None,
    });
    let ended = Arc::new(AtomicBool::new(false));
    link.push(Change::Start(Some(Box::new(Playing {
        id,
        voice: Voice::new(sample, looped),
        route: route(1.0),
        pitch: 1.0,
        ended: ended.clone(),
    }))));
    ended
}

fn route(gain: f32) -> Route {
    Route {
        gains: [[gain; 2]; 2],
        filter: LowPass::NONE,
        send: None,
    }
}

/// The left ear.
fn render(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![9.0; 2 * frames];
    mixer.take_changes();
    mixer.render(&mut out);
    out.chunks(2).map(|frame| frame[0]).collect()
}

fn ids() -> impl Iterator<Item = InstanceId> {
    (1..).map(InstanceId::numbered)
}

#[test]
fn what_has_ended_is_said_and_given_back() {
    let (mut link, mut mixer) = link(RATE);
    let ended = start(&mut link, ids().next().unwrap(), 100, false);
    link.flush();
    render(&mut mixer, 99);
    assert!(!ended.load(Ordering::Acquire));
    render(&mut mixer, 1);
    assert!(ended.load(Ordering::Acquire));
    // It still fades out.
    assert_eq!(mixer.playing.len(), 1);
    render(&mut mixer, 2 * BLOCK);
    assert!(mixer.playing.is_empty());
    assert_eq!(link.sounds, 1);
    link.flush();
    assert_eq!(link.sounds, 0);
}

#[test]
fn gains_take_a_block_however_it_is_rendered() {
    let (mut link, mut mixer) = link(RATE);
    let id = ids().next().unwrap();
    start(&mut link, id, 100, true);
    link.flush();
    assert_eq!(render(&mut mixer, 1000)[999], 0.5);
    link.push(Change::Aim {
        id,
        route: route(0.0),
        pitch: 1.0,
    });
    link.flush();
    let mut out = render(&mut mixer, 300);
    out.extend(render(&mut mixer, 1000));
    assert_eq!(out[0], 0.5);
    assert!((out[BLOCK / 2] - 0.25).abs() < 1e-6);
    assert_eq!(out[BLOCK], 0.0);
}

#[test]
fn a_hold_is_silent_and_goes_on_where_it_was() {
    let (mut link, mut mixer) = link(RATE);
    let ended = start(&mut link, ids().next().unwrap(), 2000, false);
    link.flush();
    render(&mut mixer, 500);
    link.push(Change::Hold(true));
    link.flush();
    let out = render(&mut mixer, 500);
    // Without a click.
    let steps = out.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.fold(0.0, f32::max) < 0.01);
    assert_eq!(out[499], 0.0);
    assert_eq!(render(&mut mixer, 48_000), vec![0.0; 48_000]);
    assert!(!ended.load(Ordering::Acquire));
    link.push(Change::Hold(false));
    link.flush();
    assert_eq!(render(&mut mixer, 500)[499], 0.5);
}

#[test]
fn a_mixer_that_does_not_listen_is_told_the_latest_later() {
    let (mut link, mut mixer) = link(RATE);
    let mut ids = ids();
    let id = ids.next().unwrap();
    start(&mut link, id, 100, true);
    for n in 0..10 * UPDATES {
        link.push(Change::Aim {
            id,
            route: route(n as f32 / 1000.0),
            pitch: 1.0,
        });
        link.flush();
    }
    assert!(link.behind);
    assert_eq!(link.changes.len(), 1);
    let cut = start(&mut link, ids.next().unwrap(), 100, true);
    // There is room again.
    mixer.take_changes();
    link.flush();
    assert!(!link.behind);
    let last = (10 * UPDATES - 1) as f32 / 1000.0;
    render(&mut mixer, 2 * BLOCK);
    assert_eq!(mixer.playing[0].route, route(last));
    assert_eq!(mixer.playing.len(), 2);
    assert!(!cut.load(Ordering::Acquire));
    // The lists are used again instead of new ones made.
    link.flush();
    assert!(link.spare.len() >= UPDATES);
}

#[test]
fn there_is_an_end_to_the_room_for_sounds() {
    let (mut link, mut mixer) = link(RATE);
    for id in ids().take(SOUNDS) {
        assert!(link.has_room());
        start(&mut link, id, 1, false);
    }
    assert!(!link.has_room());
    link.flush();
    let before = mixer.playing.capacity();
    render(&mut mixer, 3 * BLOCK);
    assert_eq!(mixer.playing.capacity(), before);
    link.flush();
    assert!(link.has_room());
}
