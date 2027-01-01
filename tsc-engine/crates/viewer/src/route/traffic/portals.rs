//! The trains that start in a portal: built with the others, and put on the route when they come
//! out (spec: `ai-traffic.md`, "Out of a portal").

use crate::drive::Vehicle;
use dispatcher::{Service, Stretch};

use super::*;

/// A train still in its portal.
pub(in crate::route) struct Waiting {
    pub stock: Stock,
    pub vehicles: Vec<Vehicle>,
    /// The portal's name.
    pub portal: String,
    /// What it will do once out, its `start` and `start_speed` those at which it is out, and the
    /// portal's place. `None` while it has nothing to do, when it stays in.
    pub due: Option<(Service, Vec<Stretch>)>,
}

impl Train {
    /// Puts on the route the trains whose time to be out has come, if there is room for them.
    pub(super) fn come_out(&mut self) {
        let now = self.traffic.now;
        for at in (0..self.traffic.waiting.len()).rev() {
            let waiting = &self.traffic.waiting[at];
            let Some((service, portal)) = &waiting.due else {
                continue;
            };
            if service.start > now {
                continue;
            }
            let track = self.traffic.dispatcher.track();
            let length = waiting.stock.length();
            let place = dispatcher::way_out(&self.graph, track, portal, service, length);
            let Some((front, trail)) = place else {
                continue;
            };
            let rails = self.rails();
            let mut behind = front;
            behind.forward = !front.forward;
            let mut under = Vec::new();
            walk(
                rails.graph,
                behind,
                length,
                |id| trail.contains(&id),
                |ribbon, a, b, _| under.push((ribbon, a.min(b), a.max(b))),
            );
            let standing: Vec<_> = std::iter::once(&self.stock)
                .chain(&self.others)
                .map(|stock| stock.spans(rails))
                .collect();
            if !self
                .traffic
                .dispatcher
                .is_clear(&self.graph, &under, &standing)
            {
                continue;
            }
            let Waiting {
                mut stock,
                vehicles,
                due,
                ..
            } = self.traffic.waiting.remove(at);
            let Some(drive) = &mut self.drive else {
                continue;
            };
            if !drive.add_trains(&[vehicles]).contains(&true) {
                continue;
            }
            (stock.follower, stock.trail, stock.ends) = (front, trail, [front; 2]);
            let number = stock.number;
            self.others.push(stock);
            let other = self.others.len() - 1;
            drive.set_manned(other, due.is_some());
            self.settle(other);
            self.take_signals(Some(other));
            if let Some((service, _)) = due {
                self.traffic.dispatcher.add(number, service);
            }
        }
    }
}
