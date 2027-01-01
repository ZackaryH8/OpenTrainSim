//! All that is heard: which sound controls (`ProxyName`) exist at each moment and what they are
//! told. Sound components come and go with the camera, only the three vehicles and bogies near it
//! of a train are heard, and the bogies play the rail joints (specs: `sound-train.md`, `sound.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, sync_channel};

use assets::Library;
use glam::{DVec3, Mat3};
use script::VehicleObject;
use signalling::{Look, PlacedSound};
use sound::{Config, EaxReverb, Listener, Occlusion, Player, ProxyId, SoundSystem};
use world::{BlueprintId, Guid, SoundPlace};

use crate::placed_sound::{Cycle, PlacedSounds};
pub use cars::AudioVehicle;
use crowd::CrowdSound;
pub use crowd::PlatformCrowd;
use parts::Controls;
pub use parts::{Chuffs, chuffs};
use samples::Samples;
pub use train::{TrainSound, Under};

mod cars;
mod crowd;
mod dialogue;
mod parts;
mod samples;
mod train;

/// What the trains sound on.
struct Desk {
    system: SoundSystem,
    /// With `SOUND_REPORT` set, the controllers each sound control read but never got.
    unset: Option<BTreeMap<(usize, String), BTreeSet<String>>>,
}

impl Desk {
    /// Takes away the sound of the control `name` on a vehicle.
    fn stop(&mut self, proxy: ProxyId, vehicle: usize, name: &str) {
        self.note_unset(proxy, vehicle, name);
        self.system.remove_proxy(proxy);
    }

    fn note_unset(&mut self, proxy: ProxyId, vehicle: usize, name: &str) {
        let Some(report) = &mut self.unset else {
            return;
        };
        let unset = self.system.unset_controllers(proxy);
        if !unset.is_empty() {
            report
                .entry((vehicle, name.to_owned()))
                .or_default()
                .extend(unset);
        }
    }
}

pub struct Audio {
    desk: Desk,
    /// The driven train.
    own: TrainSound,
    /// The sounds by the line.
    placed: PlacedSounds,
    /// The people on the nearest platform.
    crowd: CrowdSound,
    /// What has been read of sounds so far.
    controls: Controls,
    /// What the scenario's script plays.
    dialogue: Vec<dialogue::Line>,
    /// The reverb the track set last.
    reverb: Option<BlueprintId>,
    /// Seconds run since the last frame of sound.
    seconds: f32,
    /// Samples owed from earlier frames, so the output keeps real time.
    owed: f64,
    /// Of everything, 0 to 1.
    volume: f32,
    output: Option<SyncSender<Vec<f32>>>,
}

fn read_occlusion(library: &Library, id: Option<&BlueprintId>) -> Option<Occlusion> {
    let id = id?;
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    Occlusion::read(&bytes.ok()?)
}

impl Audio {
    /// The camera's cab is now that of a vehicle with this cab occlusion.
    pub fn set_cab(&mut self, library: &Library, occlusion: Option<&BlueprintId>) {
        let occlusion = read_occlusion(library, occlusion);
        self.desk.system.set_cab_occlusion(occlusion);
    }

    /// The sound with the driven train: `vehicles` are front to back, and `occlusion` the driven
    /// vehicle's cab occlusion. `None` if there is to be none.
    pub fn open(
        library: &Arc<Library>,
        vehicles: &[AudioVehicle],
        occlusion: Option<&BlueprintId>,
    ) -> Option<Self> {
        if std::env::var_os("NO_SOUND").is_some() {
            return None;
        }
        let config = Config::default();
        let mut system = SoundSystem::new(config, Box::new(Samples::new(library.clone())));
        let mut controls = Controls::default();
        let own = TrainSound::new(library, vehicles, &mut controls);
        system.set_cab_occlusion(read_occlusion(library, occlusion));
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
            "sound: {} sound components and {} bogies on {} vehicles",
            own.count(),
            own.bogies.len(),
            own.cars.len()
        );
        Some(Self {
            desk: Desk {
                system,
                unset: std::env::var_os("SOUND_REPORT").map(|_| BTreeMap::new()),
            },
            own,
            placed: PlacedSounds::default(),
            crowd: CrowdSound::default(),
            controls,
            dialogue: Vec::new(),
            reverb: None,
            seconds: 0.0,
            owed: 0.0,
            volume: 1.0,
            output,
        })
    }

    /// The driven train's sound.
    pub fn own(&self) -> &TrainSound {
        &self.own
    }

    pub fn own_mut(&mut self) -> &mut TrainSound {
        &mut self.own
    }

    /// The sound of another train, not heard yet.
    pub fn train(&mut self, library: &Library, vehicles: &[AudioVehicle]) -> TrainSound {
        TrainSound::new(library, vehicles, &mut self.controls)
    }

    /// The driven train is made up of other vehicles now: see [`TrainSound::regroup`].
    pub fn regroup(
        &mut self,
        library: &Library,
        vehicles: &[AudioVehicle],
        kept: &[Option<usize>],
    ) {
        let (controls, desk) = (&mut self.controls, &mut self.desk);
        self.own.regroup(library, controls, desk, vehicles, kept);
    }

    /// A coupling of the driven train was joined or undone: see [`TrainSound::coupling`].
    pub fn coupling(&mut self, at: usize, joined: bool) {
        self.own.coupling(&mut self.desk, at, joined);
    }

    /// Adds sounds by the line, in place of those `tile` had; `None` is the objects scripts
    /// run.
    pub fn place<'a>(
        &mut self,
        library: &Library,
        tile: Option<[i32; 2]>,
        sounds: impl Iterator<Item = (&'a PlacedSound, Option<Cycle>)>,
    ) {
        self.placed
            .retain(&mut self.desk.system, |held| held != tile);
        for (sound, cycle) in sounds {
            // Cab and passenger sounds belong to vehicles.
            if matches!(sound.place, SoundPlace::Cab | SoundPlace::Passenger) {
                continue;
            }
            let Some(control) = self.controls.load(library, &sound.proxy) else {
                continue;
            };
            let position = DVec3::from_array(sound.position);
            self.placed.add(
                tile,
                sound.object,
                sound.part.clone(),
                control,
                position,
                cycle,
            );
        }
    }

    /// Drops the sounds of the scenery tiles that are not ones to `keep`.
    pub fn keep_tiles(&mut self, keep: impl Fn([i32; 2]) -> bool) {
        self.placed
            .retain(&mut self.desk.system, |tile| tile.is_none_or(&keep));
    }

    /// Lets the people of a platform be heard, or none.
    pub fn set_crowd(&mut self, library: &Library, crowd: Option<PlatformCrowd>) {
        let controls = &mut self.controls;
        let load = |name: &str| controls.load(library, name);
        self.crowd.set(&mut self.desk.system, crowd, load);
    }

    /// What the script of `object` has told its sounds.
    pub fn tell_object(&mut self, object: Guid, look: &Look) {
        self.placed.tell(object, &look.sounds, &look.inactive);
    }

    /// Which sounds by the line the scripts of their objects have switched off.
    pub fn switch_objects(&mut self, is_off: impl Fn(Guid, &[usize]) -> bool) {
        self.placed.switch(is_off);
    }

    /// The volume of everything and of ambient sounds, 0 to 1.
    pub fn set_volumes(&mut self, [all, ambient]: [f32; 2]) {
        // The game only tells its sounds the first, and none of them listen to it.
        self.desk.system.set_master_volume(all);
        self.volume = all;
        self.desk.system.set_ambient_volume(ambient);
    }

    /// Turns the effects on or off: the cab muffling what is outside, the air taking the high tones of
    /// what is far away, and the reverb. The game's option `SoundEAX`.
    pub fn set_effects(&mut self, on: bool) {
        self.desk.system.set_effects(on);
    }

    /// The reverb of the track the driven train is on. Only another one than the last is acted on.
    pub fn set_reverb(&mut self, library: &Library, reverb: Option<BlueprintId>) {
        if self.reverb == reverb {
            return;
        }
        let bytes = reverb.as_ref().and_then(|id| {
            library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()
        });
        let effect = bytes.and_then(|bytes| EaxReverb::read(&bytes));
        self.desk
            .system
            .set_reverb(effect.map(|effect| effect.to_efx()));
        self.reverb = reverb;
    }

    /// Nothing sounds in the reverb any more until the track sets another.
    pub fn stop_reverb(&mut self) {
        self.desk.system.set_reverb(None);
    }

    /// What ambient sounds depend on: the time of day in seconds, the season and the weather.
    pub fn set_surroundings(&mut self, time: f64, season: i32, weather: i32) {
        self.desk.system.set_time_of_day(time);
        self.desk.system.set_season(season);
        self.desk.system.set_weather_type(weather);
    }

    /// Notes that the driven train ran for `seconds` and now goes at `speed`, metres per second, and
    /// each vehicle at its own speed in `cars`.
    pub fn feed(&mut self, seconds: f64, speed: f32, cars: &[f32]) {
        self.seconds += seconds as f32;
        self.own.set_speed(speed, cars.iter().copied());
    }

    /// Brings the sound of another train up to date, before [`listen`](Self::listen).
    pub fn hear(
        &mut self,
        train: &mut TrainSound,
        camera: &render::Camera,
        vehicles: &[(&VehicleObject, Mat3)],
    ) {
        train.update(&mut self.desk, camera, None, self.seconds, vehicles);
    }

    /// Another train is not heard any more.
    pub fn silence(&mut self, train: &mut TrainSound) {
        train.silence(&mut self.desk);
    }

    /// Brings the sound up to date with the driven train as it is heard from the camera, and sends it
    /// out. `inside` is the vehicle whose cab (`true`) or passenger view (`false`) the camera is
    /// in, and `vehicles` are front to back, each with its right, up and forward in the world.
    pub fn listen(
        &mut self,
        camera: &render::Camera,
        inside: Option<(usize, bool)>,
        vehicles: &[(&VehicleObject, Mat3)],
    ) {
        let to = |v: glam::Vec3| v.to_array();
        self.desk.system.set_listener(
            0,
            Listener {
                position: [0.0; 3],
                velocity: [0.0; 3],
                right: to(camera.right()),
                up: to(camera.up()),
                forward: to(camera.forward()),
            },
        );
        self.desk.system.set_in_cab(inside.is_some());
        let desk = &mut self.desk;
        self.own
            .update(desk, camera, inside, self.seconds, vehicles);
        let seconds = std::mem::take(&mut self.seconds);
        self.placed
            .update(&mut self.desk.system, camera.position, seconds);
        self.crowd.update(&mut self.desk.system, camera.position);
        self.desk.system.update(seconds);
        self.start_lines();
        let rate = f64::from(self.desk.system.config().sample_rate);
        self.owed += f64::from(seconds) * rate;
        let frames = (self.owed as usize).min((rate / 5.0) as usize);
        self.owed -= self.owed.floor();
        let mut block = vec![0.0; frames * 2];
        self.desk.system.render(&mut block);
        for sample in &mut block {
            *sample *= self.volume;
        }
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
            .own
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
            .own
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
        let components = self.own.cars.iter().enumerate().flat_map(|(index, car)| {
            car.components
                .iter()
                .filter_map(move |c| Some((c.proxy?, index, &c.name)))
        });
        let bogies = self
            .own
            .bogies
            .iter()
            .filter_map(|bogie| Some((bogie.proxy?, bogie.car, &bogie.name)));
        for (proxy, car, name) in components.chain(bogies) {
            self.desk.note_unset(proxy, car, name);
        }
        for ((vehicle, name), unset) in self.desk.unset.iter().flatten() {
            let unset: Vec<&str> = unset.iter().map(String::as_str).collect();
            println!(
                "sound: vehicle {vehicle} {name}: never set: {}",
                unset.join(", ")
            );
        }
    }
}
