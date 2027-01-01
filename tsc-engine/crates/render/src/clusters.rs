//! Which lamps can reach each part of the view, so that a pixel only looks at those near it.
//!
//! The view is cut into [`ACROSS`] by [`DOWN`] columns, and each of them by depth into [`SLICES`],
//! every one deeper than the one before. `lamps_near` in `frame.wgsl` finds the part a place is in.

use glam::{Vec3, Vec4};

use crate::camera::View;
use crate::lamp::GpuLamp;

pub(crate) const ACROSS: usize = 24;
pub(crate) const DOWN: usize = 14;
pub(crate) const SLICES: usize = 16;
/// How deep the first slice is, in metres.
const FIRST: f32 = 2.0;
/// Slices for each doubling of the depth after that; the last goes on for ever.
const PER_DOUBLING: f32 = 15.0 / 8.0;
/// The part of an entry that counts the lamps, which are at most 256. The rest is where they begin.
const COUNT_BITS: u32 = 9;

/// Makes `list` the one for the shader: an entry for each part of the view, then the numbers of the
/// lamps that can reach it, in the order of `lamps`.
pub(crate) fn lamp_list(view: &View, lamps: &[GpuLamp], list: &mut Vec<u32>) {
    const PARTS: usize = ACROSS * DOWN * SLICES;
    list.clear();
    list.resize(PARTS, 0);
    if lamps.is_empty() {
        return;
    }
    for lamp in lamps {
        parts_reached(view, lamp, |part| list[part] += 1);
    }
    // From how many each has to where they begin, with none there yet.
    let mut end = PARTS as u32;
    for entry in &mut *list {
        let count = *entry;
        *entry = end << COUNT_BITS;
        end += count;
    }
    list.resize(end as usize, 0);
    for (number, lamp) in (0..).zip(lamps) {
        parts_reached(view, lamp, |part| {
            let entry = list[part];
            let count = entry & ((1 << COUNT_BITS) - 1);
            list[((entry >> COUNT_BITS) + count) as usize] = number;
            list[part] = entry + 1;
        });
    }
}

/// Calls `found` with each part of the view that the lamp may reach, and perhaps some it does not.
fn parts_reached(view: &View, lamp: &GpuLamp, mut found: impl FnMut(usize)) {
    let [x, y, z, range] = lamp.position_range;
    // A little more, for what rounding does to a place at the edge.
    let range = range * 1.001 + 0.01;
    let [right, up, ahead] = [0, 1, 3].map(|row| view.matrix.row(row));
    let across = |row: Vec4| {
        let middle = row.truncate().dot(Vec3::new(x, y, z)) + row.w;
        let reach = range * row.truncate().length();
        (middle - reach, middle + reach)
    };
    let (nearest, furthest) = across(ahead);
    if furthest <= 0.0 {
        return;
    }
    let (columns, rows) = (across(right), across(up));
    let nearest = nearest.max(1e-3);
    for slice in slice_of(nearest)..=slice_of(furthest) {
        let from = nearest.max(start_of(slice));
        let to = furthest.min(start_of(slice + 1)).max(from);
        let cells = |(least, most): (f32, f32), count: usize| {
            let cell = |at: f32| {
                let cell = (at * 0.5 + 0.5) * count as f32;
                cell.clamp(0.0, count as f32 - 1.0) as usize
            };
            cell((least / from).min(least / to))..=cell((most / from).max(most / to))
        };
        for row in cells(rows, DOWN) {
            for column in cells(columns, ACROSS) {
                found((slice * DOWN + row) * ACROSS + column);
            }
        }
    }
}

fn slice_of(depth: f32) -> usize {
    let slice = ((depth / FIRST).log2() * PER_DOUBLING).floor() + 1.0;
    slice.clamp(0.0, SLICES as f32 - 1.0) as usize
}

/// The depth at which a slice begins.
fn start_of(slice: usize) -> f32 {
    match slice {
        0 => 0.0,
        SLICES.. => f32::INFINITY,
        _ => FIRST * ((slice as f32 - 1.0) / PER_DOUBLING).exp2(),
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;
    use crate::camera::Camera;

    fn view() -> View {
        let camera = Camera {
            position: DVec3::ZERO,
            yaw: 0.4,
            pitch: -0.1,
            roll: 0.05,
            fov: 1.4,
        };
        View::new(&camera, 16.0 / 9.0)
    }

    fn lamp(at: Vec3, range: f32) -> GpuLamp {
        GpuLamp {
            position_range: at.extend(range).to_array(),
            ..Default::default()
        }
    }

    fn lamp_list(view: &View, lamps: &[GpuLamp]) -> Vec<u32> {
        // What an earlier frame left there makes no difference.
        let mut list = vec![7; 9000];
        super::lamp_list(view, lamps, &mut list);
        list
    }

    /// What the shader does to find the lamps for a place.
    fn lamps_near<'a>(view: &View, list: &'a [u32], place: Vec3) -> &'a [u32] {
        let clip = view.matrix * place.extend(1.0);
        let cell = |at: f32, count: usize| {
            ((at / clip.w * 0.5 + 0.5) * count as f32).clamp(0.0, count as f32 - 1.0) as usize
        };
        let (column, row) = (cell(clip.x, ACROSS), cell(clip.y, DOWN));
        let entry = list[(slice_of(clip.w) * DOWN + row) * ACROSS + column];
        let first = (entry >> COUNT_BITS) as usize;
        &list[first..first + (entry & ((1 << COUNT_BITS) - 1)) as usize]
    }

    /// Numbers from 0 to 1 that are spread about and always the same.
    fn spread() -> impl FnMut() -> f32 {
        let mut state = 1_u32;
        move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1 << 24) as f32
        }
    }

    #[test]
    fn every_place_in_view_finds_all_the_lamps_that_reach_it() {
        let view = view();
        let mut next = spread();
        let mut around = |far: f32| Vec3::from_array([0; 3].map(|_| (next() - 0.5) * 2.0 * far));
        let lamps: Vec<_> = (0..200)
            .map(|index| {
                let near = index % 3 != 0;
                let range = if near { 4.0 } else { 200.0 };
                lamp(around(if near { 30.0 } else { 600.0 }), range)
            })
            .collect();
        let list = lamp_list(&view, &lamps);
        let mut lit = 0;
        for index in 0..60_000 {
            let place = around(if index % 2 == 0 { 30.0 } else { 600.0 });
            let clip = view.matrix * place.extend(1.0);
            if clip.w <= Camera::NEAR || clip.x.abs() > clip.w || clip.y.abs() > clip.w {
                continue;
            }
            let found = lamps_near(&view, &list, place);
            assert!(found.is_sorted(), "{found:?}");
            for (number, lamp) in (0..).zip(&lamps) {
                if lamp.reaches(place, 0.0) {
                    lit += 1;
                    assert!(found.contains(&number), "{place} misses lamp {number}");
                }
            }
        }
        assert!(lit > 1000, "{lit}");
    }

    #[test]
    fn a_place_does_not_look_at_lamps_far_from_it() {
        let view = view();
        let ahead = view.matrix.row(3).truncate();
        let lamps: Vec<_> = (1..=100)
            .map(|metres| lamp(ahead * (metres * 4) as f32, 2.0))
            .collect();
        let list = lamp_list(&view, &lamps);
        assert!(lamps_near(&view, &list, ahead * 8.0).len() <= 3);
        assert_eq!(lamps_near(&view, &lamp_list(&view, &[]), ahead).len(), 0);
    }
}
