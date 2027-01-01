//! One playing sound's voice: which part of the sample it is in and how it is resampled
//! (state machine: IDA `cOutputBufferPcOAl`, 0x1807b1960 and neighbours).

use std::ops::Range;
use std::sync::Arc;

use crate::dav::Sample;
use crate::efx::LowPass;
use crate::reverb::Four;
use crate::tone::{Tone, Toner};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Intro,
    Body,
    Outro,
    Done,
}

/// Seconds a loop takes to fade in and a sound that is cut to fade out: a wave that begins or ends
/// in its middle clicks.
pub(crate) const FADE: f32 = 0.005;
/// Frames OpenAL Soft mixes at once. A sound that has ended holds its last value to the end of the
/// block and fades out over the next one, so that one that does not end in silence does not click.
/// Gains also take one block to get to what they are set to.
pub(crate) const BLOCK: usize = 1024;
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

/// What a sound sends to the reverb: how loud each channel of the sample is in each ambisonic
/// channel, and with which tone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Send {
    pub gains: [Four; 2],
    pub tone: Tone,
}

/// Where a sound goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Route {
    pub gains: Gains,
    pub filter: LowPass,
    pub send: Option<Send>,
}

/// The gains of the channels of a sample, on their way to what they were set to last.
#[derive(Clone, Copy)]
struct Glide<const N: usize> {
    from: [[f32; N]; 2],
    to: [[f32; N]; 2],
    /// Frames since they set out, up to a block.
    done: usize,
}

impl<const N: usize> Glide<N> {
    fn new(from: [[f32; N]; 2], to: [[f32; N]; 2]) -> Self {
        Self { from, to, done: 0 }
    }

    /// How far they are, 0 to 1.
    fn part(&self) -> f32 {
        self.done as f32 / BLOCK as f32
    }

    /// The gains of a channel at [`part`](Self::part) `t` of the way.
    fn at(&self, channel: usize, t: f32) -> [f32; N] {
        let (from, to) = (&self.from[channel], &self.to[channel]);
        std::array::from_fn(|n| from[n] + (to[n] - from[n]) * t)
    }

    fn aim(&mut self, to: [[f32; N]; 2]) {
        if to != self.to {
            let t = self.part();
            *self = Self::new([0, 1].map(|channel| self.at(channel, t)), to);
        }
    }

    fn step(&mut self) {
        self.done = (self.done + 1).min(BLOCK);
    }
}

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
    /// Frames played, and what is left of the sound after its end.
    age: usize,
    tail: Option<Tail>,
    /// `None` until it is heard.
    gains: Option<Glide<2>>,
    /// `None` while nothing is sent.
    sends: Option<Glide<4>>,
    toner: Toner,
    send_toner: Toner,
}

/// A sound that has ended.
struct Tail {
    last: [f32; 2],
    /// Frames until it starts to fade, and until it is gone from then.
    hold: usize,
    left: usize,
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
            age: 0,
            tail: None,
            gains: None,
            sends: None,
            toner: Toner::default(),
            send_toner: Toner::default(),
        }
    }

    /// Whether it has ended or been cut. What was cut may still be [`fading`](Self::fading).
    pub(crate) fn finished(&self) -> bool {
        self.part == Part::Done || self.fade.is_some()
    }

    /// Whether it was cut or has ended and is not silent yet.
    pub(crate) fn fading(&self) -> bool {
        self.tail.is_some() || self.part != Part::Done && self.fade.is_some()
    }

    pub(crate) fn stereo(&self) -> bool {
        self.sample.channels >= 2
    }

    /// Ends the sound at once, but for a fade too short to hear.
    pub(crate) fn cut(&mut self) {
        if self.gains.is_none() {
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

    /// Adds `out.len() / 2` stereo frames. A `gain` that is not the last one is gone to over a block,
    /// so changes do not click.
    #[cfg(test)]
    pub(crate) fn mix(&mut self, out: &mut [f32], gain: Gains, pitch: f32, out_rate: f32) {
        let route = Route {
            gains: gain,
            filter: LowPass::NONE,
            send: None,
        };
        self.mix_fx(out, &mut [], &route, pitch, out_rate);
    }

    /// As `mix`, with the direct sound passed through the route's filter, and what it sends added to
    /// `wet`, the input of the reverb.
    pub(crate) fn mix_fx(
        &mut self,
        out: &mut [f32],
        wet: &mut [Four],
        route: &Route,
        pitch: f32,
        out_rate: f32,
    ) {
        let frames = out.len() / 2;
        let gain = route
            .gains
            .map(|channel| channel.map(|g| g * route.filter.gain));
        let tone = Tone {
            high: route.filter.gain_hf,
            low: 1.0,
        };
        // A send that starts while the sound plays rises from nothing.
        let silent = self.gains.map(|_| [[0.0; 4]; 2]);
        let mut sends = route.send.map(|send| {
            let mut sends = self
                .sends
                .unwrap_or_else(|| Glide::new(silent.unwrap_or(send.gains), send.gains));
            sends.aim(send.gains);
            sends
        });
        let mut gains = self.gains.unwrap_or_else(|| Glide::new(gain, gain));
        gains.aim(gain);
        let step = f64::from(self.sample.rate) / f64::from(out_rate) * f64::from(pitch.max(0.0));
        for n in 0..frames {
            let Some((frame, left)) = self.next(step, out_rate) else {
                break;
            };
            let (t, sent_t) = (gains.part(), sends.map_or(0.0, |sends| sends.part()));
            let channels = if self.stereo() { 2 } else { 1 };
            for (ch, &s) in frame.iter().enumerate().take(channels) {
                let direct = self.toner.process(ch, s, tone, out_rate);
                for (ear, g) in gains.at(ch, t).into_iter().enumerate() {
                    out[n * 2 + ear] += direct * (left * g);
                }
                let (Some(send), Some(sends), Some(room)) = (&route.send, &sends, wet.get_mut(n))
                else {
                    continue;
                };
                let sent = self.send_toner.process(ch, s, send.tone, out_rate);
                for (x, g) in room.iter_mut().zip(sends.at(ch, sent_t)) {
                    *x += sent * left * g;
                }
            }
            gains.step();
            if let Some(sends) = &mut sends {
                sends.step();
            }
        }
        (self.gains, self.sends) = (Some(gains), sends);
    }

    /// The next frame of the sample and how much of it is heard. `None` once it is over.
    fn next(&mut self, step: f64, out_rate: f32) -> Option<([f32; 2], f32)> {
        if self.part == Part::Done {
            return self.fade_away();
        }
        self.age += 1;
        self.rise = (self.rise + 1.0 / (FADE * out_rate)).min(1.0);
        let mut left = self.rise;
        if let Some(fade) = &mut self.fade {
            *fade -= 1.0 / (FADE * out_rate);
            if *fade <= 0.0 {
                self.part = Part::Done;
                return None;
            }
            left *= *fade;
        }
        let r = self.range();
        let i = self.pos as usize;
        let frac = (self.pos - i as f64) as f32;
        let a = self.frame(i);
        // The neighbour: where the body repeats, its start. Else the next frame, over the joins
        // of the parts too, as they follow each other in the sample.
        let repeats = self.part == Part::Body && self.looping && !self.stopping;
        let next = if repeats && i + 1 >= r.end {
            r.start
        } else {
            (i + 1).min(self.sample.frames().saturating_sub(1))
        };
        let b = self.frame(next);
        self.pos += step;
        let mut guard = 0;
        while self.part != Part::Done && self.pos >= self.range().end as f64 && guard < 4 {
            self.advance();
            guard += 1;
        }
        if self.part == Part::Done && self.fade.is_none() {
            self.tail = Some(Tail {
                last: self.frame(self.sample.frames().saturating_sub(1)),
                hold: self.age.next_multiple_of(BLOCK) - self.age,
                left: BLOCK,
            });
        }
        Some(([0, 1].map(|ch| a[ch] + (b[ch] - a[ch]) * frac), left))
    }

    fn fade_away(&mut self) -> Option<([f32; 2], f32)> {
        let tail = self.tail.as_mut()?;
        let frame = (tail.last, tail.left as f32 / BLOCK as f32);
        if tail.hold > 0 {
            tail.hold -= 1;
        } else if tail.left > 1 {
            tail.left -= 1;
        } else {
            self.tail = None;
        }
        Some(frame)
    }
}

#[cfg(test)]
mod tests;
