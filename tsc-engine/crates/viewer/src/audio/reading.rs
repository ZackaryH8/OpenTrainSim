//! Reads the sounds of trains on a thread of its own: their blueprints and control files together
//! take longer than a frame can wait.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use assets::Library;

use super::cars::AudioVehicle;
use super::parts::Controls;
use super::train::TrainSound;
use crate::work::Workers;

/// The vehicles of the trains that nothing has begun to read, by the number of the order.
type Orders = Mutex<BTreeMap<u64, Vec<AudioVehicle>>>;

pub(super) struct Reader {
    orders: Arc<Orders>,
    workers: Workers<u64, Option<TrainSound>>,
    /// The number of the last order.
    last: u64,
}

fn lock(orders: &Orders) -> MutexGuard<'_, BTreeMap<u64, Vec<AudioVehicle>>> {
    orders.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Reader {
    pub fn new(library: Arc<Library>, controls: Arc<Controls>) -> Self {
        let orders = Arc::<Orders>::default();
        let waiting = orders.clone();
        let workers = Workers::with_threads(1, move |number| {
            let vehicles = lock(&waiting).remove(&number)?;
            Some(TrainSound::new(&library, &vehicles, &controls))
        });
        Self {
            orders,
            workers,
            last: 0,
        }
    }

    /// Returns the number that [`take`](Self::take) gives the sound of these vehicles.
    pub fn order(&mut self, vehicles: Vec<AudioVehicle>) -> u64 {
        self.last += 1;
        let mut orders = lock(&self.orders);
        orders.insert(self.last, vehicles);
        self.workers.want(orders.keys().copied());
        self.last
    }

    /// A sound that has been read, if there is one.
    pub fn take(&self) -> Option<(u64, TrainSound)> {
        let (number, sound) = self.workers.take()?;
        Some((number, sound?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_train_ordered_comes_under_its_number() {
        let library = Arc::new(Library::new("/nowhere"));
        let mut reader = Reader::new(library, Arc::default());
        let orders: Vec<_> = (0..20).map(|_| reader.order(Vec::new())).collect();
        let mut came = Vec::new();
        while came.len() < orders.len() {
            match reader.take() {
                Some((number, _)) => came.push(number),
                None => std::thread::yield_now(),
            }
        }
        came.sort_unstable();
        assert_eq!(came, orders);
        assert!(reader.take().is_none());
    }
}
