//! Which side of the track a platform is on (spec: `bin-scenario.md`, "The door key").

use crate::{Curve, path_points};

/// How far to each side of the track a platform is looked for, metres.
pub const PLATFORM_REACH: f64 = 20.0;

/// Where a line square across the track meets curves, within [`PLATFORM_REACH`] of `at` (X and Z,
/// metres). `ahead` is where the track goes there. Gives for each the metres to the right,
/// negative for the left, and the metres along the curves.
pub fn crossings(at: [f64; 2], ahead: [f32; 2], curves: &[Curve]) -> Vec<(f64, f32)> {
    let [east, north] = ahead.map(f64::from);
    // Metres to the right of `at` and ahead of it.
    let seen = |[x, z]: [f64; 2]| {
        let (x, z) = (x - at[0], z - at[1]);
        (x * north - z * east, x * east + z * north)
    };
    let mut found = Vec::new();
    let mut start = 0.0;
    for curve in curves {
        let [x, z] = curve.start.metres();
        let near = (x - at[0]).hypot(z - at[1]) <= f64::from(curve.length) + PLATFORM_REACH;
        if near {
            let points = path_points(std::slice::from_ref(curve), &[], 0.0, curve.length, 0.02);
            for pair in points.windows(2) {
                let [(right, before), (next_right, after)] =
                    [0, 1].map(|i| seen([pair[i].position[0], pair[i].position[2]]));
                if (before < 0.0) == (after < 0.0) {
                    continue;
                }
                let part = before / (before - after);
                let right = right + (next_right - right) * part;
                if right.abs() <= PLATFORM_REACH {
                    let along = pair[0].at + (pair[1].at - pair[0].at) * part as f32;
                    found.push((right, start + along));
                }
            }
        }
        start += curve.length;
    }
    found
}

/// Which of `platforms` a train stands at, all in metres to the right of its track: the nearest on
/// the right, or else on the left, that no other track of `tracks` lies in front of.
pub fn platform_beside(platforms: &[f64], tracks: &[f64]) -> Option<f64> {
    [1.0, -1.0].into_iter().find_map(|side| {
        let nearest = |list: &[f64]| {
            let there = list.iter().map(|right| right * side);
            there.filter(|away| *away >= 0.0).min_by(f64::total_cmp)
        };
        let platform = nearest(platforms)?;
        let clear = nearest(tracks).is_none_or(|track| platform <= track);
        clear.then_some(platform * side)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveShape, Position};

    fn straight(x: f32, z: f32, direction: [f32; 2], length: f32) -> Curve {
        Curve {
            start: Position {
                tile: [0, 0],
                offset: [x, z],
            },
            direction,
            length,
            shape: CurveShape::Straight,
        }
    }

    #[test]
    fn a_line_across_the_track_meets_what_is_beside_it() {
        let (at, north) = ([100.0, 500.0], [0.0, 1.0]);
        // Laid the other way, in two pieces.
        let right = [
            straight(103.0, 700.0, [0.0, -1.0], 150.0),
            straight(103.0, 550.0, [0.0, -1.0], 150.0),
        ];
        let found = crossings(at, north, &right);
        assert_eq!(found.len(), 1);
        assert!((found[0].0 - 3.0).abs() < 1e-3 && (found[0].1 - 200.0).abs() < 1e-2);
        // Seen by a track that goes south it is on the left.
        assert!((crossings(at, [0.0, -1.0], &right)[0].0 + 3.0).abs() < 1e-3);
        // Too far away, and past its end.
        assert!(crossings(at, north, &[straight(121.0, 400.0, north, 200.0)]).is_empty());
        assert!(crossings(at, north, &[straight(103.0, 510.0, north, 200.0)]).is_empty());
    }

    #[test]
    fn the_platform_with_no_track_before_it_counts() {
        assert_eq!(platform_beside(&[], &[]), None);
        assert_eq!(platform_beside(&[3.0], &[]), Some(3.0));
        assert_eq!(platform_beside(&[-3.0], &[]), Some(-3.0));
        // The one on the right belongs to the next track.
        assert_eq!(platform_beside(&[-3.0, 6.0], &[3.4]), Some(-3.0));
        assert_eq!(platform_beside(&[6.0], &[3.4]), None);
        // With one on each side the right goes first, however near the other is.
        assert_eq!(platform_beside(&[-2.0, 3.0, 9.0], &[12.0]), Some(3.0));
    }
}
