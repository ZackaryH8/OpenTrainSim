//! Where track lines run into each other, and what has to be built there (spec: `xsec.md`,
//! "Junctions").
//!
//! The original has a builder for each kind of junction. We work from the shapes alone: wherever two
//! centre lines are close, rails are cut where they cross, check rails face the cuts, and timbers
//! span both lines.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Curve, HeightPoint, point_at};

/// Centre lines closer than this share a junction. Parallel tracks are further apart.
const REACH: f64 = 2.7;
/// Lines this much higher or lower pass over or under.
const CLEARANCE: f64 = 0.5;
/// Metres between the samples of a line.
const STEP: f32 = 0.5;
/// Side of a square of the lookup grid. At least the longest timber.
const CELL: f64 = 6.0;
/// Room for a wheel flange beside a rail.
const FLANGEWAY: f64 = 0.045;
/// A check rail: its straight part, and each flared end.
const CHECK_STRAIGHT: f32 = 1.5;
const CHECK_END: f32 = 0.25;
const CHECK_FLARE: f32 = 0.1;
/// A switch blade is hinged where it has drawn this far from its stock rail, which leaves room for
/// it to open.
const HEEL_GAP: f64 = 0.14;
/// No blade is longer than this.
const LONGEST_BLADE: f32 = 25.0;

/// A ribbon of track that can take part in a junction.
#[derive(Debug, Clone, Copy)]
pub struct TrackLine<'a> {
    pub curves: &'a [Curve],
    pub heights: &'a [HeightPoint],
    /// From the centre line to the middle of each rail.
    pub half: f32,
    pub rail_width: f32,
    pub timbers: TimberRules,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimberRules {
    pub pitch: f32,
    /// A timber that would be longer than this is one for each line instead.
    pub max_length: f32,
    /// How far a timber reaches past the middle of an outer rail.
    pub overhang: f32,
}

/// What differs from plain track on one line. All distances are metres along it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlap {
    /// Where the line is in a junction.
    pub ranges: Vec<[f32; 2]>,
    /// Where the left and the right rail are missing.
    pub cuts: [Vec<[f32; 2]>; 2],
    pub checks: Vec<CheckRail>,
    pub timbers: Vec<Timber>,
    /// The switch blades that are on this line. Their rails are among the `cuts`.
    pub blades: Vec<Blade>,
    /// How many earlier lines this one runs into, to keep surfaces from being level with theirs.
    pub rank: u8,
}

/// The ways out of a set of points: lines that leave one place together.
#[derive(Debug, Clone, PartialEq)]
pub struct Switch {
    /// Each a line, and whether it leaves by its start.
    pub exits: Vec<(usize, bool)>,
}

/// A rail that moves with the points, from its tip to the heel it turns about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blade {
    /// Which of the switches, and which of its exits the blade closes for.
    pub switch: usize,
    pub exit: usize,
    /// 0 for the left rail, 1 for the right.
    pub side: usize,
    pub tip: f32,
    pub heel: f32,
}

/// A short rail inside one of the running rails, as points along the line and to the right of it.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckRail {
    pub points: [[f32; 2]; 4],
}

/// A timber square across the line, from `left` to `right` of it (right is positive).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timber {
    pub at: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Clone, Copy)]
struct Sample {
    at: f32,
    point: [f64; 3],
    /// Unit vector, X and Z.
    ahead: [f64; 2],
}

impl Sample {
    fn right(&self) -> [f64; 2] {
        [self.ahead[1], -self.ahead[0]]
    }

    fn beside(&self, across: f64) -> [f64; 3] {
        let [x, z] = self.right();
        let [px, py, pz] = self.point;
        [px + x * across, py, pz + z * across]
    }
}

/// The nearest place on another line to some point.
#[derive(Clone, Copy)]
struct Near {
    line: usize,
    distance: f64,
    /// Positive to the right of that line.
    across: f64,
    /// Metres along that line.
    at: f32,
}

struct Lines {
    samples: Vec<Vec<Sample>>,
    /// Segments, as line and first sample, by the square their start is in.
    grid: HashMap<[i32; 2], Vec<(u32, u32)>>,
}

fn square(x: f64, z: f64) -> [i32; 2] {
    [(x / CELL).floor() as i32, (z / CELL).floor() as i32]
}

impl Lines {
    fn new(lines: &[TrackLine]) -> Self {
        let samples: Vec<Vec<Sample>> = lines.iter().map(samples).collect();
        let mut grid: HashMap<[i32; 2], Vec<(u32, u32)>> = HashMap::new();
        for (line, samples) in samples.iter().enumerate() {
            for (i, pair) in samples.windows(2).enumerate() {
                let [x, _, z] = pair[0].point;
                grid.entry(square(x, z))
                    .or_default()
                    .push((line as u32, i as u32));
            }
        }
        Self { samples, grid }
    }

    /// Calls `each` for every segment that starts near `point`.
    fn around(&self, point: [f64; 3], mut each: impl FnMut(usize, [Sample; 2])) {
        let [cx, cz] = square(point[0], point[2]);
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                for &(line, i) in self.grid.get(&[x, z]).into_iter().flatten() {
                    let s = &self.samples[line as usize];
                    each(line as usize, [s[i as usize], s[i as usize + 1]]);
                }
            }
        }
    }

    /// The other lines that pass `point` within `reach`. A line that only ends or starts there does
    /// not pass it.
    fn passing(&self, own: usize, point: [f64; 3], reach: f64, found: &mut Vec<Near>) {
        found.clear();
        self.around(point, |line, [a, b]| {
            if line == own {
                return;
            }
            let along = [b.point[0] - a.point[0], b.point[2] - a.point[2]];
            let from = [point[0] - a.point[0], point[2] - a.point[2]];
            let length = along[0] * along[0] + along[1] * along[1];
            if length <= 0.0 {
                return;
            }
            let t = (from[0] * along[0] + from[1] * along[1]) / length;
            // Only square off the segment. The slack is for the outside of a bend.
            if !(-0.05..=1.05).contains(&t) {
                return;
            }
            let off = [from[0] - along[0] * t, from[1] - along[1] * t];
            let distance = off[0].hypot(off[1]);
            let height = a.point[1] + (b.point[1] - a.point[1]) * t;
            if distance > reach || (height - point[1]).abs() > CLEARANCE {
                return;
            }
            let at = a.at + (b.at - a.at) * t as f32;
            let total = self.samples[line].last().map_or(0.0, |s| s.at);
            if at < 0.05 || at > total - 0.05 {
                return;
            }
            let right = a.right();
            let across = from[0] * right[0] + from[1] * right[1];
            match found.iter_mut().find(|near| near.line == line) {
                Some(near) if near.distance <= distance => {}
                Some(near) => {
                    *near = Near {
                        line,
                        distance,
                        across,
                        at,
                    }
                }
                None => found.push(Near {
                    line,
                    distance,
                    across,
                    at,
                }),
            }
        });
    }

    /// Where the other lines cross the square line through `station`: distance to the right.
    fn crossing(&self, own: usize, station: &Sample, reach: f64) -> Vec<(usize, f64)> {
        let mut found: Vec<(usize, f64)> = Vec::new();
        let right = station.right();
        self.around(station.point, |line, [a, b]| {
            if line == own {
                return;
            }
            let ahead = |s: &Sample| {
                (s.point[0] - station.point[0]) * station.ahead[0]
                    + (s.point[2] - station.point[2]) * station.ahead[1]
            };
            let (from, to) = (ahead(&a), ahead(&b));
            if (from > 0.0) == (to > 0.0) {
                return;
            }
            let t = from / (from - to);
            let at = |axis: usize| a.point[axis] + (b.point[axis] - a.point[axis]) * t;
            let across =
                (at(0) - station.point[0]) * right[0] + (at(2) - station.point[2]) * right[1];
            if across.abs() <= reach
                && (at(1) - station.point[1]).abs() <= CLEARANCE
                && found.iter().all(|&(other, _)| other != line)
            {
                found.push((line, across));
            }
        });
        found.sort_by_key(|&(line, _)| line);
        found
    }
}

fn length(line: &TrackLine) -> f32 {
    line.curves.iter().map(|curve| curve.length).sum()
}

fn sample(line: &TrackLine, at: f32) -> Option<Sample> {
    let point = point_at(line.curves, line.heights, at)?;
    Some(Sample {
        at: point.at,
        point: point.position,
        ahead: point.direction.map(f64::from),
    })
}

fn samples(line: &TrackLine) -> Vec<Sample> {
    let length = length(line);
    // A damaged length would ask for endless samples.
    if !(length > 0.0 && length < 1e5) {
        return Vec::new();
    }
    let steps = (length / STEP).ceil().max(1.0) as u32;
    (0..=steps)
        .filter_map(|step| sample(line, length * step as f32 / steps as f32))
        .collect()
}

/// Joins ranges that overlap or nearly do.
fn merged(mut ranges: Vec<[f32; 2]>, gap: f32) -> Vec<[f32; 2]> {
    ranges.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut joined: Vec<[f32; 2]> = Vec::new();
    for [from, to] in ranges {
        match joined.last_mut() {
            Some(last) if from <= last[1] + gap => last[1] = last[1].max(to),
            _ => joined.push([from, to]),
        }
    }
    joined
}

/// The junctions among `lines`, one entry for each. `switches` says where there are points.
pub fn overlaps(lines: &[TrackLine], switches: &[Switch]) -> Vec<Overlap> {
    let all = Lines::new(lines);
    // Found first, because a rail that moves does not stand in for one lying under it.
    let mut blades = vec![Vec::new(); lines.len()];
    for (index, switch) in switches.iter().enumerate() {
        for (exit, &(line, _)) in switch.exits.iter().enumerate() {
            for (side, sign) in [(0, -1.0), (1, 1.0)] {
                if let Some((tip, heel)) = blade(lines, &all, switch, exit, sign) {
                    blades[line].push(Blade {
                        switch: index,
                        exit,
                        side,
                        tip,
                        heel,
                    });
                }
            }
        }
    }
    // Each line is worked out by itself, so share them among the processors. A whole route has
    // thousands.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, Overlap)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut own_results = Vec::new();
                    loop {
                        let own = next.fetch_add(1, Ordering::Relaxed);
                        if own >= lines.len() {
                            break own_results;
                        }
                        own_results.push((own, overlap(lines, &all, &blades, own)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    found.sort_by_key(|&(line, _)| line);
    found.into_iter().map(|(_, overlap)| overlap).collect()
}

/// The blade of one rail of an exit, as its tip and heel, if that rail is one: the one that runs
/// between another exit's rails.
fn blade(
    lines: &[TrackLine],
    all: &Lines,
    switch: &Switch,
    exit: usize,
    sign: f32,
) -> Option<(f32, f32)> {
    let (own, from_start) = switch.exits[exit];
    let line = &lines[own];
    let total = all.samples[own].last()?.at;
    let tip = if from_start { 0.0 } else { total };
    let mut found = Vec::new();
    let mut longest = None;
    let steps = (total.min(LONGEST_BLADE) / STEP) as u32;
    for step in 1..=steps {
        let along = step as f32 * STEP;
        let at = if from_start { along } else { total - along };
        let rail = sample(line, at)?.beside(f64::from(sign * line.half));
        all.passing(own, rail, REACH, &mut found);
        // How far inside the gauge of another exit.
        let inside = found
            .iter()
            .filter(|near| switch.exits.iter().any(|&(other, _)| other == near.line))
            .map(|near| f64::from(lines[near.line].half) - near.across.abs())
            .fold(f64::MIN, f64::max);
        if inside >= HEEL_GAP {
            return Some((tip, at));
        }
        // A ribbon too short to reach the gap has a short blade.
        longest = (inside > 0.02).then_some((tip, at));
    }
    longest
}

fn overlap(lines: &[TrackLine], all: &Lines, blades: &[Vec<Blade>], own: usize) -> Overlap {
    let line = &lines[own];
    let samples = &all.samples[own];
    let total = samples.last().map_or(0.0, |s| s.at);
    let mut result = Overlap::default();
    let mut found = Vec::new();
    let mut ranges = Vec::new();
    let mut earlier: Vec<usize> = Vec::new();
    for s in samples {
        all.passing(own, s.point, REACH, &mut found);
        if found.is_empty() {
            continue;
        }
        ranges.push([(s.at - STEP).max(0.0), (s.at + STEP).min(total)]);
        for near in &found {
            if near.line < own && !earlier.contains(&near.line) {
                earlier.push(near.line);
            }
        }
    }
    result.blades = blades[own].clone();
    if ranges.is_empty() {
        return result;
    }
    result.ranges = merged(ranges, 2.0);
    result.rank = earlier.len().min(7) as u8;
    for (side, sign) in [(0, -1.0), (1, 1.0)] {
        let (mut cuts, crossings) = rail(lines, all, blades, own, sign, &result.ranges);
        let moving = blades[own].iter().filter(|blade| blade.side == side);
        cuts.extend(moving.map(|b| [b.tip.min(b.heel), b.tip.max(b.heel)]));
        result.cuts[side] = merged(cuts, 0.05);
        // The check rail is on the other rail, opposite the crossing.
        let inward = f64::from(line.half) - f64::from(line.rail_width) - FLANGEWAY;
        for at in crossings {
            let half = CHECK_STRAIGHT / 2.0;
            let (straight, end) = (-sign * inward as f32, -sign * (inward as f32 - CHECK_FLARE));
            let along = |offset: f32| (at + offset).clamp(0.0, total);
            result.checks.push(CheckRail {
                points: [
                    [along(-half - CHECK_END), end],
                    [along(-half), straight],
                    [along(half), straight],
                    [along(half + CHECK_END), end],
                ],
            });
        }
    }
    result.timbers = timbers(lines, all, own, &result.ranges);
    result
}

/// Where the rail on one side is missing, and where it crosses other rails.
fn rail(
    lines: &[TrackLine],
    all: &Lines,
    blades: &[Vec<Blade>],
    own: usize,
    sign: f32,
    ranges: &[[f32; 2]],
) -> (Vec<[f32; 2]>, Vec<f32>) {
    let line = &lines[own];
    let (mut cuts, mut crossings) = (Vec::new(), Vec::new());
    let mut found = Vec::new();
    // By other line and rail: where the last sample was, and how far inside that rail.
    let mut last: HashMap<(usize, bool), (f32, f64)> = HashMap::new();
    let width = f64::from(line.rail_width);
    for s in &all.samples[own] {
        if !ranges.iter().any(|&[a, b]| (a..=b).contains(&s.at)) {
            continue;
        }
        let rail = s.beside(f64::from(sign * line.half));
        all.passing(own, rail, REACH, &mut found);
        for near in &found {
            let half = f64::from(lines[near.line].half);
            for right in [false, true] {
                // Positive between the other line's rails.
                let inside = half - near.across * if right { 1.0 } else { -1.0 };
                let before = last.insert((near.line, right), (s.at, inside));
                // Two rails on top of each other, as a blade leaving its stock rail: draw one.
                let moves = blades[near.line].iter().any(|b| {
                    let along = b.tip.min(b.heel)..=b.tip.max(b.heel);
                    b.side == usize::from(right) && along.contains(&near.at)
                });
                if near.line < own && inside.abs() < 0.012 && !moves {
                    cuts.push([s.at - STEP / 2.0, s.at + STEP / 2.0]);
                }
                let Some((at, was)) = before else {
                    continue;
                };
                let ds = f64::from(s.at - at);
                if !(ds > 0.0 && ds < 2.0 * f64::from(STEP))
                    || (was < 0.0) == (inside < 0.0)
                    || was.abs().max(inside.abs()) > 1.2
                {
                    continue;
                }
                let slope = (inside - was) / ds;
                // Under about a degree the rails merge and do not cross.
                if slope.abs() < 0.02 {
                    continue;
                }
                let cross = f64::from(at) - was / slope;
                // Open the other rail's flangeway through this one.
                let [a, b] = [0.3 * width, width / 2.0 + FLANGEWAY + width / 4.0]
                    .map(|inside| (cross + inside / slope) as f32);
                cuts.push([a.min(b), a.max(b)]);
                crossings.push(cross as f32);
            }
        }
    }
    (cuts, crossings)
}

/// Each timber is laid by the earliest line it carries.
fn timbers(lines: &[TrackLine], all: &Lines, own: usize, ranges: &[[f32; 2]]) -> Vec<Timber> {
    let line = &lines[own];
    let rules = line.timbers;
    let mut timbers = Vec::new();
    if rules.pitch.is_nan() || rules.pitch <= 0.05 {
        return timbers;
    }
    // Lines whose centres are this far apart can still share a timber.
    let shared = f64::from(rules.max_length - 2.0 * (line.half + rules.overhang)).max(0.0);
    for &[from, to] in ranges {
        let mut at = from + rules.pitch / 2.0;
        while at <= to {
            if let Some(station) = sample(line, at) {
                let mut crossing = all.crossing(own, &station, CELL);
                crossing.push((own, 0.0));
                crossing.sort_by_key(|&(line, _)| line);
                if let Some([low, high]) = carried(&crossing, own, shared) {
                    let reach = line.half + rules.overhang;
                    timbers.push(Timber {
                        at,
                        left: low as f32 - reach,
                        right: high as f32 + reach,
                    });
                }
            }
            at += rules.pitch;
        }
    }
    timbers
}

/// Shares out the lines that cross one station, given in order with how far to the side each is,
/// among timbers no more than `shared` from centre line to centre line. Every one of the lines gets
/// the same answer. Returns the outermost lines of the timber that `own` has to lay, if it does.
fn carried(crossing: &[(usize, f64)], own: usize, shared: f64) -> Option<[f64; 2]> {
    let mut taken = vec![false; crossing.len()];
    for (first, &(line, across)) in crossing.iter().enumerate() {
        if taken[first] {
            continue;
        }
        let (mut low, mut high) = (across, across);
        for (other, &(_, across)) in crossing.iter().enumerate().skip(first + 1) {
            if !taken[other] && across.max(high) - across.min(low) <= shared {
                (low, high) = (low.min(across), high.max(across));
                taken[other] = true;
            }
        }
        if line == own {
            return Some([low, high]);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveShape, Position};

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
        }
    }

    #[test]
    fn plain_track_has_no_junctions() {
        let first = [curve(100.0, 100.0, [0.0, 1.0], 40.0, 0.0)];
        let next = [curve(100.0, 140.0, [0.0, 1.0], 40.0, 0.0)];
        let beside = [curve(103.4, 100.0, [0.0, 1.0], 80.0, 0.0)];
        let found = overlaps(&[line(&first), line(&next), line(&beside)], &[]);
        assert!(found.iter().all(|o| *o == Overlap::default()), "{found:?}");
    }

    #[test]
    fn a_turnout_has_one_frog_and_shared_timbers() {
        let straight = [curve(100.0, 100.0, [0.0, 1.0], 60.0, 0.0)];
        let turned = [curve(100.0, 100.0, [0.0, 1.0], 60.0, 1.0 / 190.0)];
        let found = overlaps(&[line(&straight), line(&turned)], &[]);
        // The rails nearest each other cross where the lines are a gauge apart.
        let frog = (2.0 * 190.0 * 1.504_f32).sqrt();
        for (overlap, side) in found.iter().zip([1, 0]) {
            assert_eq!(overlap.checks.len(), 1, "{overlap:?}");
            let [_, [from, across], [to, _], _] = overlap.checks[0].points;
            assert!(((from + to) / 2.0 - frog).abs() < 0.3, "{from} {to}");
            // Inside the rail opposite the frog.
            assert!(
                across.abs() < 0.752 && (across > 0.0) == (side == 0),
                "{across}"
            );
            assert!(
                overlap.cuts[side]
                    .iter()
                    .any(|&[a, b]| a < frog + 1.5 && b > frog - 0.5),
                "{:?}",
                overlap.cuts
            );
            // Until the lines are REACH apart.
            let end = overlap.ranges[0][1];
            assert!((end - (2.0 * 190.0 * 2.7_f32).sqrt()).abs() < 1.0, "{end}");
        }
        // One line lays the timbers that carry both, the other only where they are too long.
        let widest = |overlap: &Overlap| {
            let lengths = overlap.timbers.iter().map(|t| t.right - t.left);
            lengths.fold(0.0f32, f32::max)
        };
        assert!(widest(&found[0]) > 4.0 && widest(&found[0]) <= 4.5);
        assert!(found[1].timbers.iter().all(|t| t.at > 26.0));
        assert_eq!([found[0].rank, found[1].rank], [0, 1]);
    }

    #[test]
    fn each_exit_of_a_turnout_has_one_blade() {
        let straight = [curve(100.0, 100.0, [0.0, 1.0], 60.0, 0.0)];
        let turned = [curve(100.0, 100.0, [0.0, 1.0], 60.0, 1.0 / 190.0)];
        let switch = Switch {
            exits: vec![(0, true), (1, true)],
        };
        let found = overlaps(&[line(&straight), line(&turned)], &[switch]);
        // The turned line goes right, so the straight one's blade is its right rail.
        let heel = (2.0 * 190.0 * 0.14_f32).sqrt();
        for (exit, (overlap, side)) in found.iter().zip([1, 0]).enumerate() {
            let [blade] = overlap.blades[..] else {
                panic!("{:?}", overlap.blades)
            };
            assert_eq!((blade.exit, blade.side, blade.tip), (exit, side, 0.0));
            assert!((blade.heel - heel).abs() < 0.6, "{}", blade.heel);
            assert_eq!(overlap.cuts[side][0][0], 0.0);
            assert!(overlap.cuts[side][0][1] >= blade.heel);
            // The stock rail beside it stays whole from the start.
            assert!(overlap.cuts[1 - side].iter().all(|cut| cut[0] > 1.0));
        }
    }

    #[test]
    fn a_diamond_cuts_every_rail_twice() {
        let north = [curve(100.0, 80.0, [0.0, 1.0], 40.0, 0.0)];
        let angle = 0.2_f32;
        let across = [curve(
            100.0 - 20.0 * angle.sin(),
            100.0 - 20.0 * angle.cos(),
            [angle.sin(), angle.cos()],
            40.0,
            0.0,
        )];
        for overlap in overlaps(&[line(&north), line(&across)], &[]) {
            assert_eq!(overlap.checks.len(), 4, "{:?}", overlap.checks);
            for cuts in &overlap.cuts {
                assert!(!cuts.is_empty() && cuts.len() <= 2, "{cuts:?}");
            }
        }
    }

    #[test]
    fn a_line_left_off_a_long_timber_gets_its_own() {
        let crossing = [(0, 0.0), (1, 1.8), (2, -1.0)];
        assert_eq!(carried(&crossing, 0, 2.0), Some([0.0, 1.8]));
        assert_eq!(carried(&crossing, 1, 2.0), None);
        assert_eq!(carried(&crossing, 2, 2.0), Some([-1.0, -1.0]));
    }

    #[test]
    fn a_bridge_is_not_a_junction() {
        let under = [curve(100.0, 80.0, [0.0, 1.0], 40.0, 0.0)];
        let over = [curve(80.0, 100.0, [1.0, 0.0], 40.0, 0.0)];
        let height = [HeightPoint {
            at: 0.0,
            height: 6.0,
        }];
        let over = TrackLine {
            heights: &height,
            ..line(&over)
        };
        let found = overlaps(&[line(&under), over], &[]);
        assert!(found.iter().all(|o| o.ranges.is_empty()));
    }
}
