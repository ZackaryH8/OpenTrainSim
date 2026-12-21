//! Getting the mixed sound out: a WAV file, or a pipe to the system's player.

use std::io::{self, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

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

fn to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// Plays raw 16-bit stereo through whichever of `pw-cat`, `paplay` or `aplay` is installed. The
/// machine this is built on has no sound-library development files, so nothing is linked.
pub struct Player {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl Player {
    pub fn start(rate: u32) -> io::Result<Self> {
        let rate_s = rate.to_string();
        let rate_flag = format!("--rate={rate}");
        let candidates: [(&str, Vec<&str>); 3] = [
            (
                "pw-cat",
                vec![
                    "--playback",
                    "--format",
                    "s16",
                    "--rate",
                    &rate_s,
                    "--channels",
                    "2",
                    "-",
                ],
            ),
            (
                "paplay",
                vec!["--raw", "--format=s16le", "--channels=2", &rate_flag],
            ),
            (
                "aplay",
                vec!["-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", &rate_s],
            ),
        ];
        let mut last = io::Error::new(io::ErrorKind::NotFound, "no audio player found");
        for (program, args) in candidates {
            match Command::new(program)
                .args(&args)
                .stdin(Stdio::piped())
                .spawn()
            {
                Ok(mut child) => {
                    let stdin = child.stdin.take();
                    return Ok(Self { child, stdin });
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let mut buf = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            buf.extend_from_slice(&to_i16(*s).to_le_bytes());
        }
        stdin.write_all(&buf)
    }

    /// Lets what was written finish playing.
    pub fn finish(mut self) -> io::Result<()> {
        drop(self.stdin.take());
        self.child.wait().map(|_| ())
    }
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
