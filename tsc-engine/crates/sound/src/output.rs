//! Writing the mixed sound to a WAV file. Playing it is `pipe` on Linux and `device` elsewhere.

use std::io::{self, Write};

/// Writes interleaved stereo float samples as a 16-bit PCM WAV file.
pub fn write_wav<W: Write>(mut w: W, rate: u32, samples: &[f32]) -> io::Result<()> {
    let bytes = (samples.len() * 2) as u32;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + bytes).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&rate.to_le_bytes())?;
    w.write_all(&(rate * 4).to_le_bytes())?;
    w.write_all(&4u16.to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&bytes.to_le_bytes())?;
    for s in samples {
        w.write_all(&to_i16(*s).to_le_bytes())?;
    }
    Ok(())
}

pub(crate) fn to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_and_data() {
        let mut v = Vec::new();
        write_wav(&mut v, 48_000, &[0.0, 1.0, -1.0, 0.5]).unwrap();
        assert_eq!(&v[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(v[40..44].try_into().unwrap()), 8);
        assert_eq!(i16::from_le_bytes(v[46..48].try_into().unwrap()), 32767);
        assert_eq!(i16::from_le_bytes(v[48..50].try_into().unwrap()), -32767);
        assert_eq!(v.len(), 44 + 8);
    }
}
