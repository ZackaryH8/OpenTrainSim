//! Mixed sound waiting for an audio device that asks for it in its own time, at its own rate.

use std::collections::VecDeque;

pub(crate) struct Queue {
    /// Stereo frames at the mixer's rate.
    frames: VecDeque<[f32; 2]>,
    /// Mixer frames that pass for each device frame.
    step: f64,
    /// How far the device is past the first queued frame, in mixer frames.
    at: f64,
    /// Silent until this many frames are queued, so that one late block is not heard as many gaps.
    prime: usize,
    priming: bool,
    /// The most frames the device has asked for at once.
    asked: usize,
}

impl Queue {
    pub(crate) fn new(mixer_rate: u32, device_rate: u32) -> Self {
        Self {
            frames: VecDeque::with_capacity(mixer_rate as usize / 4),
            step: f64::from(mixer_rate) / f64::from(device_rate),
            at: 0.0,
            prime: mixer_rate as usize / 25,
            priming: true,
            asked: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.frames.len()
    }

    pub(crate) fn asked(&self) -> usize {
        self.asked
    }

    /// Adds interleaved stereo samples.
    pub(crate) fn push(&mut self, samples: &[f32]) {
        self.frames.extend(
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|frame| [frame[0], frame[1]]),
        );
    }

    /// Plays out what is left, however little it is.
    pub(crate) fn close(&mut self) {
        self.prime = 0;
        self.priming = false;
    }

    /// Whether everything that can be played has been.
    pub(crate) fn drained(&self) -> bool {
        self.frames.len() < 2
    }

    /// Fills a device buffer of `channels` interleaved channels. Stereo goes to the first two, the
    /// others are silent, and a mono device gets both mixed.
    pub(crate) fn fill(&mut self, out: &mut [f32], channels: usize) {
        out.fill(0.0);
        let asked = (out.len() / channels.max(1)) as f64 * self.step;
        self.asked = self.asked.max(asked.ceil() as usize);
        self.priming &= self.frames.len() < self.prime;
        if self.priming {
            return;
        }
        for frame in out.chunks_exact_mut(channels) {
            // Linear interpolation needs the frame after this one too.
            while self.at >= 1.0 && self.frames.pop_front().is_some() {
                self.at -= 1.0;
            }
            let (Some(a), Some(b)) = (self.frames.front(), self.frames.get(1)) else {
                self.priming = self.prime > 0;
                return;
            };
            let t = self.at as f32;
            let left = a[0] + (b[0] - a[0]) * t;
            let right = a[1] + (b[1] - a[1]) * t;
            match frame {
                [mono] => *mono = 0.5 * (left + right),
                [l, r, ..] => (*l, *r) = (left, right),
                [] => {}
            }
            self.at += self.step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue that has as much as it waits for, both channels counting up from 0.
    fn primed(mixer_rate: u32, device_rate: u32) -> Queue {
        let mut queue = Queue::new(mixer_rate, device_rate);
        let samples: Vec<f32> = (0..mixer_rate / 25)
            .flat_map(|i| [i as f32, -(i as f32)])
            .collect();
        queue.push(&samples);
        queue
    }

    #[test]
    fn silent_until_primed() {
        let mut queue = Queue::new(1000, 1000);
        queue.push(&[1.0; 20]);
        let mut out = [9.0; 4];
        queue.fill(&mut out, 2);
        assert_eq!(out, [0.0; 4]);
        assert_eq!(queue.len(), 10);
        queue.close();
        queue.fill(&mut out, 2);
        assert_eq!(out, [1.0; 4]);
    }

    #[test]
    fn resamples_to_the_device_rate() {
        let mut queue = primed(1000, 2000);
        let mut out = [0.0; 8];
        queue.fill(&mut out, 2);
        assert_eq!(out, [0.0, 0.0, 0.5, -0.5, 1.0, -1.0, 1.5, -1.5]);
        // Carries on where it left off.
        queue.fill(&mut out, 2);
        assert_eq!(out[..2], [2.0, -2.0]);
    }

    #[test]
    fn maps_to_the_device_channels() {
        let mut out = [9.0; 8];
        primed(1000, 1000).fill(&mut out, 4);
        assert_eq!(out, [0.0, -0.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0]);
        let mut mono = [9.0; 3];
        primed(1000, 1000).fill(&mut mono, 1);
        assert_eq!(mono, [0.0; 3]);
    }

    #[test]
    fn primes_again_after_running_dry() {
        let mut queue = primed(1000, 1000);
        let mut out = [0.0; 100];
        queue.fill(&mut out, 2);
        assert!(queue.drained());
        queue.push(&[1.0; 20]);
        queue.fill(&mut out, 2);
        assert_eq!(out, [0.0; 100]);
    }
}
