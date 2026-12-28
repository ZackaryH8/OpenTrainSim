//! Trains that start in a portal (spec: `ai-traffic.md`, "Out of a portal"): they are off the
//! route until they have gone their own length from it, and then stand on it whole.

use world::{Guid, Router, Stop, TrackFollower, TrackGraph, Traffic};

use crate::holds::Holds;
use crate::{Dispatcher, Service, Stretch, Track};

/// How long after it sets off a train of `length` metres is all out of its portal, and its speed
/// then.
// ASSUMPTION(Q122): no limit of the line holds it on the way.
pub fn out_after(service: &Service, length: f32) -> (f64, f32) {
    let ability = &service.performance;
    let top = ability.top_speed.max(0.1);
    let from = service.start_speed.clamp(0.0, top);
    let rate = ability.acceleration.max(0.01);
    // As far as it gets before it is at its top speed.
    let gaining = (top * top - from * from) / (2.0 * rate);
    let speed = (from * from + 2.0 * rate * length.min(gaining)).sqrt();
    let seconds = (speed - from) / rate + (length - gaining).max(0.0) / top;
    (f64::from(seconds), speed)
}

/// Where a train of `length` metres stands when it has come out of the portal at `portal`: its
/// front, and the ribbons under it, back to front. `None` if there is no way from there.
pub fn way_out(
    graph: &TrackGraph,
    track: &Track,
    portal: &[Stretch],
    service: &Service,
    length: f32,
) -> Option<(TrackFollower, Vec<Guid>)> {
    let starts: Vec<_> = portal
        .iter()
        .flat_map(|&(ribbon, from, to)| {
            [(from, true), (to, false)].map(|(at, forward)| TrackFollower {
                ribbon,
                at,
                forward,
            })
        })
        .collect();
    let stops: Vec<_> = service
        .calls
        .iter()
        .map(|call| Stop {
            ribbons: call.stretches.iter().map(|part| part.0).collect(),
            reversing: call.reversing,
        })
        .collect();
    let router = Router {
        graph,
        lines: &track.lines,
        traffic: Traffic::of(service.class),
        electric: service.electric,
        length,
    };
    let (way, reached) = router.way_by_stop(&starts, &stops);
    let first = way.first().filter(|_| !reached.is_empty())?;
    let start = starts
        .iter()
        .find(|&&start| world::Leg::from(start) == *first)?;
    let mut front = *start;
    let left = front.advance_preferring(graph, length, |id| way.iter().any(|leg| leg.ribbon == id));
    if left > 0.0 {
        return None;
    }
    let trail = graph.way_behind(front, start.ribbon, length + 100.0);
    Some((front, trail))
}

impl Dispatcher {
    /// Whether a train may be put on the stretches `wanted`: no train stands on any of them, as
    /// `standing` has each, or has been given them.
    pub fn is_clear(
        &self,
        graph: &TrackGraph,
        wanted: &[Stretch],
        standing: &[Vec<Stretch>],
    ) -> bool {
        let wanted = Holds::under(graph, wanted);
        let under = standing.iter().map(|under| Holds::under(graph, under));
        !under.into_iter().any(|held| held.clashes(&wanted)) && !self.holds_any(&wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Performance;
    use crate::holds::tests::{call, line};

    fn service() -> Service {
        Service {
            calls: vec![call(3, 0.0, 500.0)],
            start: 0.0,
            start_speed: 0.0,
            class: 3,
            electric: false,
            performance: Performance {
                acceleration: 0.5,
                deceleration: 0.5,
                top_speed: 20.0,
            },
        }
    }

    #[test]
    fn a_train_is_out_once_it_has_gone_its_length() {
        assert_eq!(out_after(&service(), 100.0), (20.0, 10.0));
        // At its top speed after 400 m, and 20 s more for the rest.
        assert_eq!(out_after(&service(), 800.0), (60.0, 20.0));
    }

    #[test]
    fn it_stands_with_its_rear_at_the_portal() {
        let (graph, track) = line();
        let portal = [(Guid([1, 0]), 0.0, 10.0)];
        let (front, trail) = way_out(&graph, &track, &portal, &service(), 100.0).unwrap();
        assert_eq!(
            (front.ribbon, front.at, front.forward),
            (Guid([1, 0]), 100.0, true)
        );
        assert_eq!(trail, [Guid([1, 0])]);
        let dispatcher = Dispatcher::new(track);
        let under = [(Guid([1, 0]), 0.0, 100.0)];
        assert!(dispatcher.is_clear(&graph, &under, &[]));
        let other = vec![(Guid([1, 0]), 90.0, 200.0)];
        assert!(!dispatcher.is_clear(&graph, &under, &[other]));
    }
}
