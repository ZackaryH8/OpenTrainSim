//! Samples: `.dav` (a RIFF WAVE with every byte XORed with 0x7B) and plain `.wav`
//! (spec: `formats/dav.md`; loader: IDA `kLoud::cSampleWav` at 0x1807b7af0).

use std::fmt;

/// The XOR key of `.dav` files. It is applied by the file layer below this code in the game, so
/// it is known from the files themselves (every header in the shipped set decodes with it).
const KEY: u8 = 0x7B;

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub rate: u32,
    pub channels: u16,
    /// Interleaved, 16-bit. 8-bit data is widened; 24-bit keeps its top two bytes, as the
    /// game's buffer upload does.
    pub data: Vec<i16>,
    /// The first loop of the `smpl` chunk: first and last frame of the loop, both inclusive.
    pub loop_points: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleError {
    NotRiff,
    NoFormat,
    NoData,
    /// Only PCM with 8, 16 or 24 bits and one or two channels is played.
    Unsupported(&'static str),
}

impl fmt::Display for SampleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRiff => f.write_str("not a RIFF WAVE file"),
            Self::NoFormat => f.write_str("no fmt chunk"),
            Self::NoData => f.write_str("no data chunk"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
        }
    }
}

impl std::error::Error for SampleError {}

impl Sample {
    pub fn frames(&self) -> usize {
        self.data.len() / usize::from(self.channels.max(1))
    }

    /// The parts a sample is played in: the intro before the loop, the loop body and the outro
    /// after it, as frame ranges. A sample without loop points is one body.
    ///
    /// IDA `kLoud::cSampleWavPcOAl::postLoad`: the intro is `[0, start)`, the outro starts after
    /// the loop's last frame unless that is the sample's last frame. (The game scales these
    /// by the sample size without the channel count; frames are used here, which is the same for
    /// mono samples.)
    pub fn parts(&self) -> Parts {
        let total = self.frames();
        let (start, end) = self
            .loop_points
            .map_or((0, 0), |(s, e)| (s as usize, e as usize));
        let start = start.min(total);
        let outro_at = if end != 0 && end + 1 < total {
            end + 1
        } else {
            total
        };
        Parts {
            intro: 0..start,
            body: start..outro_at.max(start),
            outro: outro_at.max(start)..total,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub intro: std::ops::Range<usize>,
    pub body: std::ops::Range<usize>,
    pub outro: std::ops::Range<usize>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Decodes a `.dav` or `.wav` file. The two are told apart by the first four bytes.
pub fn decode(bytes: &[u8]) -> Result<Sample, SampleError> {
    if bytes.starts_with(b"RIFF") {
        parse(bytes)
    } else {
        let plain: Vec<u8> = bytes.iter().map(|b| b ^ KEY).collect();
        if plain.starts_with(b"RIFF") {
            parse(&plain)
        } else {
            Err(SampleError::NotRiff)
        }
    }
}

fn parse(b: &[u8]) -> Result<Sample, SampleError> {
    if b.get(8..12) != Some(b"WAVE") {
        return Err(SampleError::NotRiff);
    }
    // The RIFF size is wrong in many files; only the chunk sizes and the real length count.
    let mut at = 12;
    let mut format = None;
    let mut data: Option<&[u8]> = None;
    let mut loop_points = None;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let size = u32_at(b, at + 4).unwrap_or(0) as usize;
        let body = &b[(at + 8).min(b.len())..(at + 8).saturating_add(size).min(b.len())];
        match id {
            b"fmt " => {
                format = Some((
                    u16_at(body, 0).unwrap_or(0),
                    u16_at(body, 2).unwrap_or(0),
                    u32_at(body, 4).unwrap_or(0),
                    u16_at(body, 14).unwrap_or(0),
                ));
            }
            b"data" if data.is_none() => data = Some(body),
            b"smpl" => {
                // 36 bytes of header, then 24 bytes per loop: id, type, start, end, ...
                if u32_at(body, 28).unwrap_or(0) > 0
                    && let (Some(s), Some(e)) = (u32_at(body, 44), u32_at(body, 48))
                {
                    loop_points = Some((s, e));
                }
            }
            _ => {}
        }
        // Chunks are padded to an even size by the format. (The game steps by the bare size, which
        // differs only for a file with an odd-sized chunk before `data`.)
        at = at.saturating_add(8 + size + (size & 1));
    }
    let (tag, channels, rate, bits) = format.ok_or(SampleError::NoFormat)?;
    let data = data.ok_or(SampleError::NoData)?;
    if tag != 1 {
        return Err(SampleError::Unsupported("not PCM"));
    }
    if !(1..=2).contains(&channels) {
        return Err(SampleError::Unsupported("channel count"));
    }
    let samples: Vec<i16> = match bits {
        8 => data.iter().map(|&v| (i16::from(v) - 128) << 8).collect(),
        16 => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect(),
        24 => data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[1], c[2]]))
            .collect(),
        _ => return Err(SampleError::Unsupported("bit depth")),
    };
    let mut samples = samples;
    samples.truncate(samples.len() / usize::from(channels) * usize::from(channels));
    Ok(Sample {
        rate: rate.max(1),
        channels,
        data: samples,
        loop_points,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn wav(rate: u32, channels: u16, bits: u16, data: &[u8], extra: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
        out.extend(b"fmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * u32::from(channels) * u32::from(bits) / 8).to_le_bytes());
        out.extend((channels * bits / 8).to_le_bytes());
        out.extend(bits.to_le_bytes());
        out.extend(extra);
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    fn smpl(start: u32, end: u32) -> Vec<u8> {
        let mut body = vec![0u8; 36];
        body[28..32].copy_from_slice(&1u32.to_le_bytes());
        body.extend(0u32.to_le_bytes());
        body.extend(0u32.to_le_bytes());
        body.extend(start.to_le_bytes());
        body.extend(end.to_le_bytes());
        body.extend([0u8; 8]);
        let mut chunk = b"smpl".to_vec();
        chunk.extend((body.len() as u32).to_le_bytes());
        chunk.extend(body);
        chunk
    }

    #[test]
    fn dav_is_the_wave_xor_7b() {
        let plain = wav(22050, 1, 16, &[1, 0, 2, 0, 0xff, 0xff], &[]);
        let dav: Vec<u8> = plain.iter().map(|b| b ^ 0x7B).collect();
        let sample = decode(&dav).unwrap();
        assert_eq!(sample, decode(&plain).unwrap());
        assert_eq!(sample.rate, 22050);
        assert_eq!(sample.data, vec![1, 2, -1]);
        assert_eq!(sample.frames(), 3);
    }

    #[test]
    fn the_riff_size_is_not_trusted() {
        let mut plain = wav(8000, 1, 16, &[5, 0, 6, 0], &[]);
        plain[4..8].copy_from_slice(&9999u32.to_le_bytes());
        assert_eq!(decode(&plain).unwrap().data, vec![5, 6]);
        // A data chunk that claims more than the file holds is cut to what is there.
        let n = plain.len();
        plain[n - 8..n - 4].copy_from_slice(&1000u32.to_le_bytes());
        assert_eq!(decode(&plain).unwrap().data, vec![5, 6]);
    }

    #[test]
    fn sample_widths() {
        let eight = decode(&wav(8000, 1, 8, &[128, 255, 0], &[])).unwrap();
        assert_eq!(eight.data, vec![0, 127 << 8, -128 << 8]);
        // 24-bit: the low byte goes.
        let deep = decode(&wav(8000, 1, 24, &[0xaa, 0x34, 0x12], &[])).unwrap();
        assert_eq!(deep.data, vec![0x1234]);
    }

    #[test]
    fn loop_points_split_the_sample() {
        let frames: Vec<u8> = (0..10i16).flat_map(i16::to_le_bytes).collect();
        let mut file = wav(8000, 1, 16, &frames, &[]);
        file.extend(smpl(2, 6));
        let sample = decode(&file).unwrap();
        assert_eq!(sample.loop_points, Some((2, 6)));
        let p = sample.parts();
        assert_eq!((p.intro, p.body, p.outro), (0..2, 2..7, 7..10));
        // A loop that ends on the last frame has no outro.
        let mut file = wav(8000, 1, 16, &frames, &[]);
        file.extend(smpl(0, 9));
        let p = decode(&file).unwrap().parts();
        assert_eq!((p.intro, p.body, p.outro), (0..0, 0..10, 10..10));
    }

    #[test]
    fn no_loop_is_one_body() {
        let sample = decode(&wav(8000, 2, 16, &[0; 16], &[])).unwrap();
        let p = sample.parts();
        assert_eq!((p.intro, p.body, p.outro), (0..0, 0..4, 4..4));
    }

    #[test]
    fn rubbish_is_an_error() {
        assert_eq!(decode(b"hello world, not audio"), Err(SampleError::NotRiff));
        assert!(decode(b"").is_err());
    }
}
