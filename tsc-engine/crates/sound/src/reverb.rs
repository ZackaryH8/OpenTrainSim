//! The reverb of the place the listener is in, made to sound as OpenAL Soft 1.20.1's does (the
//! game's `OpenAL64.dll`; spec: `sound.md`, "Reverb").
//!
//! It is a network of delays with four lanes, one for each corner of a tetrahedron round the
//! listener. What the sounds send comes in as first-order ambisonics and is turned into the lanes.
//! Two stages follow, each with a diffuser of its own: early reflections, and the late part, which
//! feeds itself. Both are turned back into ambisonics and heard in stereo.

use crate::efx::Reverb;
use crate::tone::{Memory, Shelf};

/// One value for each of the four lanes, or for each ambisonic channel: all round, left, up, front.
pub(crate) type Four = [f32; 4];

/// Metres per second, as OpenAL Soft has it for the effects.
pub(crate) const SOUND: f32 = 343.3;
/// Seconds to fade are counted until this is left of a sound: -60 dB.
pub(crate) const FADED: f32 = 0.001;
/// Frames over which new settings take over: one mixing block of OpenAL Soft.
const TAKEOVER: usize = 1024;

/// The lanes' directions. As a matrix it is its own inverse but for the scale and the order.
const CORNERS: [Four; 4] = [
    [1.0, 1.0, 1.0, 1.0],
    [1.0, -1.0, -1.0, 1.0],
    [1.0, 1.0, -1.0, -1.0],
    [1.0, -1.0, 1.0, -1.0],
];

// The lengths of the delays in seconds, to be multiplied with the room's size.
const EARLY_TAPS: Four = [0.0, 2.021_352e-4, 4.253_106e-4, 6.717_16e-4];
const EARLY_DIFFUSER: Four = [9.709_68e-5, 1.072_035_6e-4, 1.183_623_4e-4, 1.306_826e-4];
const EARLY_ECHOES: Four = [5.985_04e-4, 1.091_315e-3, 1.537_665_8e-3, 1.941_936_2e-3];
const LATE_DIFFUSER: Four = [1.618_28e-4, 2.038_906e-4, 2.815_936e-4, 3.236_56e-4];
const LATE_LOOPS: Four = [1.941_936_2e-3, 2.446_686e-3, 3.379_122e-3, 3.883_872e-3];

/// How much the delays are stretched for a density of 0 to 1.
fn stretch(density: f32) -> f32 {
    (density * 125_000.0).cbrt().max(5.0)
}

/// What is left after `length` seconds of a sound that fades in `decay` seconds.
fn left_after(length: f32, decay: f32) -> f32 {
    FADED.powf(length / decay)
}

fn mean(of: &Four) -> f32 {
    of.iter().sum::<f32>() / 4.0
}

/// A delay line that all four lanes share.
struct Line {
    frames: Vec<Four>,
}

impl Line {
    /// Long enough to look back `most` frames.
    fn new(most: usize) -> Self {
        Self {
            frames: vec![[0.0; 4]; (most + 1).next_power_of_two()],
        }
    }

    fn put(&mut self, now: usize, frame: Four) {
        let last = self.frames.len() - 1;
        self.frames[now & last] = frame;
    }

    /// Each lane as it was its own number of frames ago.
    fn ago(&self, now: usize, delays: &[usize; 4]) -> Four {
        let last = self.frames.len() - 1;
        std::array::from_fn(|lane| self.frames[now.wrapping_sub(delays[lane]) & last][lane])
    }
}

/// How long the lanes wait at each place, and what they are multiplied with there. While settings
/// change there are two of these and the sound goes from one to the other.
#[derive(Clone, Copy, Default)]
struct Paths {
    early_tap: [usize; 4],
    early_level: Four,
    early_diffuser: [usize; 4],
    echo: [usize; 4],
    echo_level: Four,
    late_tap: [usize; 4],
    late_level: Four,
    late_diffuser: [usize; 4],
    feedback: [usize; 4],
    feedback_level: Four,
    /// What each ambisonic channel of the two stages adds to the left and the right ear.
    early_ears: [[f32; 2]; 4],
    late_ears: [[f32; 2]; 4],
}

/// Between the old settings and the new.
#[derive(Clone, Copy)]
struct Blend {
    /// How far it is, 0 to 1. `None`: only the new ones count.
    part: Option<f32>,
}

impl Blend {
    fn level(self, old: f32, new: f32) -> f32 {
        self.part.map_or(new, |t| old * (1.0 - t) + new * t)
    }

    fn levels(self, old: &Four, new: &Four) -> Four {
        std::array::from_fn(|lane| self.level(old[lane], new[lane]))
    }

    /// What `line` gives, each lane with its level.
    fn read(
        self,
        line: &Line,
        now: usize,
        old: (&[usize; 4], &Four),
        new: (&[usize; 4], &Four),
    ) -> Four {
        let taken = |(delays, levels): (&[usize; 4], &Four)| -> Four {
            let was = line.ago(now, delays);
            std::array::from_fn(|lane| was[lane] * levels[lane])
        };
        match self.part {
            None => taken(new),
            Some(_) => self.levels(&taken(old), &taken(new)),
        }
    }
}

/// Mixes the lanes with each other without making them louder.
#[derive(Clone, Copy, Default)]
struct Scatter {
    own: f32,
    others: f32,
}

impl Scatter {
    /// 0 leaves the lanes apart; 1 spreads each over all of them alike.
    fn new(diffusion: f32) -> Self {
        let angle = diffusion * 3f32.sqrt().atan();
        Self {
            own: angle.cos(),
            others: angle.sin() / 3f32.sqrt(),
        }
    }

    fn apply(self, [a, b, c, d]: Four) -> Four {
        let (x, y) = (self.own, self.others);
        [
            x * a + y * (b - c + d),
            x * b + y * (c + d - a),
            x * c + y * (a - b + d),
            x * d - y * (a + b + c),
        ]
    }

    /// As [`apply`](Self::apply), with every lane bounced to the opposite one first.
    fn bounce(self, [a, b, c, d]: Four) -> Four {
        self.apply([d, c, b, a])
    }
}

/// An all-pass whose lanes are scattered on their way round.
struct Diffuser {
    line: Line,
}

impl Diffuser {
    fn run(
        &mut self,
        now: usize,
        blend: Blend,
        [old, new]: [&[usize; 4]; 2],
        (strength, scatter): (f32, Scatter),
        lanes: Four,
    ) -> Four {
        let one = &[1.0; 4];
        let was = blend.read(&self.line, now, (old, one), (new, one));
        let out: Four = std::array::from_fn(|lane| was[lane] - strength * lanes[lane]);
        let kept = std::array::from_fn(|lane| lanes[lane] + strength * out[lane]);
        self.line.put(now, scatter.apply(kept));
        out
    }
}

/// A high and a low shelf, one after the other.
#[derive(Clone, Copy, Default)]
struct Filter {
    shelves: [Shelf; 2],
    memory: [Memory; 2],
}

impl Filter {
    fn run(&mut self, x: f32) -> f32 {
        let [high, low] = &mut self.memory;
        self.shelves[1].run(low, self.shelves[0].run(high, x))
    }
}

pub(crate) struct ReverbUnit {
    rate: f32,
    now: usize,
    /// What came in, by lane.
    input: Line,
    /// The early stage on its way to the late one.
    handover: Line,
    early_diffuser: Diffuser,
    echoes: Line,
    late_diffuser: Diffuser,
    loops: Line,
    /// The tone of what comes in, and of what goes round in the late stage.
    tone: [Filter; 4],
    damping: [Filter; 4],
    scatter: Scatter,
    diffuser_strength: f32,
    old: Paths,
    new: Paths,
    /// Frames of the takeover that are left.
    changing: usize,
    /// Frames in a row that were silent all through.
    silent: usize,
}

impl ReverbUnit {
    pub(crate) fn new(settings: &Reverb, rate: f32) -> Self {
        let frames = |seconds: f32| (seconds * rate).ceil() as usize;
        let most = stretch(1.0);
        let mut unit = Self {
            rate,
            now: 0,
            // The longest delays the effect's settings allow.
            input: Line::new(frames(0.3 + EARLY_TAPS[3] * most)),
            handover: Line::new(frames(0.1 + (LATE_LOOPS[3] - LATE_LOOPS[0]) / 4.0 * most)),
            early_diffuser: Diffuser {
                line: Line::new(frames(EARLY_DIFFUSER[3] * most)),
            },
            echoes: Line::new(frames(EARLY_ECHOES[3] * most)),
            late_diffuser: Diffuser {
                line: Line::new(frames(LATE_DIFFUSER[3] * most)),
            },
            loops: Line::new(frames(LATE_LOOPS[3] * most) + 1),
            tone: Default::default(),
            damping: Default::default(),
            scatter: Scatter::default(),
            diffuser_strength: 0.0,
            old: Paths::default(),
            new: Paths::default(),
            changing: 0,
            silent: usize::MAX,
        };
        unit.tune(settings);
        unit
    }

    /// Takes other settings. What sounds already goes on, and fades over to them.
    pub(crate) fn tune(&mut self, r: &Reverb) {
        let rate = self.rate;
        let turn = |frequency: f32| (frequency / rate).min(0.49);
        let (high, low) = (turn(r.hf_reference), turn(r.lf_reference));
        for lane in &mut self.tone {
            lane.shelves = [Shelf::high(r.gain_hf, high), Shelf::low(r.gain_lf, low)];
        }
        self.scatter = Scatter::new(r.diffusion);
        self.diffuser_strength = 0.5f32.sqrt() * r.diffusion * r.diffusion;

        let size = stretch(r.density);
        let whole = |seconds: Four| seconds.map(|s| (s * rate) as usize);
        let sized = |lengths: Four| lengths.map(|l| l * size);
        let late_step = |l: f32| (l - LATE_LOOPS[0]) / 4.0 * size + r.late_delay;

        let [low_decay, high_decay] = [r.decay_lf_ratio, r.high_decay_ratio()]
            .map(|ratio| (r.decay_time * ratio).clamp(0.1, 20.0));
        let around = mean(&LATE_LOOPS) + mean(&LATE_DIFFUSER);
        // The late stage starts softer the longer it lasts, so that its loudness stays the same. The
        // time counted is that of each band by its width, of 20 kHz in all.
        let width = rate / 20_000.0;
        let lasting = low * width * low_decay
            + (high - low) * width * r.decay_time
            + (1.0 - high * width) * high_decay;
        let start = (1.0 - left_after(around * size, lasting).powi(2)).sqrt();
        let mut feedback_level = [0.0; 4];
        for lane in 0..4 {
            // The diffuser's own loss is counted in: with little diffusion each lane goes through a
            // delay of its own there, with much through all of them.
            let own = LATE_DIFFUSER[lane];
            let diffuser = own + (mean(&LATE_DIFFUSER) - own) * r.diffusion;
            let length = (LATE_LOOPS[lane] + diffuser) * size;
            let level = left_after(length, r.decay_time);
            feedback_level[lane] = level;
            self.damping[lane].shelves = [
                Shelf::high(left_after(length, high_decay) / level, high),
                Shelf::low(left_after(length, low_decay) / level, low),
            ];
        }

        // A change that comes during another starts from where that was going.
        self.old = self.new;
        self.new = Paths {
            early_tap: whole(EARLY_TAPS.map(|l| l * size + r.reflections_delay)),
            early_level: sized(EARLY_TAPS).map(|l| left_after(l, r.decay_time)),
            early_diffuser: whole(sized(EARLY_DIFFUSER)),
            echo: whole(sized(EARLY_ECHOES)),
            echo_level: sized(EARLY_ECHOES).map(|l| left_after(l, r.decay_time)),
            late_tap: whole(LATE_LOOPS.map(late_step)),
            late_level: feedback_level.map(|level| level * start),
            late_diffuser: whole(sized(LATE_DIFFUSER)),
            feedback: sized(LATE_LOOPS).map(|l| (l * rate + 0.5) as usize),
            feedback_level,
            early_ears: ears_of(r.reflections_pan, r.reflections_gain * r.gain),
            late_ears: ears_of(r.late_pan, r.late_gain * r.gain),
        };
        for (old, new) in [
            (&mut self.old.early_ears, &self.new.early_ears),
            (&mut self.old.late_ears, &self.new.late_ears),
        ] {
            for (old, new) in old.iter_mut().flatten().zip(new.iter().flatten()) {
                *old = ramp_from(*old, *new, TAKEOVER);
            }
        }
        self.changing = TAKEOVER;
    }

    /// One frame: what the sounds send, in ambisonics, and what is heard of the room.
    pub(crate) fn tick(&mut self, sent: Four) -> [f32; 2] {
        if self.is_asleep(&sent) {
            return [0.0; 2];
        }
        let now = self.now;
        self.now = now.wrapping_add(1);
        let blend = Blend {
            part: (self.changing > 0).then(|| {
                self.changing -= 1;
                1.0 - self.changing as f32 / TAKEOVER as f32
            }),
        };
        let (old, new) = (&self.old, &self.new);

        let mut lanes = to_lanes(sent);
        for (lane, filter) in lanes.iter_mut().zip(&mut self.tone) {
            *lane = filter.run(*lane);
        }
        self.input.put(now, lanes);

        let diffusion = (self.diffuser_strength, self.scatter);
        let direct = blend.read(
            &self.input,
            now,
            (&old.early_tap, &old.early_level),
            (&new.early_tap, &new.early_level),
        );
        let delays = [&old.early_diffuser, &new.early_diffuser];
        let direct = self
            .early_diffuser
            .run(now, blend, delays, diffusion, direct);
        let echo = blend.read(
            &self.echoes,
            now,
            (&old.echo, &old.echo_level),
            (&new.echo, &new.echo_level),
        );
        let [a, b, c, d] = direct;
        self.echoes.put(now, [d, c, b, a]);
        let early = std::array::from_fn(|lane| direct[lane] + echo[lane]);
        self.handover.put(now, self.scatter.bounce(early));

        let fresh = blend.read(
            &self.handover,
            now,
            (&old.late_tap, &old.late_level),
            (&new.late_tap, &new.late_level),
        );
        let again = blend.read(
            &self.loops,
            now,
            (&old.feedback, &old.feedback_level),
            (&new.feedback, &new.feedback_level),
        );
        let damped = std::array::from_fn(|lane| self.damping[lane].run(fresh[lane] + again[lane]));
        let delays = [&old.late_diffuser, &new.late_diffuser];
        let late = self
            .late_diffuser
            .run(now, blend, delays, diffusion, damped);
        self.loops.put(now, self.scatter.bounce(late));

        let quiet = early.iter().chain(&late).all(|x| x.abs() < 1e-9);
        self.silent = if quiet {
            self.silent.saturating_add(1)
        } else {
            0
        };

        // How loud it comes out is one frame behind.
        let blend = Blend {
            part: blend.part.map(|t| t - 1.0 / TAKEOVER as f32),
        };
        let mut heard = [0.0; 2];
        for (lanes, old, new) in [
            (early, &old.early_ears, &new.early_ears),
            (late, &old.late_ears, &new.late_ears),
        ] {
            for (channel, x) in from_lanes(lanes).into_iter().enumerate() {
                for (ear, sum) in heard.iter_mut().enumerate() {
                    *sum += x * blend.level(old[channel][ear], new[channel][ear]);
                }
            }
        }
        heard
    }

    /// Whether nothing comes in and nothing is left to be heard. Once nothing has been longer than
    /// its longest delays, there is no work to do, and the tail does not go on in numbers too
    /// small for the processor to be quick with.
    fn is_asleep(&mut self, sent: &Four) -> bool {
        if *sent != [0.0; 4] {
            self.silent = self.silent.min(1);
            return false;
        }
        if self.silent < self.rate as usize {
            return false;
        }
        self.changing = self.changing.saturating_sub(1);
        true
    }
}

/// Where a gain sets out from on its way to `to`: OpenAL Soft goes there at once if it would move by
/// next to nothing in each of the `frames`.
pub(crate) fn ramp_from(from: f32, to: f32, frames: usize) -> f32 {
    if (to - from).abs() / frames as f32 > f32::EPSILON {
        from
    } else {
        to
    }
}

fn to_lanes(b: Four) -> Four {
    let scale = 1.0 / 12f32.sqrt();
    CORNERS.map(|corner| corner.iter().zip(&b).map(|(c, x)| c * x).sum::<f32>() * scale)
}

fn from_lanes(lanes: Four) -> Four {
    let scale = 0.75f32.sqrt();
    std::array::from_fn(|channel| {
        let sum: f32 = (0..4)
            .map(|lane| CORNERS[lane][channel] * lanes[lane])
            .sum();
        sum * scale
    })
}

/// How loud each ambisonic channel is in the two ears: OpenAL Soft's plain stereo decoder.
pub(crate) fn decode([all, left, _, front]: Four) -> [f32; 2] {
    let middle = 0.5 * all + 0.055_230_564 * front;
    let side = 0.288_675_13 * left;
    [middle + side, middle - side]
}

/// [`decode`] for a stage of the reverb that comes from the direction `pan` (right, up, front) the
/// more the longer that is, up to 1, with `gain`.
fn ears_of(pan: [f32; 3], gain: f32) -> [[f32; 2]; 4] {
    let length = pan.iter().map(|x| x * x).sum::<f32>().sqrt();
    let [right, up, front] = pan.map(|x| x / length.max(1.0) * 3f32.sqrt());
    let spread = 1.0 - length.min(1.0);
    let channels: [Four; 4] = [
        [1.0, -right, up, front],
        [0.0, spread, 0.0, 0.0],
        [0.0, 0.0, spread, 0.0],
        [0.0, 0.0, 0.0, spread],
    ];
    channels.map(|channel| decode(channel).map(|ear| ear * gain))
}

#[cfg(test)]
pub(crate) mod tests;
