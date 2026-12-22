//! The line under and around a train, as its scripts can ask about it (spec: `track.md`,
//! "Speed limits and curvature"; `lua-api/GetNextSpeedLimit` and others).
//!
//! Distances along it are metres ahead of the front of the train, the way the train faces.

/// Changes closer than this to the nearest distance asked about are not reported.
const SKIP: f32 = 0.01;

#[derive(Clone, Debug, Default)]
pub struct TrackProfile {
    /// Speed limits, m/s, each from its distance until the next one's. Sorted by distance.
    pub limits: Vec<(f32, Option<f32>)>,
    /// Curvature at points along the line, positive where it bends right going forwards.
    /// Sorted by distance.
    pub curvatures: Vec<(f32, f32)>,
    /// Where the track stops ahead, and behind (a negative distance), if within reach.
    pub end_ahead: Option<f32>,
    pub end_behind: Option<f32>,
}

/// A signal showing warning or stop, for `GetNextRestrictiveSignal`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RestrictiveSignal {
    /// Where it is, on the same measure as the [`TrackProfile`].
    pub at: f32,
    /// 1 warning, 2 stop.
    pub state: i32,
    /// The state for the 2D map pro, -1 if the signal gave none.
    pub map_pro_state: i32,
}

/// The restrictive signals near a train, for each way along it.
#[derive(Clone, Debug, Default)]
pub struct SignalsNear {
    pub forwards: Vec<RestrictiveSignal>,
    pub backwards: Vec<RestrictiveSignal>,
}

impl SignalsNear {
    /// The nearest between `min` and `max` metres from `from`, going `way` (1 forwards, -1
    /// backwards), and how far it is.
    pub fn next(
        &self,
        from: f32,
        way: f32,
        min: f32,
        max: f32,
    ) -> Option<(RestrictiveSignal, f32)> {
        let list = if way > 0.0 {
            &self.forwards
        } else {
            &self.backwards
        };
        list.iter()
            .map(|&signal| (signal, (signal.at - from) * way))
            .filter(|&(_, distance)| distance > min + SKIP && distance <= max)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// What `GetNextSpeedLimit` found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NextLimit {
    /// A different limit on the track, this far off.
    Change {
        limit: f32,
        distance: f32,
    },
    End {
        distance: f32,
    },
    Nothing,
}

impl TrackProfile {
    pub fn limit_at(&self, at: f32) -> Option<f32> {
        let after = self.limits.partition_point(|&(from, _)| from <= at);
        self.limits.get(after.checked_sub(1)?)?.1
    }

    /// The bend at the nearest point looked at.
    pub fn curvature_at(&self, at: f32) -> f32 {
        let after = self.curvatures.partition_point(|&(s, _)| s < at);
        let before = after.checked_sub(1).and_then(|i| self.curvatures.get(i));
        [before, self.curvatures.get(after)]
            .into_iter()
            .flatten()
            .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
            .map_or(0.0, |&(_, bend)| bend)
    }

    /// The first change of limit between `min` and `max` metres from `from`, going `way`
    /// (1 forwards, -1 backwards), against the limit at `min`; or the end of the track.
    pub fn next_limit(&self, from: f32, way: f32, min: f32, max: f32) -> NextLimit {
        let here = self.limit_at(from + way * min);
        let within = |distance: f32| distance > min + SKIP && distance <= max;
        // Going forwards, a segment's limit starts where it does. Going back, the limit beyond
        // its start is the one of the segment before.
        let change = |i: usize| {
            let (boundary, limit) = self.limits[i];
            let limit = if way > 0.0 {
                limit
            } else {
                self.limits.get(i.checked_sub(1)?)?.1
            };
            let distance = (boundary - from) * way;
            limit
                .filter(|&limit| within(distance) && Some(limit) != here)
                .map(|limit| NextLimit::Change { limit, distance })
        };
        let count = self.limits.len();
        let found = if way > 0.0 {
            (0..count).find_map(change)
        } else {
            (0..count).rev().find_map(change)
        };
        if let Some(found) = found {
            return found;
        }
        match self.end(from, way) {
            Some(distance) if distance <= max => NextLimit::End { distance },
            _ => NextLimit::Nothing,
        }
    }

    /// Metres from `from` to the end of the track going `way`.
    pub fn end(&self, from: f32, way: f32) -> Option<f32> {
        let end = if way > 0.0 {
            self.end_ahead
        } else {
            self.end_behind
        };
        end.map(|end| ((end - from) * way).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> TrackProfile {
        TrackProfile {
            limits: vec![
                (-500.0, Some(20.0)),
                (100.0, Some(30.0)),
                (400.0, Some(10.0)),
            ],
            curvatures: vec![(0.0, 0.0), (10.0, 0.002)],
            end_ahead: Some(900.0),
            end_behind: Some(-500.0),
        }
    }

    #[test]
    fn finds_the_next_change_either_way() {
        let p = profile();
        let change = |limit, distance| NextLimit::Change { limit, distance };
        assert_eq!(p.next_limit(0.0, 1.0, 0.0, 1000.0), change(30.0, 100.0));
        // From the first change on: its distance is skipped.
        assert_eq!(p.next_limit(0.0, 1.0, 100.0, 1000.0), change(10.0, 400.0));
        assert_eq!(
            p.next_limit(0.0, 1.0, 400.0, 1000.0),
            NextLimit::End { distance: 900.0 }
        );
        assert_eq!(p.next_limit(0.0, 1.0, 0.0, 50.0), NextLimit::Nothing);
        assert_eq!(p.next_limit(450.0, -1.0, 0.0, 1000.0), change(30.0, 50.0));
        assert_eq!(
            p.next_limit(0.0, -1.0, 0.0, 1000.0),
            NextLimit::End { distance: 500.0 }
        );
    }

    #[test]
    fn takes_the_nearest_curvature() {
        let p = profile();
        assert_eq!(p.curvature_at(4.0), 0.0);
        assert_eq!(p.curvature_at(6.0), 0.002);
        assert_eq!(p.curvature_at(500.0), 0.002);
    }
}
