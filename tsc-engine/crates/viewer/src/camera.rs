//! The game's player cameras (tsc-spec/specs/camera-input.md). Input is queued on the `Rig`
//! and acted on at the next `update`, which knows where the train is.

mod cycle;
mod directed;
mod external;
mod free;
mod head;
mod head_out;
mod outside;
mod seat;

use std::f32::consts::FRAC_PI_2;

use glam::{DVec3, Mat3, Mat4, Vec3};
use render::{Camera, Placement};
use saves::Archive;
use world::{CabCamera, HeadOutCamera};

use directed::{Path, Return};
pub use directed::{Stop, Subject};
use external::{End, External};
use free::Free;
use head_out::HeadOut;
use outside::{Coupling, Trackside, Yard, turned};
use seat::Seat;

/// The game's base horizontal field of view, 75 degrees in radians (spec: camera-input, lens
/// zoom). The lens factor scales it.
pub const BASE_FOV: f32 = 75.0 * std::f32::consts::PI / 180.0;

/// The base field of view in radians for the `-SetFOV` angle, on a screen of `size` pixels. As in
/// the game, the angle is for a 4:3 screen and grows with half of what a screen is wider than
/// that, to twice at most. The default does not grow, so `-SetFOV=75` is not the default.
pub fn base_fov(degrees: Option<f32>, size: (u32, u32)) -> f32 {
    let Some(degrees) = degrees else {
        return BASE_FOV;
    };
    let aspect = size.0.max(1) as f32 / size.1.max(1) as f32;
    let wider = (1.0 + (aspect / 1.333 - 1.0) * 0.5).clamp(1.0, 2.0);
    degrees.to_radians() * wider
}

/// Radians of mouse look for each mouse unit, without and with Shift.
const LOOK: [f32; 2] = [0.004, 0.016];
/// Radians of pitch the cameras that turn round something stop at.
const PITCH_LIMIT: f32 = 1.31;
/// Looking straight down, kept off the pole so that the picture has an up.
const DOWN: f32 = -(FRAC_PI_2 - 0.001);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Cab,
    /// Outside, on the front of the train as the player's vehicle faces.
    Front,
    HeadOut,
    /// Outside, on the rear of the train as the player's vehicle faces.
    Rear,
    Trackside,
    Passenger,
    Coupling,
    Yard,
    Free,
    /// One that a scenario has placed. The player cannot choose it.
    Placed,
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

/// Two places of a vehicle a physics step apart, and the share of the way between them.
#[derive(Debug, Clone, Copy)]
pub struct Step {
    pub was: Placement,
    pub now: Placement,
    pub share: f32,
}

/// A vehicle of the train, front to back, as the cameras see it.
#[derive(Debug, Clone)]
pub struct Vehicle {
    pub place: Placement,
    /// The physics steps `place` lies between, if the physics moves the vehicle.
    pub step: Option<Step>,
    /// Metres up from the origin to the middle of the collision box.
    pub centre: f32,
    /// The collision box, metres.
    pub width: f32,
    pub length: f32,
    /// The front and the back end, each as metres along the vehicle from its origin and metres up
    /// (`FrontPivotX/Y`, `BackPivotX/Y`): where the coupling camera looks.
    pub ends: [[f32; 2]; 2],
    /// What its animations did to the node the head hangs on, in the vehicle's axes: nothing for
    /// most vehicles.
    pub body_moved: Mat4,
    /// Of the vehicle whose cab can be looked from.
    pub cab: Option<CabCamera>,
    /// That is the cab at its back.
    pub cab_turned: bool,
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
    /// Seconds of motion behind where the vehicles stand. It does not run with the frames: the
    /// physics moves them in whole steps.
    pub clock: f64,
    /// The terrain height at a place.
    pub ground: &'a dyn Fn(DVec3) -> Option<f64>,
    /// The point of the track, and its direction, this many metres beyond the front (`true`)
    /// or behind the rear of the train.
    pub track: &'a dyn Fn(bool, f32) -> Option<(DVec3, Vec3)>,
    /// Whether nothing is in the way from the first place to the second.
    pub sees: &'a dyn Fn(DVec3, DVec3) -> bool,
}

impl Scene<'_> {
    /// The vehicle with the cab to look from, and whether it is the one at its back.
    fn cab(&self) -> Option<(usize, bool)> {
        let at = self.vehicles.iter().position(|v| v.cab.is_some())?;
        Some((at, self.vehicles[at].cab_turned))
    }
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
    /// The head out camera, on the left side or the right.
    Lean(bool),
    Cycle,
    Press {
        arrow: Arrow,
        ctrl: bool,
    },
    /// Has the outside camera go round something.
    Follow(Subject),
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

/// The yaw and pitch of a viewpoint's direction in its blueprint, as the game reads it
/// (`cCabCameraUpdate::DirectionToYawPitch` 0x1809875F0): the yaw is only worked out when X is not
/// zero and the pitch only when Y is not zero, so `(0, 0, -1)` looks forwards, not back. A
/// direction that is nearly zero looks forwards.
fn blueprint_angles(direction: Vec3) -> (f32, f32) {
    if direction.length_squared() <= 0.01 {
        return (0.0, 0.0);
    }
    let (yaw, pitch) = angles(direction);
    (
        if direction.x == 0.0 { 0.0 } else { yaw },
        if direction.y == 0.0 { 0.0 } else { pitch },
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
    let (yaw, pitch) = blueprint_angles(Vec3::from(ahead));
    let local = direction(yaw + right, (pitch - down).clamp(DOWN, -DOWN));
    let (yaw, pitch) = angles(vehicle.place.axes * local);
    let mut camera = Camera {
        position: vehicle.place.position + (vehicle.place.axes * Vec3::from(offset)).as_dvec3(),
        yaw,
        pitch,
        roll: 0.0,
        fov,
    };
    camera.roll = lean(&camera, vehicle.place.axes, local);
    camera
}

/// The place turned to face the other way (`cCabCameraUpdate::PlaceCamera` 0x180984700).
pub fn half_turn(place: Placement) -> Placement {
    Placement {
        axes: place.axes * Mat3::from_diagonal(Vec3::new(-1.0, 1.0, -1.0)),
        ..place
    }
}

/// How far the picture of `camera` leans, when it looks along `local` in a frame of `axes`.
fn lean(camera: &Camera, axes: Mat3, local: Vec3) -> f32 {
    let (yaw, pitch) = angles(local);
    let own = Camera {
        yaw,
        pitch,
        ..*camera
    };
    let up = axes * own.level_up();
    up.dot(camera.level_right())
        .atan2(up.dot(camera.level_up()))
}

/// Every camera, and which one is in use.
#[derive(Clone)]
pub struct Rig {
    view: View,
    /// The field of view at a lens factor of 1, radians.
    base_fov: f32,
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
    path: Path,
    /// The camera a scenario's view gives way to.
    back: Option<Return>,
    /// Where the free camera is to go and what to look at, at the next `update`.
    jump: Option<DVec3>,
    turn_to: Option<DVec3>,
    /// The cab was asked for, but the player's vehicle has none.
    no_cab: bool,
}

impl Rig {
    /// The free camera at `camera`. `base_fov` is what the lens of every camera scales, radians.
    pub fn new(camera: Camera, base_fov: f32) -> Self {
        let mut free = Free::default();
        free.place(&camera);
        Self {
            view: View::Free,
            base_fov,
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
            path: Path::default(),
            back: None,
            jump: None,
            turn_to: None,
            no_cab: false,
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// Whether the cab was asked for since the last call, of a vehicle that has none.
    pub fn take_no_cab(&mut self) -> bool {
        std::mem::take(&mut self.no_cab)
    }

    /// Saves where the player looks from, or goes there again.
    pub fn keep(&mut self, archive: &mut Archive) {
        let back = self.back.map(|back| back.view);
        let view = back.filter(|_| self.view == View::Placed);
        let mut name = view.unwrap_or(self.view).name().to_owned();
        archive.value("view", &mut name);
        let Camera {
            position,
            yaw,
            pitch,
            ..
        } = &mut self.last;
        let mut at = position.to_array();
        archive.value("position", &mut at);
        *position = at.into();
        archive.value("yaw", yaw);
        archive.value("pitch", pitch);
        if archive.is_reading() {
            self.fly_from(self.last);
            let known = View::ALL.iter().find(|(_, own)| *own == name);
            if let Some(&(view, _)) = known {
                self.select(view);
            }
        }
    }

    pub fn base_fov(&self) -> f32 {
        self.base_fov
    }

    pub fn set_base_fov(&mut self, base_fov: f32) {
        self.last.fov *= base_fov / self.base_fov;
        self.base_fov = base_fov;
    }

    /// Asks for a camera. One the train has nothing for is passed over.
    pub fn select(&mut self, view: View) {
        self.back = None;
        self.queue.push(Input::Select(view));
    }

    /// Leans out of the cab on this side.
    pub fn lean_to(&mut self, left: bool) {
        self.back = None;
        self.queue.push(Input::Lean(left));
    }

    /// The camera in use, for the HUD's buttons.
    pub fn look_of(&self) -> crate::hud::Look {
        crate::hud::Look {
            view: self.view(),
            left: self.head_out.is_left(),
        }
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
            View::Trackside | View::Coupling | View::Yard | View::Placed => {}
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
            View::Coupling | View::Yard | View::Placed => {}
        }
    }

    /// Puts the free camera at `camera` and uses it.
    pub fn fly_from(&mut self, camera: Camera) {
        self.free.place(&camera);
        self.last = camera;
        self.view = View::Free;
    }

    /// As [`update`](Self::update), but what was asked of the cameras waits while it leads to the
    /// passenger view of a vehicle that is not `ready`. Also returns that vehicle.
    pub fn update_when(
        &mut self,
        seconds: f32,
        held: Held,
        scene: &Scene,
        ready: impl Fn(usize) -> bool,
    ) -> (Camera, Option<usize>) {
        if self.queue.is_empty() {
            return (self.update(seconds, held, Some(scene)), None);
        }
        let mut next = self.clone();
        let camera = next.update(seconds, held, Some(scene));
        let vehicle = next.passenger.vehicle;
        if next.view != View::Passenger || ready(vehicle) {
            *self = next;
            return (camera, None);
        }
        let waiting = std::mem::take(&mut self.queue);
        let camera = self.update(seconds, held, Some(scene));
        self.queue = waiting;
        (camera, Some(vehicle))
    }

    /// Where the camera is after `seconds`. Without a `scene` there is only the free camera.
    pub fn update(&mut self, seconds: f32, held: Held, scene: Option<&Scene>) -> Camera {
        let scene = scene.filter(|scene| !scene.vehicles.is_empty());
        self.go_back(seconds);
        for input in std::mem::take(&mut self.queue) {
            match input {
                Input::Select(view) => self.switch(view, scene),
                Input::Lean(left) => self.lean(left, scene),
                Input::Cycle => self.next_camera(scene),
                Input::Press { arrow, ctrl } => self.pressed(arrow, ctrl, scene),
                Input::Release(arrow) => self.released(arrow),
                Input::Follow(subject) => {
                    let vehicles = scene.map_or(0, |scene| scene.vehicles.len());
                    self.external.follow(subject, vehicles);
                }
            }
        }
        if self.view == View::Placed {
            if let Some(camera) = self.path.update(seconds) {
                self.last = camera;
                return camera;
            }
            let back = self.back.map_or(View::Front, |back| back.view);
            self.back = None;
            self.view = back;
            if back == View::Free {
                // The free camera is where it was left.
                self.last = self.free.update(0.0, Held::default(), scene);
            }
        }
        if self.view == View::Free {
            if let Some(position) = self.jump.take() {
                self.free.move_to(position);
            }
            if let Some(point) = self.turn_to.take() {
                self.free.turn_to(point);
            }
        }
        (self.jump, self.turn_to) = (None, None);
        let shown = scene.and_then(|scene| match self.view {
            View::Cab => {
                if let Some((vehicle, turned)) = scene.cab() {
                    self.cab.change_to(vehicle, turned);
                }
                self.cab.update(seconds, held, scene, |v| v.cab.as_ref())
            }
            View::Passenger => self
                .passenger
                .update(seconds, held, scene, |v| v.passenger.as_ref()),
            View::HeadOut => self.head_out.update(seconds, scene),
            View::Front | View::Rear => self.external.update(seconds, held, scene),
            View::Trackside => self.trackside.update(seconds, scene),
            View::Coupling => self.coupling.update(seconds, held, scene),
            View::Yard => self.yard.update(seconds, held, scene),
            View::Free | View::Placed => None,
        });
        let shown = match shown {
            None if self.view == View::Free => Some(self.free.update(seconds, held, scene)),
            shown => shown,
        };
        let camera = match shown {
            // The cameras work with the default base field of view.
            Some(camera) => Camera {
                fov: camera.fov / BASE_FOV * self.base_fov,
                ..camera
            },
            // One whose vehicle cannot be placed just now.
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
            View::Cab if scene.cab().is_some() => {}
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
            View::Front | View::Rear => {
                // The front is the one of the player's vehicle, not of the train's list.
                let end = if (view == View::Rear) != turned(scene, scene.driver) {
                    End::Rear
                } else {
                    End::Front
                };
                // Only from one vehicle to another it goes smoothly.
                let from_elsewhere = !matches!(self.view, View::Front | View::Rear);
                if from_elsewhere {
                    self.external.start(scene.driver);
                }
                self.external.aim(end, scene.vehicles.len());
                if from_elsewhere {
                    self.external.start(scene.driver);
                }
            }
            View::Trackside => self.trackside.start(),
            View::Coupling => self.coupling = Coupling::default(),
            View::Yard => self.yard = Yard::default(),
            View::Cab => {
                self.no_cab = true;
                return;
            }
            View::Free | View::Placed => return,
        }
        // A head that has been looking elsewhere starts again at rest.
        if view != self.view {
            match view {
                View::Cab => self.cab.settle(),
                View::Passenger => self.passenger.settle(),
                _ => {}
            }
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
            View::Cab if step != 0 => self.cab.change_viewpoint(step, scene, |v| v.cab.as_ref()),
            View::Passenger if step != 0 && ctrl => self.passenger.walk(step, scene),
            View::Passenger if step != 0 => {
                self.passenger
                    .change_viewpoint(step, scene, |v| v.passenger.as_ref());
            }
            View::HeadOut => self.head_out.pressed(arrow),
            View::Coupling => self.coupling.pressed(arrow, ctrl, scene),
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

    pub fn vehicle(z: f64, axes: Mat3) -> Vehicle {
        Vehicle {
            step: None,
            place: Placement {
                position: DVec3::new(0.0, 0.0, z),
                axes,
                palettes: [0; 2],
            },
            centre: 2.0,
            width: 2.8,
            length: 20.0,
            ends: [[10.0, 0.0], [-10.0, 0.0]],
            body_moved: Mat4::IDENTITY,
            cab: None,
            cab_turned: false,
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
            clock: 0.0,
            ground: &flat,
            track: &straight,
            sees: &|_, _| true,
        }
    }

    pub fn start() -> Rig {
        start_with(BASE_FOV)
    }

    fn start_with(base_fov: f32) -> Rig {
        let camera = Camera {
            position: DVec3::new(1.0, 5.0, 2.0),
            yaw: 0.3,
            pitch: -0.1,
            roll: 0.0,
            fov: base_fov,
        };
        Rig::new(camera, base_fov)
    }

    #[test]
    fn a_leaning_vehicle_leans_the_picture_with_it() {
        let axes = Mat3::from_rotation_y(0.7) * Mat3::from_rotation_z(0.1);
        let car = vehicle(0.0, axes);
        // Ahead and out of the side window, up stays the vehicle's up as far as it can.
        for right in [0.0, 1.2, -2.0] {
            let camera = mounted(&car, [0.0; 3], [0.0, 0.0, 1.0], right, 0.0, 1.0);
            assert!(
                camera.up().dot(axes * Vec3::Y) > 0.999,
                "{right}: {camera:?}"
            );
            assert!(camera.right().dot(camera.forward()).abs() < 1e-5);
        }
    }

    #[test]
    fn a_set_field_of_view_grows_on_wide_screens_only() {
        let degrees = |set, size| base_fov(set, size).to_degrees();
        for (set, size, expected) in [
            // The default is the same on every screen.
            (None, (1024, 768), 75.0),
            (None, (1920, 1080), 75.0),
            (Some(75.0), (1024, 768), 75.01),
            (Some(75.0), (1920, 1080), 87.51),
            (Some(60.0), (3440, 1440), 83.77),
            // Never less than what was asked for, never more than twice.
            (Some(60.0), (1080, 1920), 60.0),
            (Some(60.0), (8000, 1000), 120.0),
        ] {
            let got = degrees(set, size);
            assert!((got - expected).abs() < 0.02, "{set:?} {size:?}: {got}");
        }
    }

    #[test]
    fn every_camera_scales_the_base_field_of_view() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start_with(1.7);
        for view in [
            View::Free,
            View::Front,
            View::Trackside,
            View::Coupling,
            View::Yard,
        ] {
            rig.select(view);
            // Twice, as what was shown last must not be scaled again.
            for _ in 0..2 {
                let camera = rig.update(0.0, Held::default(), Some(&scene(&train)));
                assert_eq!(rig.view(), view);
                assert!((camera.fov - 1.7).abs() < 1e-5, "{view:?}: {}", camera.fov);
            }
        }
        // Zoomed right in, the lens still works on the set angle.
        rig.select(View::Front);
        rig.update(0.0, Held::default(), Some(&scene(&train)));
        rig.wheel(10_000.0);
        let camera = rig.update(100.0, Held::default(), Some(&scene(&train)));
        let least = Lens::OUTSIDE[0].min(Lens::OUTSIDE[1]);
        assert!((camera.fov - 1.7 * least).abs() < 1e-4, "{}", camera.fov);
    }

    #[test]
    fn a_camera_the_train_lacks_is_passed_over() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start();
        for view in [View::Cab, View::HeadOut, View::Passenger] {
            rig.select(view);
            rig.update(0.0, Held::default(), Some(&scene(&train)));
            assert_eq!(rig.view(), View::Free, "{view:?}");
            assert_eq!(rig.take_no_cab(), view == View::Cab, "{view:?}");
        }
        rig.select(View::Rear);
        rig.update(0.0, Held::default(), Some(&scene(&train)));
        assert_eq!(rig.view(), View::Rear);
    }

    #[test]
    fn the_passenger_view_waits_until_it_is_ready() {
        let mut train = [vehicle(0.0, Mat3::IDENTITY), vehicle(-20.0, Mat3::IDENTITY)];
        let seat = CabCamera {
            viewpoints: vec![Default::default()],
            ..Default::default()
        };
        train[1].passenger = Some(seat);
        let scene = scene(&train);
        let mut rig = start();
        rig.select(View::Front);
        rig.update(0.0, Held::default(), Some(&scene));
        rig.select(View::Passenger);
        for _ in 0..3 {
            let (_, awaited) = rig.update_when(0.1, Held::default(), &scene, |_| false);
            assert_eq!((rig.view(), awaited), (View::Front, Some(1)));
        }
        let (_, awaited) = rig.update_when(0.1, Held::default(), &scene, |car| car == 1);
        assert_eq!((rig.view(), awaited), (View::Passenger, None));
    }

    #[test]
    fn keys_2_and_3_go_by_the_way_the_players_vehicle_faces() {
        let turned = Mat3::from_rotation_y(std::f32::consts::PI);
        for (driver, is_turned, backwards) in [0, 1, 2].into_iter().flat_map(|driver| {
            [false, true].into_iter().flat_map(move |is_turned| {
                [false, true].map(|backwards| (driver, is_turned, backwards))
            })
        }) {
            let mut train = [0.0, -30.0, -60.0].map(|z| vehicle(z, Mat3::IDENTITY));
            // One other vehicle turned as well, which must not matter.
            train[(driver + 1) % 3].place.axes = turned;
            if is_turned {
                train[driver].place.axes = turned;
            }
            let mut scene = scene(&train);
            scene.driver = driver;
            scene.speed = if backwards { -10.0 } else { 10.0 };
            let mut rig = start();
            // The place along the train of what the camera goes round, 15 m away.
            let seen = |rig: &mut Rig| {
                rig.update(0.0, Held::default(), Some(&scene));
                let camera = rig.update(1.0, Held::default(), Some(&scene));
                (camera.position + camera.forward().as_dvec3() * 15.0).z
            };
            let (front, rear) = if is_turned {
                (-60.0, 0.0)
            } else {
                (0.0, -60.0)
            };
            let case = (driver, is_turned, backwards);
            for (view, z) in [(View::Front, front), (View::Rear, rear)].repeat(2) {
                rig.select(view);
                let got = seen(&mut rig);
                assert!((got - z).abs() < 0.01, "{case:?} {view:?}: {got}");
            }
            // Ctrl+Right goes from the rear towards the front, Ctrl+Left back.
            for left in [false, true] {
                let held = Held {
                    ctrl: true,
                    left,
                    right: !left,
                    ..Held::default()
                };
                rig.update(0.5, held, Some(&scene));
                let z = if left { rear } else { -30.0 };
                let got = seen(&mut rig);
                assert!((got - z).abs() < 0.01, "{case:?} {left}: {got}");
            }
        }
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

    #[test]
    fn an_outside_camera_taken_up_again_is_at_the_train() {
        let mut rig = start();
        rig.select(View::Front);
        rig.update(
            0.0,
            Held::default(),
            Some(&scene(&[vehicle(0.0, Mat3::IDENTITY)])),
        );
        rig.select(View::Free);
        rig.update(0.0, Held::default(), None);
        // The train has gone on 5 km in the meantime.
        let train = [vehicle(5000.0, Mat3::IDENTITY)];
        rig.select(View::Rear);
        let camera = rig.update(0.0, Held::default(), Some(&scene(&train)));
        assert!(
            (camera.position.z - 5000.0).abs() < 20.0,
            "{}",
            camera.position
        );
    }

    #[test]
    fn a_saved_view_is_gone_back_to() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut first = start();
        first.select(View::Front);
        first.update(0.0, Held::default(), Some(&scene(&train)));
        let mut second = start();
        saves::transfer(&mut first, &mut second, Rig::keep);
        let camera = second.update(0.0, Held::default(), Some(&scene(&train)));
        assert_eq!(second.view(), View::Front);
        assert!(camera.position.distance(first.last.position) < 1e-3);
    }
}
