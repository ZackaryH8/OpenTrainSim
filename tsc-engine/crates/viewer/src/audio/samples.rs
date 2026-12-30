//! Reads samples on a thread of its own, so that a sound heard for the first time does not hold up
//! the frame. Until its sample is there a sound does not start (spec: `sound.md`, "Starting a
//! sound").

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use assets::Library;
use sound::{Sample, SampleSource};

/// A sample that was asked for. The inner `None` is one that cannot be read.
#[derive(Clone)]
enum Entry {
    Reading,
    Read(Option<Arc<Sample>>),
}

type Entries = Arc<Mutex<HashMap<String, Entry>>>;

/// Samples from the game's `Assets`, or from any file by its whole path.
pub(super) struct Samples {
    entries: Entries,
    ask: Sender<String>,
}

impl Samples {
    /// The thread ends when this is dropped.
    pub fn new(library: Arc<Library>) -> Self {
        Self::reading(move |path| read(&library, path))
    }

    fn reading(read: impl Fn(&str) -> Option<Arc<Sample>> + Send + 'static) -> Self {
        let entries = Entries::default();
        let (ask, asked) = channel::<String>();
        let done = entries.clone();
        std::thread::spawn(move || {
            while let Ok(path) = asked.recv() {
                let sample = read(&path);
                let mut entries = done.lock().unwrap_or_else(PoisonError::into_inner);
                entries.insert(path.to_ascii_lowercase(), Entry::Read(sample));
            }
        });
        Self { entries, ask }
    }

    /// What there is of the sample, which is asked for if it has not been.
    fn entry(&self, path: &str) -> Entry {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = entries.entry(path.to_ascii_lowercase());
        entry
            .or_insert_with(|| match self.ask.send(path.to_owned()) {
                Ok(()) => Entry::Reading,
                Err(_) => Entry::Read(None),
            })
            .clone()
    }
}

impl SampleSource for Samples {
    fn load(&self, path: &str) -> Option<Arc<Sample>> {
        match self.entry(path) {
            Entry::Read(sample) => sample,
            Entry::Reading => None,
        }
    }

    fn is_ready(&self, path: &str) -> bool {
        matches!(self.entry(path), Entry::Read(_))
    }
}

fn read(library: &Library, path: &str) -> Option<Arc<Sample>> {
    let bytes = if Path::new(path).is_absolute() {
        assets::read_file(Path::new(path)).ok()?
    } else {
        library.read(&path.replace('\\', "/"))?.ok()?
    };
    sound::decode(&bytes).ok().map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_is_there_once_the_thread_has_read_it() {
        let (go, wait) = channel::<()>();
        let samples = Samples::reading(move |path| {
            wait.recv().ok()?;
            (path == "Horn.dav").then(|| {
                Arc::new(Sample {
                    rate: 1000,
                    channels: 1,
                    data: vec![0; 10],
                    loop_points: None,
                })
            })
        });
        assert!(!samples.is_ready("Horn.dav"));
        assert!(!samples.is_ready("missing.dav"));
        assert!(samples.load("Horn.dav").is_none());
        go.send(()).unwrap();
        go.send(()).unwrap();
        while !samples.is_ready("missing.dav") {
            std::thread::yield_now();
        }
        assert!(samples.load("horn.DAV").is_some());
        assert!(samples.load("missing.dav").is_none());
    }
}
