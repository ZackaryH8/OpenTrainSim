//! A thread that sorts the scenery for drawing and lets go of what is no longer shown, so that no
//! frame has to wait for either.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use render::Uploader;
use world::Guid;

use crate::scenery::{Crowd, Object};

/// The scenery of some tiles.
pub type Tiles = Vec<Arc<Vec<Object>>>;

/// What a crowd is made of.
pub struct Cast {
    pub tiles: Tiles,
    /// How long the route has been running.
    pub clock: f64,
    /// The objects that scripts may dress.
    pub scripted: Arc<HashMap<Guid, usize>>,
    /// Puts what never moves on the GPU for good.
    pub uploader: Option<Uploader>,
}

impl Cast {
    /// Sorts the objects by their models.
    pub fn crowd(&self) -> Crowd {
        let objects = self.tiles.iter().flat_map(|tile| tile.iter());
        let mut crowd = Crowd::new(objects, self.clock as f32, &self.scripted);
        if let Some(uploader) = &self.uploader {
            crowd.keep_stills(uploader);
        }
        crowd
    }
}

enum Order {
    /// The number of the order, which its crowd has too.
    Crowd(u64, Box<Cast>),
    Do(Box<dyn FnOnce() + Send>),
}

struct Made {
    number: u64,
    crowd: Crowd,
    clock: f64,
}

/// The thread, and what it has been asked for.
pub struct Backstage {
    orders: Sender<Order>,
    made: Receiver<Made>,
    /// The number of the last crowd ordered.
    last: u64,
    /// Crowds up to this number are not wanted any more.
    void: u64,
    /// A crowd is being made.
    busy: bool,
}

impl Backstage {
    pub fn new() -> Self {
        let (orders, inbox) = channel();
        let (outbox, made) = channel();
        thread::spawn(move || {
            for order in inbox {
                match order {
                    Order::Crowd(number, cast) => {
                        let (crowd, clock) = (cast.crowd(), cast.clock);
                        let made = Made {
                            number,
                            crowd,
                            clock,
                        };
                        if outbox.send(made).is_err() {
                            return;
                        }
                    }
                    Order::Do(work) => work(),
                }
            }
        });
        Self {
            orders,
            made,
            last: 0,
            void: 0,
            busy: false,
        }
    }

    /// Whether a crowd is still being made.
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Orders a crowd. [`take`](Self::take) has it when it is made.
    pub fn order(&mut self, cast: Cast) {
        self.last += 1;
        self.busy = true;
        self.send(Order::Crowd(self.last, Box::new(cast)));
    }

    /// The crowd that was ordered, if it is made, and the time it was made for.
    pub fn take(&mut self) -> Option<(Crowd, f64)> {
        let made = self.made.try_recv().ok()?;
        self.busy = made.number < self.last;
        (made.number > self.void).then_some((made.crowd, made.clock))
    }

    /// Has what was ordered so far not come any more.
    pub fn cancel(&mut self) {
        self.void = self.last;
    }

    /// Lets go of something. Freeing thousands of objects takes a while.
    pub fn drop(&self, unwanted: impl Send + 'static) {
        self.run(move || drop(unwanted));
    }

    /// Does this after what was asked for before.
    pub fn run(&self, work: impl FnOnce() + Send + 'static) {
        self.send(Order::Do(Box::new(work)));
    }

    fn send(&self, order: Order) {
        // The thread only ends with this.
        self.orders.send(order).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing() -> Cast {
        Cast {
            tiles: Vec::new(),
            clock: 5.0,
            scripted: Arc::default(),
            uploader: None,
        }
    }

    /// Waits until everything asked for so far is done.
    fn settle(backstage: &Backstage) {
        let (done, wait) = channel();
        backstage.run(move || done.send(()).unwrap());
        wait.recv().unwrap();
    }

    #[test]
    fn a_crowd_comes_with_the_time_it_was_made_for() {
        let mut backstage = Backstage::new();
        assert!(!backstage.is_busy());
        backstage.order(nothing());
        assert!(backstage.is_busy());
        settle(&backstage);
        assert_eq!(backstage.take().map(|(_, clock)| clock), Some(5.0));
        assert!(!backstage.is_busy());
        assert!(backstage.take().is_none());
    }

    #[test]
    fn what_was_cancelled_does_not_come() {
        let mut backstage = Backstage::new();
        backstage.order(nothing());
        backstage.cancel();
        settle(&backstage);
        assert!(backstage.take().is_none());
        assert!(!backstage.is_busy());
        backstage.order(nothing());
        settle(&backstage);
        assert!(backstage.take().is_some());
    }
}
