//! The cameras that do not turn: trackside, coupling and yard.

use glam::{DVec3, Vec3};
use render::Camera;

use super::{Arrow, BASE_FOV, DOWN, Held, Lens, Scene, angles};

/// `TrackSideCamera001`, metres.
const STEP_AHEAD: f32 = 200.0;
const NEAR: f32 = 7.0;
const FAR: f32 = 15.0;
const UNDER: f32 = 5.0;
const OVER: f32 = 10.0;
// The game's ray ends at the rail itself (`cTrackSideCameraUpdate::CanSeePoint`); this stands in
// for it, metres up, as our ray would hit the ground under the rail.
const LOOKED_AT: f64 = 0.5;

/// A camera at `position` looking at `target`.
fn aimed(position: DVec3, target: DVec3, fov: f32) -> Camera {
    let (yaw, pitch) = angles((target - position).as_vec3());
    Camera {
        position,
        yaw,
        pitch,
        roll: 0.0,
        fov,
    }
}

/// `position`, raised to `clear` metres over the terrain if it is lower.
fn above_ground(mut position: DVec3, clear: f64, scene: &Scene) -> DVec3 {
    if let Some(ground) = (scene.ground)(position) {
        position.y = position.y.max(ground + clear);
    }
    position
}

/// Whether enough of the line can be seen from `at`: three of five places, from the leading
/// end of the train to twice `STEP_AHEAD` beyond it.
fn watches(at: DVec3, front: bool, scene: &Scene) -> bool {
    let seen = (0..5)
        .filter_map(|step| (scene.track)(front, step as f32 * STEP_AHEAD / 2.0))
        // Just over the rails, which would otherwise hide their own place.
        .filter(|(point, _)| (scene.sees)(at, *point + DVec3::Y * LOOKED_AT))
        .count();
    seen >= 3
}

/// A camera beside the line ahead of the train, which watches it come and go.
#[derive(Debug, Clone, Default)]
pub struct Trackside {
    pub lens: Lens,
    position: Option<DVec3>,
    /// Metres to the train last time.
    distance: f32,
    receding: bool,
    /// For the choice of shot.
    random: u32,
}

impl Trackside {
    pub fn start(&mut self) {
        self.position = None;
    }

    /// The next number in [0, 1).
    fn random(&mut self) -> f32 {
        // Any odd-looking seed will do: xorshift only must not start at 0.
        let mut x = self.random.max(1).wrapping_add(0x9e37_79b9);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        (x >> 8) as f32 / (1 << 24) as f32
    }

    /// Where to stand for a shot of a train whose front end (or rear) leads.
    fn shot(&mut self, front: bool, scene: &Scene) -> Option<DVec3> {
        let (point, along) = (scene.track)(front, STEP_AHEAD)?;
        // The one number picks both the shot and the side, as in the original.
        let u = self.random();
        let side = if u < 0.5 { -1.0 } else { 1.0 };
        let across = Vec3::new(-along.z, 0.0, along.x).normalize_or(Vec3::X) * side;
        let beside = |metres: f32| {
            let at = point + (across * metres).as_dvec3();
            let ground = (scene.ground)(at).unwrap_or(at.y);
            DVec3::new(at.x, ground + 1.0, at.z)
        };
        let over = point + DVec3::Y * f64::from(OVER);
        Some(match u {
            _ if u < 0.85 => {
                let at = beside(if u < 0.575 { FAR } else { NEAR });
                // Beside the line is no good if the line cannot be seen from there.
                if watches(at, front, scene) { at } else { over }
            }
            _ if u < 0.975 => over,
            _ => point + DVec3::Y * f64::from(UNDER),
        })
    }

    pub fn update(&mut self, seconds: f32, scene: &Scene) -> Option<Camera> {
        let front = scene.speed >= -0.01;
        let lead = if front {
            scene.vehicles.first()?
        } else {
            scene.vehicles.last()?
        };
        let place = lead.place.position;
        if let Some(position) = self.position {
            let distance = position.distance(place) as f32;
            self.receding |= distance > self.distance + 0.1;
            self.distance = distance;
            if self.receding && distance >= STEP_AHEAD {
                self.position = None;
            }
        }
        let position = match self.position {
            Some(position) => position,
            None => {
                let position = self.shot(front, scene)?;
                self.position = Some(position);
                self.distance = position.distance(place) as f32;
                self.receding = false;
                position
            }
        };
        self.lens.advance(seconds, 0.5);
        let fov = BASE_FOV * self.lens.scale(Lens::OUTSIDE);
        let target = place + DVec3::Y * f64::from(lead.centre);
        Some(aimed(position, target, fov))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Top,
    Right,
}

/// A camera close to where two vehicles couple.
#[derive(Debug, Clone)]
pub struct Coupling {
    /// The vehicle looked at, counted from the front of the train.
    vehicle: usize,
    /// Which of its ends: the one towards the front of the train, or the other.
    front: bool,
    side: Side,
    /// Metres above, seen from the top.
    height: f32,
    zoom_speed: f32,
}

impl Default for Coupling {
    fn default() -> Self {
        Self {
            vehicle: 0,
            front: true,
            side: Side::Top,
            height: 10.0,
            zoom_speed: 7.0,
        }
    }
}

/// `DistanceSide`, `NearDistanceTop` and `FarDistanceTop` of `CouplingCamera001`.
const SIDE: f32 = 2.0;
const HEIGHT: [f32; 2] = [5.0, 25.0];
impl Coupling {
    pub fn pressed(&mut self, arrow: Arrow, ctrl: bool, scene: &Scene) {
        if ctrl {
            let last = scene.vehicles.len().saturating_sub(1);
            self.vehicle = self.vehicle.min(last);
            match arrow {
                // Left and Right jump to the ends of the train.
                Arrow::Left => (self.vehicle, self.front) = (0, true),
                Arrow::Right => (self.vehicle, self.front) = (last, false),
                // Up and Down go a vehicle towards the front or rear as the player's vehicle
                // faces, keeping the end looked at.
                Arrow::Up | Arrow::Down => {
                    let turned = turned(scene, scene.driver);
                    if (arrow == Arrow::Up) != turned {
                        match self.vehicle.checked_sub(1) {
                            Some(vehicle) => self.vehicle = vehicle,
                            // As in the game: no way back to the front end by this key when
                            // the player's vehicle faces the front.
                            None => self.front |= turned,
                        }
                    } else if self.vehicle < last {
                        self.vehicle += 1;
                    } else {
                        self.front = false;
                    }
                }
            }
            return;
        }
        match arrow {
            Arrow::Left => self.side = Side::Left,
            Arrow::Right => self.side = Side::Right,
            Arrow::Up => self.side = Side::Top,
            Arrow::Down => {}
        }
    }

    pub fn stop_zoom(&mut self) {
        self.zoom_speed = 7.0;
    }

    pub fn update(&mut self, seconds: f32, held: Held, scene: &Scene) -> Option<Camera> {
        if self.side == Side::Top && !held.ctrl && (held.up || held.down) {
            let k = if held.fast { 4.0 } else { 1.0 };
            let step = k * self.zoom_speed * seconds * Held::axis(held.down, held.up);
            self.height = (self.height + step).clamp(HEIGHT[0], HEIGHT[1]);
            self.zoom_speed = (self.zoom_speed + 7.5 * seconds).min(25.0);
        }
        let (point, forward) = coupling(scene, self.vehicle, self.front)?;
        let right = Vec3::new(forward.z, 0.0, -forward.x);
        let (position, yaw, pitch) = match self.side {
            Side::Top => (
                point + DVec3::Y * f64::from(self.height),
                angles(forward).0,
                DOWN,
            ),
            Side::Left => (point - (right * SIDE).as_dvec3(), angles(right).0, 0.0),
            Side::Right => (point + (right * SIDE).as_dvec3(), angles(-right).0, 0.0),
        };
        Some(Camera {
            position: above_ground(position, 1.0, scene),
            yaw,
            pitch,
            roll: 0.0,
            fov: BASE_FOV,
        })
    }
}

/// Which way along its own length a vehicle's front of the train is.
fn towards_front(scene: &Scene, index: usize) -> Option<Vec3> {
    let vehicle = scene.vehicles.get(index)?;
    let place = |index: usize| {
        scene
            .vehicles
            .get(index)
            .map_or(vehicle.place.position, |v| v.place.position)
    };
    let to_front = (place(index.saturating_sub(1)) - place(index + 1)).as_vec3();
    let along = vehicle.place.axes.z_axis;
    Some(if along.dot(to_front) < 0.0 {
        -along
    } else {
        along
    })
}

/// Whether a vehicle stands in the train with its front towards the rear.
pub(super) fn turned(scene: &Scene, index: usize) -> bool {
    towards_front(scene, index).is_some_and(|forward| {
        let along = scene.vehicles[index].place.axes.z_axis;
        along.dot(forward) < 0.0
    })
}

/// The place of one end of a vehicle, and the direction to the front of the train there.
fn coupling(scene: &Scene, index: usize, front: bool) -> Option<(DVec3, Vec3)> {
    let index = index.min(scene.vehicles.len().checked_sub(1)?);
    let vehicle = scene.vehicles.get(index)?;
    let along = vehicle.place.axes.z_axis;
    let forward = towards_front(scene, index)?;
    // Of the vehicle's own ends the front one is on `along`.
    let own_front = front != turned(scene, index);
    let [x, y] = vehicle.ends[if own_front { 0 } else { 1 }];
    let point = vehicle.place.position + (along * x).as_dvec3() + DVec3::Y * f64::from(y.max(0.0));
    Some((
        point,
        Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z),
    ))
}

/// A camera straight above the player's vehicle, north up.
#[derive(Debug, Clone)]
pub struct Yard {
    altitude: f32,
}

impl Default for Yard {
    fn default() -> Self {
        Self { altitude: 300.0 }
    }
}

impl Yard {
    pub fn update(&mut self, seconds: f32, held: Held, scene: &Scene) -> Option<Camera> {
        let speed = if held.fast { 200.0 } else { 25.0 };
        self.altitude =
            (self.altitude + Held::axis(held.down, held.up) * speed * seconds).clamp(100.0, 500.0);
        let vehicle = scene.vehicles.get(scene.driver)?;
        let position = vehicle.place.position + DVec3::Y * f64::from(self.altitude);
        Some(Camera {
            position: above_ground(position, 5.0, scene),
            yaw: 0.0,
            pitch: DOWN,
            roll: 0.0,
            fov: BASE_FOV,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::test::{scene, vehicle};
    use glam::Mat3;

    #[test]
    fn a_trackside_shot_lasts_until_the_train_has_gone() {
        let mut camera = Trackside::default();
        let run = |camera: &mut Trackside, z| {
            let train = [vehicle(z, Mat3::IDENTITY)];
            camera.update(0.1, &scene(&train)).unwrap().position
        };
        let first = run(&mut camera, 0.0);
        assert!((first.z - 200.0).abs() < 1e-6 && first.x.abs() <= 15.0);
        let chosen = camera.random;
        // Coming, passing and going, but not yet far enough.
        for z in [100.0, 199.0, 250.0, 390.0] {
            assert_eq!(run(&mut camera, z), first, "{z}");
        }
        assert_eq!(camera.random, chosen);
        run(&mut camera, 420.0);
        assert_ne!(camera.random, chosen, "a new shot");
    }

    #[test]
    fn a_blocked_side_shot_goes_over_the_track() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut scene = scene(&train);
        let shots = |scene: &Scene| {
            let mut camera = Trackside::default();
            (0..200)
                .filter_map(|_| camera.shot(true, scene))
                .map(|at| at.x)
                .collect::<Vec<_>>()
        };
        // One number picks side and shot, so only one side is near.
        let open = shots(&scene);
        for x in [-15.0, -7.0, 0.0, 15.0] {
            assert!(open.iter().any(|at| (at - x).abs() < 1e-4), "{x}");
        }
        assert!(open.iter().all(|at| (at - 7.0).abs() > 1.0));
        scene.sees = &|_, _| false;
        assert!(shots(&scene).iter().all(|at| at.abs() < 1e-4));
    }

    #[test]
    fn couplings_are_counted_from_the_front_however_vehicles_are_turned() {
        let turned = Mat3::from_rotation_y(std::f32::consts::PI);
        let train = [vehicle(0.0, turned), vehicle(-20.0, Mat3::IDENTITY)];
        let scene = scene(&train);
        for (vehicle, front, z) in [(0, true, 10.0), (1, true, -10.0), (1, false, -30.0)] {
            let (point, forward) = coupling(&scene, vehicle, front).unwrap();
            assert!((point.z - z).abs() < 1e-4, "{vehicle} {front}: {point}");
            assert!(forward.z > 0.99, "{forward}");
        }
    }

    #[test]
    fn the_coupling_point_comes_from_the_pivots() {
        let mut one = vehicle(0.0, Mat3::IDENTITY);
        one.ends = [[11.0, 0.9], [-9.0, -0.3]];
        let train = [one];
        let scene = scene(&train);
        let (front, _) = coupling(&scene, 0, true).unwrap();
        assert!((front.z - 11.0).abs() < 1e-5 && (front.y - 0.9).abs() < 1e-5);
        // A negative height is floored at 0.
        let (rear, _) = coupling(&scene, 0, false).unwrap();
        assert!((rear.z + 9.0).abs() < 1e-5 && rear.y == 0.0);
    }

    #[test]
    fn control_arrows_move_along_the_train() {
        let train = [0.0, -20.0, -40.0].map(|z| vehicle(z, Mat3::IDENTITY));
        let scene = scene(&train);
        let mut camera = Coupling::default();
        let mut press = |arrow| {
            camera.pressed(arrow, true, &scene);
            (camera.vehicle, camera.front)
        };
        assert_eq!(press(Arrow::Right), (2, false));
        assert_eq!(press(Arrow::Up), (1, false));
        assert_eq!(press(Arrow::Up), (0, false));
        // The front end is only reached again by Left.
        assert_eq!(press(Arrow::Up), (0, false));
        assert_eq!(press(Arrow::Left), (0, true));
        assert_eq!(press(Arrow::Down), (1, true));
        assert_eq!(press(Arrow::Down), (2, true));
        assert_eq!(press(Arrow::Down), (2, false));
    }

    #[test]
    fn a_turned_driver_turns_up_and_down_round() {
        let turned = Mat3::from_rotation_y(std::f32::consts::PI);
        let train = [vehicle(0.0, Mat3::IDENTITY), vehicle(-20.0, turned)];
        let mut scene = scene(&train);
        scene.driver = 1;
        let mut camera = Coupling::default();
        let mut press = |arrow| {
            camera.pressed(arrow, true, &scene);
            (camera.vehicle, camera.front)
        };
        assert_eq!(press(Arrow::Up), (1, true));
        assert_eq!(press(Arrow::Up), (1, false));
        assert_eq!(press(Arrow::Down), (0, false));
        assert_eq!(press(Arrow::Down), (0, true));
    }

    #[test]
    fn the_yard_camera_stays_between_its_heights() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let scene = scene(&train);
        let up = Held {
            up: true,
            ..Held::default()
        };
        let mut camera = Yard::default();
        assert_eq!(camera.update(1.0, up, &scene).unwrap().position.y, 275.0);
        assert_eq!(camera.update(100.0, up, &scene).unwrap().position.y, 100.0);
    }
}
