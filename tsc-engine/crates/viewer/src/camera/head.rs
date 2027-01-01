//! The head in a cab or passenger view (spec: camera-input, head sway): a small box hung from
//! the vehicle on five sprung links, one below it and one to each side, front and back. It is
//! left behind when the vehicle speeds up, brakes or curves, and tilts as it swings back. Where a
//! driver's seat goes up, the links go with it and lift the head.

use glam::{DVec3, Mat3, Mat4, Quat, Vec3};
use render::Placement;
use world::Sway;

use super::Vehicle;
use crate::place::blend;

/// Tonnes, so that springs in kN/m need no conversion.
const MASS: f32 = 0.004;
/// Metres from the middle of the box to a face, where a link is fixed.
const HALF: f32 = 0.2;
/// The moment of inertia of that box about any axis.
const INERTIA: f32 = MASS * (2.0 * HALF) * (2.0 * HALF) / 6.0;
/// Metres from the middle of the box to where a link is fixed on the vehicle.
const REACH: f32 = 0.7;
/// The share of its spin the head loses a second.
const SPIN_DAMPING: f32 = 3.75;
/// The longest step, seconds.
const STEP: f32 = 1.0 / 240.0;
/// Metres from its place beyond which the vehicle has been put somewhere else.
const LOST: f64 = 1.0;
/// Seconds of motion after which what was last seen is no longer the step before this one.
const STALE: f64 = 0.25;

/// One link: the way it goes from the head, and what it is made of.
struct Link {
    towards: Vec3,
    /// The lengths it leaves alone; outside them it pulls or pushes.
    lengths: [f32; 2],
    spring: f32,
    damping: f32,
}

fn links(sway: &Sway) -> [Link; 5] {
    let [x, y, z] = sway.spring;
    let [dx, dy, dz] = sway.damping;
    // The side links are always stretched: they pull against each other.
    let side = |towards, spring, damping| Link {
        towards,
        lengths: [0.01, 0.25],
        spring,
        damping,
    };
    [
        Link {
            towards: Vec3::NEG_Y,
            lengths: [REACH - HALF; 2],
            spring: 2.0 * y,
            damping: dy,
        },
        side(Vec3::NEG_X, x, dx),
        side(Vec3::X, x, dx),
        side(Vec3::Z, z, dz),
        side(Vec3::NEG_Z, z, dz),
    ]
}

/// The head in motion.
#[derive(Debug, Clone, Copy)]
struct Body {
    position: DVec3,
    velocity: Vec3,
    turn: Quat,
    /// Radians a second, in world axes.
    spin: Vec3,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Head {
    /// Where the vehicle was when it last moved, how it was turned, and the clock then.
    was: Option<(DVec3, Quat, f64)>,
    body: Option<Body>,
    /// What was seen at the last two physics steps, and the clock of the later.
    seen: Option<([Placement; 2], f64)>,
}

impl Head {
    /// [`Self::ride`] in a vehicle that may be drawn between two physics steps: the head moves
    /// with the steps, and is drawn between them the same way.
    pub fn ride_vehicle(
        &mut self,
        vehicle: &Vehicle,
        seat: Vec3,
        sway: &Sway,
        clock: f64,
    ) -> Placement {
        let Some(step) = vehicle.step else {
            self.seen = None;
            return self.ride(&vehicle.place, seat, &vehicle.body_moved, sway, clock);
        };
        let now = self.ride(&step.now, seat, &vehicle.body_moved, sway, clock);
        let places = match self.seen {
            Some((places, at)) if at == clock => places,
            Some(([_, last], at)) if clock - at <= STALE => [last, now],
            // Not looked through for a while: nothing to draw from but this step.
            _ => [now; 2],
        };
        self.seen = Some((places, clock));
        blend(&places[0], &places[1], step.share)
    }

    /// Moves the head on to `clock`, seconds of the vehicle's motion, in a vehicle now at
    /// `vehicle`, hung at `seat` (metres in its axes). Returns the vehicle as the head sees it:
    /// what is fixed in that frame moves and tilts with the head.
    ///
    /// `hung` is how far what the links are fixed to has moved in the vehicle. The head starts
    /// there, turned with it; when it moves later, the links bring the head along.
    ///
    /// The clock is the physics', not the frames': a frame in which the vehicle has not stepped
    /// must not look like a stop, nor one with two steps like a jolt.
    pub fn ride(
        &mut self,
        vehicle: &Placement,
        seat: Vec3,
        hung: &Mat4,
        sway: &Sway,
        clock: f64,
    ) -> Placement {
        if sway.spring == [0.0; 3] {
            return *vehicle;
        }
        let turn = Quat::from_mat3(&vehicle.axes).normalize();
        let hangs = hung.transform_point3(seat);
        let hung = Quat::from_mat4(hung).normalize();
        match self.was {
            // Not stepped since: the head has not moved either.
            Some((.., at)) if clock == at => {}
            Some((origin, from_turn, at)) if clock > at => {
                let seconds = (clock - at) as f32;
                // Both with the links where they are now: what moves them in the vehicle is not
                // the vehicle's speed, which would throw the head.
                let from = origin + (from_turn * hangs).as_dvec3();
                let place = vehicle.position + (turn * hangs).as_dvec3();
                let moved = (place - from).as_vec3() / seconds;
                let body = self.body.get_or_insert(Body {
                    position: from,
                    velocity: moved,
                    turn: from_turn * hung,
                    spin: Vec3::ZERO,
                });
                let steps = (seconds / STEP).ceil().max(1.0);
                let step = seconds / steps;
                let links = links(sway);
                for at in 0..steps as u32 {
                    // Forces are taken at the start of the step, as the head is.
                    let share = at as f32 / steps;
                    let here = from.lerp(place, f64::from(share));
                    body.step(
                        here,
                        from_turn.slerp(turn, share) * hung,
                        moved,
                        &links,
                        step,
                    );
                }
                if body.position.distance(place) > LOST || !body.position.is_finite() {
                    self.body = None;
                }
                self.was = Some((vehicle.position, turn, clock));
            }
            // The first sight of the vehicle, or a clock put back.
            _ => {
                self.body = None;
                self.was = Some((vehicle.position, turn, clock));
            }
        }
        // Without a body yet, where it will start.
        let (position, turn) = match self.body {
            Some(body) => (body.position, body.turn),
            None => (
                vehicle.position + (turn * hangs).as_dvec3(),
                (turn * hung).normalize(),
            ),
        };
        let axes = Mat3::from_quat(turn);
        Placement {
            position: position - (axes * seat).as_dvec3(),
            axes,
            palettes: [0; 2],
        }
    }
}

impl Body {
    /// One step, with the head's place in the vehicle now at `place`.
    fn step(&mut self, place: DVec3, turn: Quat, moving: Vec3, links: &[Link; 5], seconds: f32) {
        let offset = (self.position - place).as_vec3();
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        for link in links {
            let arm = self.turn * (link.towards * HALF);
            let fixed = turn * (link.towards * REACH);
            let apart = offset + arm - fixed;
            let length = apart.length();
            let along = apart / length.max(1e-6);
            let [least, most] = link.lengths;
            let stretch = length - length.clamp(least, most);
            let rate = along.dot(self.velocity + self.spin.cross(arm) - moving);
            let pull = -along * (link.spring * stretch + link.damping * rate);
            force += pull;
            torque += arm.cross(pull);
        }
        self.velocity += force / MASS * seconds;
        self.spin += torque / INERTIA * seconds;
        self.spin *= (1.0 - SPIN_DAMPING * seconds).max(0.0);
        self.position += (self.velocity * seconds).as_dvec3();
        self.turn = (Quat::from_scaled_axis(self.spin * seconds) * self.turn).normalize();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Step, test};
    use super::*;

    /// A shipped cab camera's values.
    const SWAY: Sway = Sway {
        spring: [0.1, 0.12, 0.06],
        damping: [0.018, 0.015, 0.01],
    };
    const FRAME: f32 = 1.0 / 60.0;
    const SEAT: Vec3 = Vec3::new(-0.6, 2.7, 8.0);

    /// How far the head is from its place after driving for `seconds` as `at` says where the
    /// vehicle is.
    fn drive(head: &mut Head, from: f32, seconds: f32, at: impl Fn(f32) -> DVec3) -> Vec3 {
        drive_hung(head, &Mat4::IDENTITY, from, seconds, at)
    }

    fn drive_hung(
        head: &mut Head,
        hung: &Mat4,
        from: f32,
        seconds: f32,
        at: impl Fn(f32) -> DVec3,
    ) -> Vec3 {
        let mut offset = Vec3::ZERO;
        for frame in 0..=(seconds / FRAME).round() as u32 {
            let vehicle = Placement {
                position: at(from + frame as f32 * FRAME),
                axes: Mat3::IDENTITY,
                palettes: [0; 2],
            };
            let clock = f64::from(from + frame as f32 * FRAME);
            let seen = head.ride(&vehicle, SEAT, hung, &SWAY, clock);
            offset = (seen.position + (seen.axes * SEAT).as_dvec3()
                - vehicle.position
                - SEAT.as_dvec3())
            .as_vec3();
        }
        offset
    }

    #[test]
    fn a_steady_speed_leaves_the_head_still() {
        let mut head = Head::default();
        let at = |t: f32| DVec3::new(0.0, 0.0, f64::from(40.0 * t));
        let offset = drive(&mut head, 0.0, 10.0, at);
        assert!(offset.length() < 2e-3, "{offset}");
    }

    #[test]
    fn frames_between_the_physics_steps_leave_the_head_still() {
        // 144 frames a second over 60 steps: most frames find the vehicle where it was.
        let mut head = Head::default();
        for frame in 0..1440_u32 {
            let step = f64::from(frame * 60 / 144) / 60.0;
            let vehicle = Placement {
                position: DVec3::Z * (40.0 * step),
                axes: Mat3::IDENTITY,
                palettes: [0; 2],
            };
            let seen = head.ride(&vehicle, SEAT, &Mat4::IDENTITY, &SWAY, step);
            let offset = (seen.position - vehicle.position).length();
            assert!(offset < 2e-3, "{frame}: {offset}");
        }
    }

    #[test]
    fn a_view_come_back_to_is_drawn_where_the_vehicle_is_now() {
        let at = |z| Placement {
            position: DVec3::Z * z,
            axes: Mat3::IDENTITY,
            palettes: [0; 2],
        };
        let vehicle = |z| Vehicle {
            step: Some(Step {
                was: at(z),
                now: at(z),
                share: 0.5,
            }),
            ..test::vehicle(z, Mat3::IDENTITY)
        };
        let mut head = Head::default();
        head.ride_vehicle(&vehicle(0.0), SEAT, &SWAY, 0.0);
        let seen = head.ride_vehicle(&vehicle(600.0), SEAT, &SWAY, 20.0);
        assert!((seen.position.z - 600.0).abs() < 1e-3, "{}", seen.position);
    }

    #[test]
    fn braking_throws_the_head_forwards() {
        let mut head = Head::default();
        // 1 m/s² of braking from 30 m/s.
        let at = |t: f32| DVec3::new(0.0, 0.0, f64::from(30.0 * t - 0.5 * t * t));
        let offset = drive(&mut head, 0.0, 6.0, at);
        // m·a over the forward stiffness, two links of 0.06 and the pull of the side pair.
        let expected = MASS / (2.0 * 0.06 + 0.1);
        assert!((offset.z - expected).abs() < 0.3 * expected, "{offset}");
    }

    #[test]
    fn a_curve_throws_the_head_outwards_and_it_swings_back() {
        let mut head = Head::default();
        // Sideways at 1 m/s² for two seconds, then steadily.
        let at = |t: f32| {
            let x = if t < 2.0 {
                0.5 * t * t
            } else {
                2.0 + 2.0 * (t - 2.0)
            };
            DVec3::new(f64::from(x), 0.0, 0.0)
        };
        assert!(drive(&mut head, 0.0, 2.0, at).x < -0.005);
        let settled = drive(&mut head, 2.0 + FRAME, 6.0, at);
        assert!(settled.length() < 2e-3, "{settled}");
    }

    #[test]
    fn a_vehicle_put_elsewhere_takes_the_head_with_it() {
        let mut head = Head::default();
        drive(&mut head, 0.0, 1.0, |_| DVec3::ZERO);
        let offset = drive(&mut head, 1.0 + FRAME, 1.0, |_| DVec3::new(500.0, 0.0, 0.0));
        assert!(offset.length() < 1e-3, "{offset}");
    }

    #[test]
    fn a_seat_that_goes_up_lifts_the_head_gently() {
        let raised = Mat4::from_translation(Vec3::new(0.0, 0.14, 0.01));
        let at = |t: f32| DVec3::new(0.0, 0.0, f64::from(40.0 * t));
        let mut head = Head::default();
        drive(&mut head, 0.0, 1.0, at);
        let began = 1.0 + FRAME;
        let soon = drive_hung(&mut head, &raised, began, 2.0 * FRAME, at);
        assert!((0.0..0.07).contains(&soon.y), "{soon}");
        let mut highest = 0.0_f32;
        for part in 0..20 {
            let from = began + 3.0 * FRAME + part as f32 * 13.0 * FRAME;
            let offset = drive_hung(&mut head, &raised, from, 12.0 * FRAME, at);
            highest = highest.max(offset.y);
        }
        let end = began + 263.0 * FRAME;
        let settled = drive_hung(&mut head, &raised, end, 1.0, at);
        // Less than twice as far: sprung from rest, not thrown.
        assert!(highest < 0.28, "{highest}");
        assert!(
            settled.abs_diff_eq(Vec3::new(0.0, 0.14, 0.01), 2e-3),
            "{settled}"
        );
    }

    #[test]
    fn the_head_starts_where_the_seat_already_is() {
        let hung =
            Mat4::from_rotation_translation(Quat::from_rotation_y(0.2), Vec3::new(0.0, 0.14, 0.01));
        let moved = hung.transform_point3(SEAT) - SEAT;
        let at = |t: f32| DVec3::new(0.0, 0.0, f64::from(40.0 * t));
        let mut head = Head::default();
        // From the first sight of it on, through the making of the body and after.
        for frame in 0..30 {
            let offset = drive_hung(&mut head, &hung, frame as f32 * FRAME, 0.0, at);
            assert!(offset.abs_diff_eq(moved, 2e-3), "{frame}: {offset}");
        }
    }

    #[test]
    fn no_springs_no_sway() {
        let vehicle = Placement {
            position: DVec3::ONE,
            axes: Mat3::IDENTITY,
            palettes: [0; 2],
        };
        let mut head = Head::default();
        for frame in 0..3 {
            let seen = head.ride(
                &vehicle,
                SEAT,
                &Mat4::IDENTITY,
                &Sway::default(),
                f64::from(frame),
            );
            assert_eq!(seen.position, vehicle.position);
        }
    }
}
