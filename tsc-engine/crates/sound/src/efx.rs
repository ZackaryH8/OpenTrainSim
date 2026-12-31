//! The environment effects: cab occlusion (a low-pass on the direct sound and on the send to the
//! room) and the track's reverb (spec: `sound.md`, "Effects"; IDA `0x180d149c0`, `0x180d14dd0`,
//! conversions at `0x18057f6f0` and `0x18057f3a0`).
//!
//! The game hands both to OpenAL's EFX extension. This engine mixes in software: `tone.rs` has the
//! filters and `reverb.rs` the reverb.

use std::ops::RangeInclusive;

use serz::Element;
use serz::lookup;

use crate::reverb::{FADED, SOUND};
use crate::tone::Tone;

fn mb_to_gain(mb: f32) -> f32 {
    // EAX works in hundredths of a decibel; -10000 is silence.
    if mb == -10_000.0 {
        0.0
    } else {
        10f32.powf(mb / 2000.0)
    }
}

fn document(bytes: &[u8]) -> Option<serz::Document> {
    if bytes.starts_with(b"SERZ") {
        serz::read(bytes).ok()?
    } else {
        serz::read_xml(std::str::from_utf8(bytes).ok()?).ok()?
    }
}

/// The first element of a class, at any depth.
fn find<'a>(e: &'a Element, class: &str) -> Option<&'a Element> {
    if e.name.replace("::", "-") == class {
        return Some(e);
    }
    e.children.iter().find_map(|n| match n {
        serz::Node::Element(x) => find(x, class),
        _ => None,
    })
}

/// An EFX low-pass filter: a gain, and what high frequencies are multiplied by on top of it.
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
        Self::from_element(find(&document(bytes)?.root, "cCabOcclusionBlueprint")?)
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
    /// Where the reflections and the late part come from: right, up, front.
    pub reflections_pan: [f32; 3],
    pub reverb_pan: [f32; 3],
}

/// What OpenAL's EFX reverb takes (IDA `0x18057f3a0`): gains linear, times in seconds. The echo and the
/// modulation are left out: OpenAL Soft 1.20.1 takes them and does nothing with them.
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
    pub air_absorption_gain_hf: f32,
    pub hf_reference: f32,
    pub lf_reference: f32,
    pub room_rolloff_factor: f32,
    pub decay_hf_limit: bool,
    /// Right, up, front.
    pub reflections_pan: [f32; 3],
    pub late_pan: [f32; 3],
}

impl EaxReverb {
    /// Reads a reverb blueprint file (`.bin` or `.xml`). `None` if it is not one.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        Self::from_element(find(&document(bytes)?.root, "cReverbEffectBlueprint")?)
    }

    /// Reads the fields of a `cReverbEffectBlueprint` element.
    pub fn from_element(e: &Element) -> Option<Self> {
        let f = |n: &str| lookup::value(e, n).and_then(lookup::float);
        let i = |n: &str| {
            lookup::value(e, n)
                .and_then(lookup::integer)
                .map(|v| v as i32)
        };
        let pan = |n: &str| ["X", "Y", "Z"].map(|axis| f(&format!("{n}Pan{axis}")).unwrap_or(0.0));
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
            reflections_pan: pan("Reflections"),
            reverb_pan: pan("Reverb"),
        })
    }

    /// What the effect is set to. OpenAL refuses a value out of its range, and the effect keeps the
    /// one it starts with: `Reverb_Under_Bridges` asks for a roll-off of 100 and gets none.
    pub fn to_efx(&self) -> Reverb {
        let within = |value: f32, range: RangeInclusive<f32>, otherwise: f32| {
            if range.contains(&value) {
                value
            } else {
                otherwise
            }
        };
        let level = |mb: i32| mb_to_gain(mb as f32);
        // The room's size cubed over 16, at most 1.
        let density = (self.environment_size.powi(3) * 0.0625).min(1.0);
        Reverb {
            density: within(density, 0.0..=1.0, 1.0),
            diffusion: within(self.environment_diffusion, 0.0..=1.0, 1.0),
            gain: within(level(self.room), 0.0..=1.0, 0.32),
            gain_hf: within(level(self.room_hf), 0.0..=1.0, 0.89),
            gain_lf: within(level(self.room_lf), 0.0..=1.0, 1.0),
            decay_time: within(self.decay_time, 0.1..=20.0, 1.49),
            decay_hf_ratio: within(self.decay_hf_ratio, 0.1..=2.0, 0.83),
            decay_lf_ratio: within(self.decay_lf_ratio, 0.1..=2.0, 1.0),
            reflections_gain: within(level(self.reflections), 0.0..=3.16, 0.05),
            reflections_delay: within(self.reflections_delay, 0.0..=0.3, 0.007),
            late_gain: within(level(self.reverb), 0.0..=10.0, 1.26),
            late_delay: within(self.reverb_delay, 0.0..=0.1, 0.011),
            air_absorption_gain_hf: within(mb_to_gain(self.air_absorption_hf), 0.892..=1.0, 0.994),
            hf_reference: within(self.hf_reference, 1000.0..=20_000.0, 5000.0),
            lf_reference: within(self.lf_reference, 20.0..=1000.0, 250.0),
            room_rolloff_factor: within(self.room_rolloff_factor, 0.0..=10.0, 0.0),
            decay_hf_limit: self.decay_hf_limit,
            reflections_pan: self.reflections_pan,
            late_pan: self.reverb_pan,
        }
    }
}

impl Reverb {
    /// How much faster the high frequencies fade, no slower than the air lets them if that is asked
    /// for.
    pub(crate) fn high_decay_ratio(&self) -> f32 {
        let air = self.air_absorption_gain_hf;
        if !self.decay_hf_limit || air >= 1.0 {
            return self.decay_hf_ratio;
        }
        let most = 1.0 / (air.log(FADED) * self.decay_time * SOUND);
        self.decay_hf_ratio.min(most)
    }

    /// What is left of what a source sends once it has gone `metres` more than its reference
    /// distance, and what its tone is then.
    pub(crate) fn on_the_way(&self, metres: f32) -> (f32, Tone) {
        let left = |reach: f32| FADED.powf(metres / reach);
        let reach = self.decay_time * SOUND;
        let mut high_reach = reach * self.decay_hf_ratio;
        if self.decay_hf_limit && self.air_absorption_gain_hf < 1.0 {
            high_reach = high_reach.min(FADED.log(self.air_absorption_gain_hf));
        }
        let gain = left(reach);
        if gain <= 0.0 {
            return (0.0, Tone::FLAT);
        }
        let tone = Tone {
            high: (left(high_reach) / gain).min(1.0),
            low: (left(reach * self.decay_lf_ratio) / gain).min(1.0),
        };
        (gain, tone)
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
            reflections_pan: [0.0; 3],
            reverb_pan: [0.0; 3],
        };
        let r = e.to_efx();
        assert_eq!(r.density, 0.5, "2 cubed over 16");
        assert!((r.gain - 10f32.powf(-0.5)).abs() < 1e-6);
        assert_eq!(r.gain_hf, 0.0);
        assert_eq!(r.gain_lf, 1.0);
        assert!((r.late_gain - 10f32.powf(-2.0)).abs() < 1e-6);
        assert!(r.decay_hf_limit);
    }
}
