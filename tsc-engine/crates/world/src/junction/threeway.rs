//! The rails of a three-way turnout as the original lays them (spec: `formats/xsec.md`,
//! "Junctions").
//!
//! Three lines leave the toe: the left turnout, the right turnout and the straight line between them.
//! The builder first measures where their rails first cross, which sets how far from the toe the
//! junction goes and the lengths of the check and wing rails; the pieces are in `threeway.rows`.

use std::sync::OnceLock;

use super::pieces::{Moving, Sizes, Table, lay};
use super::profile::{Profile, cross_all, gap};
use super::rails::{LineRails, lean_at};
use super::rowtext;
use super::{TrackLine, length};

/// The pieces, read once.
static TABLE: OnceLock<Option<Table>> = OnceLock::new();
/// The arms, by their place in the table.
const LEFT: usize = 0;
const RIGHT: usize = 1;
const STRAIGHT: usize = 2;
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
    let arms = [&cut[LEFT], &cut[RIGHT], &cut[STRAIGHT]];
    let width = sizes.width;
    lay(table, &arms, &sizes, |all, blade| {
        lean(&arms, width, all, blade)
    })
    .try_into()
    .ok()
}

/// Where the tip of a blade is planed down to. Each lies against the rail of the line it parts
/// from. The turnout that parts last also has the blade of the straight line beside it, which it
/// has to clear by as much of its width as is left of it there.
fn lean(arms: &[&Profile; 3], width: f64, all: &[Moving], blade: &Moving) -> f64 {
    let find = |line: usize, side: i8| all.iter().find(|b| b.line == line && b.side == side);
    let (Some(left), Some(right)) = (find(LEFT, 1), find(RIGHT, -1)) else {
        return -f64::from(blade.side) * lean_at(None, width);
    };
    let between = |a: usize, b: usize, at: f32| gap(arms[a], at, arms[b], at);
    let towards_left = lean_at(between(STRAIGHT, LEFT, left.tip), width);
    let towards_right = lean_at(between(STRAIGHT, RIGHT, right.tip), width);
    // The later turnout: `first` parted before it, on the other side.
    let later = |turnout: usize, own: &Moving, first: &Moving, first_lean: f64| {
        let Some(gap) = between(STRAIGHT, turnout, own.tip) else {
            return 1.0;
        };
        let gone = f64::from(own.tip - first.tip) / f64::from(first.heel - first.tip);
        let gone = if gone.is_nan() { 1.0 } else { gone.min(1.0) };
        let edge = ((1.0 - gone) * first_lean + gone + 1.0) * width / 2.0;
        1.0 - 2.0 * (edge - gap) / width
    };
    match (blade.line, blade.side) {
        (STRAIGHT, -1) => towards_left,
        (STRAIGHT, _) => -towards_right,
        (LEFT, _) if right.tip <= left.tip => later(LEFT, left, right, towards_right),
        (LEFT, _) => -lean_at(between(LEFT, RIGHT, left.tip), width),
        _ if left.tip <= right.tip => -later(RIGHT, right, left, towards_left),
        _ => lean_at(between(LEFT, RIGHT, right.tip), width),
    }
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
        // The straight line has a stretch of each rail missing, and the outer rails of the
        // turnouts on their outer sides are whole.
        assert!(!laid[2].cuts[0].is_empty() && !laid[2].cuts[1].is_empty());
        assert!(laid[0].cuts[0].is_empty());
        assert!(laid[1].cuts[1].is_empty());
        assert!(laid.iter().all(|rails| !rails.legs.is_empty()));
    }

    #[test]
    fn four_blades_open_for_the_other_ways() {
        let (left, right, middle) = ([curve(-1.0 / 190.0)], [curve(1.0 / 190.0)], [curve(0.0)]);
        let laid = three_way([
            (&line(&left), true),
            (&line(&right), true),
            (&line(&middle), true),
        ])
        .expect("the rails cross");
        // Straight on is state 0, left 1 and right 2.
        let open = |line: usize, side: usize| {
            let found = laid[line].blades.iter().find(|b| b.side == side);
            found.and_then(|b| b.open)
        };
        assert_eq!(open(STRAIGHT, 0), Some(0b010));
        assert_eq!(open(STRAIGHT, 1), Some(0b100));
        assert_eq!(open(RIGHT, 0), Some(0b011));
        assert_eq!(open(LEFT, 1), Some(0b101));
        for (rails, blade) in laid
            .iter()
            .flat_map(|rails| rails.blades.iter().map(move |b| (rails, b)))
        {
            // Never longer than eight metres, and the line has no other rail there.
            assert!(blade.heel > blade.tip && blade.heel - blade.tip < 8.01);
            let within = |c: &&[f32; 2]| c[0] <= blade.tip && c[1] >= blade.heel - 0.01;
            assert!(rails.cuts[blade.side].iter().any(|c| within(&c)));
            // The tip lies towards the middle of the line.
            assert_eq!(blade.lean > 0.0, blade.side == 0, "{blade:?}");
        }
    }

    #[test]
    fn a_reversed_line_has_its_blades_on_the_other_side() {
        let (left, right) = ([curve(-1.0 / 190.0)], [curve(1.0 / 190.0)]);
        let mut back = curve(0.0);
        back.start.offset = [100.0, 220.0];
        back.direction = [0.0, -1.0];
        let back = [back];
        let laid = three_way([
            (&line(&left), true),
            (&line(&right), true),
            (&line(&back), false),
        ])
        .expect("the rails cross");
        let blade = laid[STRAIGHT].blades.iter().find(|b| b.side == 1);
        let blade = blade.expect("the left rail going out");
        assert_eq!(blade.open, Some(0b010));
        assert!(blade.tip > blade.heel && blade.lean < 0.0, "{blade:?}");
    }
}
