//! The environment effects: cab occlusion (a low-pass on the direct sound and on the send to the
//! room) and the track's reverb (spec: `sound.md`, "Effects"; IDA `0x180d149c0`, `0x180d14dd0`,
//! conversions at `0x18057f6f0` and `0x18057f3a0`).
//!
//! The game hands both to OpenAL's EFX extension. This engine mixes in software, so the filter and
//! the reverb are our own simple implementations of the same parameters.

use serz::Element;
use serz::lookup;

fn mb_to_gain(mb: f32) -> f32 {
    // EAX works in hundredths of a decibel; -10000 is silence.
    if mb == -10_000.0 {
        0.0
    } else {
        10f32.powf(mb / 2000.0)
    }
}

/// An EFX low-pass filter: a gain, and the gain at high frequencies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LowPass {
    pub gain: f32,
    pub gain_hf: f32,
}

impl LowPass {
    pub const NONE: Self = Self {
        gain: 1.0,
        gain_hf: 1.0,
    };
}

/// `cCabOcclusionBlueprint`: how much the cab shuts the outside out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Occlusion {
    /// Hundredths of a decibel (negative).
    pub occlusion: i32,
    pub lf_ratio: f32,
    pub room_ratio: f32,
    pub direct_ratio: f32,
}

impl Occlusion {
    /// Reads a cab occlusion blueprint file (`.bin` or `.xml`). `None` if it is not one.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let document = if bytes.starts_with(b"SERZ") {
            serz::read(bytes).ok()?
        } else {
            serz::read_xml(std::str::from_utf8(bytes).ok()?).ok()?
        }?;
        fn find<'a>(e: &'a Element, class: &str) -> Option<&'a Element> {
            if e.name.replace("::", "-") == class {
                return Some(e);
            }
            e.children.iter().find_map(|n| match n {
                serz::Node::Element(x) => find(x, class),
                _ => None,
            })
        }
        Self::from_element(find(&document.root, "cCabOcclusionBlueprint")?)
    }

    /// Reads a `cCabOcclusionBlueprint` element (the blueprint's own element, not the loader).
    pub fn from_element(e: &Element) -> Option<Self> {
        let f = |n: &str| lookup::value(e, n).and_then(lookup::float);
        Some(Self {
            occlusion: lookup::value(e, "Occlusion").and_then(lookup::integer)? as i32,
            lf_ratio: f("OcclusionLFratio")?,
            room_ratio: f("OcclusionRoomRatio")?,
            direct_ratio: f("OcclusionDirectRatio")?,
        })
    }

    /// The filters on the direct sound and on the send to the room (IDA `0x18057f6f0`). With
    /// `o` the occlusion, `l` the low-frequency ratio and `d` or `r` the direct or room ratio:
    /// gain = `10^(o · max(l·x, l+x-1) / 2000)` and gain at high frequencies = `10^(o · x / 2000)`.
    pub fn filters(&self) -> (LowPass, LowPass) {
        let o = self.occlusion as f32;
        let part = |x: f32| LowPass {
            gain: mb_to_gain(o * (self.lf_ratio * x).max(self.lf_ratio + x - 1.0)),
            gain_hf: mb_to_gain(o * x),
        };
        (part(self.direct_ratio), part(self.room_ratio))
    }
}

/// A reverb in EAX terms (`cReverbEffectBlueprint`; levels in hundredths of a decibel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EaxReverb {
    pub environment_size: f32,
    pub environment_diffusion: f32,
    pub room: i32,
    pub room_hf: i32,
    pub room_lf: i32,
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    pub decay_lf_ratio: f32,
    pub reflections: i32,
    pub reflections_delay: f32,
    pub reverb: i32,
    pub reverb_delay: f32,
    pub echo_time: f32,
    pub echo_depth: f32,
    pub modulation_time: f32,
    pub modulation_depth: f32,
    pub air_absorption_hf: f32,
    pub hf_reference: f32,
    pub lf_reference: f32,
    pub room_rolloff_factor: f32,
    /// Bit 5 of the EAX flags: the decay at high frequencies is limited by the air.
    pub decay_hf_limit: bool,
}

/// What OpenAL's EFX reverb takes (IDA `0x18057f3a0`): gains linear, times in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reverb {
    pub density: f32,
    pub diffusion: f32,
    pub gain: f32,
    pub gain_hf: f32,
    pub gain_lf: f32,
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    pub decay_lf_ratio: f32,
    pub reflections_gain: f32,
    pub reflections_delay: f32,
    pub late_gain: f32,
    pub late_delay: f32,
    pub echo_time: f32,
    pub echo_depth: f32,
    pub modulation_time: f32,
    pub modulation_depth: f32,
    pub air_absorption_gain_hf: f32,
    pub hf_reference: f32,
    pub lf_reference: f32,
    pub room_rolloff_factor: f32,
    pub decay_hf_limit: bool,
}

impl EaxReverb {
    /// Reads the fields of a `cReverbEffectBlueprint` element. Panning is left out: it is
    /// copied by the game but this mixer has one reverb channel.
    pub fn from_element(e: &Element) -> Option<Self> {
        let f = |n: &str| lookup::value(e, n).and_then(lookup::float);
        let i = |n: &str| {
            lookup::value(e, n)
                .and_then(lookup::integer)
                .map(|v| v as i32)
        };
        // The scale and limit flags are separate booleans in the file, bit 5 is the limit.
        let limit = lookup::boolean(e, "ReverbDecayHFlimit").unwrap_or(false);
        Some(Self {
            environment_size: f("EnvironmentSize")?,
            environment_diffusion: f("EnvironmentDiffusion")?,
            room: i("Room")?,
            room_hf: i("RoomHF")?,
            room_lf: i("RoomLF")?,
            decay_time: f("DecayTime")?,
            decay_hf_ratio: f("DecayHFratio")?,
            decay_lf_ratio: f("DecayLFratio")?,
            reflections: i("Reflections")?,
            reflections_delay: f("ReflectionsDelay")?,
            reverb: i("Reverb")?,
            reverb_delay: f("ReverbDelay")?,
            echo_time: f("EchoTime")?,
            echo_depth: f("EchoDepth")?,
            modulation_time: f("ModulationTime")?,
            modulation_depth: f("ModulationDepth")?,
            air_absorption_hf: f("AirAbsorptionHF")?,
            hf_reference: f("HFreference")?,
            lf_reference: f("LFreference")?,
            room_rolloff_factor: f("RoomRollOffFactor")?,
            decay_hf_limit: limit,
        })
    }

    pub fn to_efx(&self) -> Reverb {
        Reverb {
            // The room's size cubed over 16, at most 1.
            density: (self.environment_size.powi(3) * 0.0625).min(1.0),
            diffusion: self.environment_diffusion,
            gain: mb_to_gain(self.room as f32),
            gain_hf: mb_to_gain(self.room_hf as f32),
            gain_lf: mb_to_gain(self.room_lf as f32),
            decay_time: self.decay_time,
            decay_hf_ratio: self.decay_hf_ratio,
            decay_lf_ratio: self.decay_lf_ratio,
            reflections_gain: mb_to_gain(self.reflections as f32),
            reflections_delay: self.reflections_delay,
            late_gain: mb_to_gain(self.reverb as f32),
            late_delay: self.reverb_delay,
            echo_time: self.echo_time,
            echo_depth: self.echo_depth,
            modulation_time: self.modulation_time,
            modulation_depth: self.modulation_depth,
            air_absorption_gain_hf: mb_to_gain(self.air_absorption_hf),
            hf_reference: self.hf_reference,
            lf_reference: self.lf_reference,
            room_rolloff_factor: self.room_rolloff_factor,
            decay_hf_limit: self.decay_hf_limit,
        }
    }
}

/// A one-pole low-pass for the filters above: `gain` overall, and `gain_hf` at 5 kHz (the point
/// OpenAL's EFX filters define the high-frequency gain at; our own choice of a one-pole shape).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Smoother {
    state: [f32; 2],
}

impl Smoother {
    pub(crate) fn process(&mut self, ch: usize, x: f32, filter: LowPass, rate: f32) -> f32 {
        let ratio = if filter.gain > 0.0 {
            (filter.gain_hf / filter.gain).clamp(0.0, 1.0)
        } else {
            0.0
        };
        // |H| = 1 / sqrt(1 + (5000 / fc)^2) = ratio at 5 kHz.
        let y = if ratio >= 0.999 {
            x
        } else if ratio <= 0.0 {
            0.0
        } else {
            let fc = 5000.0 / (1.0 / (ratio * ratio) - 1.0).sqrt();
            let a = 1.0 - (-2.0 * std::f32::consts::PI * fc / rate).exp();
            self.state[ch] += a * (x - self.state[ch]);
            self.state[ch]
        };
        y * filter.gain
    }
}

/// A small reverb: reflections, then a bank of combs and all-passes for the late part, tuned by
/// the decay time. A simple stand-in for OpenAL Soft's (documented in DIFFERENCES.md).
pub(crate) struct ReverbUnit {
    params: Reverb,
    early: Delay,
    combs: [Comb; 4],
    allpass: [Allpass; 2],
}

struct Delay {
    buf: Vec<f32>,
    at: usize,
}

impl Delay {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            at: 0,
        }
    }
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.buf[self.at];
        self.buf[self.at] = x;
        self.at = (self.at + 1) % self.buf.len();
        y
    }
}

struct Comb {
    delay: Delay,
    feedback: f32,
    damp: f32,
    lp: f32,
}

impl Comb {
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.delay.buf[self.delay.at];
        self.lp += self.damp * (y - self.lp);
        self.delay.tick(x + self.lp * self.feedback);
        y
    }
}

struct Allpass(Delay);

impl Allpass {
    fn tick(&mut self, x: f32, g: f32) -> f32 {
        let d = self.0.buf[self.0.at];
        let y = d - g * x;
        self.0.tick(x + g * d);
        y
    }
}

impl ReverbUnit {
    pub(crate) fn new(params: Reverb, rate: f32) -> Self {
        let size = |seconds: f32| (seconds * rate) as usize;
        let t = params.decay_time.max(0.1);
        // Base delays in seconds, scaled by the room's density.
        let scale = 0.6 + 0.8 * params.density.clamp(0.0, 1.0);
        let combs = [0.0297, 0.0371, 0.0411, 0.0437].map(|d| {
            let len = d * scale;
            Comb {
                delay: Delay::new(size(len)),
                // Level falls 60 dB in `decay_time` seconds.
                feedback: 10f32.powf(-3.0 * len / t),
                damp: (0.5 * params.decay_hf_ratio.clamp(0.1, 2.0)).clamp(0.05, 1.0),
                lp: 0.0,
            }
        });
        Self {
            early: Delay::new(size(params.reflections_delay.max(0.0)) + 1),
            combs,
            allpass: [
                Allpass(Delay::new(size(0.005))),
                Allpass(Delay::new(size(0.0017))),
            ],
            params,
        }
    }

    /// One frame: the mono send in, the stereo reverb out (added to the mix by the caller).
    pub(crate) fn tick(&mut self, x: f32) -> [f32; 2] {
        let p = self.params;
        let early = self.early.tick(x) * p.reflections_gain;
        let late_in = x * p.late_gain;
        let mut late = 0.0;
        for (i, c) in self.combs.iter_mut().enumerate() {
            let y = c.tick(late_in);
            late += if i % 2 == 0 { y } else { -y };
        }
        let g = 0.3 + 0.4 * p.diffusion.clamp(0.0, 1.0);
        for a in &mut self.allpass {
            late = a.tick(late, g);
        }
        let wet = (early + late * 0.25) * p.gain;
        [wet, wet]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cab_occlusion_of_the_class_156() {
        // The shipped Class 156 cab: -3000, LF 0.7, room 0.75, direct 1.0.
        let o = Occlusion {
            occlusion: -3000,
            lf_ratio: 0.7,
            room_ratio: 0.75,
            direct_ratio: 1.0,
        };
        let (direct, room) = o.filters();
        assert!((direct.gain - 10f32.powf(-3000.0 * 0.7 / 2000.0)).abs() < 1e-6);
        assert!((direct.gain_hf - 10f32.powf(-1.5)).abs() < 1e-6);
        assert!((room.gain - 10f32.powf(-3000.0 * 0.525 / 2000.0)).abs() < 1e-6);
        assert!((room.gain_hf - 10f32.powf(-3000.0 * 0.75 / 2000.0)).abs() < 1e-6);
    }

    #[test]
    fn minus_10000_is_silence() {
        let o = Occlusion {
            occlusion: -10_000,
            lf_ratio: 1.0,
            room_ratio: 1.0,
            direct_ratio: 1.0,
        };
        let (d, _) = o.filters();
        assert_eq!(d.gain, 0.0);
        assert_eq!(d.gain_hf, 0.0);
    }

    #[test]
    fn eax_converts_to_efx() {
        let e = EaxReverb {
            environment_size: 2.0,
            environment_diffusion: 0.8,
            room: -1000,
            room_hf: -10_000,
            room_lf: 0,
            decay_time: 1.5,
            decay_hf_ratio: 0.8,
            decay_lf_ratio: 1.0,
            reflections: -2000,
            reflections_delay: 0.01,
            reverb: -4000,
            reverb_delay: 0.02,
            echo_time: 0.25,
            echo_depth: 0.0,
            modulation_time: 0.25,
            modulation_depth: 0.0,
            air_absorption_hf: -5.0,
            hf_reference: 5000.0,
            lf_reference: 250.0,
            room_rolloff_factor: 0.0,
            decay_hf_limit: true,
        };
        let r = e.to_efx();
        assert_eq!(r.density, 0.5, "2 cubed over 16");
        assert!((r.gain - 10f32.powf(-0.5)).abs() < 1e-6);
        assert_eq!(r.gain_hf, 0.0);
        assert_eq!(r.gain_lf, 1.0);
        assert!((r.late_gain - 10f32.powf(-2.0)).abs() < 1e-6);
        assert!(r.decay_hf_limit);
    }

    #[test]
    fn reverb_tail_decays() {
        let mut e = EaxReverb {
            environment_size: 7.5,
            environment_diffusion: 1.0,
            room: 0,
            room_hf: 0,
            room_lf: 0,
            decay_time: 0.5,
            decay_hf_ratio: 1.0,
            decay_lf_ratio: 1.0,
            reflections: 0,
            reflections_delay: 0.0,
            reverb: 0,
            reverb_delay: 0.0,
            echo_time: 0.25,
            echo_depth: 0.0,
            modulation_time: 0.25,
            modulation_depth: 0.0,
            air_absorption_hf: 0.0,
            hf_reference: 5000.0,
            lf_reference: 250.0,
            room_rolloff_factor: 0.0,
            decay_hf_limit: false,
        };
        e.decay_time = 0.5;
        let mut r = ReverbUnit::new(e.to_efx(), 8000.0);
        let energy = |from: usize, to: usize, r: &mut ReverbUnit| {
            let mut s = 0.0;
            for n in from..to {
                let y = r.tick(if n == 0 { 1.0 } else { 0.0 });
                s += y[0] * y[0];
            }
            s
        };
        let early = energy(0, 4000, &mut r);
        let late = energy(4000, 8000, &mut r);
        let later = energy(8000, 12000, &mut r);
        assert!(early > 0.0 && late < early && later < late);
    }
}
