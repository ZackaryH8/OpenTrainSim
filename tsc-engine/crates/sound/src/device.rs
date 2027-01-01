//! Playing on Windows and macOS: the default output device, through cpal (WASAPI, CoreAudio).

use std::io;
use std::sync::{Arc, Condvar, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, Stream};

use crate::feed::{Feed, Shared, lock};
use crate::playback::duration;
use crate::queue::Queue;

pub struct Player {
    feed: Feed<Stream>,
    rate: u32,
}

impl Player {
    /// Plays interleaved stereo at `rate`. With no device yet, or none any more, what is written
    /// is dropped until there is one, so this and `write` do not fail.
    pub fn start(rate: u32) -> io::Result<Self> {
        // Little, as it is how far behind the sound is, but more than the queue starts with.
        let feed = Feed::new(rate as usize / 20, move || open(rate));
        Ok(Self { feed, rate })
    }

    /// Queues the samples, first waiting while the device has enough. With no device, waits as long as
    /// they would have sounded.
    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        if !self.feed.write(samples) {
            std::thread::sleep(duration(samples.len() / 2, self.rate));
        }
        Ok(())
    }

    /// Lets what was written finish playing.
    pub fn finish(self) -> io::Result<()> {
        self.feed.finish();
        Ok(())
    }
}

/// Starts a stream on the default device, which keeps its own rate and channels.
fn open(rate: u32) -> Result<(Stream, Shared), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no output device")?;
    let config = device
        .default_output_config()
        .map_err(|error| error.to_string())?
        .config();
    let channels = usize::from(config.channels);
    let shared: Shared = Arc::new((
        Mutex::new(Queue::new(rate, config.sample_rate)),
        Condvar::new(),
    ));
    let playing = shared.clone();
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                lock(&playing.0).fill(out, channels);
                playing.1.notify_one();
            },
            |error| {
                // A late buffer or an ordinary-priority thread is not worth saying.
                if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                    eprintln!("sound: {error}");
                }
            },
            None,
        )
        .map_err(|error| error.to_string())?;
    stream.play().map_err(|error| error.to_string())?;
    Ok((stream, shared))
}
