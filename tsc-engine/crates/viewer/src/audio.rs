//! The train's sound: which sound controls (`ProxyName`) exist at each moment and what they are
//! told. Sound components come and go with the camera, only the three vehicles and bogies near it
//! are heard, and the bogies play the rail joints (specs: `sound-train.md`, `sound.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, sync_channel};

use assets::Library;
use glam::{DVec3, Mat3, Vec3};
use script::VehicleObject;
use signalling::PlacedSound;
use sound::{
    Config, Listener, Occlusion, Player, ProxyControl, ProxyId, Sample, SampleSource, SoundSystem,
    SourceState,
};
use world::{BlueprintId, BogieBlueprint, Guid, ObjectBlueprint, SoundPlace, VehicleBlueprint};

use crate::consist_sound::{Joints, TrackEnd, along, choose, ease_curvature};
use crate::placed_sound::{Cycle, PlacedSounds};

/// Reads samples from the game's `Assets`.
struct Disk(Arc<Library>);

impl SampleSource for Disk {
    fn load(&self, path: &str) -> Option<Arc<Sample>> {
        let bytes = self.0.read(&path.replace('\\', "/"))?.ok()?;
        sound::decode(&bytes).ok().map(Arc::new)
    }
}

/// A vehicle to give a voice.
pub struct AudioVehicle<'a> {
    /// Its blueprint file.
    pub path: &'a Path,
    pub blueprint: &'a VehicleBlueprint,
    /// Faces the back of the train.
    pub flipped: bool,
}

/// What the track under the train is like, for the joints and the bogies.
#[derive(Debug, Default)]
pub struct Under {
    /// At the front of the train and at the back.
    pub ends: [TrackEnd; 2],
    /// 1 / radius under each bogie, in the order of [`Audio::bogie_places`].
    pub curvatures: Vec<f32>,
}

/// A sound component of a vehicle. It has a proxy only while it runs.
struct Component {
    name: String,
    /// The child's name in the vehicle blueprint: what `SetParameter` is called on.
    child: String,
    control: Arc<ProxyControl>,
    /// Where it sits on the vehicle: X right, Y up, Z forwards.
    offset: Vec3,
    place: SoundPlace,
    proxy: Option<ProxyId>,
}

impl Component {
    /// Whether the camera lets it run.
    fn hears(&self, in_this_cab: bool) -> bool {
        match self.place {
            SoundPlace::Cab => in_this_cab,
            // There is no passenger view yet.
            SoundPlace::Passenger => false,
            SoundPlace::Ambient | SoundPlace::RailVehicle => true,
        }
    }
}

struct Car {
    components: Vec<Component>,
    /// Set when the vehicle is one of the three, and cleared when it stops being unless
    /// `keep_on`.
    switched_on: bool,
    /// An engine (locomotive or powered unit) stays switched on: only the engine interface
    /// keeps its sounds on. The game also stops the components of engines outside the player's
    /// train, which makes no difference here.
    keep_on: bool,
    length: f32,
    /// Metres from the front of the train to its middle.
    behind: f32,
    /// The names of its animations.
    animations: Vec<String>,
    previous: Option<DVec3>,
}

struct Bogie {
    car: usize,
    name: String,
    control: Arc<ProxyControl>,
    /// From the middle of the vehicle, in the vehicle's axes.
    offset: Vec3,
    /// Metres from the front of the train.
    behind: f32,
    /// The same for each axle.
    axles: Vec<f32>,
    proxy: Option<ProxyId>,
    joint_count: f32,
    curvature: f32,
}

pub struct Audio {
    system: SoundSystem,
    cars: Vec<Car>,
    bogies: Vec<Bogie>,
    /// The sounds by the line.
    placed: PlacedSounds,
    /// Their sound control files read so far.
    placed_controls: BTreeMap<String, Option<Arc<ProxyControl>>>,
    bogie_places: Vec<f32>,
    joints: Joints,
    under: Under,
    /// Metres per second, positive towards the front of the train.
    speed: f32,
    /// `speed` as the last frame had it, for `Acceleration`.
    last_speed: f32,
    /// Seconds run since the last frame of sound.
    seconds: f32,
    /// Samples owed from earlier frames, so the output keeps real time.
    owed: f64,
    output: Option<SyncSender<Vec<f32>>>,
    /// With `SOUND_REPORT` set, the controllers each sound control read but never got.
    unset: Option<BTreeMap<(usize, String), BTreeSet<String>>>,
}

impl Audio {
    /// The sound of a train: `vehicles` are front to back, and `occlusion` the driven vehicle's
    /// cab occlusion. `None` if there is nothing to play or to play it with.
    pub fn open(
        library: &Arc<Library>,
        vehicles: &[AudioVehicle],
        occlusion: Option<&BlueprintId>,
    ) -> Option<Self> {
        if std::env::var_os("NO_SOUND").is_some() {
            return None;
        }
        let config = Config::default();
        let mut system = SoundSystem::new(config, Box::new(Disk(library.clone())));
        let mut controls = Controls {
            library,
            read: BTreeMap::new(),
        };
        let mut cars = Vec::new();
        let mut bogies = Vec::new();
        let mut front = 0.0;
        for (index, vehicle) in vehicles.iter().enumerate() {
            let blueprint = vehicle.blueprint;
            let length = (blueprint.front_pivot - blueprint.back_pivot).abs();
            let behind = front + length / 2.0;
            front += length;
            cars.push(Car {
                components: components(library, vehicle.path, &mut controls),
                switched_on: false,
                keep_on: blueprint.engine_simulation.is_some(),
                length,
                behind,
                animations: blueprint
                    .animations
                    .named
                    .iter()
                    .map(|named| named.id.clone())
                    .collect(),
                previous: None,
            });
            let name = &blueprint.bogie_audio;
            if name.is_empty() {
                continue;
            }
            let Some(control) = controls.load(name) else {
                continue;
            };
            // Forwards on the vehicle is towards the back of the train if it is flipped, and
            // its bogies then come in the other order.
            let back = if vehicle.flipped { 1.0 } else { -1.0 };
            let mut found: Vec<_> = blueprint
                .bogies
                .iter()
                .filter_map(|bogie| {
                    let axles = axle_offsets(library, &bogie.blueprint);
                    let place = behind + back * (bogie.forward - blueprint.origin_behind_middle());
                    (!axles.is_empty()).then(|| Bogie {
                        car: index,
                        name: name.clone(),
                        control: control.clone(),
                        offset: Vec3::new(0.0, bogie.up, bogie.forward),
                        behind: place,
                        axles: axles.iter().map(|axle| place + back * axle).collect(),
                        proxy: None,
                        joint_count: 0.0,
                        curvature: 0.0,
                    })
                })
                .collect();
            if vehicle.flipped {
                found.reverse();
            }
            bogies.append(&mut found);
        }
        let count: usize = cars.iter().map(|car| car.components.len()).sum();
        if count + bogies.len() == 0 {
            return None;
        }
        if let Some(id) = occlusion
            && let Some(bytes) = library.read_blueprint(&id.provider, &id.product, &id.path)
        {
            system.set_cab_occlusion(bytes.ok().and_then(|bytes| Occlusion::read(&bytes)));
        }
        let output = match Player::start(config.sample_rate) {
            Ok(mut player) => {
                let (send, receive) = sync_channel::<Vec<f32>>(16);
                std::thread::spawn(move || {
                    while let Ok(block) = receive.recv() {
                        if player.write(&block).is_err() {
                            break;
                        }
                    }
                    let _ = player.finish();
                });
                Some(send)
            }
            Err(error) => {
                eprintln!("sound: no way to play it ({error})");
                None
            }
        };
        println!(
            "sound: {count} sound components and {} bogies on {} vehicles",
            bogies.len(),
            cars.len()
        );
        Some(Self {
            system,
            cars,
            bogie_places: bogies.iter().map(|bogie| bogie.behind).collect(),
            bogies,
            placed: PlacedSounds::default(),
            placed_controls: BTreeMap::new(),
            joints: Joints::default(),
            under: Under::default(),
            speed: 0.0,
            last_speed: 0.0,
            seconds: 0.0,
            owed: 0.0,
            output,
            unset: std::env::var_os("SOUND_REPORT").map(|_| BTreeMap::new()),
        })
    }

    /// Metres from the front of the train to each bogie that makes a sound.
    pub fn bogie_places(&self) -> &[f32] {
        &self.bogie_places
    }

    pub fn set_track(&mut self, under: Under) {
        self.under = under;
    }

    /// Adds sounds by the line, in place of those `tile` had; `None` is the objects scripts
    /// run.
    pub fn place<'a>(
        &mut self,
        library: &Library,
        tile: Option<[i32; 2]>,
        sounds: impl Iterator<Item = (&'a PlacedSound, Option<Cycle>)>,
    ) {
        self.placed.retain(&mut self.system, |held| held != tile);
        let mut controls = Controls {
            library,
            read: std::mem::take(&mut self.placed_controls),
        };
        for (sound, cycle) in sounds {
            // Cab and passenger sounds belong to vehicles.
            if matches!(sound.place, SoundPlace::Cab | SoundPlace::Passenger) {
                continue;
            }
            let Some(control) = controls.load(&sound.proxy) else {
                continue;
            };
            let position = DVec3::from_array(sound.position);
            self.placed
                .add(tile, sound.object, &sound.child, control, position, cycle);
        }
        self.placed_controls = controls.read;
    }

    /// Drops the sounds of the scenery tiles that are not ones to `keep`.
    pub fn keep_tiles(&mut self, keep: impl Fn([i32; 2]) -> bool) {
        self.placed
            .retain(&mut self.system, |tile| tile.is_none_or(&keep));
    }

    /// A script's `SetParameter` on a child of `object`.
    pub fn set_parameter(&mut self, object: Guid, child: &str, name: &str, value: f32) {
        self.placed.set(object, child, name, value);
    }

    /// What ambient sounds depend on: the time of day in seconds, the season and the weather.
    pub fn set_surroundings(&mut self, time: f64, season: i32, weather: i32) {
        self.system.set_time_of_day(time);
        self.system.set_season(season);
        self.system.set_weather_type(weather);
    }

    /// Notes that the train ran for `seconds` and now goes at `speed`, metres per second.
    pub fn feed(&mut self, seconds: f64, speed: f32) {
        self.seconds += seconds as f32;
        self.speed = speed;
    }

    /// Brings the sound up to date with the train as it is heard from the camera, and sends it
    /// out. `cab` is the vehicle whose cab the camera is in, and `vehicles` are front to back,
    /// each with its right, up and forward in the world.
    pub fn listen(
        &mut self,
        camera: &render::Camera,
        cab: Option<usize>,
        vehicles: &[(&VehicleObject, Mat3)],
    ) {
        let to = |v: glam::Vec3| v.to_array();
        self.system.set_listener(
            0,
            Listener {
                position: [0.0; 3],
                velocity: [0.0; 3],
                right: to(camera.right()),
                up: to(camera.up()),
                forward: to(camera.forward()),
            },
        );
        self.system.set_in_cab(cab.is_some());
        let seconds = std::mem::take(&mut self.seconds);
        let places: Vec<DVec3> = vehicles
            .iter()
            .map(|(object, _)| {
                let [x, y, z] = object.position;
                DVec3::new(x.into(), y.into(), z.into())
            })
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

        let along = along(
            self.cars
                .iter()
                .zip(&places)
                .map(|(car, &place)| (place.distance_squared(camera.position), car.length)),
        );
        let chosen = choose(self.cars.iter().map(|car| car.behind), along);
        for (index, car) in self.cars.iter_mut().enumerate() {
            if chosen.contains(&Some(index)) {
                car.switched_on = true;
            } else if !car.keep_on {
                car.switched_on = false;
            }
        }

        let acceleration = if seconds > 0.0 {
            (self.speed - self.last_speed) / seconds
        } else {
            0.0
        };
        self.last_speed = self.speed;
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
                    note_unset(&mut self.unset, &self.system, proxy, bogie.car, &bogie.name);
                    self.system.remove_proxy(proxy);
                }
                bogie.joint_count = 0.0;
                continue;
            }
            bogie.curvature = ease_curvature(bogie.curvature, track, self.speed, seconds);
            let proxy = *bogie.proxy.get_or_insert_with(|| {
                self.system
                    .add_proxy(bogie.control.clone(), SourceState::default())
            });
            self.system.set_source(
                proxy,
                SourceState {
                    alive: true,
                    position: ((position - camera.position).as_vec3() + axes * bogie.offset).into(),
                    velocity: velocities[bogie.car],
                    speed: self.speed.abs(),
                },
            );
            self.system
                .set_controller(proxy, "JointCount", bogie.joint_count);
            self.system
                .set_controller(proxy, "Curvature", bogie.curvature);
            self.system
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
            .flat_map(|(index, bogie)| bogie.axles.iter().map(move |&at| (index, at)))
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
            let in_this_cab = cab == Some(index);
            for component in &mut car.components {
                if !(car.switched_on && component.hears(in_this_cab)) {
                    if let Some(proxy) = component.proxy.take() {
                        note_unset(&mut self.unset, &self.system, proxy, index, &component.name);
                        self.system.remove_proxy(proxy);
                    }
                    continue;
                }
                let proxy = *component.proxy.get_or_insert_with(|| {
                    let proxy = self
                        .system
                        .add_proxy(component.control.clone(), SourceState::default());
                    // A rail vehicle's sounds take the pause volume but not the ambient one.
                    self.system.set_group_mask(proxy, 5);
                    for name in object.controls.names() {
                        let value = object.controls.value(name).unwrap_or(0.0);
                        self.system.set_controller_both(proxy, name, value);
                    }
                    proxy
                });
                self.system.set_enabled(proxy, near);
                // IDA `cSoundComponent::update` 0x180d1cae0: a Cab or Passenger sound of the
                // vehicle the camera is in is heard at the camera.
                let at_camera = in_this_cab
                    && matches!(component.place, SoundPlace::Cab | SoundPlace::Passenger);
                let position = if at_camera {
                    Vec3::ZERO
                } else {
                    relative + axes * component.offset
                };
                self.system.set_source(
                    proxy,
                    SourceState {
                        alive: true,
                        position: position.into(),
                        velocity: velocities[index],
                        speed: self.speed.abs(),
                    },
                );
                for name in object.controls.names() {
                    let value = object.controls.value(name).unwrap_or(0.0);
                    self.system.set_controller(proxy, name, value);
                }
                for name in &car.animations {
                    if let Some(time) = object.clips.time(name) {
                        self.system
                            .set_controller(proxy, &format!("AnimationTime_{name}"), time);
                    }
                }
                // `SetParameter` is a call on one child: only that sound component's proxy gets it.
                for (name, value) in parameters_for(&object.sound_parameters, &component.child) {
                    self.system.set_controller(proxy, name, value);
                }
                if self.speed.abs() > 0.01 {
                    self.system.add_to_controller(
                        proxy,
                        "DistanceTravelled",
                        self.speed.abs() * seconds,
                    );
                }
            }
        }

        self.placed
            .update(&mut self.system, camera.position, seconds);
        self.system.update(seconds);
        let rate = f64::from(self.system.config().sample_rate);
        self.owed += f64::from(seconds) * rate;
        let frames = (self.owed as usize).min((rate / 5.0) as usize);
        self.owed -= self.owed.floor();
        let mut block = vec![0.0; frames * 2];
        self.system.render(&mut block);
        if let Some(output) = &self.output {
            // Dropped when the player has not caught up.
            let _ = output.try_send(block);
        }
    }
}

#[cfg(test)]
impl Audio {
    /// The vehicle and control of every component proxy, and each bogie's `JointCount` if it
    /// has one.
    pub fn running(&self) -> (Vec<(usize, &str)>, Vec<Option<f32>>) {
        let components = self
            .cars
            .iter()
            .enumerate()
            .flat_map(|(index, car)| {
                car.components
                    .iter()
                    .filter(|component| component.proxy.is_some())
                    .map(move |component| (index, component.name.as_str()))
            })
            .collect();
        let bogies = self
            .bogies
            .iter()
            .map(|bogie| bogie.proxy.map(|_| bogie.joint_count))
            .collect();
        (components, bogies)
    }
}

impl Drop for Audio {
    /// With `SOUND_REPORT` set, says which controllers each sound control read but never got.
    fn drop(&mut self) {
        let components = self.cars.iter().enumerate().flat_map(|(index, car)| {
            car.components
                .iter()
                .filter_map(move |c| Some((c.proxy?, index, &c.name)))
        });
        let bogies = self
            .bogies
            .iter()
            .filter_map(|bogie| Some((bogie.proxy?, bogie.car, &bogie.name)));
        for (proxy, car, name) in components.chain(bogies) {
            note_unset(&mut self.unset, &self.system, proxy, car, name);
        }
        for ((vehicle, name), unset) in self.unset.iter().flatten() {
            let unset: Vec<&str> = unset.iter().map(String::as_str).collect();
            println!(
                "sound: vehicle {vehicle} {name}: never set: {}",
                unset.join(", ")
            );
        }
    }
}

fn note_unset(
    report: &mut Option<BTreeMap<(usize, String), BTreeSet<String>>>,
    system: &SoundSystem,
    proxy: ProxyId,
    vehicle: usize,
    name: &str,
) {
    let Some(report) = report else { return };
    let unset = system.unset_controllers(proxy);
    if !unset.is_empty() {
        report
            .entry((vehicle, name.to_owned()))
            .or_default()
            .extend(unset);
    }
}

/// The sound control files read so far, by `ProxyName`. `None` for one that would not load.
struct Controls<'a> {
    library: &'a Library,
    read: BTreeMap<String, Option<Arc<ProxyControl>>>,
}

impl Controls<'_> {
    fn load(&mut self, name: &str) -> Option<Arc<ProxyControl>> {
        let library = self.library;
        self.read
            .entry(name.to_owned())
            .or_insert_with(|| {
                load_proxy(library, name)
                    .map(Arc::new)
                    .map_err(|error| eprintln!("sound {name}: {error}"))
                    .ok()
            })
            .clone()
    }
}

/// The sound components among a vehicle's children.
fn components(library: &Library, path: &Path, controls: &mut Controls) -> Vec<Component> {
    let blueprint = assets::read_file(path)
        .ok()
        .and_then(|bytes| ObjectBlueprint::read(&bytes).ok());
    blueprint
        .iter()
        .flat_map(|object| &object.children)
        .filter_map(|child| {
            let id = &child.blueprint;
            let bytes = library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()?;
            let sound = world::read_sound_blueprint(&bytes).ok().flatten()?;
            let [.., x, y, z, _] = child.matrix;
            Some(Component {
                control: controls.load(&sound.proxy)?,
                name: sound.proxy,
                child: child.name.clone(),
                offset: Vec3::new(x, y, z),
                place: sound.place,
                proxy: None,
            })
        })
        .collect()
}

/// What scripts set with `SetParameter` on the child called `child`, and on no other.
fn parameters_for<'a>(
    all: &'a std::collections::HashMap<(String, String), f32>,
    child: &'a str,
) -> impl Iterator<Item = (&'a str, f32)> {
    all.iter()
        .filter(move |((owner, _), _)| owner == child)
        .map(|((_, name), &value)| (name.as_str(), value))
}

/// Where a bogie's axles are, metres forwards of its middle.
fn axle_offsets(library: &Library, id: &BlueprintId) -> Vec<f32> {
    let Some(bytes) = library.read_blueprint(&id.provider, &id.product, &id.path) else {
        return Vec::new();
    };
    bytes
        .ok()
        .and_then(|bytes| BogieBlueprint::read(&bytes).ok())
        .map(|bogie| bogie.axles.iter().map(|axle| axle.offset).collect())
        .unwrap_or_default()
}

/// A control file from its `ProxyName`, in either form.
fn load_proxy(library: &Library, name: &str) -> Result<ProxyControl, String> {
    let stem = name.replace('\\', "/");
    let bytes = [".proxyxml", ".proxybin"]
        .iter()
        .find_map(|ending| {
            library
                .read(&format!("{stem}{ending}"))
                .and_then(Result::ok)
                .filter(|bytes| !bytes.is_empty())
        })
        .ok_or("no control file")?;
    ProxyControl::read(&bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::parameters_for;

    #[test]
    fn a_parameter_goes_only_to_the_child_it_was_set_on() {
        let all = HashMap::from([
            (("Horn".to_owned(), "Pitch".to_owned()), 0.5),
            (("Bell".to_owned(), "Pitch".to_owned()), 0.9),
        ]);
        let horn: Vec<_> = parameters_for(&all, "Horn").collect();
        assert_eq!(horn, [("Pitch", 0.5)]);
        assert_eq!(parameters_for(&all, "Engine").count(), 0);
    }
}
