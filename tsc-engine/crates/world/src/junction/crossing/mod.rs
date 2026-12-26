//! The rails of a diamond crossing as the original lays them (spec: `formats/xsec.md`,
//! "Junctions").
//!
//! The four arms all end at the middle, so the two lines are each an arm going in and an arm going
//! out. The original lays each rail as pieces that are cut by planes through where rails meet
//! (a wall along the bisector of the two directions at the acute meetings, a plane square to it at the
//! obtuse ones), and adds wing and check rails in the gaps. Distances in the table are from the
//! start of a profile, which begins `reach` metres before the middle.

mod rows;

use super::rails::{GuardRules, LineRails, RailLeg};
use super::{TrackLine, length, sample};
use rows::{MEETINGS, ROWS, RUNNING, Rail};

/// Metres between samples of a line.
const STEP: f64 = 0.1;
/// How far out from the middle a line is sampled.
const LIMIT: f32 = 60.0;
/// Rails further apart than this along their lines are not looked at for meetings.
const WINDOW: f64 = 20.0;

/// A line through the middle: its own direction runs from its first arm to its second.
struct Line {
    t: Vec<f64>,
    pos: Vec<[f64; 2]>,
    /// To the right of the line's own direction.
    right: Vec<[f64; 2]>,
    /// The arm for negative `t` and the arm for positive `t`.
    halves: [usize; 2],
}

fn arm_samples(line: &TrackLine, from_start: bool) -> Option<Vec<([f64; 2], [f64; 2])>> {
    let whole = length(line);
    let reach = whole.min(LIMIT);
    if reach <= STEP as f32 || reach.is_nan() {
        return None;
    }
    let steps = (f64::from(reach) / STEP).ceil() as usize;
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = (i as f32 * STEP as f32).min(reach);
        let s = sample(line, if from_start { u } else { whole - u })?;
        let ahead = if from_start {
            s.ahead
        } else {
            [-s.ahead[0], -s.ahead[1]]
        };
        out.push(([s.point[0], s.point[2]], [ahead[1], -ahead[0]]));
    }
    Some(out)
}

impl Line {
    fn new(samples: [&[([f64; 2], [f64; 2])]; 2], halves: [usize; 2]) -> Self {
        let (mut t, mut pos, mut right) = (Vec::new(), Vec::new(), Vec::new());
        for (i, &(p, r)) in samples[0].iter().enumerate().rev() {
            t.push(-(i as f64) * STEP);
            pos.push(p);
            right.push([-r[0], -r[1]]);
        }
        for (i, &(p, r)) in samples[1].iter().enumerate().skip(1) {
            t.push(i as f64 * STEP);
            pos.push(p);
            right.push(r);
        }
        Self {
            t,
            pos,
            right,
            halves,
        }
    }

    fn place(&self, i: usize, across: f64) -> [f64; 2] {
        [
            self.pos[i][0] + self.right[i][0] * across,
            self.pos[i][1] + self.right[i][1] * across,
        ]
    }

    /// Where the line is at `t`, `across` to its right.
    fn at(&self, t: f64, across: f64) -> [f64; 2] {
        let i = self
            .t
            .partition_point(|&x| x < t)
            .clamp(1, self.t.len() - 1);
        let f = ((t - self.t[i - 1]) / (self.t[i] - self.t[i - 1])).clamp(0.0, 1.0);
        let (a, b) = (self.place(i - 1, across), self.place(i, across));
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }

    /// How long the rail `across` right of the line is from `from` to `to`: on the inside of a bend
    /// it is shorter than the line.
    fn rail_length(&self, across: f64, [from, to]: [f64; 2]) -> f64 {
        let between = |&&t: &&f64| t > from && t < to;
        let stations: Vec<f64> = std::iter::once(from)
            .chain(self.t.iter().filter(between).copied())
            .chain([to])
            .collect();
        let places = stations.iter().map(|&t| self.at(t, across));
        let places: Vec<[f64; 2]> = places.collect();
        let step = |p: &[[f64; 2]]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
        places.windows(2).map(step).sum()
    }

    fn reversed(&self) -> Self {
        Self {
            t: self.t.iter().rev().map(|t| -t).collect(),
            pos: self.pos.iter().rev().copied().collect(),
            right: self.right.iter().rev().map(|r| [-r[0], -r[1]]).collect(),
            halves: [self.halves[1], self.halves[0]],
        }
    }
}

struct Meeting {
    at: [f64; 2],
    point: [f64; 2],
    /// Unit directions of the two lines there.
    ahead: [[f64; 2]; 2],
}

/// The first place where `a` (`oa` to its right) crosses `b` (`ob`), looking along `a` from its start.
fn cross(a: &Line, oa: f64, b: &Line, ob: f64) -> Option<Meeting> {
    let unit = |v: [f64; 2]| {
        let l = v[0].hypot(v[1]);
        [v[0] / l, v[1] / l]
    };
    let pb: Vec<[f64; 2]> = (0..b.t.len()).map(|j| b.place(j, ob)).collect();
    for i in 0..a.t.len() - 1 {
        let (a0, a1) = (a.place(i, oa), a.place(i + 1, oa));
        let p = [a1[0] - a0[0], a1[1] - a0[1]];
        let low = b.t.partition_point(|&x| x < a.t[i] - WINDOW);
        let high =
            b.t.partition_point(|&x| x < a.t[i] + WINDOW)
                .min(b.t.len() - 1);
        for j in low..high {
            let q = [pb[j + 1][0] - pb[j][0], pb[j + 1][1] - pb[j][1]];
            let det = p[0] * q[1] - p[1] * q[0];
            if det.abs() < 1e-12 {
                continue;
            }
            let from = [pb[j][0] - a0[0], pb[j][1] - a0[1]];
            let s = (from[0] * q[1] - from[1] * q[0]) / det;
            let u = (from[0] * p[1] - from[1] * p[0]) / det;
            if !(0.0..=1.0).contains(&s) || !(0.0..1.0).contains(&u) {
                continue;
            }
            return Some(Meeting {
                at: [
                    a.t[i] + (a.t[i + 1] - a.t[i]) * s,
                    b.t[j] + (b.t[j + 1] - b.t[j]) * u,
                ],
                point: [a0[0] + p[0] * s, a0[1] + p[1] * s],
                ahead: [unit(p), unit(q)],
            });
        }
    }
    None
}

/// Keeps the side where `normal · p < d`.
#[derive(Clone, Copy)]
struct Plane {
    normal: [f64; 2],
    d: f64,
}

impl Plane {
    fn side(&self, p: [f64; 2]) -> f64 {
        self.normal[0] * p[0] + self.normal[1] * p[1] - self.d
    }

    fn flipped(self) -> Self {
        Self {
            normal: [-self.normal[0], -self.normal[1]],
            d: -self.d,
        }
    }
}

/// The planes of a meeting: a wall along the bisector, or square across it.
fn plane(m: &Meeting, wall: bool) -> Plane {
    let sum = [m.ahead[0][0] + m.ahead[1][0], m.ahead[0][1] + m.ahead[1][1]];
    let l = sum[0].hypot(sum[1]).max(1e-12);
    let b = [sum[0] / l, sum[1] / l];
    let normal = if wall { [b[1], -b[0]] } else { b };
    Plane {
        normal,
        d: normal[0] * m.point[0] + normal[1] * m.point[1],
    }
}

/// The numbers that the rows are written in: where the lines first meet, in metres from the
/// start of a profile, and the sizes of the section.
struct Values {
    /// `k5`, `k6`, `k8`, `k9`, `k10`, the slope term, `K` (half the distance between two meetings on
    /// the crossing line), the half gauge, and the guard and flare lengths.
    v: [f64; 10],
}

impl Values {
    fn of(&self, coefs: &[f64; 10]) -> f64 {
        coefs.iter().zip(&self.v).map(|(c, v)| c * v).sum()
    }
}

struct Layout<'a> {
    lines: [Line; 2],
    arms: [(&'a TrackLine<'a>, bool); 4],
    h: f64,
    r: f64,
    /// Metres from the start of a profile to the middle.
    meetings: Vec<Option<(Plane, Plane)>>,
}

impl Layout<'_> {
    fn lateral(&self, side: f64) -> f64 {
        // 1 is the running rail, 2 the check rail line; the sign is the side.
        if side.abs() > 1.5 {
            side.signum() * self.r
        } else {
            side * self.h
        }
    }

    fn line_of(&self, rail: Rail) -> (&Line, f64) {
        match rail {
            Rail::Main(side) => (&self.lines[0], self.lateral(side)),
            Rail::Cross(side) => (&self.lines[1], self.lateral(side)),
        }
    }

    /// The parts of `[from, to]` (stations) where `line` at `lat(t)` is on the kept side of `plane`.
    fn kept(
        &self,
        line: usize,
        lat: impl Fn(f64) -> f64,
        [from, to]: [f64; 2],
        plane: Option<Plane>,
    ) -> Vec<[f64; 2]> {
        let line = &self.lines[line];
        let Some(plane) = plane else {
            return vec![[from, to]];
        };
        let steps = ((to - from) / STEP).ceil().max(1.0) as usize;
        let mut out: Vec<[f64; 2]> = Vec::new();
        let mut open: Option<f64> = None;
        let mut previous: Option<(f64, f64)> = None;
        for i in 0..=steps {
            let t = from + (to - from) * i as f64 / steps as f64;
            let value = plane.side(line.at(t, lat(t)));
            if let Some((t0, v0)) = previous
                && (v0 < 0.0) != (value < 0.0)
            {
                let at = t0 + (t - t0) * v0 / (v0 - value);
                if value < 0.0 {
                    open = Some(at);
                } else if let Some(start) = open.take() {
                    out.push([start, at]);
                }
            } else if previous.is_none() && value < 0.0 {
                open = Some(t);
            }
            previous = Some((t, value));
        }
        if let Some(start) = open {
            out.push([start, to]);
        }
        out
    }

    fn arm(&self, line: usize, t: f64) -> usize {
        self.lines[line].halves[usize::from(t > 0.0)]
    }

    /// The parts of a stretch of stations either side of the middle.
    fn halves([t0, t1]: [f64; 2]) -> Vec<[f64; 2]> {
        let parts = if t0 < 0.0 && t1 > 0.0 {
            vec![[t0, 0.0], [0.0, t1]]
        } else {
            vec![[t0, t1]]
        };
        parts.into_iter().filter(|p| p[1] - p[0] > 1e-4).collect()
    }

    /// Lays a leg, `across` right of the line at each end, on whichever arm the stations are on.
    fn leg(&self, out: &mut [LineRails; 4], line: usize, stretch: [f64; 2], across: [f64; 2]) {
        let [t0, t1] = stretch;
        for [lo, hi] in Self::halves(stretch) {
            let slot = self.arm(line, (lo + hi) * 0.5);
            let (arm, from_start) = self.arms[slot];
            let outward = lo + hi > 0.0;
            let at = |t: f64| {
                let f = if t1 - t0 > 1e-9 {
                    (t - t0) / (t1 - t0)
                } else {
                    0.0
                };
                let right = across[0] + (across[1] - across[0]) * f;
                // To the right going outwards, as the arm's own line has it.
                (if outward { right } else { -right }) * if from_start { 1.0 } else { -1.0 }
            };
            let whole = f64::from(length(arm));
            let place = |t: f64| (if from_start { t.abs() } else { whole - t.abs() }, at(t));
            let (a, b) = (place(lo), place(hi));
            let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            out[slot].legs.push(RailLeg {
                from: a.0 as f32,
                to: b.0 as f32,
                across: [a.1 as f32, b.1 as f32],
            });
        }
    }

    /// Marks stations `stretch` of the rail `across` right of `line` as missing.
    fn cut(&self, out: &mut [LineRails; 4], line: usize, across: f64, stretch: [f64; 2]) {
        for [lo, hi] in Self::halves(stretch) {
            let slot = self.arm(line, (lo + hi) * 0.5);
            let (arm, from_start) = self.arms[slot];
            let outward = lo + hi > 0.0;
            let outwards_across = if outward { across } else { -across };
            let index = usize::from(outwards_across * if from_start { 1.0 } else { -1.0 } > 0.0);
            let whole = f64::from(length(arm));
            let place = |t: f64| (if from_start { t.abs() } else { whole - t.abs() }) as f32;
            let (a, b) = (place(lo), place(hi));
            out[slot].cuts[index].push([a.min(b), a.max(b)]);
        }
    }
}

/// The rails of the four arms, in the order they were given, or `None` where the rails of the two
/// lines do not all meet.
pub fn crossing(arms: [(&TrackLine, bool); 4]) -> Option<[LineRails; 4]> {
    let samples: Vec<_> = arms
        .iter()
        .map(|&(line, from_start)| arm_samples(line, from_start))
        .collect::<Option<_>>()?;
    let guard: &GuardRules = &arms[0].0.guard;
    let h = f64::from(arms[0].0.half);
    let main = Line::new([&samples[0], &samples[2]], [0, 2]);
    let mut cross_line = Line::new([&samples[1], &samples[3]], [1, 3]);
    // The crossing line runs the way that has it meet the main line's far rail first.
    let first = cross(&main, -h, &cross_line, h)?;
    let second = cross(&main, h, &cross_line, h)?;
    if second.at[1] - first.at[1] < 0.0 {
        cross_line = cross_line.reversed();
    }
    let first = cross(&main, -h, &cross_line, h)?;
    let second = cross(&main, h, &cross_line, h)?;
    let d = cross_line.rail_length(h, [first.at[1], second.at[1]]);
    let k12 = (d * d - 4.0 * h * h).max(0.0).sqrt();
    let vee = (k12 + d) * 0.5;
    let overhang = f64::from(arms[0].0.timbers.overhang);
    let (g, e, o) = (
        f64::from(guard.length),
        f64::from(guard.ext_length),
        f64::from(guard.ext_offset),
    );
    // The profiles are a whole number of metres either side of the middle.
    let reach = (g + vee + e + 0.1)
        .max(1.25 * overhang * vee / h + vee)
        .ceil();
    let r = h - f64::from(guard.indent);
    // Where the first meetings are, from the start of a profile, along the rails that meet.
    let (along_first, along_second, across_first) = (
        main.rail_length(-h, [-reach, first.at[0]]),
        main.rail_length(h, [-reach, second.at[0]]),
        cross_line.rail_length(h, [-reach, first.at[1]]),
    );
    let k6 = along_first.min(along_second);
    let (k9, k10) = if along_second <= along_first {
        (k12, 0.0)
    } else {
        (0.0, k12)
    };
    let slope = (k10 - k9) * (h - r) / (2.0 * h);
    let values = Values {
        v: [
            k6 - g,
            k6,
            across_first - k9,
            k9,
            k10,
            slope,
            d * 0.5,
            h,
            g,
            e,
        ],
    };
    let mut layout = Layout {
        lines: [main, cross_line],
        arms,
        h,
        r,
        meetings: Vec::new(),
    };
    for &(a, b, wall) in &MEETINGS {
        let (la, oa) = layout.line_of(a);
        let (lb, ob) = layout.line_of(b);
        let _ = wall;
        layout
            .meetings
            .push(cross(la, oa, lb, ob).map(|m| (plane(&m, true), plane(&m, false))));
    }
    let mut out: [LineRails; 4] = Default::default();
    let plane_of = |n: usize, flipped: bool| {
        let (wall, square) = layout.meetings[n]?;
        let plane = if MEETINGS[n].2 { wall } else { square };
        Some(if flipped { plane.flipped() } else { plane })
    };
    // The running rails: what is kept of each, and so what is left out of the middle stretch.
    let mut kept: Vec<(usize, f64, Vec<[f64; 2]>)> = Vec::new();
    for &(line, side, meeting, flipped) in &RUNNING {
        let plane = plane_of(meeting, flipped)?;
        let lat = layout.lateral(side);
        let found = layout.kept(line, |_| lat, [-reach, reach], Some(plane));
        match kept.iter_mut().find(|(l, s, _)| *l == line && *s == side) {
            Some(entry) => entry.2.extend(found),
            None => kept.push((line, side, found)),
        }
    }
    for (line, side, mut have) in kept {
        have.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut at = -reach;
        let lat = layout.lateral(side);
        for [from, to] in have {
            if from > at + 1e-3 {
                layout.cut(&mut out, line, lat, [at, from]);
            }
            at = at.max(to);
        }
        if at < reach - 1e-3 {
            layout.cut(&mut out, line, lat, [at, reach]);
        }
    }
    // Wing and check rails.
    for piece in &ROWS {
        let (start, end) = (values.of(&piece.from) - reach, values.of(&piece.to) - reach);
        let (from, to) = (start.max(-reach), end.min(reach));
        if to <= from + 1e-4 {
            continue;
        }
        let lat0 = piece.lat[0] * h + piece.lat[1] * r + piece.lat[2] * o;
        let lat = |t: f64| lat0 + piece.ramp * o * ((t - start) / (end - start));
        let plane = match piece.cut {
            Some((n, flipped)) => match plane_of(n, flipped) {
                Some(plane) => Some(plane),
                None => continue,
            },
            None => None,
        };
        for [a, b] in layout.kept(piece.line, lat, [from, to], plane) {
            layout.leg(&mut out, piece.line, [a, b], [lat(a), lat(b)]);
        }
    }
    Some(out)
}
