//! The game's player cameras (tsc-spec/specs/camera-input.md). Input is queued on the `Rig`
//! and acted on at the next `update`, which knows where the train is.

mod external;
mod free;
mod head_out;
mod outside;
mod seat;

use std::f32::consts::FRAC_PI_2;

use glam::{DVec3, Vec3};
use render::{Camera, Placement};
use world::{CabCamera, HeadOutCamera};

use external::{End, External};
use free::Free;
use head_out::HeadOut;
use outside::{Coupling, Trackside, Yard};
use seat::Seat;

/// The game's base horizontal field of view, 75 degrees in radians (spec: camera-input, lens
/// zoom). The lens factor scales it.
pub const BASE_FOV: f32 = 75.0 * std::f32::consts::PI / 180.0;

/// Radians of mouse look for each mouse unit, without and with Shift.
const LOOK: [f32; 2] = [0.004, 0.016];
/// Radians of pitch the cameras that turn round something stop at.
const PITCH_LIMIT: f32 = 1.31;
/// Looking straight down, kept off the pole so that the picture has an up.
const DOWN: f32 = -(FRAC_PI_2 - 0.001);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Cab,
    /// Outside, on the front of the train.
    Front,
    HeadOut,
    /// Outside, on the rear of the train.
    Rear,
    Trackside,
    Passenger,
    Coupling,
    Yard,
    Free,
}

impl View {
    pub const ALL: [(Self, &str); 9] = [
        (Self::Cab, "cab"),
        (Self::Front, "front"),
        (Self::HeadOut, "headout"),
        (Self::Rear, "rear"),
        (Self::Trackside, "trackside"),
        (Self::Passenger, "passenger"),
        (Self::Coupling, "coupling"),
        (Self::Yard, "yard"),
        (Self::Free, "free"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(view, _)| *view == self)
            .map_or("", |(_, name)| name)
    }
}

/// A vehicle of the train, front to back, as the cameras see it.
#[derive(Debug, Clone, Copy)]
pub struct Vehicle {
    pub place: Placement,
    /// Metres up from the origin to the middle of the collision box.
    pub centre: f32,
    /// The collision box, metres.
    pub width: f32,
    pub length: f32,
    /// The front and the back end, each as metres along the vehicle from its origin and metres up
    /// (`FrontPivotX/Y`, `BackPivotX/Y`): where the coupling camera looks.
    pub ends: [[f32; 2]; 2],
    pub cab: Option<CabCamera>,
    pub passenger: Option<CabCamera>,
    pub head_out: Option<HeadOutCamera>,
}

/// The train and the land round it.
pub struct Scene<'a> {
    pub vehicles: &'a [Vehicle],
    /// The player's vehicle.
    pub driver: usize,
    /// Metres per second, positive towards the front.
    pub speed: f32,
    /// The terrain height at a place.
    pub ground: &'a dyn Fn(DVec3) -> Option<f64>,
    /// The point of the track, and its direction, this many metres beyond the front (`true`)
    /// or behind the rear of the train.
    pub track: &'a dyn Fn(bool, f32) -> Option<(DVec3, Vec3)>,
    /// Whether nothing is in the way from the first place to the second.
    pub sees: &'a dyn Fn(DVec3, DVec3) -> bool,
}

/// Which camera keys are held.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Held {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// Shift.
    pub fast: bool,
    /// Control.
    pub ctrl: bool,
}

impl Held {
    /// 1, -1 or 0 as the keys say.
    fn axis(plus: bool, minus: bool) -> f32 {
        f32::from(i8::from(plus) - i8::from(minus))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy)]
enum Input {
    Select(View),
    Press { arrow: Arrow, ctrl: bool },
    Release(Arrow),
}

/// The lens the mouse wheel zooms: 0 is all the way out, 1 all the way in.
#[derive(Debug, Clone, Copy, Default)]
struct Lens {
    wanted: f32,
    shown: f32,
}

impl Lens {
    fn turn(&mut self, by: f32) {
        self.wanted = (self.wanted + by).clamp(0.0, 1.0);
    }

    /// Moves what is shown towards what is wanted, `rate` a second.
    fn advance(&mut self, seconds: f32, rate: f32) {
        let step = rate * seconds;
        self.shown += (self.wanted - self.shown).clamp(-step, step);
    }

    /// The share of the field of view from `max` when out to `min` when in. It also scales
    /// mouse look.
    fn scale(&self, [min, max]: [f32; 2]) -> f32 {
        (1.0 - self.shown).powi(2) * (max - min) + min
    }

    /// The range of the cameras that have no blueprint for one.
    const OUTSIDE: [f32; 2] = [0.1, 1.0];
}

/// `shown` moved towards `target` with this half-life, seconds.
fn smooth(shown: f32, target: f32, seconds: f32, half_life: f32) -> f32 {
    target - (target - shown) * 0.5_f32.powf(seconds / half_life)
}

/// The direction `yaw` to the right and `pitch` up from +Z.
fn direction(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    )
}

/// The yaw and pitch of a direction.
fn angles(direction: Vec3) -> (f32, f32) {
    let length = direction.length().max(1e-6);
    (
        direction.x.atan2(direction.z),
        (direction.y / length).clamp(-1.0, 1.0).asin(),
    )
}

/// A camera fixed to a vehicle at `offset`, turned from the direction `ahead` (vehicle axes)
/// by `right` and `down` radians.
fn mounted(
    vehicle: &Vehicle,
    offset: [f32; 3],
    ahead: [f32; 3],
    right: f32,
    down: f32,
    fov: f32,
) -> Camera {
    let (yaw, pitch) = angles(Vec3::from(ahead));
    let local = direction(yaw + right, (pitch - down).clamp(DOWN, -DOWN));
    let (yaw, pitch) = angles(vehicle.place.axes * local);
    Camera {
        position: vehicle.place.position + (vehicle.place.axes * Vec3::from(offset)).as_dvec3(),
        yaw,
        pitch,
        fov,
    }
}

/// Every camera, and which one is in use.
pub struct Rig {
    view: View,
    queue: Vec<Input>,
    /// What was shown last.
    last: Camera,
    external: External,
    cab: Seat,
    passenger: Seat,
    head_out: HeadOut,
    trackside: Trackside,
    coupling: Coupling,
    yard: Yard,
    free: Free,
}

impl Rig {
    /// The free camera at `camera`.
    pub fn new(camera: Camera) -> Self {
        let mut free = Free::default();
        free.place(&camera);
        Self {
            view: View::Free,
            queue: Vec::new(),
            last: camera,
            external: External::default(),
            cab: Seat::default(),
            passenger: Seat::default(),
            head_out: HeadOut::default(),
            trackside: Trackside::default(),
            coupling: Coupling::default(),
            yard: Yard::default(),
            free,
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// Asks for a camera. One the train has nothing for is passed over.
    pub fn select(&mut self, view: View) {
        self.queue.push(Input::Select(view));
    }

    pub fn press(&mut self, arrow: Arrow, ctrl: bool) {
        self.queue.push(Input::Press { arrow, ctrl });
    }

    pub fn release(&mut self, arrow: Arrow) {
        self.queue.push(Input::Release(arrow));
    }

    /// The vehicle whose inside is drawn in place of its outside: the cab's or the passenger
    /// view's, and whether it is the cab.
    pub fn inside(&self, driver: usize) -> Option<(usize, bool)> {
        match self.view {
            View::Cab => Some((driver, true)),
            View::Passenger => Some((self.passenger.vehicle, false)),
            _ => None,
        }
    }

    /// The mouse moved with the look button held, in mouse units.
    pub fn look(&mut self, x: f32, y: f32, fast: bool) {
        let speed = LOOK[usize::from(fast)];
        let (x, y) = (x * speed, y * speed);
        match self.view {
            View::Cab => self.cab.look(x, y),
            View::Passenger => self.passenger.look(x, y),
            View::HeadOut => self.head_out.look(x, y),
            View::Front | View::Rear => self.external.look(x, y),
            // Shift does not speed up the free camera's head.
            View::Free => self.free.look(x * LOOK[0] / speed, y * LOOK[0] / speed),
            View::Trackside | View::Coupling | View::Yard => {}
        }
    }

    /// The mouse wheel turned, 120 units a notch; positive zooms in.
    pub fn wheel(&mut self, units: f32) {
        let by = units * 0.001;
        match self.view {
            View::Cab => self.cab.lens.turn(by),
            View::Passenger => self.passenger.lens.turn(by),
            View::HeadOut => self.head_out.lens.turn(by),
            View::Front | View::Rear => self.external.lens.turn(by),
            View::Trackside => self.trackside.lens.turn(by),
            View::Free => self.free.lens.turn(by),
            View::Coupling | View::Yard => {}
        }
    }

    /// Puts the free camera at `camera` and uses it.
    pub fn fly_from(&mut self, camera: Camera) {
        self.free.place(&camera);
        self.last = camera;
        self.view = View::Free;
    }

    /// Where the camera is after `seconds`. Without a `scene` there is only the free camera.
    pub fn update(&mut self, seconds: f32, held: Held, scene: Option<&Scene>) -> Camera {
        let scene = scene.filter(|scene| !scene.vehicles.is_empty());
        for input in std::mem::take(&mut self.queue) {
            match input {
                Input::Select(view) => self.switch(view, scene),
                Input::Press { arrow, ctrl } => self.pressed(arrow, ctrl, scene),
                Input::Release(arrow) => self.released(arrow),
            }
        }
        let shown = scene.and_then(|scene| match self.view {
            View::Cab => self.cab.update(seconds, held, scene, |v| v.cab),
            View::Passenger => self.passenger.update(seconds, held, scene, |v| v.passenger),
            View::HeadOut => self.head_out.update(seconds, scene),
            View::Front | View::Rear => self.external.update(seconds, held, scene),
            View::Trackside => self.trackside.update(seconds, scene),
            View::Coupling => self.coupling.update(seconds, held, scene),
            View::Yard => self.yard.update(seconds, held, scene),
            View::Free => None,
        });
        let camera = match shown {
            Some(camera) => camera,
            // The free camera, or one whose vehicle cannot be placed just now.
            None if self.view == View::Free => self.free.update(seconds, held, scene),
            None => self.last,
        };
        self.last = camera;
        camera
    }

    fn switch(&mut self, view: View, scene: Option<&Scene>) {
        if view == View::Free {
            if self.view != View::Free {
                let last = self.last;
                self.fly_from(last);
            }
            return;
        }
        let Some(scene) = scene else { return };
        let driver = scene.vehicles.get(scene.driver);
        match view {
            View::Cab if driver.is_some_and(|v| v.cab.is_some()) => {}
            View::Passenger => {
                let Some(first) = scene.vehicles.iter().position(|v| v.passenger.is_some()) else {
                    return;
                };
                self.passenger.sit(first);
            }
            View::HeadOut => {
                let Some(camera) = driver.and_then(|v| v.head_out) else {
                    return;
                };
                if self.view != View::HeadOut {
                    self.head_out.start(&camera);
                }
            }
            View::Front => self.external.aim(End::Front, scene.vehicles.len()),
            View::Rear => self.external.aim(End::Rear, scene.vehicles.len()),
            View::Trackside => self.trackside.start(),
            View::Coupling => self.coupling = Coupling::default(),
            View::Yard => self.yard = Yard::default(),
            View::Cab | View::Free => return,
        }
        if view == View::Cab {
            self.cab.vehicle = scene.driver;
        }
        self.view = view;
    }

    fn pressed(&mut self, arrow: Arrow, ctrl: bool, scene: Option<&Scene>) {
        let Some(scene) = scene else { return };
        let step = match arrow {
            Arrow::Left => -1,
            Arrow::Right => 1,
            Arrow::Up | Arrow::Down => 0,
        };
        match self.view {
            View::Cab if step != 0 => self.cab.change_viewpoint(scene, |v| v.cab),
            View::Passenger if step != 0 && ctrl => self.passenger.walk(step, scene),
            View::Passenger if step != 0 => {
                self.passenger.change_viewpoint(scene, |v| v.passenger);
            }
            View::HeadOut => self.head_out.pressed(arrow),
            View::Front | View::Rear if step != 0 && ctrl => {
                self.external.step_target(step, scene.vehicles.len());
            }
            View::Coupling => self.coupling.pressed(arrow, ctrl, scene.vehicles.len()),
            _ => {}
        }
    }

    fn released(&mut self, arrow: Arrow) {
        if matches!(arrow, Arrow::Up | Arrow::Down) {
            self.external.stop_zoom();
            self.coupling.stop_zoom();
        }
    }
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;
    use glam::Mat3;

    pub fn vehicle(z: f64, axes: Mat3) -> Vehicle {
        Vehicle {
            place: Placement {
                position: DVec3::new(0.0, 0.0, z),
                axes,
            },
            centre: 2.0,
            width: 2.8,
            length: 20.0,
            ends: [[10.0, 0.0], [-10.0, 0.0]],
            cab: None,
            passenger: None,
            head_out: None,
        }
    }

    pub fn flat(_: DVec3) -> Option<f64> {
        Some(0.0)
    }

    pub fn straight(front: bool, beyond: f32) -> Option<(DVec3, Vec3)> {
        let z = if front { beyond } else { -beyond };
        Some((DVec3::new(0.0, 0.0, f64::from(z)), Vec3::Z))
    }

    pub fn scene(vehicles: &[Vehicle]) -> Scene<'_> {
        Scene {
            vehicles,
            driver: 0,
            speed: 0.0,
            ground: &flat,
            track: &straight,
            sees: &|_, _| true,
        }
    }

    fn start() -> Rig {
        Rig::new(Camera {
            position: DVec3::new(1.0, 5.0, 2.0),
            yaw: 0.3,
            pitch: -0.1,
            fov: BASE_FOV,
        })
    }

    #[test]
    fn a_camera_the_train_lacks_is_passed_over() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start();
        for view in [View::Cab, View::HeadOut, View::Passenger] {
            rig.select(view);
            rig.update(0.0, Held::default(), Some(&scene(&train)));
            assert_eq!(rig.view(), View::Free, "{view:?}");
        }
        rig.select(View::Rear);
        rig.update(0.0, Held::default(), Some(&scene(&train)));
        assert_eq!(rig.view(), View::Rear);
    }

    #[test]
    fn the_free_camera_starts_where_the_last_one_was() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start();
        rig.select(View::Front);
        let outside = rig.update(0.0, Held::default(), Some(&scene(&train)));
        rig.select(View::Free);
        let free = rig.update(0.0, Held::default(), Some(&scene(&train)));
        assert!(free.position.distance(outside.position) < 1e-4);
        assert!(free.forward().dot(outside.forward()) > 0.9999);
    }
}
