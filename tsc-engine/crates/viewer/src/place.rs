//! Where a vehicle's bogies and body stand, from where its axles are on the track
//! (tsc-spec/specs/consist.md, "Placing bogies and bodies", rule 9).

use glam::{DVec3, Mat3, Quat, Vec3};
use render::Placement;

/// The model origin sits this far above the track.
const RIDE_HEIGHT: f64 = 0.00875;

/// A bogie as its blueprints describe it.
#[derive(Debug, Clone, PartialEq)]
pub struct Bogie {
    /// Metres forwards of the vehicle's origin (`BogeyPivotX`).
    pub pivot: f32,
    /// Metres forwards of the bogie's middle where the body rests.
    pub pivot_offset: f32,
    /// Metres forwards of the bogie's middle, front first. Never empty.
    pub axles: Vec<f32>,
    /// The model node that turns with the bogie.
    pub geometry: String,
}

/// What the track gives under one axle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axle {
    pub position: DVec3,
    /// The way the vehicle faces along the track here.
    pub tangent: Vec3,
    /// Radians, about the vehicle's forward.
    pub cant: f32,
}

/// A bogie's middle and axes: columns right, up, forward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub centre: DVec3,
    pub axes: Mat3,
}

/// Right is level, and the whole frame is then rolled about `forward`.
fn frame(forward: Vec3, roll: f32) -> Option<Mat3> {
    let right = Vec3::new(forward.z, 0.0, -forward.x).try_normalize()?;
    let level = Mat3::from_cols(right, forward.cross(right), forward);
    Some(Mat3::from_axis_angle(forward, roll) * level)
}

/// The place `share` of the way from `was` to `now`: straight between them, turned the short
/// way round.
pub fn blend(was: &Placement, now: &Placement, share: f32) -> Placement {
    let turn = |axes: Mat3| Quat::from_mat3(&axes).normalize();
    Placement {
        position: was.position.lerp(now.position, f64::from(share)),
        axes: Mat3::from_quat(turn(was.axes).slerp(turn(now.axes), share)),
        palettes: [0; 2],
    }
}

/// A bogie's pose from its first and last axle. `axle` answers for an offset along the
/// vehicle from the bogie's middle. A bogie with fewer than two axles keeps its `previous` pose;
/// the first time, it follows the track under its axle.
pub fn bogie(
    bogie: &Bogie,
    previous: Option<Frame>,
    axle: impl Fn(f32) -> Option<Axle>,
) -> Option<Frame> {
    if bogie.axles.len() < 2
        && let Some(frame) = previous
    {
        return Some(frame);
    }
    let (&front_offset, &rear_offset) = (bogie.axles.first()?, bogie.axles.last()?);
    let front = axle(front_offset)?;
    let rear = axle(rear_offset)?;
    let forward = if bogie.axles.len() < 2 {
        rear.tangent.try_normalize()?
    } else {
        (front.position - rear.position).as_vec3().try_normalize()?
    };
    let axes = frame(forward, (front.cant + rear.cant) / 2.0)?;
    let centre =
        rear.position - forward.as_dvec3() * f64::from(rear_offset) + DVec3::Y * RIDE_HEIGHT;
    Some(Frame { centre, axes })
}

/// The body's pose on bogies given front first.
pub fn body(bogies: &[(&Bogie, Frame)]) -> Option<Placement> {
    let (first, front) = bogies.first()?;
    let (last, rear) = bogies.last()?;
    if bogies.len() == 1 {
        let forward = front.axes.z_axis.as_dvec3();
        return Some(Placement {
            position: front.centre - forward * f64::from(first.pivot),
            axes: front.axes,
            palettes: [0; 2],
        });
    }
    let rest = |bogie: &Bogie, frame: &Frame| {
        frame.centre + frame.axes.z_axis.as_dvec3() * f64::from(bogie.pivot_offset)
    };
    let (front_rest, rear_rest) = (rest(first, front), rest(last, rear));
    let between = front_rest - rear_rest;
    if between.length() < 0.1 {
        return None;
    }
    let forward = between.normalize().as_vec3();
    // Roll comes from the front bogie only.
    let right = front.axes.y_axis.cross(forward).try_normalize()?;
    let axes = Mat3::from_cols(right, forward.cross(right), forward);
    let back = f64::from(first.pivot + first.pivot_offset);
    Some(Placement {
        position: front_rest - between.normalize() * back,
        axes,
        palettes: [0; 2],
    })
}

/// How far a bogie is turned from the body, radians, positive to the right.
pub fn yaw(bogie: &Frame, body: &Placement) -> f32 {
    let (d, f) = (bogie.axes.z_axis, body.axes.z_axis);
    let angle = d.dot(f).clamp(-1.0, 1.0).acos();
    if angle <= 0.001 {
        return 0.0;
    }
    angle.copysign(d.x * f.z - d.z * f.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(pivot: f32, pivot_offset: f32) -> Bogie {
        Bogie {
            pivot,
            pivot_offset,
            axles: vec![1.3, -1.3],
            geometry: "bo".into(),
        }
    }

    /// Track along a circle of `radius` bending right, starting at the origin along +Z.
    fn on_curve(radius: f64, along: f64) -> Axle {
        let angle = along / radius;
        Axle {
            position: DVec3::new(radius * (1.0 - angle.cos()), 0.0, radius * angle.sin()),
            tangent: Vec3::new(angle.sin() as f32, 0.0, angle.cos() as f32),
            cant: 0.0,
        }
    }

    fn place(bogies: &[Bogie], radius: f64) -> (Vec<Frame>, Placement) {
        let frames: Vec<_> = bogies
            .iter()
            .map(|b| {
                bogie(b, None, |o| Some(on_curve(radius, f64::from(b.pivot + o)))).expect("a bogie")
            })
            .collect();
        let pairs: Vec<_> = bogies.iter().zip(frames.iter().copied()).collect();
        let body = body(&pairs).expect("a body");
        (frames, body)
    }

    #[test]
    fn a_bogie_with_one_axle_keeps_its_previous_pose() {
        let mut single = rig(0.0, 0.0);
        single.axles = vec![0.0];
        let before = Frame {
            centre: DVec3::new(1.0, 2.0, 3.0),
            axes: Mat3::IDENTITY,
        };
        let kept = bogie(&single, Some(before), |o| Some(on_curve(1e9, f64::from(o))));
        assert_eq!(kept, Some(before));
        // The first time it follows the track under its axle.
        let first = bogie(&single, None, |o| Some(on_curve(1e9, f64::from(o)))).unwrap();
        assert!(first.axes.z_axis.z > 0.99);
    }

    #[test]
    fn straight_track_puts_the_origin_at_the_middle() {
        let (frames, body) = place(&[rig(8.0, 0.0), rig(-8.0, 0.0)], 1e9);
        assert!(body.position.z.abs() < 1e-3, "{}", body.position);
        assert!((body.position.y - RIDE_HEIGHT).abs() < 1e-9);
        assert!(body.axes.abs_diff_eq(Mat3::IDENTITY, 1e-5));
        assert_eq!(yaw(&frames[0], &body), 0.0);
    }

    #[test]
    fn a_long_vehicle_bends_round_a_curve() {
        let (frames, body) = place(&[rig(8.0, 0.0), rig(-8.0, 0.0)], 200.0);
        // The front bogie turns further right than the body, the rear one less.
        let (front, rear) = (yaw(&frames[0], &body), yaw(&frames[1], &body));
        assert!((front - 0.04).abs() < 1e-3, "{front}");
        assert!((rear + 0.04).abs() < 1e-3, "{rear}");
        // The middle of the body cuts inside the curve by the versine, 8 * 8 / 400 m.
        let middle = on_curve(200.0, 0.0).position;
        let inside = (body.position - middle).dot(body.axes.x_axis.as_dvec3());
        assert!((inside - 0.16).abs() < 0.01, "{inside}");
    }

    #[test]
    fn the_body_rests_at_the_pivot_offsets() {
        let (_, body) = place(&[rig(8.0, 0.5), rig(-8.0, -0.5)], 1e9);
        assert!(body.position.z.abs() < 1e-3, "{}", body.position);
    }

    #[test]
    fn one_bogie_carries_the_body_at_its_pivot() {
        let (_, body) = place(&[rig(2.0, 0.0)], 1e9);
        assert!(body.position.z.abs() < 1e-3, "{}", body.position);
    }

    #[test]
    fn a_one_axle_bogie_follows_the_track() {
        let mut single = rig(3.0, 0.0);
        single.axles = vec![0.0];
        let (frames, _) = place(&[single], 100.0);
        assert!((frames[0].axes.z_axis.x - 0.03f32.sin()).abs() < 1e-5);
    }

    #[test]
    fn coincident_rests_fail() {
        let same = rig(0.0, 0.0);
        let frame = Frame {
            centre: DVec3::ZERO,
            axes: Mat3::IDENTITY,
        };
        assert!(body(&[(&same, frame), (&same, frame)]).is_none());
        assert!(body(&[]).is_none());
    }
}
