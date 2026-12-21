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
            last_gain: None,
            smoother: Smoother::default(),
        }
    }

    pub(crate) fn finished(&self) -> bool {
        self.part == Part::Done
    }

    pub(crate) fn stereo(&self) -> bool {
        self.sample.channels >= 2
    }

    /// Ends the sound at once.
    pub(crate) fn cut(&mut self) {
        self.part = Part::Done;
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
                    let g = from[ch][ear] + (gain[ch][ear] - from[ch][ear]) * t;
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
