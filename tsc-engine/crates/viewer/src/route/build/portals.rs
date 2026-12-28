//! The trains that start in a portal, loaded with the others but not put on the route.

use super::super::traffic::Waiting;
use super::*;

impl Builder<'_> {
    /// The trains that start in portals, numbered after `numbered`.
    pub(super) fn in_portals(&mut self, trains: Vec<&Placed>, numbered: usize) -> Vec<Waiting> {
        let trains = trains.into_iter().zip(numbered + 1..);
        let waiting = trains.map(|(of, number)| {
            let service = of
                .consist
                .driver
                .as_ref()
                .map(|driver| driver.service.any());
            let nowhere = TrackFollower {
                ribbon: Guid::default(),
                at: 0.0,
                forward: true,
            };
            Waiting {
                stock: Stock {
                    number,
                    service: service.unwrap_or_default().to_owned(),
                    class: class_of(&of.consist),
                    order: of.order,
                    cars: self.cars(&of.train.vehicles),
                    ends: [nowhere; 2],
                    follower: nowhere,
                    trail: Vec::new(),
                    awake: false,
                },
                vehicles: driven_as(&of.train),
                portal: of.consist.portal.clone(),
                due: None,
            }
        });
        waiting.collect()
    }
}
