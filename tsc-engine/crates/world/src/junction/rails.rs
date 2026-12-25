//! The rails of a set of points as the original lays them (spec: `formats/xsec.md`, "Junctions").
//!
//! The two lines that leave the toe are walked outwards from it. Where the inner rails would run
//! through each other, the original does not notch them: the inner rails are blades for the first
//! metres, then closure rails that end where the check rail line meets the other rail, and from the
//! vee on they carry on past a wall that runs along the bisector. Wing and check rails stand beside
//! the vee for a guard length either side of it, flared at both ends.

use super::{Sample, TrackLine, length, sample};

/// How far from the toe the lines are walked. The vee is within a few tens of metres.
const REACH: f32 = 150.0;
/// Metres between the points of a walked line.
pub(super) const STEP: f32 = 0.5;
/// Crossings are only looked for between points this far apart along their lines.
const WINDOW: f32 = 12.0;
/// A blade is at least this long, and this long if the lines never part by a rail width.
const LEAST_BLADE: f32 = 1.0;
const DEFAULT_BLADE: f32 = 5.0;
/// Where the blade is looked for if the lines never part.
const DEFAULT_START: f32 = 0.5;
/// How far a check rail starts before the crossing that it belongs to.
const CHECK_BEFORE_RIGHT: f32 = 0.05;
const CHECK_BEFORE_LEFT: f32 = 0.15;

/// What the junction needs of the section's properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuardRules {
    /// How far a check rail is set in from the middle of the running rail.
    pub indent: f32,
    /// Metres of check rail either side of the vee.
    pub length: f32,
    /// Metres of each flared end, and how far it opens.
    pub ext_length: f32,
    pub ext_offset: f32,
}

impl Default for GuardRules {
    fn default() -> Self {
        Self {
            indent: 0.07,
            length: 1.5,
            ext_length: 0.25,
            ext_offset: 0.1,
        }
    }
}

/// A straight piece of rail whose distance from the centre line changes evenly: metres along the
/// line, and to the right of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailLeg {
    pub from: f32,
    pub to: f32,
    pub across: [f32; 2],
}

/// A moving rail: where the lines part the width of a rail, and where of two rails.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BladeSpan {
    /// 0 for the left rail, 1 for the right.
    pub side: usize,
    pub tip: f32,
    pub heel: f32,
}

/// What the points change on one line. Distances are along the line as it is, not from the toe.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LineRails {
    /// Where the left and the right rail are missing.
    pub cuts: [Vec<[f32; 2]>; 2],
    pub legs: Vec<RailLeg>,
    pub blade: Option<BladeSpan>,
}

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
    fn offset(&self, across: f64) -> Vec<[f64; 2]> {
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

    pub(super) fn end(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// The line's own distance for one from the toe.
    pub(super) fn at(&self, d: f32) -> f32 {
        if self.from_start { d } else { self.whole - d }
    }
}

pub(super) struct Hit {
    /// Metres along the first and the second line.
    pub(super) at: [f32; 2],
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
            let p = [a[i + 1][0] - a[i][0], a[i + 1][1] - a[i][1]];
            let q = [b[j + 1][0] - b[j][0], b[j + 1][1] - b[j][1]];
            let det = p[0] * q[1] - p[1] * q[0];
            if det.abs() < 1e-9 {
                continue;
            }
            let from = [b[j][0] - a[i][0], b[j][1] - a[i][1]];
            let t = (from[0] * q[1] - from[1] * q[0]) / det;
            let u = (from[0] * p[1] - from[1] * p[0]) / det;
            let slack = 1e-5;
            if t < -slack || t > 1.0 + slack || u < -slack || u > 1.0 + slack {
                continue;
            }
            let at_first = first.along[i] + (first.along[i + 1] - first.along[i]) * t as f32;
            let at_second = second.along[j] + (second.along[j + 1] - second.along[j]) * u as f32;
            let unit = |v: [f64; 2]| {
                let l = v[0].hypot(v[1]);
                [v[0] / l, v[1] / l]
            };
            let (p, q) = (unit(p), unit(q));
            let mean = [p[0] + q[0], p[1] + q[1]];
            let l = mean[0].hypot(mean[1]);
            let ahead = if l > 1e-9 {
                [mean[0] / l, mean[1] / l]
            } else {
                p
            };
            return Some(Hit {
                at: [at_first, at_second],
                point: [
                    a[i][0] + p[0] * 0.0 + (a[i + 1][0] - a[i][0]) * t,
                    a[i][1] + (a[i + 1][1] - a[i][1]) * t,
                ],
                ahead,
            });
        }
    }
    None
}

/// Where `line` (`across` to its right) passes the wall through `hit` along the bisector, going
/// outwards from where it crosses: the rail is only there from this on.
fn wall(profile: &Profile, across: f64, hit: &Hit, near: f32) -> f32 {
    let normal = [hit.ahead[1], -hit.ahead[0]];
    let places = profile.offset(across);
    let side = |i: usize| {
        (places[i][0] - hit.point[0]) * normal[0] + (places[i][1] - hit.point[1]) * normal[1]
    };
    let start = profile
        .along
        .iter()
        .position(|&d| d >= near - 6.0)
        .unwrap_or(0);
    let first = side(start);
    for i in start..places.len() - 1 {
        let (a, b) = (side(i), side(i + 1));
        if (a > 0.0) != (first > 0.0) || (b > 0.0) == (first > 0.0) {
            continue;
        }
        let t = (a / (a - b)) as f32;
        return profile.along[i] + (profile.along[i + 1] - profile.along[i]) * t;
    }
    near
}

/// Which line: the one that turns out of the main line, or the main line.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Branch,
    Main,
}

struct Plan<'a> {
    branch: &'a Profile,
    main: &'a Profile,
    rules: &'a GuardRules,
    half: f64,
    width: f64,
    /// 1 if the branch goes to the right of the main line, -1 if to the left.
    right: f64,
    out: [LineRails; 2],
}

impl Plan<'_> {
    fn profile(&self, which: Which) -> &Profile {
        match which {
            Which::Branch => self.branch,
            Which::Main => self.main,
        }
    }

    fn slot(which: Which) -> usize {
        usize::from(which == Which::Main)
    }

    /// A leg as the line has it: a distance and a place to the right, in the line's own frame.
    fn leg(&mut self, which: Which, [from, to]: [f32; 2], across: [f32; 2]) {
        let profile = self.profile(which);
        let (to, from) = (to.min(profile.end()), from.max(0.0));
        if to <= from + 1e-4 || to.is_nan() {
            return;
        }
        let sign = if profile.from_start { 1.0 } else { -1.0 };
        let [lower, upper] = [profile.at(from), profile.at(to)];
        // The line's frame runs the other way for a reversed line.
        let (start, end) = if lower <= upper {
            ((lower, across[0] * sign), (upper, across[1] * sign))
        } else {
            ((upper, across[1] * sign), (lower, across[0] * sign))
        };
        let slot = Self::slot(which);
        self.out[slot].legs.push(RailLeg {
            from: start.0,
            to: end.0,
            across: [start.1, end.1],
        });
    }

    fn cut(&mut self, which: Which, across: f32, [from, to]: [f32; 2]) {
        let profile = self.profile(which);
        let (from, to) = (from.max(0.0), to.min(profile.whole));
        if to <= from || to.is_nan() {
            return;
        }
        let sign = if profile.from_start { 1.0 } else { -1.0 };
        let side = usize::from(across * sign > 0.0);
        let [a, b] = [profile.at(from), profile.at(to)];
        let slot = Self::slot(which);
        self.out[slot].cuts[side].push([a.min(b), a.max(b)]);
    }

    /// A check rail with a flared end at either end, `across` to the side of the line.
    fn check(&mut self, which: Which, across: f32, span: [f32; 2], flare_start: bool) {
        let r = self.rules;
        let flared = across - across.signum() * r.ext_offset;
        let [from, to] = span;
        if flare_start {
            self.leg(which, [from - r.ext_length, from], [flared, across]);
        }
        self.leg(which, [from, to], [across, across]);
        self.leg(which, [to, to + r.ext_length], [across, flared]);
    }
}

/// The rails of a turnout, for the branch and then the main line, or `None` where their rails do
/// not cross and the shapes alone have to decide.
pub fn turnout(
    branch: (&TrackLine, bool),
    main: (&TrackLine, bool),
    rules: &GuardRules,
) -> Option<[LineRails; 2]> {
    let branch_profile = Profile::new(branch.0, branch.1)?;
    let main_profile = Profile::new(main.0, main.1)?;
    let h = f64::from(branch.0.half);
    let w = f64::from(branch.0.rail_width);
    // Which way the branch goes is which of its rails meets the main line's.
    let (sigma, centres) = [1.0, -1.0].into_iter().find_map(|s: f64| {
        cross(&branch_profile, -s * h, &main_profile, s * h).map(|hit| (s, hit))
    })?;
    let mut plan = Plan {
        branch: &branch_profile,
        main: &main_profile,
        rules,
        half: h,
        width: w,
        right: sigma,
        out: [LineRails::default(), LineRails::default()],
    };
    plan.build(&centres);
    Some(plan.out)
}

impl Plan<'_> {
    fn build(&mut self, centres: &Hit) {
        let (h, w, s) = (self.half, self.width, self.right);
        let r1 = (self.half as f32) - self.rules.indent;
        let (branch, main) = (self.branch, self.main);

        // Where the two rails are a width apart, and where they have parted by two.
        let first = cross(main, s * w / 2.0, branch, s * w / 4.0);
        let (z0, z1) = match &first {
            Some(hit) => {
                let z0 = hit.at[1].max(0.0);
                let second = cross(main, s * w, branch, -s * w).map(|hit| hit.at[1]);
                (
                    z0,
                    second.map_or(z0 + DEFAULT_BLADE, |z| z.max(z0 + LEAST_BLADE)),
                )
            }
            None => (DEFAULT_START, DEFAULT_START + DEFAULT_BLADE),
        };

        // The rails that run through each other are the branch's on the side it turns to and the
        // main line's on the other.
        let inner = [
            (Which::Branch, (-s * h) as f32),
            (Which::Main, (s * h) as f32),
        ];
        let edge = |across: f64| across;
        let vee = cross(branch, -s * (h - w / 2.0), main, s * (h - w / 2.0));
        let walls = vee.as_ref().map(|hit| {
            [
                wall(branch, -s * h, hit, hit.at[0]),
                wall(main, s * h, hit, hit.at[1]),
            ]
        });

        // Where each closure rail ends, and where each check rail starts.
        let e1 = cross(
            branch,
            edge(-s * f64::from(r1) - s * w / 2.0),
            main,
            s * h - s * w / 2.0,
        );
        let e2 = cross(
            branch,
            -s * h + s * w / 2.0,
            main,
            s * f64::from(r1) + s * w / 2.0,
        );
        let [a_end, b_end, a_check, b_check] = if s > 0.0 {
            let (e1, e2) = (e1.as_ref(), e2.as_ref());
            [
                e2.map(|e| e.at[0]),
                e1.map(|e| e.at[1]),
                e1.map(|e| e.at[0] - CHECK_BEFORE_RIGHT),
                e2.map(|e| e.at[1]),
            ]
        } else {
            let (e1, e2) = (e1.as_ref(), e2.as_ref());
            [
                e2.map(|e| e.at[1]),
                e1.map(|e| e.at[0] + CHECK_BEFORE_LEFT),
                e1.map(|e| e.at[1] - CHECK_BEFORE_LEFT),
                e2.map(|e| e.at[0] - CHECK_BEFORE_RIGHT),
            ]
        };

        // Blades, as the part of the inner rail the moving blade replaces.
        for (which, across) in inner {
            let profile = self.profile(which);
            let sign = if profile.from_start { 1.0 } else { -1.0 };
            let side = usize::from(across * sign > 0.0);
            let span = BladeSpan {
                side,
                tip: profile.at(z0),
                heel: profile.at(z1),
            };
            self.out[Self::slot(which)].blade = Some(span);
            self.cut(which, across, [z0, z1]);
        }
        // The gap between the end of each closure rail and the wall.
        if let Some([branch_wall, main_wall]) = walls {
            for (which, end, wall) in [
                (Which::Branch, a_end, branch_wall),
                (Which::Main, b_end, main_wall),
            ] {
                let across = inner[Self::slot(which)].1;
                let end = end.unwrap_or(wall);
                self.cut(which, across, [end.min(wall), wall]);
            }
        }

        // Check rails opposite the vee, for the guard length either side of where the rails cross.
        let guard = self.rules.length;
        let a_window = [centres.at[0] - guard, centres.at[0] + guard];
        let b_window = [centres.at[1] - guard, centres.at[1] + guard];
        let r = r1;
        let sf = s as f32;
        if let Some(start) = a_check {
            let far = a_window[1];
            // The branch has one rail on each side of its middle.
            self.check(Which::Branch, -sf * r, [start, far], false);
            self.check(Which::Branch, sf * r, [a_window[0], far], true);
        }
        if let Some(start) = b_check {
            let far = b_window[1];
            self.check(Which::Main, sf * r, [start, far], false);
            self.check(Which::Main, -sf * r, [b_window[0], far], true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::TimberRules;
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
    fn a_turnout_to_the_right_cuts_the_inner_rails() {
        let main = [curve(100.0, 100.0, [0.0, 1.0], 120.0, 0.0)];
        let branch = [curve(100.0, 100.0, [0.0, 1.0], 120.0, 1.0 / 190.0)];
        let [branch_rails, main_rails] = turnout(
            (&line(&branch), true),
            (&line(&main), true),
            &GuardRules::default(),
        )
        .expect("the rails cross");
        // The branch turns right, so the main line's blade is its right rail.
        assert_eq!(main_rails.blade.map(|b| b.side), Some(1));
        assert_eq!(branch_rails.blade.map(|b| b.side), Some(0));
        let heel = main_rails.blade.expect("blade").heel;
        assert!(
            (heel - (2.0 * 190.0 * 0.14_f32).sqrt()).abs() < 0.6,
            "{heel}"
        );
        // The right rail of the main line is gone from the blade tip to past the vee, the left stays.
        let tip = main_rails.blade.expect("blade").tip;
        assert!(
            (tip - (2.0 * 190.0 * 0.0175_f32).sqrt()).abs() < 0.3,
            "{tip}"
        );
        assert!((main_rails.cuts[1][0][0] - tip).abs() < 0.01);
        let [_, end] = *main_rails.cuts[1].last().expect("cut");
        assert!(end > heel + 3.0, "{end}");
        assert!(main_rails.cuts[0].is_empty());
        // Both lines get check rails.
        assert!(branch_rails.legs.len() >= 5, "{:?}", branch_rails.legs);
        assert!(main_rails.legs.len() >= 5, "{:?}", main_rails.legs);
    }

    #[test]
    fn a_reversed_line_is_the_same_in_its_own_frame() {
        let main = [curve(100.0, 220.0, [0.0, -1.0], 120.0, 0.0)];
        let branch = [curve(100.0, 100.0, [0.0, 1.0], 120.0, 1.0 / 190.0)];
        // The main line is drawn running towards the toe, so its right rail is on the other side.
        let [_, main_rails] = turnout(
            (&line(&branch), true),
            (&line(&main), false),
            &GuardRules::default(),
        )
        .expect("the rails cross");
        assert_eq!(main_rails.blade.map(|b| b.side), Some(0));
        let blade = main_rails.blade.expect("blade");
        assert!(blade.tip > blade.heel && blade.tip > 116.0, "{blade:?}");
    }
}
