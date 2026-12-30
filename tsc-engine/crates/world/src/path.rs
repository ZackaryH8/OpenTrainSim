//! Where the points of a ribbon are (spec: `track.md`).

use crate::{Curve, CurveShape, HeightPoint};

mod metres;
pub use metres::stretch;

/// A point on a curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvePoint {
    /// X and Z in metres from the route's origin.
    pub position: [f64; 2],
    /// Unit vector, X and Z.
    pub direction: [f32; 2],
}

/// A point on a ribbon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathPoint {
    /// Metres along the ribbon.
    pub at: f32,
    /// X, Y and Z in metres from the route's origin.
    pub position: [f64; 3],
    /// Where the ribbon goes on the map: unit vector, X and Z.
    pub direction: [f32; 2],
}

/// Which wire a loft of catenary curves draws, as its section says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WireKind {
    /// Hangs between its ends (`eWire`, and what is not known).
    #[default]
    Hanging,
    /// Runs straight at the second offsets, with droppers up to a hanging wire (`eCatenary`).
    Contact,
    /// The hanging wire that goes with a contact wire.
    OverContact,
}

/// A dropper wire, in metres from the ribbon's height and the line it follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dropper {
    /// Metres along the curve.
    pub at: f32,
    /// Height of the top, where it holds the hanging wire.
    pub top: f32,
    /// Where the bottom, on the contact wire, is: east, up and south of the line.
    pub bottom: [f32; 3],
}

/// Distance ahead and to the right of where a curve starts, and how far it has turned right, as
/// the parts of a unit vector ahead and to the right.
struct Turn {
    ahead: f64,
    right: f64,
    direction: [f64; 2],
}

impl Curve {
    /// The point `at` metres along the curve.
    pub fn at(&self, at: f32) -> CurvePoint {
        let at = f64::from(at);
        let turn = match self.shape {
            CurveShape::Arc { curvature, sign } => arc(f64::from(curvature * sign), at),
            CurveShape::Easement { .. } => self.easement(at),
            // A wire hangs straight seen from above.
            CurveShape::Straight | CurveShape::Catenary { .. } => arc(0.0, at),
        };
        let [x, z] = self.direction.map(f64::from);
        // The right of a direction is a quarter turn clockwise, seen from above.
        let place = |ahead: f64, right: f64| [x * ahead + z * right, z * ahead - x * right];
        let [start_x, start_z] = self.start.metres();
        let [dx, dz] = place(turn.ahead, turn.right);
        CurvePoint {
            position: [start_x + dx, start_z + dz],
            direction: place(turn.direction[0], turn.direction[1]).map(|part| part as f32),
        }
    }

    /// How far above the ribbon's height the point `at` metres along the curve is. Only a wire
    /// differs from the ribbon: it hangs between its ends in a catenary, and its first offsets
    /// raise or lower the ends. Seen from above it stays on the line.
    pub fn rise(&self, at: f32) -> f32 {
        self.rise_flattened(at, 0.0)
    }

    /// As [`Curve::rise`], for a wire whose scale is `flattened` more than the curve says.
    fn rise_flattened(&self, at: f32, flattened: f32) -> f32 {
        let CurveShape::Catenary {
            scale,
            start_offsets: [[_, start, ..], _],
            end_offsets: [[_, end, ..], _],
        } = self.shape
        else {
            return 0.0;
        };
        let scale = scale + flattened;
        if self.length <= 0.0 || scale.abs() < 1e-3 {
            return 0.0;
        }
        let along = (at / self.length).clamp(0.0, 1.0);
        let hang = scale * (((2.0 * along - 1.0) / scale).cosh() - (1.0 / scale).cosh());
        start + (end - start) * along + hang
    }

    /// How far above the ribbon's height the hanging wire over a contact wire is. It is kept 5 cm
    /// above the contact wire by flattening it, a quarter of its scale at a time, up to 8 times.
    pub fn rise_over_contact(&self, at: f32) -> f32 {
        self.rise_flattened(at, self.flattening())
    }

    fn flattening(&self) -> f32 {
        let CurveShape::Catenary { scale, .. } = self.shape else {
            return 0.0;
        };
        let steps = ((self.length / 6.0) as u32).max(4);
        let mut flattened = 0.0;
        for _ in 0..8 {
            let clear = (0..steps).all(|step| {
                let at = self.length * step as f32 / steps as f32;
                self.contact(at)[1] + 0.05 <= self.rise_flattened(at, flattened)
            });
            if clear {
                break;
            }
            flattened += scale * 0.25;
        }
        flattened
    }

    /// Where the straight contact wire is relative to the ribbon, `at` metres along the curve:
    /// the second offsets of its two ends, which are in the same directions as the map.
    pub fn contact(&self, at: f32) -> [f32; 3] {
        let CurveShape::Catenary {
            start_offsets: [_, [sx, sy, sz, _]],
            end_offsets: [_, [ex, ey, ez, _]],
            ..
        } = self.shape
        else {
            return [0.0; 3];
        };
        let along = if self.length > 0.0 {
            (at / self.length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        [
            sx + (ex - sx) * along,
            sy + (ey - sy) * along,
            sz + (ez - sz) * along,
        ]
    }

    /// The droppers that join the hanging wire to the contact wire, evenly spread and not at the
    /// ends.
    pub fn droppers(&self) -> Vec<Dropper> {
        if !matches!(self.shape, CurveShape::Catenary { .. }) || self.length <= 0.0 {
            return Vec::new();
        }
        let steps = ((self.length / 6.0) as u32).max(4);
        (1..steps)
            .map(|step| {
                let at = self.length * step as f32 / steps as f32;
                Dropper {
                    at,
                    top: self.rise_over_contact(at),
                    bottom: self.contact(at),
                }
            })
            .collect()
    }

    fn easement(&self, at: f64) -> Turn {
        let CurveShape::Easement {
            sharpness,
            offset,
            l0,
            curve_sign,
            traversal_sign,
            ..
        } = self.shape
        else {
            return arc(0.0, at);
        };
        let [sharpness, offset, l0, side, way] =
            [sharpness, offset, l0, curve_sign, traversal_sign].map(f64::from);
        let spiral = Spiral {
            sharpness,
            offset,
            way,
        };
        let (from, to) = (spiral.at(l0), spiral.at(l0 + way * at));
        // Both are relative to where the spiral is straight. Turn that to the curve's start.
        let relative = |[x, z]: [f64; 2]| {
            let [start_x, start_z] = from.direction.map(|part| part * way);
            [
                x * start_x + z * start_z,
                side * (z * start_x - x * start_z),
            ]
        };
        let [ahead, right] = relative([to.point[0] - from.point[0], to.point[1] - from.point[1]]);
        Turn {
            ahead,
            right,
            direction: relative(to.direction.map(|part| part * way)),
        }
    }

    /// How sharp the bend is at its sharpest, as 1 / radius.
    pub fn sharpest(&self) -> f32 {
        match self.shape {
            CurveShape::Straight | CurveShape::Catenary { .. } => 0.0,
            CurveShape::Arc { curvature, .. } => curvature.abs(),
            CurveShape::Easement {
                sharpness,
                l0,
                traversal_sign,
                ..
            } => {
                let end = l0 + traversal_sign * self.length;
                sharpness.abs() * l0.abs().max(end.abs())
            }
        }
    }
}

/// How sharp the bend is `at` metres along a ribbon made of `curves`, as 1 / radius.
pub fn curvature_at(curves: &[Curve], at: f32) -> f32 {
    signed_curvature_at(curves, at).abs()
}

/// As [`curvature_at`], positive where the line bends right going towards higher distances.
pub fn signed_curvature_at(curves: &[Curve], at: f32) -> f32 {
    let mut start = 0.0;
    for curve in curves {
        if at <= start + curve.length {
            return match curve.shape {
                CurveShape::Straight | CurveShape::Catenary { .. } => 0.0,
                CurveShape::Arc { curvature, sign } => curvature * sign,
                CurveShape::Easement {
                    sharpness,
                    l0,
                    curve_sign,
                    traversal_sign,
                    ..
                } => {
                    let spiral = l0 + traversal_sign * (at - start).max(0.0);
                    curve_sign * traversal_sign * sharpness * spiral
                }
            };
        }
        start += curve.length;
    }
    0.0
}

/// `curvature` is positive to the right.
fn arc(curvature: f64, at: f64) -> Turn {
    let (sin, cos) = (curvature * at).sin_cos();
    let (ahead, right) = if (curvature * at).abs() < 1e-6 {
        (at, curvature * at * at / 2.0)
    } else {
        (sin / curvature, (1.0 - cos) / curvature)
    };
    Turn {
        ahead,
        right,
        direction: [cos, sin],
    }
}

/// A clothoid that is straight at 0 and bends to +Z, or a line at an even distance beside it.
struct Spiral {
    /// Curvature gained with each metre.
    sharpness: f64,
    /// Distance from the clothoid to the line.
    offset: f64,
    /// 1 if the line is followed away from the straight end, -1 if towards it.
    way: f64,
}

struct SpiralPoint {
    point: [f64; 2],
    /// Away from the straight end.
    direction: [f64; 2],
}

impl Spiral {
    /// Metres along the clothoid where the line beside it is `at` metres long, as the game has it.
    fn beside(&self, at: f64) -> f64 {
        let root = (1.0 - 2.0 * self.offset * self.sharpness * at).max(0.0);
        2.0 * at / (1.0 + root.sqrt())
    }

    /// `at` is measured along the line, from the straight end.
    fn at(&self, at: f64) -> SpiralPoint {
        // The line is shorter or longer than the clothoid beside it, by offset × angle. For
        // `way` -1 the sign of that is wrong, but the game does the same, and the files fit it.
        let l = self.beside(at);
        // The first terms of the Fresnel integrals and of sine and cosine are not exact, but the
        // files were made with them.
        let angle = self.sharpness * l * l / 2.0;
        let (sin, cos) = (angle, 1.0 - angle * angle / 2.0);
        let length = sin.hypot(cos);
        let (sin, cos) = (sin / length, cos / length);
        let beside = self.offset * self.way;
        SpiralPoint {
            point: [
                l * (1.0 - angle * angle / 10.0) - beside * sin,
                l * angle / 3.0 + beside * cos,
            ],
            direction: [cos, sin],
        }
    }
}

/// The height `at` metres along a ribbon: even slopes between the points, level outside them.
pub fn height_at(heights: &[HeightPoint], at: f32) -> f32 {
    let next = heights.partition_point(|point| point.at < at);
    match (
        next.checked_sub(1).and_then(|i| heights.get(i)),
        heights.get(next),
    ) {
        (Some(a), Some(b)) => {
            let length = b.at - a.at;
            if length < 1e-5 {
                a.height
            } else {
                a.height + (b.height - a.height) * (at - a.at) / length
            }
        }
        (Some(only), None) | (None, Some(only)) => only.height,
        (None, None) => 0.0,
    }
}

/// The longest step between two points of [`path_points`], so that what is built from them can be
/// cut into pieces.
const LONGEST: f32 = 32.0;

/// Points along a ribbon from `from` to `to`, close enough together that straight lines between
/// them stay within `tolerance` metres of the curves. Empty if no curve is in the range.
pub fn path_points(
    curves: &[Curve],
    heights: &[HeightPoint],
    from: f32,
    to: f32,
    tolerance: f32,
) -> Vec<PathPoint> {
    path_points_of(curves, heights, from, to, tolerance, WireKind::Hanging)
}

/// As [`path_points`], with wires made as `wire` says.
pub fn path_points_of(
    curves: &[Curve],
    heights: &[HeightPoint],
    from: f32,
    to: f32,
    tolerance: f32,
    wire: WireKind,
) -> Vec<PathPoint> {
    /// Points closer than this are one.
    const CLOSE: f32 = 0.001;
    let mut points: Vec<PathPoint> = Vec::new();
    let mut start = 0.0;
    for curve in curves {
        let (first, last) = (from.max(start), to.min(start + curve.length));
        // A comparison with NaN is false, which leaves damaged curves out.
        if last - first > CLOSE {
            // A chord of length c across a circle of radius r is c² / 8r away from it.
            let chord = (8.0 * tolerance / curve.sharpest())
                .sqrt()
                .clamp(0.5, LONGEST);
            let mut steps = ((last - first) / chord).ceil().max(1.0) as u32;
            if wire != WireKind::Contact && matches!(curve.shape, CurveShape::Catenary { .. }) {
                // A wire bends in height, so a long chord would cut off its dip.
                let whole = (curve.length / 4.0).ceil().clamp(8.0, 64.0) as u32;
                steps = steps.max((whole as f32 * (last - first) / curve.length).ceil() as u32);
            }
            let mut places: Vec<f32> = (0..=steps)
                .map(|step| first + (last - first) * step as f32 / steps as f32)
                .collect();
            places.extend(
                heights
                    .iter()
                    .map(|point| point.at)
                    .filter(|&at| at > first && at < last),
            );
            places.sort_by(f32::total_cmp);
            for at in places {
                if points.last().is_some_and(|last| at - last.at < CLOSE) {
                    continue;
                }
                let CurvePoint {
                    position: [x, z],
                    direction,
                } = curve.at(at - start);
                let height = height_at(heights, at);
                let position = match wire {
                    WireKind::Hanging => [x, (height + curve.rise(at - start)).into(), z],
                    WireKind::OverContact => {
                        [x, (height + curve.rise_over_contact(at - start)).into(), z]
                    }
                    WireKind::Contact => {
                        let [dx, dy, dz] = curve.contact(at - start);
                        [x + f64::from(dx), (height + dy).into(), z + f64::from(dz)]
                    }
                };
                points.push(PathPoint {
                    at,
                    position,
                    direction,
                });
            }
        }
        start += curve.length;
    }
    points
}

/// The points every `spacing` metres from `from`, and one at `to` if none falls there. Only the two
/// ends if `spacing` is not above 0.
pub fn spaced_points(
    curves: &[Curve],
    heights: &[HeightPoint],
    [from, to]: [f32; 2],
    spacing: f32,
) -> Vec<PathPoint> {
    /// What the original takes for the same place.
    const CLOSE: f32 = 0.001;
    /// More than this in one section is a mistake in the route; the original gives up too.
    const MOST: f32 = 10_000.0;
    let total: f32 = curves.iter().map(|curve| curve.length).sum();
    let (from, to) = (from.max(0.0), to.min(total));
    let long = to - from;
    let spacing = if spacing > CLOSE { spacing } else { long };
    // A comparison with NaN is false, which leaves damaged curves out.
    if !(long > CLOSE && long / spacing < MOST) {
        return Vec::new();
    }
    let steps = ((long + 1e-4) / spacing).floor();
    let mut places: Vec<f32> = (0..=steps as u32)
        .map(|step| (from + step as f32 * spacing).min(to))
        .collect();
    if long - steps * spacing > CLOSE {
        places.push(to);
    }
    let points = places.into_iter();
    points
        .filter_map(|at| point_at(curves, heights, at))
        .collect()
}

/// The point `at` metres along a ribbon, clamped to its curves. `None` if it has no curves.
pub fn point_at(curves: &[Curve], heights: &[HeightPoint], at: f32) -> Option<PathPoint> {
    let total: f32 = curves.iter().map(|curve| curve.length).sum();
    let at = if at.is_nan() {
        0.0
    } else {
        at.clamp(0.0, total)
    };
    let mut start = 0.0;
    for curve in curves {
        if at <= start + curve.length || std::ptr::eq(curve, curves.last()?) {
            let CurvePoint {
                position: [x, z],
                direction,
            } = curve.at((at - start).clamp(0.0, curve.length));
            return Some(PathPoint {
                at,
                position: [x, height_at(heights, at).into(), z],
                direction,
            });
        }
        start += curve.length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Position;

    fn curve(direction: [f32; 2], length: f32, shape: CurveShape) -> Curve {
        Curve {
            start: Position {
                tile: [1, 0],
                offset: [10.0, 20.0],
            },
            direction,
            length,
            shape,
        }
    }

    fn easement(offset: f32, l0: f32, way: f32) -> CurveShape {
        CurveShape::Easement {
            sharpness: 2e-5,
            offset,
            l0,
            curve_sign: 1.0,
            traversal_sign: way,
            l0_offset: [0.0; 4],
            l0_tangent: [0.0; 2],
        }
    }

    fn assert_near<const N: usize>(found: [f64; N], expected: [f64; N], tolerance: f64) {
        let near = found
            .iter()
            .zip(&expected)
            .all(|(a, b)| (a - b).abs() < tolerance);
        assert!(near, "{found:?} is not {expected:?}");
    }

    #[test]
    fn a_positive_sign_turns_right() {
        let shape = CurveShape::Arc {
            curvature: 0.01,
            sign: 1.0,
        };
        // A quarter of a circle, starting north.
        let end = curve([0.0, 1.0], 200.0, shape).at(50.0 * std::f32::consts::PI);
        assert_near(end.position, [1134.0, 120.0], 1e-3);
        assert_near(end.direction.map(f64::from), [1.0, 0.0], 1e-6);
    }

    #[test]
    fn easements_bend_more_and_more() {
        let end = curve([0.0, 1.0], 100.0, easement(0.0, 0.0, 1.0)).at(100.0);
        // Turned by sharpness · length² / 2, and gone a third of that to the side.
        assert_near(end.direction.map(f64::from), [0.1, 1.0], 0.006);
        assert_near(end.position, [1034.0 + 3.33, 120.0 - 0.1], 0.01);
    }

    #[test]
    fn easements_are_the_same_both_ways() {
        let there = curve([0.6, 0.8], 100.0, easement(0.0, 0.0, 1.0));
        let end = there.at(100.0);
        let back = Curve {
            direction: end.direction.map(|part| -part),
            shape: easement(0.0, 100.0, -1.0),
            ..there
        };
        for at in [30.0, 100.0] {
            let [from, to] = [there.at(100.0 - at), back.at(at)];
            let gone = |curve: Curve, to: CurvePoint| {
                let start = curve.at(0.0).position;
                [to.position[0] - start[0], to.position[1] - start[1]]
            };
            let ([x, z], [end_x, end_z]) = (gone(there, from), gone(there, end));
            assert_near(gone(back, to), [x - end_x, z - end_z], 1e-4);
            let backwards = from.direction.map(|part| f64::from(-part));
            assert_near(to.direction.map(f64::from), backwards, 1e-6);
        }
    }

    #[test]
    fn lines_beside_an_easement_are_as_long_as_they_say() {
        for offset in [-3.5, 3.5] {
            let line = curve([0.0, 1.0], 100.0, easement(offset, 0.0, 1.0));
            let length: f64 = (0..100u8)
                .map(|at| {
                    let [a, b] = [at, at + 1].map(|at| line.at(at.into()).position);
                    (a[0] - b[0]).hypot(a[1] - b[1])
                })
                .sum();
            assert!((length - 100.0).abs() < 1e-3, "{length}");
        }
    }

    #[test]
    fn wires_hang_between_their_ends() {
        let wire = curve(
            [0.0, 1.0],
            80.0,
            CurveShape::Catenary {
                scale: 0.75,
                start_offsets: [[0.0; 4]; 2],
                end_offsets: [[0.0; 4]; 2],
            },
        );
        assert!(wire.rise(0.0).abs() < 1e-6 && wire.rise(80.0).abs() < 1e-6);
        // 0.75 · (1 − cosh(4/3)) below the ends in the middle, however long the span is.
        assert!(
            (wire.rise(40.0) + 0.7715).abs() < 0.001,
            "{}",
            wire.rise(40.0)
        );
        let straight = curve([0.0, 1.0], 80.0, CurveShape::Straight);
        assert_eq!(straight.rise(40.0), 0.0);
    }

    #[test]
    fn contact_wires_run_straight_below_their_droppers() {
        let wire = curve(
            [0.0, 1.0],
            80.0,
            CurveShape::Catenary {
                scale: 0.75,
                start_offsets: [[0.0; 4], [0.0, -1.74, 0.0, 0.0]],
                end_offsets: [[0.0; 4], [0.0, -1.74, 0.0, 0.0]],
            },
        );
        assert_eq!(wire.contact(40.0), [0.0, -1.74, 0.0]);
        let droppers = wire.droppers();
        // Every 6 m or so, not at the ends.
        assert_eq!(droppers.len(), 12);
        for dropper in &droppers {
            assert!((dropper.top - wire.rise(dropper.at)).abs() < 1e-4);
            assert_eq!(dropper.bottom, [0.0, -1.74, 0.0]);
        }
        // A contact wire that would reach the hanging wire makes it flatten.
        let high = Curve {
            shape: CurveShape::Catenary {
                scale: 0.75,
                start_offsets: [[0.0; 4], [0.0, -0.35, 0.0, 0.0]],
                end_offsets: [[0.0; 4], [0.0, -0.35, 0.0, 0.0]],
            },
            ..wire
        };
        for step in 0..=16 {
            let at = 80.0 * step as f32 / 16.0;
            let clear = high.rise_over_contact(at) - high.contact(at)[1];
            assert!(clear >= 0.05 - 1e-4, "{at}: {clear}");
        }
        // ... and the same wire over a deep contact wire is not touched.
        assert_eq!(wire.rise_over_contact(40.0), wire.rise(40.0));
    }

    #[test]
    fn heights_are_level_outside_their_points() {
        let heights = [(10.0, 1.0), (20.0, 3.0)].map(|(at, height)| HeightPoint { at, height });
        let found = [0.0, 10.0, 15.0, 20.0, 30.0].map(|at| height_at(&heights, at));
        assert_eq!(found, [1.0, 1.0, 2.0, 3.0, 3.0]);
        assert_eq!(height_at(&[], 5.0), 0.0);
    }

    #[test]
    fn paths_join_curves_and_stop_at_heights() {
        let straight = curve([0.0, 1.0], 50.0, CurveShape::Straight);
        let bend = Curve {
            start: Position {
                tile: [1, 0],
                offset: [10.0, 70.0],
            },
            shape: CurveShape::Arc {
                curvature: 0.002,
                sign: -1.0,
            },
            ..straight
        };
        let heights = [HeightPoint {
            at: 30.0,
            height: 2.0,
        }];
        let points = path_points(&[straight, bend], &heights, 10.0, 90.0, 0.007);
        let at: Vec<f32> = points.iter().map(|point| point.at).collect();
        assert_eq!(at[..3], [10.0, 30.0, 50.0]);
        assert_eq!(at.last(), Some(&90.0));
        // √(8 · 0.007 · 500) is 5.3 metres.
        assert_eq!(at.len(), 3 + 8);
        assert_near(points[1].position, [1034.0, 2.0, 50.0], 1e-6);
        assert!(points[10].position[0] < 1034.0);
        assert!(path_points(&[straight], &heights, 60.0, 90.0, 0.007).is_empty());
    }

    #[test]
    fn point_at_follows_the_curves() {
        let curves = [
            curve([0.0, 1.0], 10.0, CurveShape::Straight),
            curve([1.0, 0.0], 5.0, CurveShape::Straight),
        ];
        let second = point_at(&curves, &[], 12.0).unwrap();
        assert_eq!(second.direction, [1.0, 0.0]);
        assert_near([second.position[0]], [1024.0 + 10.0 + 2.0], 1e-6);
        assert_eq!(point_at(&curves, &[], 99.0).unwrap().at, 15.0);
        assert!(point_at(&[], &[], 1.0).is_none());
    }

    #[test]
    fn spaced_points_go_on_over_curves_and_finish_at_the_end() {
        let curves = [
            curve([0.0, 1.0], 10.0, CurveShape::Straight),
            curve([0.0, 1.0], 15.0, CurveShape::Straight),
        ];
        let places = |span, spacing| {
            let points = spaced_points(&curves, &[], span, spacing);
            points.iter().map(|point| point.at).collect::<Vec<_>>()
        };
        assert_eq!(places([0.0, 25.0], 8.0), [0.0, 8.0, 16.0, 24.0, 25.0]);
        assert_eq!(places([5.0, 25.0], 10.0), [5.0, 15.0, 25.0]);
        assert_eq!(places([0.0, 25.0], 0.0), [0.0, 25.0]);
        assert_eq!(places([0.0, 25.0], 0.002), Vec::<f32>::new());
        assert_eq!(places([9.0, 9.0], 1.0), Vec::<f32>::new());
    }

    /// The sign agrees with the way the drawn line turns, for every kind of easement.
    #[test]
    fn signed_curvature_follows_the_line() {
        for curve_sign in [-1.0, 1.0] {
            for traversal_sign in [-1.0, 1.0] {
                let curve = Curve {
                    length: 20.0,
                    start: Default::default(),
                    direction: [0.0, 1.0],
                    shape: CurveShape::Easement {
                        sharpness: 1e-4,
                        offset: 0.0,
                        l0: 40.0,
                        curve_sign,
                        traversal_sign,
                        l0_offset: [0.0; 4],
                        l0_tangent: [0.0; 2],
                    },
                };
                let [x, z] = curve.at(10.0).direction;
                let [x2, z2] = curve.at(10.5).direction;
                // Right of [x, z] is [z, -x].
                let turned = ((x2 - x) * z - (z2 - z) * x) / 0.5;
                let said = signed_curvature_at(&[curve], 10.25);
                assert!((turned - said).abs() < 2e-4, "{turned} against {said}");
            }
        }
    }
}
