//! Reads off the route what the train's scripts can ask about the line: speed limits, bends and
//! where the track ends (spec: `track.md`, "Speed limits and curvature").

use std::collections::HashMap;

use script::{SpeedSign, TrackProfile};
use world::{BlueprintId, Guid, Property, PropertyKind, TrackFollower, TrackGraph, TrackRules};

/// Metres of line looked at beyond each end of the train for limits.
const LIMITS: f32 = 10_000.0;
/// The same for bends, and the distance between the places looked at.
const BENDS: f32 = 2_000.0;
const BEND_STEP: f32 = 5.0;
/// Past the end of a ribbon, to be on the next one.
const STEP_OVER: f32 = 0.01;

/// What was met on the way along the line, in metres from its start.
#[derive(Default)]
struct Walked {
    /// Stretches of even limit as (from, to, limit).
    stretches: Vec<(f32, f32, Option<f32>)>,
    /// Speed signs; `forwards` are those for trains going the way of the walk.
    signs: Vec<SpeedSign>,
    /// Where the track ends.
    end: Option<f32>,
}

/// A speed sign beside a ribbon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignBeside {
    /// Metres along the ribbon.
    pub at: f32,
    /// It is for trains going towards the ribbon's finish.
    pub towards_finish: bool,
    /// The primary and secondary limit, m/s.
    pub limits: [f32; 2],
}

/// The speed signs beside each ribbon.
pub type Signs = HashMap<Guid, Vec<SignBeside>>;

/// What the profile is read from.
pub struct Line<'a> {
    pub graph: &'a TrackGraph,
    pub properties: &'a HashMap<Guid, Vec<Property>>,
    pub rules: &'a HashMap<BlueprintId, TrackRules>,
    /// The route's unit, for track without rules.
    pub metric: bool,
    /// The driver is on freight (`ServiceClass` 4 to 7): the secondary limits apply.
    pub secondary: bool,
    pub signs: &'a Signs,
}

impl Line<'_> {
    /// The speed limit at a place, m/s: a limit laid on the track, or else the default of its
    /// track rules, both in the rules' unit.
    pub fn limit_at(&self, place: &TrackFollower) -> Option<f32> {
        let covering = || {
            let properties = self.properties.get(&place.ribbon).into_iter().flatten();
            properties.filter(|p| p.from <= place.at && place.at <= p.to)
        };
        let rules = covering().find_map(|property| match &property.kind {
            PropertyKind::TrackRule(Some(id)) => self.rules.get(id),
            _ => None,
        });
        let laid = covering().find_map(|property| match property.kind {
            PropertyKind::SpeedLimit { primary, secondary } => {
                Some(crate::route::pick(primary, secondary, self.secondary)).filter(|&v| v > 0)
            }
            _ => None,
        });
        let value = laid.or_else(|| {
            rules
                .map(|rules| crate::route::pick(rules.primary, rules.secondary, self.secondary))
                .filter(|&v| v > 0)
        })?;
        let metric = rules.map_or(self.metric, |rules| rules.metric);
        Some(value as f32 * if metric { 1.0 / 3.6 } else { 0.447_04 })
    }

    /// Where the limit may change on a ribbon, as distances along it.
    fn boundaries(&self, ribbon: Guid) -> impl Iterator<Item = f32> + '_ {
        let properties = self.properties.get(&ribbon).into_iter().flatten();
        properties
            .filter(|p| {
                matches!(
                    p.kind,
                    PropertyKind::SpeedLimit { .. } | PropertyKind::TrackRule(_)
                )
            })
            .flat_map(|p| [p.from, p.to])
    }

    /// Goes `reach` metres from `start`, the way it faces.
    fn walk(&self, mut start: TrackFollower, reach: f32, preferred: &[Guid]) -> Walked {
        let mut walked = Walked::default();
        let mut travelled = 0.0;
        // A guard against rings of tiny ribbons.
        for _ in 0..10_000 {
            if travelled >= reach {
                break;
            }
            let length = self.graph.length(start.ribbon).unwrap_or(0.0);
            let left = if start.forward {
                length - start.at
            } else {
                start.at
            };
            let way = if start.forward { 1.0 } else { -1.0 };
            let beside = self.signs.get(&start.ribbon).into_iter().flatten();
            walked.signs.extend(beside.filter_map(|sign| {
                let distance = (sign.at - start.at) * way;
                (0.0..=left).contains(&distance).then(|| SpeedSign {
                    at: travelled + distance,
                    forwards: sign.towards_finish == start.forward,
                    limit: sign.limits[usize::from(self.secondary)],
                })
            }));
            let mut cuts: Vec<f32> = self
                .boundaries(start.ribbon)
                .map(|at| (at - start.at) * way)
                .filter(|&d| d > 0.0 && d < left)
                .collect();
            cuts.push(left);
            cuts.sort_by(f32::total_cmp);
            let mut from = 0.0;
            for to in cuts {
                if to > from {
                    let mut middle = start;
                    middle.at += (from + to) / 2.0 * way;
                    let limit = self.limit_at(&middle);
                    walked
                        .stretches
                        .push((travelled + from, travelled + to, limit));
                    from = to;
                }
            }
            travelled += left;
            if start.advance_preferring(self.graph, left + STEP_OVER, |id| preferred.contains(&id))
                > 0.0
            {
                walked.end = Some(travelled);
                return walked;
            }
            travelled += STEP_OVER;
        }
        walked
    }

    /// The line around a train `length` metres long whose front is at `front`. `preferred` are
    /// the ribbons it has come along; `bend` gives the curvature towards higher distances.
    pub fn profile(
        &self,
        front: TrackFollower,
        length: f32,
        preferred: &[Guid],
        bend: impl Fn(Guid, f32) -> f32,
    ) -> TrackProfile {
        let mut back = front;
        back.turn_round();
        let ahead = self.walk(front, LIMITS, preferred);
        let behind = self.walk(back, length + LIMITS, preferred);

        let mut limits: Vec<(f32, Option<f32>)> = behind
            .stretches
            .iter()
            .rev()
            .map(|&(_, to, limit)| (-to, limit))
            .chain(
                ahead
                    .stretches
                    .iter()
                    .map(|&(from, _, limit)| (from, limit)),
            )
            .collect();
        limits.dedup_by(|next, kept| next.1 == kept.1);

        let mut curvatures = Vec::new();
        for (start, way, reach) in [(back, -1.0, length + BENDS), (front, 1.0, BENDS)] {
            let mut place = start;
            let mut distance = 0.0;
            while distance <= reach {
                let turn = if place.forward { way } else { -way };
                curvatures.push((way * distance, bend(place.ribbon, place.at) * turn));
                let left =
                    place.advance_preferring(self.graph, BEND_STEP, |id| preferred.contains(&id));
                if left > 0.0 {
                    break;
                }
                distance += BEND_STEP;
            }
        }
        curvatures.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut signs = ahead.signs;
        signs.extend(behind.signs.into_iter().map(|sign| SpeedSign {
            at: -sign.at,
            forwards: !sign.forwards,
            ..sign
        }));

        TrackProfile {
            limits,
            curvatures,
            end_ahead: ahead.end,
            end_behind: behind.end.map(|end| -end),
            signs,
        }
    }
}

#[cfg(test)]
mod tests {
    use world::{Network, Ribbon};

    use super::*;

    #[test]
    fn signs_are_met_both_ways_along_the_line() {
        let id = Guid([1, 0]);
        let graph = TrackGraph::new(&Network {
            ribbons: vec![Ribbon {
                id,
                length: 1000.0,
                heights: vec![],
                properties: vec![],
                curves: vec![],
                superelevated: false,
                one_way: None,
            }],
            ..Default::default()
        });
        let sign = |at, towards_finish| SignBeside {
            at,
            towards_finish,
            limits: [20.0, 10.0],
        };
        let signs = HashMap::from([(id, vec![sign(700.0, true), sign(300.0, false)])]);
        let line = |secondary| {
            Line {
                graph: &graph,
                properties: &HashMap::new(),
                rules: &HashMap::new(),
                metric: false,
                secondary,
                signs: &signs,
            }
            .profile(
                TrackFollower {
                    ribbon: id,
                    at: 600.0,
                    forward: false,
                },
                100.0,
                &[],
                |_, _| 0.0,
            )
            .signs
        };
        let mut met = line(false);
        met.sort_by(|a, b| a.at.total_cmp(&b.at));
        let expect = |at, forwards, limit| SpeedSign {
            at,
            forwards,
            limit,
        };
        // The train runs against the ribbon: the sign at 300 is ahead of it and faces it.
        assert_eq!(
            met,
            [expect(-100.0, false, 20.0), expect(300.0, true, 20.0)]
        );
        assert!(line(true).iter().all(|sign| sign.limit == 10.0));
    }
}
