//! The reverb against what the game's `OpenAL64.dll` was measured to play.

use super::*;

/// The effect as OpenAL starts it.
pub(crate) const OPENAL_DEFAULT: Reverb = Reverb {
    density: 1.0,
    diffusion: 1.0,
    gain: 0.32,
    gain_hf: 0.89,
    gain_lf: 1.0,
    decay_time: 1.49,
    decay_hf_ratio: 0.83,
    decay_lf_ratio: 1.0,
    reflections_gain: 0.05,
    reflections_delay: 0.007,
    late_gain: 1.26,
    late_delay: 0.011,
    air_absorption_gain_hf: 0.994,
    hf_reference: 5000.0,
    lf_reference: 250.0,
    room_rolloff_factor: 0.0,
    decay_hf_limit: true,
    reflections_pan: [0.0; 3],
    late_pan: [0.0; 3],
};

/// A click straight ahead.
fn click() -> Four {
    let level = 32_767.0 / 32_768.0;
    [level, 0.0, 0.0, 3f32.sqrt() * level]
}

/// What is heard in the frames after the click.
fn after_click(settings: &Reverb, frames: usize) -> Vec<[f32; 2]> {
    let mut unit = ReverbUnit::new(settings, 48_000.0);
    // The settings take over from silence.
    for _ in 0..TAKEOVER {
        assert_eq!(unit.tick([0.0; 4]), [0.0; 2]);
    }
    let mut heard = vec![unit.tick(click())];
    heard.extend((1..frames).map(|_| unit.tick([0.0; 4])));
    heard
}

#[test]
fn a_click_echoes_as_in_openal_soft() {
    let short = Reverb {
        density: 0.5,
        decay_time: 0.5,
        decay_hf_ratio: 1.0,
        ..OPENAL_DEFAULT
    };
    let long = Reverb {
        decay_time: 3.0,
        decay_hf_ratio: 0.5,
        ..OPENAL_DEFAULT
    };
    // Frames after the click, and what the two ears heard in the game's OpenAL.
    let cases = [
        (
            OPENAL_DEFAULT,
            [
                (864, [0.0224177, 0.00708071]),
                (1349, [-0.0214175, -0.00677201]),
                (3000, [-0.00125464, -0.00109889]),
                (5000, [8.65146e-05, 5.24727e-05]),
                (5039, [0.0148127, 0.00369715]),
                (19936, [1.66882e-05, -0.000198821]),
            ],
        ),
        (
            short,
            [
                (864, [0.0144003, 0.00454847]),
                (1249, [-0.0128901, -0.00407238]),
                (1548, [0.00571212, 0.00121743]),
                (3000, [-0.000233226, -1.44288e-06]),
                (5000, [-1.88052e-05, -0.000110775]),
                (19936, [-4.37707e-06, 7.10265e-06]),
            ],
        ),
        (
            long,
            [
                (864, [0.02114, 0.00667714]),
                (1349, [-0.0206802, -0.00653915]),
                (3000, [-0.00147719, -0.00128722]),
                (5000, [0.000100157, -1.44653e-05]),
                (5524, [0.017382, 0.0052312]),
                (19936, [-7.18483e-06, -0.000650989]),
            ],
        ),
    ];
    for (settings, points) in cases {
        let heard = after_click(&settings, 20_000);
        for (frame, want) in points {
            for (got, want) in heard[frame].iter().zip(want) {
                assert!((got - want).abs() < 2e-7, "frame {frame}: {got} for {want}");
            }
        }
    }
}

#[test]
fn it_changes_without_a_jump_and_goes_quiet() {
    let small = Reverb {
        density: 0.1,
        decay_time: 0.4,
        ..OPENAL_DEFAULT
    };
    let wave = |n: usize| (n as f32 * 0.02).sin() * 0.5;
    let mut unit = ReverbUnit::new(&OPENAL_DEFAULT, 48_000.0);
    let mut last = 0.0;
    let mut jump = 0f32;
    for n in 0..48_000 {
        if n == 24_000 {
            unit.tune(&small);
        }
        let [now, _] = unit.tick([wave(n), 0.0, 0.0, 0.0]);
        jump = jump.max((now - last).abs());
        last = now;
    }
    // The delays fade over. Only the damping is another at once, in OpenAL Soft too, which is a step far
    // below the level of the sound, 0.05.
    assert!(jump < 0.005, "{jump}");
    for _ in 0..3 * 48_000 {
        unit.tick([0.0; 4]);
    }
    assert!(unit.is_asleep(&[0.0; 4]));
}
