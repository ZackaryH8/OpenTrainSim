//! One playing sound's voice: which part of the sample it is in and how it is resampled
//! (state machine: IDA `cOutputBufferPcOAl`, 0x1807b1960 and neighbours).

use std::ops::Range;
use std::sync::Arc;

use crate::dav::Sample;
use crate::efx::{LowPass, Smoother};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Intro,
    Body,
    Outro,
    Done,
}

/// Seconds a loop takes to fade in and a sound that is cut to fade out: a wave that begins or ends
/// in its middle clicks.
const FADE: f32 = 0.005;
/// Seconds the limiter takes to let go of all it holds back.
const RELEASE: f32 = 2.0;

/// Turns the mix down while it is louder than the output can play, which would otherwise cut the
/// tops off its waves and rasp.
pub(crate) struct Limiter {
    gain: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl Limiter {
    /// `out` is interleaved stereo. Both ears are turned down alike.
    pub(crate) fn process(&mut self, out: &mut [f32], out_rate: f32) {
        for frame in out.as_chunks_mut::<2>().0 {
            let peak = frame[0].abs().max(frame[1].abs());
            self.gain = (self.gain + 1.0 / (RELEASE * out_rate)).min(1.0);
            if peak * self.gain > 1.0 {
                self.gain = 1.0 / peak;
            }
            frame[0] *= self.gain;
            frame[1] *= self.gain;
        }
    }
}

/// How loud each channel of a sample is in each ear: `[channel][left, right]`. A mono sample
/// uses only the first row.
pub(crate) type Gains = [[f32; 2]; 2];

pub(crate) struct Voice {
    sample: Arc<Sample>,
    intro: Range<usize>,
    body: Range<usize>,
    outro: Range<usize>,
    part: Part,
    /// Position in frames from the start of the sample.
    pos: f64,
    /// The body repeats until told to stop.
    looping: bool,
    /// A stop was asked for: the body ends its pass instead of repeating.
    stopping: bool,
    /// How far a loop has faded in, 0 to 1.
    rise: f32,
    /// Set once it is cut: how much of it is left, 1 to 0.
    fade: Option<f32>,
    last_gain: Option<Gains>,
    smoother: Smoother,
}

impl Voice {
    pub(crate) fn new(sample: Arc<Sample>, looped: bool) -> Self {
        let parts = sample.parts();
        let first = if !parts.intro.is_empty() {
            Part::Intro
        } else if !parts.body.is_empty() {
            Part::Body
        } else if !parts.outro.is_empty() {
            Part::Outro
        } else {
            Part::Done
        };
        let pos = match first {
            Part::Intro => parts.intro.start,
            Part::Body => parts.body.start,
            Part::Outro => parts.outro.start,
            Part::Done => 0,
        } as f64;
        Self {
            intro: parts.intro,
            body: parts.body,
            outro: parts.outro,
            sample,
            part: first,
            pos,
            looping: looped,
            stopping: false,
            rise: if looped { 0.0 } else { 1.0 },
            fade: None,
            last_gain: None,
            smoother: Smoother::default(),
        }
    }

    /// Whether it has ended or been cut. What was cut may still be [`fading`](Self::fading).
    pub(crate) fn finished(&self) -> bool {
        self.part == Part::Done || self.fade.is_some()
    }

    /// Whether it was cut and is not silent yet.
    pub(crate) fn fading(&self) -> bool {
        self.part != Part::Done && self.fade.is_some()
    }

    pub(crate) fn stereo(&self) -> bool {
        self.sample.channels >= 2
    }

    /// Ends the sound at once, but for a fade too short to hear.
    pub(crate) fn cut(&mut self) {
        if self.last_gain.is_none() {
            // Not heard yet.
            self.part = Part::Done;
        } else if self.fade.is_none() {
            self.fade = Some(1.0);
        }
    }

    /// Lets a looping sound finish its pass of the body and play its outro. Without an outro
    /// the sound just stops.
    pub(crate) fn stop_loop(&mut self) {
        if self.outro.is_empty() {
            self.cut();
        } else {
            self.stopping = true;
        }
    }

    fn range(&self) -> Range<usize> {
        match self.part {
            Part::Intro => self.intro.clone(),
            Part::Body => self.body.clone(),
            Part::Outro => self.outro.clone(),
            Part::Done => 0..0,
        }
    }

    /// Moves on to the next part when the current one has run out.
    fn advance(&mut self) {
        match self.part {
            Part::Intro => self.enter(Part::Body),
            Part::Body => {
                if self.looping && !self.stopping {
                    self.pos = self.body.start as f64 + (self.pos - self.body.end as f64);
                } else if !self.looping || self.stopping {
                    self.enter(Part::Outro);
                }
            }
            Part::Outro | Part::Done => self.part = Part::Done,
        }
    }

    fn enter(&mut self, part: Part) {
        let carry = self.pos - self.range().end as f64;
        self.part = part;
        let r = self.range();
        if r.is_empty() {
            match part {
                Part::Body => self.enter(Part::Outro),
                _ => self.part = Part::Done,
            }
        } else {
            self.pos = r.start as f64 + carry.max(0.0);
        }
    }

    fn frame(&self, i: usize) -> [f32; 2] {
        let c = usize::from(self.sample.channels.max(1));
        let at =
            |ch: usize| f32::from(self.sample.data.get(i * c + ch).copied().unwrap_or(0)) / 32768.0;
        if c >= 2 {
            [at(0), at(1)]
        } else {
            [at(0), at(0)]
        }
    }

    /// Adds `out.len() / 2` stereo frames. `gain` is what it is at the end of the block; it is
    /// ramped from where the last block ended so changes do not click.
    #[cfg(test)]
    pub(crate) fn mix(&mut self, out: &mut [f32], gain: Gains, pitch: f32, out_rate: f32) {
        self.mix_fx(out, None, gain, pitch, out_rate, LowPass::NONE, 0.0);
    }

    /// As `mix`, with the direct sound passed through `filter`, and `send` of it (mono, after the
    /// gains) added to `wet`, the input of the room reverb.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mix_fx(
        &mut self,
        out: &mut [f32],
        mut wet: Option<&mut [f32]>,
        gain: Gains,
        pitch: f32,
        out_rate: f32,
        filter: LowPass,
        send: f32,
    ) {
        let frames = out.len() / 2;
        let from = self.last_gain.unwrap_or(gain);
        self.last_gain = Some(gain);
        let step = f64::from(self.sample.rate) / f64::from(out_rate) * f64::from(pitch.max(0.0));
        for n in 0..frames {
            if self.part == Part::Done {
                break;
            }
            self.rise = (self.rise + 1.0 / (FADE * out_rate)).min(1.0);
            let mut left = self.rise;
            if let Some(fade) = &mut self.fade {
                *fade -= 1.0 / (FADE * out_rate);
                if *fade <= 0.0 {
                    self.part = Part::Done;
                    break;
                }
                left *= *fade;
            }
            let t = (n + 1) as f32 / frames as f32;
            let r = self.range();
            let i = self.pos as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = self.frame(i);
            // The neighbour: the next frame of this part, or where the part leads on to.
            let next = if i + 1 < r.end {
                i + 1
            } else if self.part == Part::Body && self.looping && !self.stopping {
                r.start
            } else {
                i
            };
            let b = self.frame(next);
            let mut heard = 0.0;
            let channels = if self.stereo() { 2 } else { 1 };
            for ch in 0..channels {
                let s = a[ch] + (b[ch] - a[ch]) * frac;
                let filtered = if filter == LowPass::NONE {
                    s
                } else {
                    self.smoother.process(ch, s, filter, out_rate)
                };
                for ear in 0..2 {
                    let g = left * (from[ch][ear] + (gain[ch][ear] - from[ch][ear]) * t);
                    heard += s * g;
                    out[n * 2 + ear] += filtered * g;
                }
            }
            if let Some(w) = wet.as_deref_mut() {
                w[n] += 0.5 * heard * send;
            }
            self.pos += step;
            let mut guard = 0;
            while self.part != Part::Done && self.pos >= self.range().end as f64 && guard < 4 {
                self.advance();
                guard += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(o[4], 0.0);
        assert!(v.finished());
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
            [400, 500, 600, 0, 0]
        );
        assert!(v.finished());
    }

    #[test]
    fn not_looped_plays_all_three_parts() {
        let mut v = Voice::new(sample(6, Some((2, 3))), false);
        let o = run(&mut v, 7);
        assert_eq!(
            o.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
            [100, 200, 300, 400, 500, 600, 0]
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
}
