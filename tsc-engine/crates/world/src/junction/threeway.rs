//! The rails of a three-way turnout as the original lays them (spec: `formats/xsec.md`,
//! "Junctions").
//!
//! Three lines leave the toe: the left turnout, the right turnout and the straight line between them.
//! The builder first measures where their rails first cross, which sets how far from the toe the
//! junction goes and the lengths of the check and wing rails; the pieces are in `threeway_rows.rs`.

use std::sync::OnceLock;

use super::pieces::{Sizes, Table, lay};
use super::rails::{LineRails, Profile, cross_all};
use super::rowtext;
use super::{TrackLine, length};

/// The pieces, read once.
static TABLE: OnceLock<Option<Table>> = OnceLock::new();
/// Junction lengths are a whole number of metres.
const WHOLE: f32 = 1.0;
/// How far a sleeper reaches past the middle of a rail, in the builder's own measure.
const SLEEPER_REACH: f64 = 1.25;

/// The rails of the three arms, in the order left turnout, right turnout, straight, each given as a
/// line and whether it leaves the toe by its start. `None` where their rails do not cross as a
/// three-way's do.
pub fn three_way(arms: [(&TrackLine, bool); 3]) -> Option<[LineRails; 3]> {
    let first = arms[0].0;
    let h = f64::from(first.half);
    let guard = f64::from(first.guard.length);
    let full: Vec<Profile> = arms
        .iter()
        .map(|&(line, from_start)| Profile::new(line, from_start))
        .collect::<Option<_>>()?;
    let [left, right, middle] = [&full[0], &full[1], &full[2]];
    // Where each pair of rails first crosses, along both lines.
    let pairs = [
        cross_all(left, h, middle, -h)?,
        cross_all(right, -h, middle, h)?,
        cross_all(left, h, right, -h)?,
    ];
    let mut blocks = [0.0; 16];
    for (i, hit) in pairs.iter().enumerate() {
        blocks[9 + 2 * i] = f64::from(hit.at[0]);
        blocks[10 + 2 * i] = f64::from(hit.at[1]);
    }
    // How far out the junction reaches: past the crossings of the outer sleeper edges, and a
    // guard length beyond the last crossing of the check rails.
    let reach_out = h + SLEEPER_REACH * f64::from(first.timbers.overhang);
    let furthest = blocks[9..13].iter().copied().fold(0.0, f64::max);
    let beyond =
        |a: &Profile, oa: f64, b: &Profile, ob: f64, whole: f32| match cross_all(a, oa, b, ob) {
            Some(hit) => hit.at[0].max(hit.at[1]),
            None => whole,
        };
    let whole = |p: &Profile| p.whole;
    let right_side = beyond(
        right,
        -reach_out,
        middle,
        reach_out,
        whole(right).min(whole(middle)),
    );
    let left_side = beyond(
        left,
        reach_out,
        middle,
        -reach_out,
        whole(left).min(whole(middle)),
    );
    let wanted = f64::from(left_side.max(right_side)).max(2.0 * guard + furthest);
    let junction = (wanted as f32 / WHOLE).ceil() * WHOLE;
    let cut: Vec<Profile> = arms
        .iter()
        .map(|&(line, from_start)| {
            Profile::with_reach(line, from_start, junction.min(length(line)))
        })
        .collect::<Option<_>>()?;
    let sizes = Sizes {
        half: h,
        indent: f64::from(first.guard.indent),
        guard,
        flare: f64::from(first.guard.ext_length),
        opening: f64::from(first.guard.ext_offset),
        width: f64::from(first.rail_width),
        blocks,
    };
    let table = TABLE
        .get_or_init(|| rowtext::parse(include_str!("threeway.rows")))
        .as_ref()?;
    let laid = lay(table, &[&cut[0], &cut[1], &cut[2]], &sizes)?;
    laid.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::{GuardRules, TimberRules};
    use crate::{Curve, CurveShape, Position};

    fn curve(curvature: f32) -> Curve {
        Curve {
            start: Position {
                tile: [0, 0],
                offset: [100.0, 100.0],
            },
            direction: [0.0, 1.0],
            length: 120.0,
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

    #[test]
    fn the_three_lines_lose_their_crossing_rails_near_the_toe() {
        let (left, right, middle) = ([curve(-1.0 / 190.0)], [curve(1.0 / 190.0)], [curve(0.0)]);
        let laid = three_way([
            (&line(&left), true),
            (&line(&right), true),
            (&line(&middle), true),
        ])
        .expect("the rails cross");
        for (i, rails) in laid.iter().enumerate() {
            eprintln!("line {i}: cuts {:?}", rails.cuts);
            for leg in &rails.legs {
                eprintln!("   leg {leg:?}");
            }
        }
        // The straight line has a stretch of each rail missing, and the outer rails of the
        // turnouts on their outer sides are whole.
        assert!(!laid[2].cuts[0].is_empty() && !laid[2].cuts[1].is_empty());
        assert!(laid[0].cuts[0].is_empty());
        assert!(laid[1].cuts[1].is_empty());
        assert!(laid.iter().all(|rails| !rails.legs.is_empty()));
    }
}
