//! Tests of the thread that mixes: what is heard when the frames do not come.

use std::sync::Arc;
use std::sync::mpsc::channel;

use super::*;
use crate::{Config, Sample, SampleSource, SoundSystem};

const RATE: u32 = 48_000;

struct Tone;

impl SampleSource for Tone {
    fn load(&self, _: &str) -> Option<Arc<Sample>> {
        Some(Arc::new(Sample {
            rate: RATE,
            channels: 1,
            data: vec![16384; 10 * RATE as usize],
            loop_points: None,
        }))
    }
}

/// What is played, block by block, while nothing tells the mixer anything after the start.
fn left_alone(milliseconds: u64) -> Vec<f32> {
    let (mut system, mixer) = SoundSystem::apart(Config::default(), Box::new(Tone));
    system.play_direct("tone", 1.0);
    system.update(0.01);
    let (send, played) = channel();
    let (go, wait) = channel::<()>();
    let thread = thread::spawn(move || {
        run(mixer, RATE, |block| {
            let _ = send.send(block.to_vec());
            let _ = wait.recv();
        });
    });
    let blocks = milliseconds * u64::from(RATE) / 1000 / FRAMES as u64;
    let heard = (0..blocks).flat_map(|_| {
        let block = played.recv().unwrap();
        go.send(()).unwrap();
        block
    });
    let heard = heard.collect();
    drop((system, go));
    thread.join().unwrap();
    heard
}

#[test]
fn a_frame_that_takes_300_ms_is_not_heard() {
    let heard = left_alone(300);
    assert!(heard.len() > 28_000);
    assert!(heard.iter().all(|x| *x > 0.25));
}

#[test]
fn a_program_that_hangs_goes_silent() {
    let heard = left_alone(PATIENCE + 100);
    let patience = 2 * (PATIENCE as usize * RATE as usize / 1000 - FRAMES);
    assert!(heard[..patience].iter().all(|x| *x > 0.25));
    assert_eq!(heard.last(), Some(&0.0));
}
