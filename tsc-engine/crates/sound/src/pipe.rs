//! Playing on Linux: a pipe to the system's player.

use std::io::{self, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

use crate::output::to_i16;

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
