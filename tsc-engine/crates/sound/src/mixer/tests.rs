//! Tests of a voice and of the limiter.

use super::*;

fn sample(frames: usize, loop_points: Option<(u32, u32)>) -> Arc<Sample> {
    Arc::new(Sample {
        rate: 100,
        channels: 1,
        data: (0..frames).map(|i| (i as i16 + 1) * 100).collect(),
        loop_points,
    })
}

fn run(v: &mut Voice, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    v.mix(&mut out, [[1.0, 0.0], [0.0, 1.0]], 1.0, 100.0);
    out.chunks(2).map(|c| c[0] * 32768.0).collect()
}

#[test]
fn a_plain_sample_plays_once() {
    let mut v = Voice::new(sample(4, None), false);
    let o = run(&mut v, 6);
    assert_eq!(
        o[..4].iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
        [100, 200, 300, 400]
    );
    // The last value stays to the end of OpenAL's block and fades over the next.
    assert_eq!(o[4].round(), 400.0);
    assert!(v.finished() && v.fading());
    let o = run(&mut v, 2100);
    assert_eq!(o[1024 - 7].round(), 400.0);
    assert_eq!(o[1024 - 6 + 512].round(), 200.0);
    assert_eq!(o[2048 - 6], 0.0);
    assert!(!v.fading());
}

#[test]
fn a_looped_single_buffer_repeats_and_stops_at_once() {
    let mut v = Voice::new(sample(3, None), true);
    let o = run(&mut v, 7);
    assert_eq!(
        o.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
        [100, 200, 300, 100, 200, 300, 100]
    );
    v.stop_loop();
    assert!(v.finished());
}

#[test]
fn a_loop_starts_and_is_cut_without_a_click() {
    let level = Arc::new(Sample {
        rate: 48_000,
        channels: 1,
        data: vec![16384; 1000],
        loop_points: None,
    });
    let mut v = Voice::new(level, true);
    let gain = [[1.0; 2]; 2];
    let mut out = vec![0.0; 1000];
    v.mix(&mut out, gain, 1.0, 48_000.0);
    // It starts as softly.
    assert!(out[0] < 0.01, "{}", out[0]);
    assert_eq!(out[998], 0.5);
    v.cut();
    assert!(v.finished() && v.fading());
    let mut last = out[998];
    let mut out = vec![0.0; 1000];
    v.mix(&mut out, gain, 1.0, 48_000.0);
    for frame in out.chunks(2) {
        assert!((frame[0] - last).abs() < 0.01, "{last} to {}", frame[0]);
        last = frame[0];
    }
    assert_eq!(last, 0.0);
    assert!(!v.fading());
}

#[test]
fn a_loud_mix_is_turned_down_and_a_quiet_one_left_alone() {
    let wave = |level: f32| -> Vec<f32> {
        let at = |n: usize| (n as f32 * 0.05).sin() * level;
        (0..48_000).flat_map(|n| [at(n), at(n) * 0.5]).collect()
    };
    let mut quiet = wave(0.9);
    Limiter::default().process(&mut quiet, 48_000.0);
    assert_eq!(quiet, wave(0.9));

    let mut loud = wave(1.6);
    Limiter::default().process(&mut loud, 48_000.0);
    assert!(loud.iter().all(|x| x.abs() <= 1.0001));
    // Once it holds the level, the wave keeps its shape instead of losing its tops.
    for (got, was) in loud.iter().zip(wave(1.6)).skip(1000) {
        assert!((got - was / 1.6).abs() < 0.01, "{got} for {was}");
    }
}

#[test]
fn intro_body_outro() {
    // frames: intro 0..2, body 2..4, outro 4..6
    let mut v = Voice::new(sample(6, Some((2, 3))), true);
    let o = run(&mut v, 7);
    assert_eq!(
        o.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
        [100, 200, 300, 400, 300, 400, 300]
    );
    v.stop_loop();
    // The current pass of the body ends, then the outro.
    let o = run(&mut v, 5);
    assert_eq!(
        o.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
        [400, 500, 600, 600, 600]
    );
    assert!(v.finished());
}

#[test]
fn not_looped_plays_all_three_parts() {
    let mut v = Voice::new(sample(6, Some((2, 3))), false);
    let o = run(&mut v, 7);
    assert_eq!(
        o.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
        [100, 200, 300, 400, 500, 600, 600]
    );
}

#[test]
fn pitch_two_goes_twice_as_fast() {
    let mut v = Voice::new(sample(6, None), false);
    let mut out = vec![0.0; 6];
    v.mix(&mut out, [[1.0, 0.0], [0.0, 1.0]], 2.0, 100.0);
    assert_eq!(
        out.chunks(2)
            .map(|c| (c[0] * 32768.0).round() as i32)
            .collect::<Vec<_>>(),
        [100, 300, 500]
    );
}

#[test]
fn it_glides_over_the_joins_of_the_parts() {
    // At half speed there is a frame halfway between each two, also from intro to body, from the
    // body's end to its start, and from the body to the outro.
    let mut v = Voice::new(sample(6, Some((2, 3))), true);
    let mut out = vec![0.0; 18];
    v.mix(&mut out, [[1.0, 0.0], [0.0, 1.0]], 0.5, 100.0);
    let o = |out: &[f32]| -> Vec<i32> {
        let level = |c: &[f32]| (c[0] * 32768.0).round() as i32;
        out.chunks(2).map(level).collect()
    };
    assert_eq!(o(&out), [100, 150, 200, 250, 300, 350, 400, 350, 300]);
    v.stop_loop();
    let mut out = vec![0.0; 10];
    v.mix(&mut out, [[1.0, 0.0], [0.0, 1.0]], 0.5, 100.0);
    assert_eq!(o(&out), [350, 400, 450, 500, 550]);
}
