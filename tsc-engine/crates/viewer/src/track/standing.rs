//! The models that stand along a section: the arches of a viaduct, the posts of a fence, the ends of a
//! bridge (spec: `track.md`, "Models along a section").

use glam::{DVec3, Mat3, Vec3};
use render::Placement;
use std::sync::Arc;
use world::{PathPoint, PropertyKind, spaced_points};

use super::Piece;
use crate::scenery::{Loader, Object, Section};

/// The models of all sections of a ribbon. Only its own sections have them, not the secondary ones.
pub(super) fn along(loader: &Loader, piece: &Piece) -> Vec<Object> {
    let mut sections: Vec<_> = piece
        .properties
        .iter()
        .filter_map(|property| {
            let PropertyKind::Section { blueprint, .. } = &property.kind else {
                return None;
            };
            let section = loader.section(blueprint.as_ref()?)?;
            Some(([property.from, property.to], section))
        })
        .collect();
    sections.sort_by(|([a, _], _), ([b, _], _)| a.total_cmp(b));
    let mut objects = Vec::new();
    for (index, (span, section)) in sections.iter().enumerate() {
        let before = index.checked_sub(1).map(|index| &sections[index].1);
        let after = sections.get(index + 1).map(|(_, section)| section);
        let ends = [
            is_end(section, before, piece.open[0]),
            is_end(section, after, piece.open[1]),
        ];
        let standing = &section.standing;
        let models = [&standing.start, &standing.middle, &standing.end];
        if models.iter().all(|parts| parts.is_empty()) {
            continue;
        }
        let rules = &standing.rules;
        let points = spaced_points(piece.curves, piece.heights, *span, rules.spacing);
        let places = places(&points, rules.spacing, rules.start_faces_back);
        for (spot, place) in places {
            let parts = match spot {
                Spot::Start if ends[0] => &standing.start,
                Spot::End if ends[1] => &standing.end,
                Spot::Middle => &standing.middle,
                _ => continue,
            };
            objects.extend(Loader::stand(parts, place));
        }
    }
    objects
}

/// Whether a section has a model at the end where `next` goes on.
fn is_end(section: &Arc<Section>, next: Option<&Arc<Section>>, open: bool) -> bool {
    next.map_or(open, |next| {
        section.standing.rules.ends_at_change && !Arc::ptr_eq(section, next)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Start,
    Middle,
    End,
}

/// Where the models of a section go: one at each point. They stay upright and lean along the slope,
/// which the original takes once for all the middle ones.
fn places(points: &[PathPoint], spacing: f32, start_faces_back: bool) -> Vec<(Spot, Placement)> {
    let slope = |from: usize| match points.get(from..from + 2) {
        Some([a, b]) if spacing > 0.0 => (b.position[1] - a.position[1]) as f32 / spacing,
        _ => 0.0,
    };
    let last = points.len().saturating_sub(1);
    let place = |(index, point): (usize, &PathPoint)| {
        let [dx, dz] = point.direction;
        let right = Vec3::new(dz, 0.0, -dx);
        let (spot, right, rise) = if index == 0 {
            let right = if start_faces_back { -right } else { right };
            (Spot::Start, right, -slope(0))
        } else if index == last {
            // Not the last step, which can be shorter than the others.
            let rise = if last > 1 { slope(last - 2) } else { 0.0 };
            (Spot::End, right, rise)
        } else {
            (Spot::Middle, right, slope(1))
        };
        let ahead = Vec3::new(-right.z, rise, right.x);
        let placement = Placement {
            position: DVec3::from(point.position),
            axes: Mat3::from_cols(right, Vec3::Y, ahead),
            palettes: [0; 2],
        };
        (spot, placement)
    };
    points.iter().enumerate().map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Northwards and up one in ten, a point every 10 m.
    fn climb(count: usize) -> Vec<PathPoint> {
        let point = |index| PathPoint {
            at: index as f32 * 10.0,
            position: [0.0, index as f64, index as f64 * 10.0],
            direction: [0.0, 1.0],
        };
        (0..count).map(point).collect()
    }

    #[test]
    fn arches_stand_between_the_ends_and_lean_along_the_slope() {
        let places = places(&climb(4), 10.0, true);
        let spots: Vec<_> = places.iter().map(|&(spot, _)| spot).collect();
        assert_eq!(spots, [Spot::Start, Spot::Middle, Spot::Middle, Spot::End]);
        let [(_, start), rest @ ..] = places.as_slice() else {
            panic!("no places");
        };
        assert!((start.axes.z_axis - Vec3::new(0.0, -0.1, -1.0)).length() < 1e-6);
        for (_, place) in rest {
            assert!((place.axes.z_axis - Vec3::new(0.0, 0.1, 1.0)).length() < 1e-6);
            assert_eq!(place.axes.x_axis, Vec3::X);
        }
    }

    #[test]
    fn a_section_without_spacing_has_only_its_ends() {
        let places = places(&climb(2), 0.0, false);
        assert_eq!(places.len(), 2);
        assert!(places.iter().all(|(_, place)| place.axes == Mat3::IDENTITY));
    }
}
