//! Loads things on other threads, most wanted first.

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

struct Queue<K> {
    /// The most wanted is last.
    waiting: Vec<K>,
    busy: HashSet<K>,
    closed: bool,
}

/// Threads that turn keys into values.
pub struct Workers<K, V> {
    queue: Arc<(Mutex<Queue<K>>, Condvar)>,
    results: Receiver<(K, V)>,
}

impl<K: Copy + Eq + Hash + Send + 'static, V: Send + 'static> Workers<K, V> {
    pub fn new(job: impl Fn(K) -> V + Send + Sync + 'static) -> Self {
        // One processor is left for drawing.
        let threads =
            thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).max(1));
        Self::with_threads(threads, job)
    }

    pub fn with_threads(threads: usize, job: impl Fn(K) -> V + Send + Sync + 'static) -> Self {
        let queue = Arc::new((
            Mutex::new(Queue {
                waiting: Vec::new(),
                busy: HashSet::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        let (sender, results) = channel();
        let job = Arc::new(job);
        for _ in 0..threads {
            let (queue, sender, job) = (queue.clone(), sender.clone(), job.clone());
            thread::spawn(move || work(&queue, &sender, &*job));
        }
        Self { queue, results }
    }

    /// Replaces what is waiting. `keys` has the most wanted first. Work that has begun goes on.
    pub fn want(&self, keys: impl DoubleEndedIterator<Item = K>) {
        let (queue, changed) = &*self.queue;
        let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = keys.rev().filter(|key| !queue.busy.contains(key)).collect();
        queue.waiting = waiting;
        changed.notify_all();
    }

    /// A finished piece of work, if there is one.
    pub fn take(&self) -> Option<(K, V)> {
        let (key, value) = self.results.try_recv().ok()?;
        self.finish(key);
        Some((key, value))
    }

    /// Waits for a finished piece of work. `None` if nothing is being worked on.
    pub fn wait(&self) -> Option<(K, V)> {
        {
            let queue = self.queue.0.lock().unwrap_or_else(PoisonError::into_inner);
            if queue.waiting.is_empty() && queue.busy.is_empty() {
                return None;
            }
        }
        let (key, value) = self.results.recv().ok()?;
        self.finish(key);
        Some((key, value))
    }

    fn finish(&self, key: K) {
        let mut queue = self.queue.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.busy.remove(&key);
    }
}

impl<K, V> Drop for Workers<K, V> {
    fn drop(&mut self) {
        let (queue, changed) = &*self.queue;
        queue.lock().unwrap_or_else(PoisonError::into_inner).closed = true;
        changed.notify_all();
    }
}

fn work<K: Copy + Eq + Hash, V>(
    (queue, changed): &(Mutex<Queue<K>>, Condvar),
    results: &Sender<(K, V)>,
    job: &impl Fn(K) -> V,
) {
    loop {
        let key = {
            let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if queue.closed {
                    return;
                }
                if let Some(key) = queue.waiting.pop() {
                    // Stays busy until the result is taken, so that it is not done twice.
                    queue.busy.insert(key);
                    break key;
                }
                queue = changed.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        if results.send((key, job(key))).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_wanted_is_done_once() {
        let workers = Workers::new(|key: u32| key * 2);
        workers.want(0..100);
        workers.want(0..100);
        let mut done: Vec<_> = std::iter::from_fn(|| workers.wait()).collect();
        done.sort_unstable();
        assert_eq!(done, (0..100).map(|key| (key, key * 2)).collect::<Vec<_>>());
        assert_eq!(workers.take(), None);
    }
}
