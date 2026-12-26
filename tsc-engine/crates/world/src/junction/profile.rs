//! Lines walked outwards from a junction, and where the rails beside two of them cross.

use super::{Sample, TrackLine, length, sample};

/// How far from the toe the lines are walked. The vee is within a few tens of metres.
const REACH: f32 = 150.0;
/// Metres between the points of a walked line.
pub(super) const STEP: f32 = 0.5;
/// Crossings are only looked for between points this far apart along their lines.
const WINDOW: f32 = 12.0;

/// A line walked outwards from the toe.
pub(super) struct Profile {
    pub(super) along: Vec<f32>,
    pub(super) point: Vec<[f64; 3]>,
    /// To the right going outwards.
    pub(super) right: Vec<[f64; 2]>,
    /// Length of the line, which is more than the part walked.
    pub(super) whole: f32,
    pub(super) from_start: bool,
}

impl Profile {
    pub(super) fn new(line: &TrackLine, from_start: bool) -> Option<Self> {
        Self::with_reach(line, from_start, REACH)
    }

    /// The line walked outwards for at most `reach` metres.
    pub(super) fn with_reach(line: &TrackLine, from_start: bool, reach: f32) -> Option<Self> {
        let whole = length(line);
        let walked = whole.min(reach);
        if walked <= STEP || walked.is_nan() {
            return None;
        }
        let steps = (walked / STEP).ceil() as u32;
        let (mut along, mut point, mut right) = (Vec::new(), Vec::new(), Vec::new());
        for step in 0..=steps {
            let d = walked * step as f32 / steps as f32;
            let at = if from_start { d } else { whole - d };
            let Sample {
                point: p, ahead, ..
            } = sample(line, at)?;
            let side = [ahead[1], -ahead[0]];
            along.push(d);
            point.push(p);
            right.push(if from_start {
                side
            } else {
                [-side[0], -side[1]]
            });
        }
        Some(Self {
            along,
            point,
            right,
            whole,
            from_start,
        })
    }

    /// Where the line is, `across` to the right of it, at each point.
    pub(super) fn offset(&self, across: f64) -> Vec<[f64; 2]> {
        self.point
            .iter()
            .zip(&self.right)
            .map(|(p, r)| [p[0] + r[0] * across, p[2] + r[1] * across])
            .collect()
    }

    /// Where the line is, `across` to the right of it, `d` metres from the toe.
    pub(super) fn place(&self, d: f32, across: f64) -> [f64; 2] {
        let last = self.along.len() - 1;
        let i = self.along.partition_point(|&a| a < d).clamp(1, last);
        let span = self.along[i] - self.along[i - 1];
        let f = if span > 0.0 {
            f64::from(((d - self.along[i - 1]) / span).clamp(0.0, 1.0))
        } else {
            0.0
        };
        let at = |k: usize| {
            [
                self.point[k][0] + self.right[k][0] * across,
                self.point[k][2] + self.right[k][1] * across,
            ]
        };
        let (a, b) = (at(i - 1), at(i));
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }

    /// Which way the line runs, `d` metres from the toe; nothing past its end.
    pub(super) fn ahead(&self, d: f32) -> Option<[f64; 2]> {
        let i = self.along.partition_point(|&a| a < d).max(1);
        let (p, q) = (self.point[i - 1], self.point.get(i)?);
        let (x, z) = (q[0] - p[0], q[2] - p[2]);
        let l = x.hypot(z);
        (l > 0.0).then_some([x / l, z / l])
    }

    pub(super) fn end(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// The line's own distance for one from the toe.
    pub(super) fn at(&self, d: f32) -> f32 {
        if self.from_start { d } else { self.whole - d }
    }
}

/// Metres between two lines at a distance along each, if both reach that far.
pub(super) fn gap(a: &Profile, at_a: f32, b: &Profile, at_b: f32) -> Option<f64> {
    if at_a > a.end() || at_b > b.end() {
        return None;
    }
    let (p, q) = (a.place(at_a, 0.0), b.place(at_b, 0.0));
    Some((p[0] - q[0]).hypot(p[1] - q[1]))
}

pub(super) struct Hit {
    /// Metres along the first and the second line, at the side of them that crosses: along the inside
    /// of a bend that is less than along the line itself.
    pub(super) at: [f32; 2],
    /// The same, along the lines themselves.
    pub(super) centre: [f32; 2],
    pub(super) point: [f64; 2],
    /// Unit vector along the middle of the two.
    pub(super) ahead: [f64; 2],
}

/// The first place the line `first` (`first_across` to the right of it) crosses `second`, looking
/// along `first` from the toe.
pub(super) fn cross(
    first: &Profile,
    first_across: f64,
    second: &Profile,
    second_across: f64,
) -> Option<Hit> {
    find(
        first,
        first_across,
        second,
        second_across,
        (WINDOW / STEP) as usize,
    )
}

/// As `cross`, looking at every pair of stretches, as the original does.
pub(super) fn cross_all(
    first: &Profile,
    first_across: f64,
    second: &Profile,
    second_across: f64,
) -> Option<Hit> {
    find(first, first_across, second, second_across, usize::MAX)
}

/// The last place, looking back along `first` from its end and for each stretch along `second` from
/// its own.
pub(super) fn cross_back(
    first: &Profile,
    first_across: f64,
    second: &Profile,
    second_across: f64,
) -> Option<Hit> {
    let a = first.offset(first_across);
    let b = second.offset(second_across);
    let (i, j, [t, u]) = (0..a.len() - 1).rev().find_map(|i| {
        let mut others = (0..b.len() - 1).rev();
        others.find_map(|j| meet([a[i], a[i + 1]], [b[j], b[j + 1]]).map(|at| (i, j, at)))
    })?;
    let mut hit = Hit::new([first, second], [&a, &b], [i, j], [t, u]);
    // The original counts these from the end of the line itself.
    for (at, (line, places)) in hit.at.iter_mut().zip([(first, &a), (second, &b)]) {
        *at += line.end() - along(places, places.len() - 2, 1.0);
    }
    Some(hit)
}

fn find(
    first: &Profile,
    first_across: f64,
    second: &Profile,
    second_across: f64,
    reach: usize,
) -> Option<Hit> {
    let a = first.offset(first_across);
    let b = second.offset(second_across);
    for i in 0..a.len() - 1 {
        let low = i.saturating_sub(reach);
        let high = i.saturating_add(reach).min(b.len() - 1);
        for j in low..high {
            if let Some(at) = meet([a[i], a[i + 1]], [b[j], b[j + 1]]) {
                return Some(Hit::new([first, second], [&a, &b], [i, j], at));
            }
        }
    }
    None
}

/// How far along each of two stretches they cross, from 0 to 1.
fn meet(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> Option<[f64; 2]> {
    let p = [a[1][0] - a[0][0], a[1][1] - a[0][1]];
    let q = [b[1][0] - b[0][0], b[1][1] - b[0][1]];
    let det = p[0] * q[1] - p[1] * q[0];
    if det.abs() < 1e-9 {
        return None;
    }
    let from = [b[0][0] - a[0][0], b[0][1] - a[0][1]];
    let t = (from[0] * q[1] - from[1] * q[0]) / det;
    let u = (from[0] * p[1] - from[1] * p[0]) / det;
    let slack = 1e-5;
    let on = |f: f64| (-slack..=1.0 + slack).contains(&f);
    (on(t) && on(u)).then_some([t, u])
}

/// Metres along `places` to `f` of the way from the `i`th to the next.
fn along(places: &[[f64; 2]], i: usize, f: f64) -> f32 {
    let step = |k: usize| {
        let (p, q) = (places[k], places[k + 1]);
        (q[0] - p[0]).hypot(q[1] - p[1])
    };
    ((0..i).map(step).sum::<f64>() + step(i) * f) as f32
}

impl Hit {
    /// Where stretch `on[0]` of the first line crosses `on[1]` of the second, `at` of the way along.
    fn new(lines: [&Profile; 2], places: [&[[f64; 2]]; 2], on: [usize; 2], at: [f64; 2]) -> Self {
        let centre = |k: usize| {
            let (line, i) = (lines[k], on[k]);
            line.along[i] + (line.along[i + 1] - line.along[i]) * at[k] as f32
        };
        let unit = |k: usize| {
            let (p, q) = (places[k][on[k]], places[k][on[k] + 1]);
            let l = (q[0] - p[0]).hypot(q[1] - p[1]);
            [(q[0] - p[0]) / l, (q[1] - p[1]) / l]
        };
        let (p, q) = (unit(0), unit(1));
        let mean = [p[0] + q[0], p[1] + q[1]];
        let l = mean[0].hypot(mean[1]);
        let (from, to) = (places[0][on[0]], places[0][on[0] + 1]);
        Self {
            at: [
                along(places[0], on[0], at[0]),
                along(places[1], on[1], at[1]),
            ],
            centre: [centre(0), centre(1)],
            point: [
                from[0] + (to[0] - from[0]) * at[0],
                from[1] + (to[1] - from[1]) * at[0],
            ],
            ahead: if l > 1e-9 {
                [mean[0] / l, mean[1] / l]
            } else {
                p
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::{GuardRules, TimberRules};
    use crate::{Curve, CurveShape, Position};

    fn curve(x: f32, z: f32, direction: [f32; 2], length: f32, curvature: f32) -> Curve {
        Curve {
            start: Position {
                tile: [0, 0],
                offset: [x, z],
            },
            direction,
            length,
            shape: CurveShape::Arc {
                curvature,
                sign: 1.0,
            },
        }
    }

    fn line(curves: &[Curve]) -> TrackLine<'_> {
        TrackLine {
            curves,
            heights: &[],
            half: 0.752,
            rail_width: 0.07,
            timbers: TimberRules {
                pitch: 0.65,
                max_length: 4.5,
                overhang: 0.45,
            },
            guard: GuardRules::default(),
        }
    }

    #[test]
    fn a_crossing_is_as_far_as_the_rail_is_long() {
        // The right rail of a line that bends right is on the inside, and so shorter.
        let bend = [curve(100.0, 100.0, [0.0, 1.0], 120.0, 1.0 / 190.0)];
        let straight = [curve(100.0, 100.0, [0.0, 1.0], 120.0, 0.0)];
        let (bend, straight) = (line(&bend), line(&straight));
        let bend = Profile::new(&bend, true).expect("walked");
        let straight = Profile::new(&straight, true).expect("walked");
        let hit = cross_all(&bend, -0.752, &straight, 0.752).expect("they cross");
        assert!((hit.at[1] - hit.centre[1]).abs() < 1e-3);
        let longer = hit.at[0] / hit.centre[0];
        assert!((longer - (190.0 + 0.752) / 190.0).abs() < 1e-4, "{longer}");
    }

    #[test]
    fn lines_that_cross_twice_have_a_last_crossing() {
        let straight = [curve(100.0, 100.0, [0.0, 1.0], 120.0, 0.0)];
        // Starts to the left, bends across and comes back.
        let angle = (60.0_f32 / 190.0).asin();
        let bend = [curve(
            95.0,
            100.0,
            [angle.sin(), angle.cos()],
            120.0,
            -1.0 / 190.0,
        )];
        let (straight, bend) = (line(&straight), line(&bend));
        let straight = Profile::new(&straight, true).expect("walked");
        let bend = Profile::new(&bend, true).expect("walked");
        let first = cross_all(&bend, 0.0, &straight, 0.0).expect("they cross");
        let last = cross_back(&bend, 0.0, &straight, 0.0).expect("they cross");
        // Both are as far from the middle of the bend, which is 60 metres on.
        assert!(first.at[1] < 30.0 && last.at[1] > 90.0);
        assert!((first.at[1] + last.at[1] - 120.0).abs() < 0.1);
        assert!((last.at[0] - last.centre[0]).abs() < 0.01);
    }
}
