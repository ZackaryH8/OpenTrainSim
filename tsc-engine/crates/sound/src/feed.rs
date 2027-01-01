//! Keeping sound going to an audio device that can fail or be missing: a stream that stops taking
//! sound is dropped and another opened.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::queue::Queue;

/// What a stream's callback takes from, and how it says that it has.
pub(crate) type Shared = Arc<(Mutex<Queue>, Condvar)>;

/// A stream, which plays for as long as it is held, and its queue.
type Opened<S> = (S, Shared);

/// A stream that takes nothing for this long is dead.
const STALLED: Duration = Duration::from_secs(1);
/// How long to leave it before looking for a device again.
const RETRY: Duration = Duration::from_secs(1);

pub(crate) struct Feed<S> {
    open: Box<dyn FnMut() -> Result<Opened<S>, String> + Send>,
    playing: Option<Opened<S>>,
    /// When opening last failed.
    failed: Option<Instant>,
    /// Frames to hold before `write` waits. A device that takes many at once gets twice as many as
    /// that.
    limit: usize,
    stalled: Duration,
    retry: Duration,
}

impl<S> Feed<S> {
    pub(crate) fn new(
        limit: usize,
        open: impl FnMut() -> Result<Opened<S>, String> + Send + 'static,
    ) -> Self {
        let mut feed = Self {
            open: Box::new(open),
            playing: None,
            failed: None,
            limit,
            stalled: STALLED,
            retry: RETRY,
        };
        feed.reopen();
        feed
    }

    fn reopen(&mut self) {
        match (self.open)() {
            Ok(opened) => {
                self.playing = Some(opened);
                self.failed = None;
            }
            Err(error) => {
                // Said once, not at every try.
                if self.failed.is_none() {
                    eprintln!("sound: no way to play it yet ({error})");
                }
                self.failed = Some(Instant::now());
            }
        }
    }

    /// Queues interleaved stereo samples, first waiting while the device has enough. They are
    /// dropped while there is no device: then it does not wait, and returns false.
    pub(crate) fn write(&mut self, samples: &[f32]) -> bool {
        if self.playing.is_none() && self.failed.is_none_or(|at| at.elapsed() >= self.retry) {
            self.reopen();
        }
        let Some((_, shared)) = &self.playing else {
            return false;
        };
        let limit = self.limit;
        let has_room = |queue: &Queue| queue.len() < limit.max(2 * queue.asked());
        if let Some(mut queue) = wait(shared, self.stalled, has_room) {
            queue.push(samples);
            return true;
        }
        eprintln!("sound: the device stopped, opening it again");
        self.playing = None;
        false
    }

    /// Lets what was written finish playing.
    pub(crate) fn finish(self) {
        let Some((stream, shared)) = self.playing else {
            return;
        };
        lock(&shared.0).close();
        if wait(&shared, self.stalled, Queue::drained).is_some() {
            // The device still has its own last buffer to play.
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(stream);
    }
}

/// Waits for the device to take enough, or gives up if it stops taking any.
fn wait(
    shared: &Shared,
    stalled: Duration,
    ready: impl Fn(&Queue) -> bool,
) -> Option<MutexGuard<'_, Queue>> {
    let (queue, taken) = &**shared;
    let mut queue = lock(queue);
    while !ready(&queue) {
        let (next, timeout) = taken
            .wait_timeout(queue, stalled)
            .unwrap_or_else(PoisonError::into_inner);
        queue = next;
        if timeout.timed_out() && !ready(&queue) {
            return None;
        }
    }
    Some(queue)
}

pub(crate) fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// A feed whose streams never take anything, and that finds a device from the `from`th try.
    fn feed(from: usize) -> (Feed<()>, Arc<AtomicUsize>, Arc<Mutex<Option<Shared>>>) {
        let tries = Arc::new(AtomicUsize::new(0));
        let last = Arc::new(Mutex::new(None));
        let (counted, kept) = (tries.clone(), last.clone());
        let mut feed = Feed::new(10, move || {
            if counted.fetch_add(1, Ordering::Relaxed) + 1 < from {
                return Err("none".to_owned());
            }
            let shared: Shared = Arc::new((Mutex::new(Queue::new(1000, 1000)), Condvar::new()));
            *kept.lock().unwrap() = Some(shared.clone());
            Ok(((), shared))
        });
        feed.stalled = Duration::from_millis(1);
        feed.retry = Duration::ZERO;
        (feed, tries, last)
    }

    fn queued(last: &Mutex<Option<Shared>>) -> usize {
        lock(&last.lock().unwrap().as_ref().unwrap().0).len()
    }

    #[test]
    fn keeps_looking_for_a_device() {
        let (mut feed, tries, last) = feed(3);
        feed.write(&[0.0; 4]);
        assert_eq!(tries.load(Ordering::Relaxed), 2);
        assert!(last.lock().unwrap().is_none());
        feed.write(&[0.0; 4]);
        assert_eq!(queued(&last), 2);
    }

    #[test]
    fn opens_another_when_the_stream_stops() {
        let (mut feed, tries, last) = feed(1);
        feed.write(&[0.0; 20]);
        // Full, and nothing takes from it.
        feed.write(&[0.0; 4]);
        assert_eq!(tries.load(Ordering::Relaxed), 1);
        feed.write(&[0.0; 4]);
        assert_eq!(tries.load(Ordering::Relaxed), 2);
        assert_eq!(queued(&last), 2);
    }

    #[test]
    fn a_device_that_takes_much_at_once_gets_more() {
        let (mut feed, _, last) = feed(1);
        assert!(feed.write(&[0.0; 20]));
        // Three times what is held otherwise.
        let shared = last.lock().unwrap().clone().unwrap();
        lock(&shared.0).fill(&mut [0.0; 60], 2);
        for _ in 0..5 {
            assert!(feed.write(&[0.0; 20]));
        }
        assert_eq!(queued(&last), 60);
        assert!(!feed.write(&[0.0; 20]));
    }

    #[test]
    fn finishing_gives_up_on_a_stopped_stream() {
        let (mut feed, ..) = feed(1);
        feed.write(&[0.0; 20]);
        feed.finish();
    }

    #[test]
    fn waits_before_trying_again() {
        let (mut feed, tries, _) = feed(usize::MAX);
        feed.retry = Duration::from_secs(60);
        feed.write(&[0.0; 4]);
        assert_eq!(tries.load(Ordering::Relaxed), 1);
    }
}
