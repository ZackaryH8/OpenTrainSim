//! The sound of one train: its vehicles' components, its bogies and the joints that run under
//! them (spec: `sound-train.md`, "Audio consist").

use assets::Library;
use glam::{DVec3, Mat3, Vec3};
use script::VehicleObject;
use sound::SourceState;
use world::SoundPlace;

use super::Desk;
use super::cars::{AudioVehicle, Bogie, Car, Joint, bogies_of, lay_out};
use super::parts::Controls;
use crate::consist_sound::{Joints, TrackEnd, along, choose, ease_curvature};

/// What the track under the train is like, for the joints and the bogies.
#[derive(Debug, Default)]
pub struct Under {
    /// At the front of the train and at the back.
    pub ends: [TrackEnd; 2],
    /// 1 / radius under each bogie, in the order of [`TrainSound::bogie_places`].
    pub curvatures: Vec<f32>,
}

/// The sound of a train. It is heard with [`Audio::listen`](super::Audio::listen) or
/// [`Audio::hear`](super::Audio::hear).
pub struct TrainSound {
    pub(super) cars: Vec<Car>,
    pub(super) bogies: Vec<Bogie>,
    /// The sound of the coupling that was joined or undone last, and where it is.
    joint: Option<Joint>,
    bogie_places: Vec<f32>,
    joints: Joints,
    under: Under,
    /// Metres from its front to where it is nearest to the camera, if that is near.
    nearest: Option<f32>,
    /// The train's, metres per second, positive towards the front of the train.
    speed: f32,
    /// The speed of the vehicle nearest the camera at the last frame, for `Acceleration`.
    last_speed: f32,
    /// It has a driver, the player or the computer. Without one its engines are silent.
    manned: bool,
}

impl TrainSound {
    /// `vehicles` are front to back.
    pub(super) fn new(
        library: &Library,
        vehicles: &[AudioVehicle],
        controls: &mut Controls,
    ) -> Self {
        let mut cars = Vec::new();
        let mut bogies = Vec::new();
        for (index, vehicle) in vehicles.iter().enumerate() {
            cars.push(Car::new(library, vehicle, controls));
            bogies.append(&mut bogies_of(library, index, vehicle, controls));
        }
        lay_out(&mut cars, &mut bogies);
        Self {
            bogie_places: bogies.iter().map(|bogie| bogie.behind).collect(),
            cars,
            bogies,
            joint: None,
            joints: Joints::default(),
            under: Under::default(),
            nearest: None,
            speed: 0.0,
            last_speed: 0.0,
            manned: true,
        }
    }

    /// How many sound components its vehicles have.
    pub(super) fn count(&self) -> usize {
        self.cars.iter().map(|car| car.components.len()).sum()
    }

    /// Metres from the front of the train to each bogie that makes a sound.
    pub fn bogie_places(&self) -> &[f32] {
        &self.bogie_places
    }

    /// How many sound controls play it now.
    #[cfg(test)]
    pub fn sounding(&self) -> usize {
        let components = self.cars.iter().flat_map(|car| &car.components);
        let components = components.filter(|component| component.proxy.is_some());
        let bogies = self.bogies.iter().filter(|bogie| bogie.proxy.is_some());
        components.count() + bogies.count()
    }

    /// Metres from its front to where it was nearest to the camera when it was last heard. `None` if it
    /// was too far away for the track there to matter.
    pub fn nearest(&self) -> Option<f32> {
        self.nearest
    }

    pub fn set_track(&mut self, under: Under) {
        self.under = under;
    }

    /// Whether it has a driver.
    pub fn set_manned(&mut self, manned: bool) {
        self.manned = manned;
    }

    /// The train goes at `speed`, metres per second, and each vehicle at its own speed in `cars`.
    pub fn set_speed(&mut self, speed: f32, cars: impl IntoIterator<Item = f32>) {
        self.speed = speed;
        for (car, own) in self.cars.iter_mut().zip(cars) {
            car.speed = own;
        }
    }

    /// Stops all of it.
    pub(super) fn silence(&mut self, desk: &mut Desk) {
        for (index, car) in self.cars.iter_mut().enumerate() {
            car.switched_on = false;
            car.previous = None;
            for component in &mut car.components {
                if let Some(proxy) = component.proxy.take() {
                    desk.stop(proxy, index, &component.name);
                    // The game keeps this proxy and what it was told: the next one is told it all.
                    component.heard = 0;
                }
            }
        }
        for bogie in &mut self.bogies {
            bogie.joint_count = 0.0;
            if let Some(proxy) = bogie.proxy.take() {
                desk.stop(proxy, bogie.car, &bogie.name);
            }
        }
        if let Some(joint) = self.joint.take() {
            desk.system.remove_proxy(joint.proxy);
        }
        self.joints = Joints::default();
    }

    /// The train is made up of other vehicles now: `kept` has for each its place before, if it was
    /// in the train. Those go on sounding without a break.
    pub(super) fn regroup(
        &mut self,
        library: &Library,
        controls: &mut Controls,
        desk: &mut Desk,
        vehicles: &[AudioVehicle],
        kept: &[Option<usize>],
    ) {
        let mut before: Vec<_> = std::mem::take(&mut self.cars)
            .into_iter()
            .map(Some)
            .collect();
        let mut wheels = std::mem::take(&mut self.bogies);
        for (index, vehicle) in vehicles.iter().enumerate() {
            let place = kept.get(index).copied().flatten();
            let found = place.and_then(|place| Some((place, before.get_mut(place)?.take()?)));
            let Some((place, mut car)) = found else {
                self.cars.push(Car::new(library, vehicle, controls));
                let mut bogies = bogies_of(library, index, vehicle, controls);
                self.bogies.append(&mut bogies);
                continue;
            };
            car.flipped = vehicle.flipped;
            self.cars.push(car);
            for mut bogie in wheels.extract_if(.., |bogie| bogie.car == place) {
                bogie.car = index;
                self.bogies.push(bogie);
            }
        }
        let components = before.into_iter().flatten().flat_map(|car| car.components);
        let gone = components.filter_map(|component| component.proxy);
        let joint = self.joint.take().map(|joint| joint.proxy);
        for proxy in gone
            .chain(wheels.into_iter().filter_map(|bogie| bogie.proxy))
            .chain(joint)
        {
            desk.system.remove_proxy(proxy);
        }
        lay_out(&mut self.cars, &mut self.bogies);
        self.bogie_places = self.bogies.iter().map(|bogie| bogie.behind).collect();
        // Joints counted from the old front mean nothing now.
        self.joints = Joints::default();
    }

    /// See [`nearest`](Self::nearest): along the vehicle whose middle is the nearest to the camera, but
    /// not past the ends of the train. The game looks for it while that vehicle is within 300 m, and
    /// further ahead of the train or behind it by as much as the camera is past its end.
    fn find_nearest(
        &self,
        camera: &render::Camera,
        vehicles: &[(&VehicleObject, Mat3)],
    ) -> Option<f32> {
        const NEAR: f64 = 300.0;
        let away = vehicles
            .iter()
            .map(|(object, _)| camera.position - DVec3::from(object.position));
        let cars = self.cars.iter().zip(vehicles).zip(away);
        let ((car, (_, axes)), away) =
            cars.min_by(|(_, a), (_, b)| a.length_squared().total_cmp(&b.length_squared()))?;
        let forward = away.dot(axes.z_axis.as_dvec3()) as f32;
        let behind = car.behind + car.backwards() * forward;
        let length = self.cars.iter().map(|car| car.length).sum();
        let at = behind.clamp(0.0, length);
        let past = f64::from(behind - at);
        (away.length_squared() < NEAR * NEAR + past * past).then_some(at)
    }

    /// The coupling in front of vehicle `at` has been joined, or undone if not `joined`; one more
    /// than the last is the coupling at the back of the train.
    pub(super) fn coupling(&mut self, desk: &mut Desk, at: usize, joined: bool) {
        let Some(last) = self.cars.len().checked_sub(1) else {
            return;
        };
        // The game's couplings after the first take the sound of the vehicle before them.
        let index = at.saturating_sub(1).min(last);
        let car = &self.cars[index];
        let Some(control) = car.coupling.clone() else {
            return;
        };
        let end = if at == 0 { -1.0 } else { 1.0 };
        let along = end * car.backwards() * car.length / 2.0;
        if let Some(old) = self.joint.take() {
            desk.system.remove_proxy(old.proxy);
        }
        let proxy = desk.system.add_proxy(control, SourceState::default());
        desk.system.set_controller_both(proxy, "CouplingState", 0.0);
        self.joint = Some(Joint {
            proxy,
            car: index,
            along,
            state: if joined { 1.0 } else { -1.0 },
        });
    }

    /// Brings it up to date after `seconds`, as heard from the camera. `inside` is the vehicle
    /// whose cab (`true`) or passenger view (`false`) the camera is in, and `vehicles` are front
    /// to back, each with its right, up and forward in the world.
    pub(super) fn update(
        &mut self,
        desk: &mut Desk,
        camera: &render::Camera,
        inside: Option<(usize, bool)>,
        seconds: f32,
        vehicles: &[(&VehicleObject, Mat3)],
    ) {
        let places: Vec<DVec3> = vehicles
            .iter()
            .map(|(object, _)| object.position.into())
            .collect();
        let velocities: Vec<[f32; 3]> = self
            .cars
            .iter_mut()
            .zip(&places)
            .map(|(car, &position)| {
                let velocity = match car.previous {
                    Some(before) if seconds > 0.0 => {
                        ((position - before) / f64::from(seconds)).as_vec3().into()
                    }
                    _ => [0.0; 3],
                };
                car.previous = Some(position);
                velocity
            })
            .collect();

        self.nearest = self.find_nearest(camera, vehicles);
        let along = along(
            self.cars
                .iter()
                .zip(&places)
                .map(|(car, &place)| (place.distance_squared(camera.position), car.length)),
        );
        let chosen = choose(self.cars.iter().map(|car| car.behind), along);
        for (index, car) in self.cars.iter_mut().enumerate() {
            if car.engine && (car.disabled || !self.manned) {
                car.switched_on = false;
            } else if chosen.contains(&Some(index)) {
                car.switched_on = true;
            } else if !car.engine {
                car.switched_on = false;
            }
        }

        // The nearest vehicle's speed, by the way it faces (spec: consist.md, "Speeds").
        let nearest = self
            .cars
            .iter()
            .zip(&places)
            .min_by(|(_, a), (_, b)| {
                let distance = |p: &DVec3| p.distance_squared(camera.position);
                distance(a).total_cmp(&distance(b))
            })
            .map_or(
                0.0,
                |(car, _)| {
                    if car.flipped { -car.speed } else { car.speed }
                },
            );
        let acceleration = if seconds > 0.0 {
            (nearest - self.last_speed) / seconds
        } else {
            0.0
        };
        self.last_speed = nearest;
        let chosen = choose(self.bogies.iter().map(|bogie| bogie.behind), along);
        for (index, bogie) in self.bogies.iter_mut().enumerate() {
            let track = self.under.curvatures.get(index).copied().unwrap_or(0.0);
            let (Some(&position), Some(&(_, axes))) =
                (places.get(bogie.car), vehicles.get(bogie.car))
            else {
                continue;
            };
            if !chosen.contains(&Some(index)) {
                if let Some(proxy) = bogie.proxy.take() {
                    desk.stop(proxy, bogie.car, &bogie.name);
                }
                bogie.joint_count = 0.0;
                continue;
            }
            bogie.curvature = ease_curvature(bogie.curvature, track, self.speed, seconds);
            let proxy = *bogie.proxy.get_or_insert_with(|| {
                desk.system
                    .add_proxy(bogie.control.clone(), SourceState::default())
            });
            desk.system.set_source(
                proxy,
                SourceState {
                    alive: true,
                    position: ((position - camera.position).as_vec3() + axes * bogie.offset).into(),
                    velocity: velocities[bogie.car],
                    speed: self.cars.get(bogie.car).map_or(0.0, |car| car.speed.abs()),
                },
            );
            desk.system
                .set_controller(proxy, "JointCount", bogie.joint_count);
            desk.system
                .set_controller(proxy, "Curvature", bogie.curvature);
            desk.system
                .set_controller(proxy, "Acceleration", acceleration);
        }

        // Counted by the bogies from the next frame. The viewer's train goes towards its front
        // at a positive speed, whichever way the leading vehicle faces.
        let length = self.cars.iter().map(|car| car.length).sum();
        let axles: Vec<(usize, f32)> = self
            .bogies
            .iter()
            .enumerate()
            .filter(|(_, bogie)| bogie.proxy.is_some())
            .flat_map(|(index, bogie)| {
                let back = self.cars[bogie.car].backwards();
                let axles = bogie.axles.iter();
                axles.map(move |axle| (index, bogie.behind + back * axle))
            })
            .collect();
        let [front, rear] = &self.under.ends;
        let bogies = &mut self.bogies;
        self.joints.advance(
            self.speed * seconds,
            length,
            [front, rear],
            &axles,
            |index| bogies[index].joint_count += 1.0,
        );

        for (index, ((car, &(object, axes)), &position)) in
            self.cars.iter_mut().zip(vehicles).zip(&places).enumerate()
        {
            let relative = (position - camera.position).as_vec3();
            // A component more than three tiles from the camera's is silent.
            let tile = |metres: f64| (metres / 1024.0).floor();
            let near = (tile(position.x) - tile(camera.position.x)).abs() <= 3.0
                && (tile(position.z) - tile(camera.position.z)).abs() <= 3.0;
            // The camera's place in this vehicle, if it is in it at all.
            let seat = inside
                .filter(|&(vehicle, _)| vehicle == index)
                .map(|(_, is_cab)| {
                    if is_cab {
                        SoundPlace::Cab
                    } else {
                        SoundPlace::Passenger
                    }
                });
            for component in &mut car.components {
                // `SetParameter` acts on the proxy there is at that moment, once: a proxy made
                // later does not get it (spec: sound.md, "Where controllers come from").
                let heard = std::mem::replace(&mut component.heard, object.sound_calls);
                // One switched off with `ActivateEntity` is stopped, and starts anew.
                let runs = car.switched_on && component.hears(seat);
                if !runs || object.is_off(&[component.index]) {
                    if let Some(proxy) = component.proxy.take() {
                        desk.stop(proxy, index, &component.name);
                    }
                    continue;
                }
                let proxy = *component.proxy.get_or_insert_with(|| {
                    let proxy = desk
                        .system
                        .add_proxy(component.control.clone(), SourceState::default());
                    // A rail vehicle's sounds take the pause volume but not the ambient one.
                    desk.system.set_group_mask(proxy, 5);
                    for name in object.controls.names() {
                        let value = object.controls.value(name).unwrap_or(0.0);
                        desk.system.set_controller_both(proxy, name, value);
                    }
                    proxy
                });
                desk.system.set_enabled(proxy, near);
                // IDA `cSoundComponent::update` 0x180d1cae0: a Cab or Passenger sound of the
                // vehicle the camera is in is heard at the camera.
                let at_camera = seat.is_some()
                    && matches!(component.place, SoundPlace::Cab | SoundPlace::Passenger);
                let position = if at_camera {
                    Vec3::ZERO
                } else {
                    relative + axes * component.offset
                };
                desk.system.set_source(
                    proxy,
                    SourceState {
                        alive: true,
                        position: position.into(),
                        velocity: velocities[index],
                        speed: car.speed.abs(),
                    },
                );
                for name in object.controls.names() {
                    let value = object.controls.value(name).unwrap_or(0.0);
                    desk.system.set_controller(proxy, name, value);
                }
                for name in &car.animations {
                    if let Some(time) = object.clips.time(name) {
                        desk.system
                            .set_controller(proxy, &format!("AnimationTime_{name}"), time);
                    }
                }
                // `SetParameter` is a call on one child: only that sound component's proxy gets it.
                let child = script::child_key(
                    object.children.as_deref(),
                    &[component.index],
                    &component.child,
                );
                for (name, value) in parameters_for(&object.sound_parameters, &child, heard) {
                    desk.system.set_controller(proxy, name, value);
                }
                if car.speed.abs() > 0.01 {
                    desk.system.add_to_controller(
                        proxy,
                        "DistanceTravelled",
                        car.speed.abs() * seconds,
                    );
                }
            }
        }

        if let Some(joint) = &self.joint
            && let (Some(&position), Some(&(_, axes))) =
                (places.get(joint.car), vehicles.get(joint.car))
        {
            let relative = (position - camera.position).as_vec3();
            let source = SourceState {
                alive: true,
                position: (relative + axes * Vec3::new(0.0, 0.0, joint.along)).into(),
                velocity: velocities[joint.car],
                speed: self.cars[joint.car].speed.abs(),
            };
            desk.system.set_source(joint.proxy, source);
            let state = joint.state;
            desk.system
                .set_controller(joint.proxy, "CouplingState", state);
        }
    }
}

/// What scripts set with `SetParameter` on the child called `child`, and on no other, in calls
/// after call number `after`.
fn parameters_for<'a>(
    all: &'a std::collections::HashMap<(String, String), (f32, u64)>,
    child: &'a str,
    after: u64,
) -> impl Iterator<Item = (&'a str, f32)> {
    all.iter()
        .filter(move |((owner, _), (_, call))| owner == child && *call > after)
        .map(|((_, name), &(value, _))| (name.as_str(), value))
}

#[cfg(test)]
mod tests;
