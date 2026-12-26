//! The rails of a slip as the original lays them (spec: `formats/xsec.md`, "Junctions").
//!
//! A double slip is four nodes round a middle node. Each node has an outer ribbon that leaves the
//! slip, an inner ribbon to the middle and a through ribbon to its neighbour. The builder makes four
//! profiles of them: two diagonals (outer, inner, inner, outer) that cross in the middle, and the two
//! through ribbons. How far the outer ribbons are drawn into the junction comes from where the rails
//! of neighbouring diagonals first cross; the pieces are in `doubleslip.rows`.
//! A single slip has three such lines, and its pieces are in `singleslip.rows`.

use std::sync::OnceLock;

use super::joined::{Part, Span, joined, split};
use super::pieces::{Moving, Sizes, Table, lay};
use super::profile::{Profile, cross_all, gap};
use super::rails::{LineRails, lean_at};
use super::{TrackLine, length, rowtext};

static DOUBLE: OnceLock<Option<Table>> = OnceLock::new();
static SINGLE: OnceLock<Option<Table>> = OnceLock::new();
/// How far a sleeper reaches past the middle of a rail, in the builder's own measure.
const SLEEPER_REACH: f64 = 1.25;
/// Outer ribbons are only followed this far when looking for where rails cross.
const FAR: f32 = 40.0;

/// The ten ribbons of a double slip: the outer and the inner ribbon of nodes 0 to 3, then the
/// through ribbon of node 0 (to node 1) and of node 3 (to node 2). Each is a line and whether the
/// ribbon starts at the node it is listed for.
pub type Ribbons<'a> = [(&'a TrackLine<'a>, bool); 10];

const OUTER: [usize; 4] = [0, 2, 4, 6];
const INNER: [usize; 4] = [1, 3, 5, 7];

/// A whole number of metres, as the builder rounds a section length (zero stays zero).
fn whole_metres(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x.ceil() }
}

/// The rails of the ten ribbons, or `None` where the lines are not laid as a double slip is.
pub fn double_slip(ribbons: &Ribbons) -> Option<[LineRails; 10]> {
    let first = ribbons[0].0;
    let h = f64::from(first.half);
    let guard = f64::from(first.guard.length);
    let flare = f64::from(first.guard.ext_length);
    let len = |i: usize| length(ribbons[i].0);
    let starts = |i: usize| ribbons[i].1;
    // The line of node `n` from the middle outwards: inner ribbon, then outer ribbon.
    let arm = |n: usize| -> Option<Profile> {
        let (outer, inner) = (OUTER[n], INNER[n]);
        let parts = [
            Part {
                line: ribbons[inner].0,
                forward: !starts(inner),
                from: 0.0,
                to: len(inner),
            },
            Part {
                line: ribbons[outer].0,
                forward: starts(outer),
                from: 0.0,
                to: len(outer).min(FAR),
            },
        ];
        joined(&parts).map(|(profile, _)| profile)
    };
    let arms = [arm(0)?, arm(1)?, arm(2)?, arm(3)?];
    // Nodes 0 and 3 are the two on one side of the middle, 2 and 1 the two on the other; the first
    // of each pair lies to the right of the second, looking away from the middle.
    let sleeper = h + SLEEPER_REACH * f64::from(first.timbers.overhang);
    let pairs = [(0, 3), (2, 1)];
    let mut reach = [0.0f64; 4];
    for (a, b) in pairs {
        let wide = cross_all(&arms[a], -sleeper, &arms[b], sleeper);
        let (inner_a, inner_b) = (f64::from(len(INNER[a])), f64::from(len(INNER[b])));
        let (mut over_a, mut over_b) = match wide {
            Some(ref hit) => (
                (f64::from(hit.at[0]) - inner_a).max(0.0),
                (f64::from(hit.at[1]) - inner_b).max(0.0),
            ),
            None => {
                let whole =
                    (inner_a + f64::from(len(OUTER[a]))).min(inner_b + f64::from(len(OUTER[b])));
                ((whole - inner_a).max(0.0), (whole - inner_b).max(0.0))
            }
        };
        let rails = cross_all(&arms[a], -h, &arms[b], h)?;
        over_a = over_a.max(guard + f64::from(rails.at[0]) + flare - inner_a);
        over_b = over_b.max(guard + f64::from(rails.at[1]) + flare - inner_b);
        reach[a] = whole_metres(over_a);
        reach[b] = whole_metres(over_b);
    }
    // How much of each outer ribbon is in the junction.
    let drawn: Vec<f32> = (0..4)
        .map(|n| (reach[n] as f32).min(len(OUTER[n])))
        .collect();
    let inner = |n: usize| f64::from(len(INNER[n]));
    let mut blocks = [0.0; 16];
    blocks[9] = f64::from(drawn[0]);
    blocks[10] = f64::from(drawn[0]) + inner(0) + inner(2);
    blocks[11] = f64::from(drawn[3]);
    blocks[12] = f64::from(drawn[3]) + inner(3) + inner(1);
    // The four profiles, each walked from its north end: outer ribbon inwards, inner, inner, outer
    // ribbon outwards.
    let diagonal = |a: usize, b: usize| {
        [
            (
                OUTER[a],
                !starts(OUTER[a]),
                len(OUTER[a]) - drawn[a],
                len(OUTER[a]),
            ),
            (INNER[a], starts(INNER[a]), 0.0, len(INNER[a])),
            (INNER[b], !starts(INNER[b]), 0.0, len(INNER[b])),
            (OUTER[b], starts(OUTER[b]), 0.0, drawn[b]),
        ]
    };
    let layout = vec![
        diagonal(0, 2).to_vec(),
        diagonal(3, 1).to_vec(),
        vec![(8, starts(8), 0.0, len(8))],
        vec![(9, starts(9), 0.0, len(9))],
    ];
    let table = DOUBLE
        .get_or_init(|| rowtext::parse(include_str!("doubleslip.rows")))
        .as_ref()?;
    lay_ribbons(ribbons, &layout, blocks, table)?
        .try_into()
        .ok()
}

/// Walks the profiles of `layout` (each a list of ribbon, forward, from, to), lays the pieces of
/// `table` on them and gives each ribbon what it is left with.
fn lay_ribbons(
    ribbons: &[(&TrackLine, bool)],
    layout: &[Vec<(usize, bool, f32, f32)>],
    blocks: [f64; 16],
    table: &Table,
) -> Option<Vec<LineRails>> {
    let first = ribbons[0].0;
    let mut profiles = Vec::new();
    let mut spans: Vec<Vec<Option<Span>>> = Vec::new();
    for parts in layout {
        let walk: Vec<Part> = parts
            .iter()
            .map(|&(i, forward, from, to)| Part {
                line: ribbons[i].0,
                forward,
                from,
                to,
            })
            .collect();
        let (profile, made) = joined(&walk)?;
        profiles.push(profile);
        spans.push(made);
    }
    let sizes = Sizes {
        half: f64::from(first.half),
        indent: f64::from(first.guard.indent),
        guard: f64::from(first.guard.length),
        // The pieces halve these two, which the original's block holds whole here.
        flare: 2.0 * f64::from(first.guard.ext_length),
        opening: 2.0 * f64::from(first.guard.ext_offset),
        width: f64::from(first.rail_width),
        blocks,
    };
    let refs: Vec<&Profile> = profiles.iter().collect();
    // The first diagonal and the first through line part at the first node, the others at the last.
    let leans = |all: &[Moving]| {
        let parted = |diagonal: usize, side: i8, before: f64| {
            let through = refs.get(diagonal + 2)?;
            let tip = all
                .iter()
                .find(|b| b.line == diagonal && b.side == side)
                .map(|b| b.tip)?;
            gap(refs[diagonal], tip, through, tip - before as f32)
        };
        [
            lean_at(parted(0, -1, blocks[9]), sizes.width),
            lean_at(parted(1, 1, blocks[11]), sizes.width),
        ]
    };
    let laid = lay(table, &refs, &sizes, |all, blade| {
        let [first, last] = leans(all);
        match (blade.line, blade.side) {
            (0 | 1, -1) => first,
            (0 | 1, _) => -last,
            (2, _) => -first,
            _ => last,
        }
    });
    let mut out: Vec<LineRails> = ribbons.iter().map(|_| LineRails::default()).collect();
    for ((rails, parts), spans) in laid.iter().zip(layout).zip(&spans) {
        for (&(ribbon, ..), own) in parts.iter().zip(split(rails, spans)) {
            let mine = &mut out[ribbon];
            mine.cuts[0].extend(own.cuts[0].iter().copied());
            mine.cuts[1].extend(own.cuts[1].iter().copied());
            mine.legs.extend(own.legs.iter().copied());
            mine.blades.extend(own.blades.iter().copied());
        }
    }
    Some(out)
}

/// The seven ribbons of a single slip: the outer and the inner ribbon of node 0 (a switch), the two
/// ribbons that leave the middle node without a switch, the inner and the outer ribbon of node 1, and
/// the through ribbon from node 0 to node 1. Each is a line and whether the ribbon starts at the node
/// it is listed for (the middle node for the two in the middle).
pub type SingleRibbons<'a> = [(&'a TrackLine<'a>, bool); 7];

/// The rails of the seven ribbons, or `None` where the lines are not laid as a single slip is.
pub fn single_slip(ribbons: &SingleRibbons) -> Option<[LineRails; 7]> {
    const OUTER0: usize = 0;
    const INNER0: usize = 1;
    const X: usize = 2;
    const Y: usize = 3;
    const INNER1: usize = 4;
    const OUTER1: usize = 5;
    const THROUGH: usize = 6;
    let first = ribbons[0].0;
    let h = f64::from(first.half);
    let len = |i: usize| length(ribbons[i].0);
    let starts = |i: usize| ribbons[i].1;
    // Lines from the middle outwards: [inner, outer] on the node sides, the lone ribbons elsewhere.
    let walk = |parts: &[(usize, bool, f32)]| -> Option<Profile> {
        let parts: Vec<Part> = parts
            .iter()
            .map(|&(i, forward, to)| Part {
                line: ribbons[i].0,
                forward,
                from: 0.0,
                to,
            })
            .collect();
        joined(&parts).map(|(profile, _)| profile)
    };
    let arm0 = walk(&[
        (INNER0, !starts(INNER0), len(INNER0)),
        (OUTER0, starts(OUTER0), len(OUTER0).min(FAR)),
    ])?;
    let arm_x = walk(&[(X, starts(X), len(X))])?;
    let arm_y = walk(&[(Y, !starts(Y), len(Y))])?;
    let arm1 = walk(&[
        (INNER1, !starts(INNER1), len(INNER1)),
        (OUTER1, starts(OUTER1), len(OUTER1).min(FAR)),
    ])?;
    let sleeper = h + SLEEPER_REACH * f64::from(first.timbers.overhang);
    let (inner0, inner1) = (f64::from(len(INNER0)), f64::from(len(INNER1)));
    // Where the rails of the line through node 0 and the lone ribbon Y first cross, and of X and the
    // line through node 1: the ribbons are drawn that far.
    let (reach_outer0, reach_y) = match cross_all(&arm0, -sleeper, &arm_y, sleeper) {
        Some(hit) => (
            (f64::from(hit.at[0]) - inner0).max(0.0),
            f64::from(hit.at[1]),
        ),
        None => {
            let both = (inner0 + f64::from(len(OUTER0))).min(f64::from(len(Y)));
            ((both - inner0).max(0.0), both)
        }
    };
    let (reach_x, reach_outer1) = match cross_all(&arm_x, -sleeper, &arm1, sleeper) {
        Some(hit) => (
            f64::from(hit.at[0]),
            (f64::from(hit.at[1]) - inner1).max(0.0),
        ),
        None => {
            let both = f64::from(len(X)).min(f64::from(len(OUTER1)) + inner1);
            (both, (both - inner1).max(0.0))
        }
    };
    let drawn = |reach: f64, i: usize| (reach as f32).min(len(i));
    let [d_outer0, d_x, d_y, d_outer1] = [
        drawn(reach_outer0, OUTER0),
        drawn(reach_x, X),
        drawn(reach_y, Y),
        drawn(reach_outer1, OUTER1),
    ];
    let mut blocks = [0.0; 16];
    blocks[9] = f64::from(d_outer0);
    blocks[12] = f64::from(d_y) + inner1;
    let layout = vec![
        vec![
            (OUTER0, !starts(OUTER0), len(OUTER0) - d_outer0, len(OUTER0)),
            (INNER0, starts(INNER0), 0.0, len(INNER0)),
            (X, starts(X), 0.0, d_x),
        ],
        vec![
            (Y, !starts(Y), len(Y) - d_y, len(Y)),
            (INNER1, !starts(INNER1), 0.0, len(INNER1)),
            (OUTER1, starts(OUTER1), 0.0, d_outer1),
        ],
        vec![(THROUGH, starts(THROUGH), 0.0, len(THROUGH))],
    ];
    let table = SINGLE
        .get_or_init(|| rowtext::parse(include_str!("singleslip.rows")))
        .as_ref()?;
    lay_ribbons(ribbons, &layout, blocks, table)?
        .try_into()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::{GuardRules, TimberRules};
    use crate::{Curve, CurveShape, Position};

    /// A straight ribbon from `from` towards `to`.
    fn ribbon(from: [f64; 2], to: [f64; 2]) -> Curve {
        let (dx, dz) = (to[0] - from[0], to[1] - from[1]);
        let length = dx.hypot(dz);
        Curve {
            start: Position {
                tile: [0, 0],
                offset: [(1000.0 + from[0]) as f32, (1000.0 + from[1]) as f32],
            },
            direction: [(dx / length) as f32, (dz / length) as f32],
            length: length as f32,
            shape: CurveShape::Straight,
        }
    }

    fn line(curves: &[Curve]) -> TrackLine<'_> {
        TrackLine {
            curves,
            heights: &[],
            half: 0.7175,
            rail_width: 0.07,
            timbers: TimberRules {
                pitch: 0.65,
                max_length: 4.5,
                overhang: 0.45,
            },
            guard: GuardRules::default(),
        }
    }

    /// The shape of a double slip on the Great Western: diagonals about nine degrees apart, crossing in
    /// the middle, with a through ribbon from node 0 to node 1 and from node 3 to node 2.
    #[test]
    fn a_double_slip_finds_every_crossing_and_lays_rails() {
        let at = |degrees: f64, metres: f64| {
            let r = degrees.to_radians();
            [metres * r.sin(), metres * r.cos()]
        };
        // Node 0 and 3 to the north, 1 and 2 to the south; arms 0 and 2 are one diagonal, 3 and 1 the other.
        let [n0, n3, n2, n1] = [
            at(-14.0, 10.37),
            at(-23.4, 10.37),
            at(166.0, 10.37),
            at(156.6, 10.37),
        ];
        let [f0, f3, f2, f1] = [
            at(-14.0, 40.0),
            at(-23.4, 40.0),
            at(166.0, 40.0),
            at(156.6, 40.0),
        ];
        let middle = [0.0, 0.0];
        // Each ribbon runs away from the node it is listed for, so every one starts there.
        let curves = [
            [ribbon(n0, f0)],
            [ribbon(n0, middle)],
            [ribbon(n1, f1)],
            [ribbon(n1, middle)],
            [ribbon(n2, f2)],
            [ribbon(n2, middle)],
            [ribbon(n3, f3)],
            [ribbon(n3, middle)],
            [ribbon(n0, n1)],
            [ribbon(n3, n2)],
        ];
        let lines: Vec<TrackLine> = curves.iter().map(|c| line(c)).collect();
        let ribbons: Ribbons = std::array::from_fn(|i| (&lines[i], true));
        let laid = double_slip(&ribbons).expect("a double slip is laid");
        // Both diagonals lose a stretch of rail at the middle where they cross.
        let cut = |i: usize| laid[i].cuts.iter().map(Vec::len).sum::<usize>();
        assert!(cut(1) + cut(5) > 0 && cut(3) + cut(7) > 0, "{laid:?}");
        assert!(
            laid.iter().map(|r| r.legs.len()).sum::<usize>() > 20,
            "{laid:?}"
        );
        // One blade on each inner ribbon and two on each through one, tip to the node. Those of the
        // diagonals stand open in the first slipping state, those of the through ribbons in the other.
        for (ribbon, count, open) in [
            (1, 1, 1),
            (3, 1, 1),
            (5, 1, 1),
            (7, 1, 1),
            (8, 2, 2),
            (9, 2, 2),
        ] {
            let blades = &laid[ribbon].blades;
            assert_eq!(blades.len(), count, "{ribbon}: {blades:?}");
            for b in blades {
                assert_eq!(b.open, Some(open));
                let whole = length(ribbons[ribbon].0);
                let from_end = |d: f32| d.min(whole - d);
                assert!(from_end(b.tip) < from_end(b.heel), "{ribbon}: {b:?}");
            }
        }
    }
}
