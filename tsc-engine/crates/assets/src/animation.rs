//! Reads `.ban` animations: keyframes for the named nodes of a model, and samples them.
//!
//! Spec: `tsc-spec/specs/formats/ban.md`.

use crate::Error;

/// Keys per second in every file.
const KEY_RATE: f32 = 30.0;
const HEADER: usize = 88;
/// The version number every file starts with.
const VERSION: f32 = 0.4;
const RECORD: usize = 76;

/// Keyframes for the nodes of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub name: String,
    /// Seconds.
    pub duration: f32,
    pub tracks: Vec<Track>,
}

/// What one node does. Where a list is empty, the node keeps its own value.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Matches the name of a model's transform.
    pub node: String,
    /// The node is mirrored: its scale is -1 on every axis.
    pub mirrored: bool,
    /// Metres, evenly spaced over the duration.
    pub translations: Vec<[f32; 3]>,
    /// Evenly spaced over the duration.
    pub rotations: Vec<RotationKey>,
}

/// A quaternion `[x, y, z, w]` as stored: `negate` says the key is stored as the opposite
/// quaternion, so that neighbouring keys lie on the same side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationKey {
    pub quaternion: [f32; 4],
    pub negate: bool,
}

/// A node's pose at one time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose<'a> {
    pub node: &'a str,
    pub translation: Option<[f32; 3]>,
    /// A unit quaternion `[x, y, z, w]`.
    pub rotation: Option<[f32; 4]>,
    pub mirrored: bool,
}

impl Animation {
    /// The pose of every node at `time` seconds, which is held at the ends.
    pub fn sample(&self, time: f32) -> impl Iterator<Item = Pose<'_>> {
        let time = time.clamp(0.0, self.duration);
        let (key, fraction) = key_at(time);
        self.tracks.iter().map(move |track| Pose {
            node: &track.node,
            translation: translation_at(&track.translations, key, fraction),
            rotation: rotation_at(&track.rotations, key, fraction),
            mirrored: track.mirrored,
        })
    }
}

/// The key a time falls on and how far it is towards the next. A time within a thousandth of a
/// key of the next one counts as being on it (as the game does).
fn key_at(time: f32) -> (usize, f32) {
    let position = time * KEY_RATE;
    let key = position.floor();
    let fraction = position - key;
    if 1.0 - fraction < 0.001 {
        (key as usize + 1, 0.0)
    } else {
        (key as usize, fraction)
    }
}

/// Where to read the keys of a track: the one `key` and the one after it, held at the ends.
fn neighbours(count: usize, key: usize, fraction: f32) -> (usize, Option<usize>) {
    let before = key.min(count - 1);
    if fraction < 0.001 || key + 2 > count {
        (before, None)
    } else {
        (before, Some(before + 1))
    }
}

fn translation_at(keys: &[[f32; 3]], key: usize, fraction: f32) -> Option<[f32; 3]> {
    if keys.is_empty() {
        return None;
    }
    let (before, after) = neighbours(keys.len(), key, fraction);
    let a = keys[before];
    Some(match after.filter(|_| keys.len() > 1) {
        None => a,
        Some(after) => std::array::from_fn(|i| a[i] * (1.0 - fraction) + keys[after][i] * fraction),
    })
}

fn rotation_at(keys: &[RotationKey], key: usize, fraction: f32) -> Option<[f32; 4]> {
    if keys.is_empty() {
        return None;
    }
    let (before, after) = neighbours(keys.len(), key, fraction);
    let first = keys[before];
    let flip = |key: RotationKey, factor: f32| {
        let factor = if key.negate { -factor } else { factor };
        key.quaternion.map(|v| v * factor)
    };
    let blended = match after.filter(|_| keys.len() > 1) {
        None => flip(first, 1.0),
        Some(after) => {
            // The game flips only the first key, and takes the second as it is.
            let (a, b) = (flip(first, 1.0 - fraction), keys[after].quaternion);
            std::array::from_fn(|i| a[i] + b[i] * fraction)
        }
    };
    let length = blended.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [x, y, z, w] = if length > 0.0 {
        blended.map(|v| v / length)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    // The keys hold the inverse of the turn they stand for: with them as they are, a speedometer
    // needle runs from 0 to 100 the wrong way round (checked on the Class 156 cab).
    Some([-x, -y, -z, w])
}

/// Reads a `.ban` file.
pub fn read_animation(bytes: &[u8]) -> Result<Animation, Error> {
    let short = Error::Inconsistent("animation file is cut short");
    if bytes.len() < HEADER {
        return Err(short);
    }
    if f32_at(bytes, 0) != VERSION {
        return Err(Error::Inconsistent("animation file is not version 0.4"));
    }
    let name = text(&bytes[8..72]);
    let duration = f32_at(bytes, 72);
    let count = u32_at(bytes, 76) as usize;
    if !duration.is_finite() || duration < 0.0 {
        return Err(Error::Inconsistent(
            "animation duration is not a length of time",
        ));
    }
    let records = count
        .checked_mul(RECORD)
        .and_then(|size| size.checked_add(HEADER))
        .filter(|&end| end <= bytes.len())
        .ok_or_else(|| short.clone())?;

    let mut data = records;
    let mut tracks = Vec::with_capacity(count);
    for index in 0..count {
        let record = &bytes[HEADER + index * RECORD..][..RECORD];
        let translation_keys = u32_at(record, 32) as usize;
        let rotation_keys = u32_at(record, 36) as usize;
        let step = [0, 1, 2].map(|i| f32_at(record, 48 + 4 * i));
        let base = [0, 1, 2].map(|i| f32_at(record, 60 + 4 * i));
        let mirrored = u32_at(record, 72) & 1 != 0;

        let size = translation_keys
            .checked_mul(4)
            .zip(rotation_keys.checked_mul(6))
            .and_then(|(t, r)| t.checked_add(r))
            .ok_or_else(|| short.clone())?;
        let block = bytes
            .get(data..)
            .and_then(|rest| rest.get(..size))
            .ok_or_else(|| short.clone())?;
        let (moves, turns) = block.split_at(translation_keys * 4);

        let translations = moves
            .as_chunks::<4>()
            .0
            .iter()
            .map(|key| {
                let raw = u32::from_le_bytes([key[0], key[1], key[2], key[3]]);
                // X is the top 11 bits, Y the middle 11 and Z the bottom 10.
                let raw = [raw >> 21, (raw >> 10) & 0x7ff, raw & 0x3ff];
                std::array::from_fn(|i| base[i] + step[i] * raw[i] as f32)
            })
            .collect();
        let rotations = turns
            .as_chunks::<6>()
            .0
            .iter()
            .map(|key| {
                let word = |i: usize| u16::from_le_bytes([key[2 * i], key[2 * i + 1]]);
                rotation(word(0), word(1), word(2))
            })
            .collect();

        tracks.push(Track {
            node: text(&record[..32]),
            mirrored,
            translations,
            rotations,
        });
        data += size.next_multiple_of(4);
    }
    Ok(Animation {
        name,
        duration,
        tracks,
    })
}

/// X and Y have 15 bits and Z 16, each spread over -1 to 1. The top bit of the first word is the
/// sign of W, and the top bit of the second says the key is stored negated.
fn rotation(a: u16, b: u16, c: u16) -> RotationKey {
    let x = (f32::from(a & 0x7fff) - 16384.0) / 16384.0;
    let y = (f32::from(b & 0x7fff) - 16384.0) / 16384.0;
    let z = (f32::from(c) - 32768.0) / 32768.0;
    let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
    RotationKey {
        quaternion: [x, y, z, if a & 0x8000 != 0 { -w } else { w }],
        negate: b & 0x8000 != 0,
    }
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(bytes, at))
}

#[cfg(test)]
mod tests;
