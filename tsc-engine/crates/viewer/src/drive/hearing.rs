//! What the camera tells the trains: which are heard, whose scripts are near it, and whose
//! inside it is in (spec: `sound-train.md`).

use super::*;

/// Metres.
const TILE: f64 = 1024.0;

/// How many tiles apart two places are, on the axis where that is more.
fn tiles_apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    let apart = |axis: usize| ((a[axis] / TILE).floor() - (b[axis] / TILE).floor()).abs();
    apart(0).max(apart(1))
}

impl Unit {
    fn tiles_from(&self, camera: &render::Camera) -> f64 {
        let [x, _, z] = self.object.borrow().position;
        let eye = camera.position;
        tiles_apart([x, z], [eye.x, eye.z])
    }
}

impl Other {
    /// Whether anything of it is to be heard: one that stands without a driver is silent, and so is
    /// one with neither end within two tiles.
    fn is_heard(&self, camera: &render::Camera) -> bool {
        const FAR: f64 = 2.0;
        let mut ends = self.fleet.first().into_iter().chain(self.fleet.last());
        self.awake
            && (self.manned || !self.consist.is_still())
            && ends.any(|end| end.tiles_from(camera) <= FAR)
    }
}

/// Lets `with` see the vehicles as the sound needs them.
fn seen<T>(fleet: &[Unit], with: impl FnOnce(&[(&VehicleObject, Mat3)]) -> T) -> T {
    let objects: Vec<_> = fleet.iter().map(|unit| unit.object.borrow()).collect();
    let axes = fleet.iter().map(|unit| unit.axes);
    let vehicles: Vec<_> = objects.iter().map(|object| &**object).zip(axes).collect();
    with(&vehicles)
}

impl Drive {
    /// Plays the sounds of the trains as heard from the camera, which may be `inside` a vehicle
    /// of the driven one: which, and whether it is the driver's cab and not the passenger view.
    pub fn listen(&mut self, camera: &render::Camera, inside: Option<(usize, bool)>) {
        self.tell_camera(inside);
        self.tell_near(camera);
        let Some(audio) = &mut self.audio else { return };
        while let Some((number, sound)) = audio.take_train() {
            let mut others = self.others.iter_mut();
            // That of a train that is gone or made up anew is of no use.
            if let Some(other) = others.find(|other| other.sound_asked == Some(number)) {
                other.sound_asked = None;
                other.sound = Some(sound);
            }
        }
        for other in &mut self.others {
            if !other.is_heard(camera) {
                if let Some(mut sound) = other.sound.take() {
                    audio.silence(&mut sound);
                }
                continue;
            }
            if other.sound.is_none() && other.sound_asked.is_none() {
                other.sound_asked = Some(audio.order_train(other.voices()));
            }
            let Some(sound) = &mut other.sound else {
                continue;
            };
            let consist = &other.consist;
            let cars = (0..other.fleet.len()).map(|car| consist.car_speed(car) as f32);
            sound.set_speed(consist.speed() as f32, cars);
            sound.set_manned(other.manned);
            seen(&other.fleet, |vehicles| {
                audio.hear(sound, camera, vehicles);
            });
        }
        seen(&self.fleet, |vehicles| {
            audio.listen(camera, inside, vehicles)
        });
    }

    /// Tells the scripts whether the camera is near their train (`GetIsNearCamera`).
    fn tell_near(&self, camera: &render::Camera) {
        const NEAR: f64 = 4.0;
        let others = self.others.iter().filter(|other| other.awake);
        for fleet in others
            .map(|other| &other.fleet)
            .chain(std::iter::once(&self.fleet))
        {
            let near = fleet
                .first()
                .is_some_and(|first| first.tiles_from(camera) <= NEAR);
            for unit in fleet {
                unit.object.borrow_mut().state.near_camera = near;
            }
        }
    }

    /// Tells the scripts when the camera goes into a vehicle or out of it.
    ///
    /// The game does this for the cab and the passenger view alone: in the head-out view the
    /// camera is outside. The cab end is 1 or 2 in the vehicle whose cab is looked from, and 0 in
    /// every other one.
    pub(super) fn tell_camera(&mut self, inside: Option<(usize, bool)>) {
        let seen = self.inside.seat;
        let inside = inside.and_then(|(vehicle, is_cab)| {
            let object: script::ObjectRef = self.fleet.get(vehicle)?.object.clone();
            let end = match vehicle == seen.vehicle {
                true => 1 + u8::from(seen.rear),
                false => 0,
            };
            Some((object, !is_cab, end))
        });
        let same = match (&self.camera_inside, &inside) {
            (Some((old, was_passenger, left)), Some((new, is_passenger, entered))) => {
                Rc::ptr_eq(old, new) && was_passenger == is_passenger && left == entered
            }
            (old, new) => old.is_none() && new.is_none(),
        };
        if same {
            return;
        }
        if let Some((left, ..)) = std::mem::replace(&mut self.camera_inside, inside) {
            let leave = Callback::new("OnCameraLeave", vec![]);
            self.host.deliver_to_object(&left, &leave);
        }
        if let Some((entered, is_passenger, end)) = &self.camera_inside {
            let passenger = f32::from(u8::from(*is_passenger));
            let enter = Callback::new(
                "OnCameraEnter",
                vec![Value::Num(f32::from(*end)), Value::Num(passenger)],
            );
            self.host.deliver_to_object(entered, &enter);
        }
    }

    /// The trains heard besides the driven one, with the metres from their front to each bogie
    /// that makes a sound.
    pub fn heard(&self) -> Vec<(usize, Vec<f32>)> {
        let others = self.others.iter().enumerate();
        let heard = others.filter_map(|(index, other)| {
            let sound = other.sound.as_ref()?;
            Some((index, sound.bogie_places().to_vec()))
        });
        heard.collect()
    }

    /// Whether a train without the player has a driver: without one its engines are silent.
    pub fn set_manned(&mut self, other: usize, manned: bool) {
        if let Some(train) = self.others.get_mut(other) {
            train.manned = manned;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet;

    /// A Class 317 the computer drives past the camera, next to one of the player's:
    /// `cargo test -p viewer another_317 -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the game's files"]
    fn another_317_is_lit_and_heard() {
        let assets = world::install_dir().join("Assets").display().to_string();
        let library = Arc::new(Library::new(assets));
        let choices = fleet::list(&library, &["Steam"]);
        let is_317 = |choice: &&fleet::Choice| choice.file.ends_with("BR_2_4_Car.bin");
        let choice = choices.iter().find(is_317).expect("no Class 317 installed");
        let train = fleet::open(&library, &choice.file).unwrap();
        let vehicles = || -> Vec<_> {
            let vehicles = train.vehicles.iter().map(|vehicle| Vehicle {
                blueprint: vehicle.blueprint.clone(),
                flipped: vehicle.flipped,
                number: None,
                cargo: None,
                disabled: false,
            });
            vehicles.collect()
        };
        let mut drive = Drive::open_consist(&library, &vehicles(), train.driver, 0.0).unwrap();
        assert_eq!(drive.add_trains(&[vehicles()]), [true]);
        drive.wake(0);
        drive.set_manned(0, true);
        let camera = |x| render::Camera {
            position: glam::DVec3::new(x, 3.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            fov: 1.0,
        };
        let sounding = |drive: &Drive| {
            let sound = drive.others[0].sound.as_ref();
            sound.map_or(0, TrainSound::sounding)
        };
        let mut x = 0.0;
        for frame in 0..240 {
            // Pulls away at 1 m/s².
            let speed = frame as f32 / 60.0;
            x += speed / 60.0;
            drive.advance(1.0 / 60.0, 0.0);
            let motion = dispatcher::Motion {
                speed,
                metres: speed / 60.0,
            };
            drive.carry(0, motion);
            for car in 0..drive.others[0].fleet.len() {
                let place = DVec3::new(4.0, 0.0, f64::from(x) - 20.0 * car as f64);
                drive.set_place(Some(0), car, place, Mat3::IDENTITY);
            }
            drive.listen(&camera(9.0), None);
        }
        let lamps = |car: usize| {
            let object = drive.others[0].fleet[car].object.borrow();
            let lit = |name: &str, node: &str| {
                let part = object.parts.get(name)?;
                part.nodes.get(node).copied()
            };
            let units = ["317_headlight_old", "317_headlight_led"];
            let nodes = ["lights01_fwdhead", "lights_revtail"];
            nodes.map(|node| units.map(|unit| lit(unit, node)))
        };
        let last = drive.others[0].fleet.len() - 1;
        println!("front {:?}, back {:?}", lamps(0), lamps(last));
        let on = |lamps: [Option<bool>; 2]| lamps.contains(&Some(true));
        assert!(on(lamps(0)[0]) && !on(lamps(0)[1]));
        assert!(!on(lamps(last)[0]) && on(lamps(last)[1]));
        for unit in &drive.others[0].fleet {
            let object = unit.object.borrow();
            let shown = ["TractiveEffort", "Current", "MotzCurrent"];
            println!("{:?}", shown.map(|name| object.controls.value(name)));
        }
        println!("{} sounds", sounding(&drive));
        assert!(sounding(&drive) > 3);
        drive.listen(&camera(9000.0), None);
        assert_eq!(sounding(&drive), 0);
    }

    #[test]
    fn tiles_are_counted_by_their_edges() {
        assert_eq!(tiles_apart([1023.0, 0.0], [1025.0, 0.0]), 1.0);
        assert_eq!(tiles_apart([-1.0, 0.0], [3000.0, 1000.0]), 3.0);
    }
}
