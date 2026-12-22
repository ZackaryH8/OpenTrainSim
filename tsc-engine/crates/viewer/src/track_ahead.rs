//! Reads off the route what the train's scripts can ask about the line: speed limits, bends and
//! where the track ends (spec: `track.md`, "Speed limits and curvature").

use std::collections::HashMap;

use script::TrackProfile;
use world::{BlueprintId, Guid, Property, PropertyKind, TrackFollower, TrackGraph, TrackRules};

/// Metres of line looked at beyond each end of the train for limits.
const LIMITS: f32 = 10_000.0;
/// The same for bends, and the distance between the places looked at.
const BENDS: f32 = 2_000.0;
const BEND_STEP: f32 = 5.0;
/// Past the end of a ribbon, to be on the next one.
const STEP_OVER: f32 = 0.01;

/// Stretches of even limit as (from, to, limit), and the distance to the end of the track.
type Walked = (Vec<(f32, f32, Option<f32>)>, Option<f32>);

/// What the profile is read from.
pub struct Line<'a> {
    pub graph: &'a TrackGraph,
    pub properties: &'a HashMap<Guid, Vec<Property>>,
    pub rules: &'a HashMap<BlueprintId, TrackRules>,
    /// The route's unit, for track without rules.
    pub metric: bool,
    /// The driver is on freight (`ServiceClass` 4 to 7): the secondary limits apply.
    pub secondary: bool,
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

    /// Goes `reach` metres from `start`, the way it faces, and gives the stretches of even limit
    /// as (from, to, limit), in metres from `start`. Also the distance to the end of the track.
    fn walk(&self, mut start: TrackFollower, reach: f32, preferred: &[Guid]) -> Walked {
        let mut stretches = Vec::new();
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
            let mut cuts: Vec<f32> = self
                .boundaries(start.ribbon)
                .map(|at| (at - start.at) * if start.forward { 1.0 } else { -1.0 })
                .filter(|&d| d > 0.0 && d < left)
                .collect();
            cuts.push(left);
            cuts.sort_by(f32::total_cmp);
            let mut from = 0.0;
            for to in cuts {
                if to > from {
                    let mut middle = start;
                    middle.at += (from + to) / 2.0 * if start.forward { 1.0 } else { -1.0 };
                    stretches.push((travelled + from, travelled + to, self.limit_at(&middle)));
                    from = to;
                }
            }
            travelled += left;
            if start.advance_preferring(self.graph, left + STEP_OVER, |id| preferred.contains(&id))
                > 0.0
            {
                return (stretches, Some(travelled));
            }
            travelled += STEP_OVER;
        }
        (stretches, None)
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
        let (ahead, end_ahead) = self.walk(front, LIMITS, preferred);
        let (behind, end_behind) = self.walk(back, length + LIMITS, preferred);

        let mut limits: Vec<(f32, Option<f32>)> = behind
            .iter()
            .rev()
            .map(|&(_, to, limit)| (-to, limit))
            .chain(ahead.iter().map(|&(from, _, limit)| (from, limit)))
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

        TrackProfile {
            limits,
            curvatures,
            end_ahead,
            end_behind: end_behind.map(|end| -end),
        }
    }
}
