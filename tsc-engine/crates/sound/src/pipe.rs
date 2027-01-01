//! Playing on Linux: a pipe to the system's player.

use std::io::{self, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

use crate::output::to_i16;

/// Bytes the pipe to the player holds. `write` waits while it is full, so this much is how far behind
/// the sound is at least: 85 ms, two of the largest reads of `pw-cat`. Linux gives four times as
/// much.
const PIPE: usize = 16 * 1024;

/// Plays raw 16-bit stereo through whichever of `pw-cat`, `paplay` or `aplay` is installed. The
/// machine this is built on has no sound-library development files, so nothing is linked.
pub struct Player {
    child: Child,
    stdin: Option<ChildStdin>,
    /// The samples as the player takes them.
    bytes: Vec<u8>,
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
                    if let Some(stdin) = &stdin
                        && let Err(error) = rustix::pipe::fcntl_setpipe_size(stdin, PIPE)
                    {
                        eprintln!("sound: it will be late ({error})");
                    }
                    return Ok(Self {
                        child,
                        stdin,
                        bytes: Vec::new(),
                    });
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
        self.bytes.clear();
        let bytes = samples.iter().flat_map(|s| to_i16(*s).to_le_bytes());
        self.bytes.extend(bytes);
        stdin.write_all(&self.bytes)
    }

    /// Lets what was written finish playing.
    pub fn finish(mut self) -> io::Result<()> {
        drop(self.stdin.take());
        self.child.wait().map(|_| ())
    }
}
