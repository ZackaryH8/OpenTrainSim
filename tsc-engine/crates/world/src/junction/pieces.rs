//! Junctions laid from tables of pieces (spec: `formats/xsec.md`, "Junctions").
//!
//! The original builds a junction's rails as pieces: a stretch of one line at a lateral offset that
//! may ramp, kept on one side of a plane through a crossing of two offset lines. The tables in the
//! `*.rows` files were produced by running the builders on symbolic values (`tools/junction-rows`),
//! so every number in a piece is a small formula of the rail sizes and of where the offset lines
//! cross. This file reads the formulas and lays the pieces: a line's own rail is the union of the
//! pieces that follow it, so what they leave out is cut; the other pieces are extra rails.

use super::profile::{Hit, Profile, cross_all, cross_back};
use super::rails::{BladeSpan, LineRails, RailLeg};

/// Metres between the places a plane is tested at.
const STEP: f32 = 0.1;
/// Gaps in a rail shorter than this are not real.
const GAP: f32 = 1e-3;

/// A number the formulas are written in.
#[derive(Clone, Copy)]
pub(super) enum Sym {
    /// Half gauge, and the check rail line (half gauge less the indent).
    H,
    R1,
    /// Guard length, half the flare length, half the flare opening, half the guard length.
    G,
    E2,
    O2,
    G2,
    /// Rail width.
    W,
    /// The numbered numbers of the builder's block, which are distances between crossings.
    Blk(u8),
    /// Metres along the first and the second line of a crossing.
    Xa(u8),
    Xb(u8),
    /// Length of a line.
    Len(u8),
}

/// One step of a formula, written after its operands.
#[derive(Clone, Copy)]
pub(super) enum Op {
    K(f64),
    S(Sym),
    /// Whether a crossing was found.
    Found(u8),
    /// One of the table's shared formulas.
    Shared(u16),
    /// The part of a line's direction at a distance that leads away from the plane of a crossing.
    Turn(u8, u8),
    Add,
    Sub,
    Mul,
    Div,
    Neg,
    Max,
    Min,
    Sqrt,
    Abs,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    Not,
    And,
    Or,
    /// Condition, then, else.
    Sel,
}

/// Where two offset lines cross. A crossing with a `wall` also gives a plane: along the bisector
/// of the two lines if true, square across it if false.
pub(super) struct Crossing {
    pub(super) a: u8,
    pub(super) offset_a: Vec<Op>,
    pub(super) b: u8,
    pub(super) offset_b: Vec<Op>,
    pub(super) wall: Option<bool>,
    /// Looked for from the far ends of the lines, for a second place where they cross.
    pub(super) back: bool,
}

/// A stretch of a line, `lat` to its right at the start and `ramp` further at the end.
pub(super) struct Piece {
    pub(super) line: u8,
    pub(super) from: Vec<Op>,
    pub(super) to: Vec<Op>,
    pub(super) lat: Vec<Op>,
    pub(super) ramp: Vec<Op>,
    pub(super) enabled: Vec<Op>,
    /// The piece is only laid when this is true (empty: always).
    pub(super) when: Vec<Op>,
    /// The plane that cuts the piece.
    pub(super) start: Option<Start>,
    /// What it does if it is a switch blade.
    pub(super) moves: Option<Moves>,
    /// The side (1 right, -1 left) of the line's own rail, when the piece lays it.
    pub(super) rail: Option<i8>,
}

#[derive(Clone, Copy)]
pub(super) struct Moves {
    /// The states of the pattern in which the blade stands open, a bit for each.
    pub(super) open: u8,
    /// Whether the tip is where the piece ends. The heel is at the other end.
    pub(super) tip_last: bool,
}

/// A plane through a crossing.
#[derive(Clone, Copy)]
pub(super) struct Start {
    pub(super) crossing: u8,
    /// The plane square across the lines, whatever the crossing's own plane is.
    pub(super) square: bool,
    /// Whether the other side is kept.
    pub(super) flipped: bool,
}

pub(super) struct Table {
    pub(super) crossings: Vec<Crossing>,
    /// Formulas that others ask for by number, each only for earlier ones.
    pub(super) shared: Vec<Vec<Op>>,
    pub(super) pieces: Vec<Piece>,
}

/// The sizes the formulas of a junction are worked out from.
pub(super) struct Sizes {
    pub(super) half: f64,
    pub(super) indent: f64,
    pub(super) guard: f64,
    pub(super) flare: f64,
    pub(super) opening: f64,
    pub(super) width: f64,
    /// Distances between crossings that the builder works out first, by number.
    pub(super) blocks: [f64; 16],
}

/// A switch blade as it is laid on a profile: distances are along the profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Moving {
    pub(super) line: usize,
    /// 1 for the right rail of the profile, -1 for the left.
    pub(super) side: i8,
    pub(super) tip: f32,
    pub(super) heel: f32,
}

/// Keeps the side where `normal · p < d`.
#[derive(Clone, Copy)]
struct Plane {
    normal: [f64; 2],
    d: f64,
}

impl Plane {
    fn of(hit: &Hit, wall: bool) -> Self {
        let b = hit.ahead;
        let normal = if wall { [b[1], -b[0]] } else { b };
        Self {
            normal,
            d: normal[0] * hit.point[0] + normal[1] * hit.point[1],
        }
    }

    fn flipped(self) -> Self {
        Self {
            normal: [-self.normal[0], -self.normal[1]],
            d: -self.d,
        }
    }

    fn side(&self, p: [f64; 2]) -> f64 {
        self.normal[0] * p[0] + self.normal[1] * p[1] - self.d
    }
}

struct Found {
    hit: Option<Hit>,
    wall: Option<bool>,
}

/// What the formulas can ask for.
struct Env<'a> {
    sizes: &'a Sizes,
    lens: &'a [f32],
    profiles: &'a [&'a Profile],
    found: Vec<Found>,
    shared: Vec<f64>,
}

impl Env<'_> {
    fn sym(&self, s: Sym) -> f64 {
        let z = &self.sizes;
        match s {
            Sym::H => z.half,
            Sym::R1 => z.half - z.indent,
            Sym::G => z.guard,
            Sym::E2 => z.flare / 2.0,
            Sym::O2 => z.opening / 2.0,
            Sym::G2 => z.guard / 2.0,
            Sym::W => z.width,
            Sym::Blk(n) => z.blocks[usize::from(n)],
            Sym::Xa(n) => self.found[usize::from(n)]
                .hit
                .as_ref()
                .map_or(0.0, |h| f64::from(h.at[0])),
            Sym::Xb(n) => self.found[usize::from(n)]
                .hit
                .as_ref()
                .map_or(0.0, |h| f64::from(h.at[1])),
            Sym::Len(n) => f64::from(self.lens[usize::from(n)]),
        }
    }

    fn turn(&self, line: u8, crossing: u8, at: f64) -> f64 {
        let found = &self.found[usize::from(crossing)];
        let (Some(hit), Some(wall)) = (&found.hit, found.wall) else {
            return 0.0;
        };
        let Some([x, z]) = self.profiles[usize::from(line)].ahead(at as f32) else {
            return 0.0;
        };
        let normal = Plane::of(hit, wall).normal;
        (normal[0] * x + normal[1] * z).abs()
    }

    fn eval(&self, ops: &[Op]) -> f64 {
        let mut stack: Vec<f64> = Vec::with_capacity(8);
        let flag = |x: bool| f64::from(u8::from(x));
        for &op in ops {
            let value = match op {
                Op::K(k) => k,
                Op::S(s) => self.sym(s),
                Op::Found(n) => flag(self.found[usize::from(n)].hit.is_some()),
                Op::Shared(n) => self.shared.get(usize::from(n)).copied().unwrap_or(0.0),
                Op::Turn(line, crossing) => self.turn(line, crossing, stack.pop().unwrap_or(0.0)),
                Op::Neg | Op::Sqrt | Op::Abs | Op::Not => {
                    let x = stack.pop().unwrap_or(0.0);
                    match op {
                        Op::Neg => -x,
                        Op::Sqrt => x.max(0.0).sqrt(),
                        Op::Abs => x.abs(),
                        _ => flag(x == 0.0),
                    }
                }
                Op::Sel => {
                    let (no, yes, c) = (
                        stack.pop().unwrap_or(0.0),
                        stack.pop().unwrap_or(0.0),
                        stack.pop().unwrap_or(0.0),
                    );
                    if c != 0.0 { yes } else { no }
                }
                _ => {
                    let (y, x) = (stack.pop().unwrap_or(0.0), stack.pop().unwrap_or(0.0));
                    match op {
                        Op::Add => x + y,
                        Op::Sub => x - y,
                        Op::Mul => x * y,
                        Op::Div => {
                            if y == 0.0 {
                                0.0
                            } else {
                                x / y
                            }
                        }
                        Op::Max => x.max(y),
                        Op::Min => x.min(y),
                        Op::Lt => flag(x < y),
                        Op::Le => flag(x <= y),
                        Op::Gt => flag(x > y),
                        Op::Ge => flag(x >= y),
                        Op::Eq => flag(x == y),
                        Op::Ne => flag(x != y),
                        Op::And => flag(x != 0.0 && y != 0.0),
                        _ => flag(x != 0.0 || y != 0.0),
                    }
                }
            };
            stack.push(value);
        }
        stack.pop().unwrap_or(0.0)
    }
}

/// The parts of `[from, to]` (metres from the toe) where `profile`, `lat(d)` to its right, is on the
/// kept side of `plane`.
fn kept(
    profile: &Profile,
    lat: impl Fn(f32) -> f64,
    [from, to]: [f32; 2],
    plane: Option<Plane>,
) -> Vec<[f32; 2]> {
    let Some(plane) = plane else {
        return vec![[from, to]];
    };
    let steps = ((to - from) / STEP).ceil().max(1.0) as usize;
    let mut out: Vec<[f32; 2]> = Vec::new();
    let mut open: Option<f32> = None;
    let mut previous: Option<(f32, f64)> = None;
    for i in 0..=steps {
        let d = from + (to - from) * i as f32 / steps as f32;
        let value = plane.side(profile.place(d, lat(d)));
        match previous {
            Some((d0, v0)) if (v0 < 0.0) != (value < 0.0) => {
                let at = d0 + (d - d0) * (v0 / (v0 - value)) as f32;
                if value < 0.0 {
                    open = Some(at);
                } else if let Some(start) = open.take() {
                    out.push([start, at]);
                }
            }
            None if value < 0.0 => open = Some(d),
            _ => {}
        }
        previous = Some((d, value));
    }
    if let Some(start) = open {
        out.push([start, to]);
    }
    out
}

/// A leg as the line has it: a distance and a place to the right, in the line's own frame.
fn leg(profile: &Profile, [from, to]: [f32; 2], across: [f32; 2]) -> RailLeg {
    let sign = if profile.from_start { 1.0 } else { -1.0 };
    let [lower, upper] = [profile.at(from), profile.at(to)];
    // The line's frame runs the other way for a reversed line.
    let (start, end) = if lower <= upper {
        ((lower, across[0] * sign), (upper, across[1] * sign))
    } else {
        ((upper, across[1] * sign), (lower, across[0] * sign))
    };
    RailLeg {
        from: start.0,
        to: end.0,
        across: [start.1, end.1],
    }
}

/// Lays the pieces of `table` on `profiles` (each cut to the junction's length), which `sizes` are
/// the sizes of. Returns what each line has to change. `lean` says where the tip of a blade is
/// planed down to, as [`BladeSpan::lean`] has it but on the profile; it is given all the blades and
/// asked for one.
pub(super) fn lay(
    table: &Table,
    profiles: &[&Profile],
    sizes: &Sizes,
    lean: impl Fn(&[Moving], &Moving) -> f64,
) -> Vec<LineRails> {
    let lens: Vec<f32> = profiles.iter().map(|p| p.end()).collect();
    let mut env = Env {
        sizes,
        lens: &lens,
        profiles,
        found: Vec::new(),
        shared: Vec::with_capacity(table.shared.len()),
    };
    for crossing in &table.crossings {
        let (a, b) = (
            profiles[usize::from(crossing.a)],
            profiles[usize::from(crossing.b)],
        );
        let look = if crossing.back { cross_back } else { cross_all };
        let hit = look(
            a,
            env.eval(&crossing.offset_a),
            b,
            env.eval(&crossing.offset_b),
        );
        env.found.push(Found {
            hit,
            wall: crossing.wall,
        });
    }
    for formula in &table.shared {
        let value = env.eval(formula);
        env.shared.push(value);
    }
    let mut moving: Vec<(Moving, u8)> = Vec::new();
    let mut out: Vec<LineRails> = profiles.iter().map(|_| LineRails::default()).collect();
    // For each line and each side: what its own rail is kept as.
    let mut covered: Vec<[Vec<[f32; 2]>; 2]> =
        profiles.iter().map(|_| Default::default()).collect();
    for piece in &table.pieces {
        if !piece.when.is_empty() && env.eval(&piece.when) == 0.0 {
            continue;
        }
        let line = usize::from(piece.line);
        let profile = profiles[line];
        let from = (env.eval(&piece.from) as f32).max(0.0);
        let to = (env.eval(&piece.to) as f32).min(profile.end());
        if to.is_nan() || to <= from + 1e-4 {
            continue;
        }
        if let (Some(moves), Some(side)) = (piece.moves, piece.rail) {
            let (tip, heel) = if moves.tip_last {
                (to, from)
            } else {
                (from, to)
            };
            let blade = Moving {
                line,
                side,
                tip,
                heel,
            };
            moving.push((blade, moves.open));
            continue;
        }
        let plane = match piece.start {
            Some(start) if env.eval(&piece.enabled) != 0.0 => {
                let found = &env.found[usize::from(start.crossing)];
                // A plane from a crossing that is not there keeps nothing.
                let (Some(hit), Some(wall)) = (found.hit.as_ref(), found.wall) else {
                    continue;
                };
                let plane = Plane::of(hit, wall && !start.square);
                Some(if start.flipped {
                    plane.flipped()
                } else {
                    plane
                })
            }
            _ => None,
        };
        let (lat0, ramp) = (env.eval(&piece.lat), env.eval(&piece.ramp));
        let lat = |d: f32| lat0 + ramp * f64::from((d - from) / (to - from));
        for [a, b] in kept(profile, lat, [from, to], plane) {
            match piece.rail {
                Some(side) => covered[line][usize::from(side > 0)].push([a, b]),
                None => out[line]
                    .legs
                    .push(leg(profile, [a, b], [lat(a) as f32, lat(b) as f32])),
            }
        }
    }
    // What no piece lays of a line's own rails is missing.
    for (line, sides) in covered.iter_mut().enumerate() {
        let profile = profiles[line];
        let sign = if profile.from_start { 1.0 } else { -1.0 };
        for (side, have) in sides.iter_mut().enumerate() {
            have.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let mut at = 0.0;
            let mut missing: Vec<[f32; 2]> = Vec::new();
            for &[a, b] in have.iter() {
                if a > at + GAP {
                    missing.push([at, a]);
                }
                at = at.max(b);
            }
            if at < profile.end() - GAP {
                missing.push([at, profile.end()]);
            }
            // In the line's own frame the right rail is the one that was `across > 0` of a line
            // that runs the same way.
            let slot = usize::from((side == 1) == (sign > 0.0));
            for [a, b] in missing {
                let [p, q] = [profile.at(a), profile.at(b)];
                out[line].cuts[slot].push([p.min(q), p.max(q)]);
            }
        }
    }
    let all: Vec<Moving> = moving.iter().map(|(blade, _)| *blade).collect();
    for (blade, open) in moving {
        let profile = profiles[blade.line];
        // The line's frame has its sides the other way round if it runs the other way.
        let sign = if profile.from_start { 1.0 } else { -1.0 };
        out[blade.line].blades.push(BladeSpan {
            side: usize::from(f32::from(blade.side) * sign > 0.0),
            tip: profile.at(blade.tip),
            heel: profile.at(blade.heel),
            lean: lean(&all, &blade) as f32 * sign,
            open: Some(open),
        });
    }
    out
}
