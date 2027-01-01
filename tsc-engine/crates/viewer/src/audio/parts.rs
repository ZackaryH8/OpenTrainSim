//! What the vehicles' files say about their sounds: the sound components and the sound control
//! files they play (specs: `sound-train.md`, `sound.md`).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use assets::Library;
use glam::Vec3;
use sound::{ProxyControl, ProxyId};
use world::{BlueprintId, BogieBlueprint, ObjectBlueprint, SoundPlace};

/// A sound component of a vehicle. It has a proxy only while it runs.
#[derive(Clone)]
pub(super) struct Component {
    pub name: String,
    /// The child's name in the vehicle blueprint: what `SetParameter` is called on.
    pub child: String,
    /// Which of the vehicle blueprint's children it is.
    pub index: usize,
    pub control: Arc<ProxyControl>,
    /// Where it sits on the vehicle: X right, Y up, Z forwards.
    pub offset: Vec3,
    pub place: SoundPlace,
    pub proxy: Option<ProxyId>,
    /// The `SetParameter` calls up to this one are past: the proxy has had them, or there was
    /// none to take them.
    pub heard: u64,
}

impl Component {
    /// Whether the camera lets it run, given the place the camera is in this vehicle.
    pub fn hears(&self, camera: Option<SoundPlace>) -> bool {
        audible_from(self.place, camera)
    }
}

/// Whether a sound component of this place runs while the camera is at `camera` in its vehicle:
/// `Cab` only in the cab, `Passenger` only in the passenger view, the rest always (spec:
/// `sound-train.md`, "`cameraOk`").
pub fn audible_from(place: SoundPlace, camera: Option<SoundPlace>) -> bool {
    match place {
        SoundPlace::Cab | SoundPlace::Passenger => camera == Some(place),
        SoundPlace::Ambient | SoundPlace::RailVehicle => true,
    }
}

/// What has been read of the vehicles' sounds so far. Threads share it; none waits while another
/// reads.
#[derive(Default)]
pub(super) struct Controls {
    /// The sound control files, by `ProxyName`. `None` for one that would not load.
    read: Mutex<BTreeMap<String, Option<Arc<ProxyControl>>>>,
    /// The sound components of each kind of vehicle, none of them running.
    components: Mutex<HashMap<PathBuf, Vec<Component>>>,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Controls {
    pub fn load(&self, library: &Library, name: &str) -> Option<Arc<ProxyControl>> {
        if name.is_empty() {
            return None;
        }
        let known = lock(&self.read).get(name).cloned();
        known.unwrap_or_else(|| {
            let control = load_proxy(library, name)
                .map(Arc::new)
                .map_err(|error| eprintln!("sound {name}: {error}"))
                .ok();
            let mut read = lock(&self.read);
            read.entry(name.to_owned()).or_insert(control).clone()
        })
    }

    /// The sound components among a vehicle's children.
    pub fn components(&self, library: &Library, path: &Path) -> Vec<Component> {
        let known = lock(&self.components).get(path).cloned();
        known.unwrap_or_else(|| {
            let components = components(library, path, self);
            lock(&self.components).insert(path.to_owned(), components.clone());
            components
        })
    }
}

/// The sound components among a vehicle's children.
fn components(library: &Library, path: &Path, controls: &Controls) -> Vec<Component> {
    let blueprint = assets::read_file(path)
        .ok()
        .and_then(|bytes| ObjectBlueprint::read(&bytes).ok());
    blueprint
        .iter()
        .flat_map(|object| object.children.iter().enumerate())
        .filter_map(|(index, child)| {
            let id = &child.blueprint;
            let bytes = library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()?;
            let sound = world::read_sound_blueprint(&bytes).ok().flatten()?;
            let [.., x, y, z, _] = child.matrix;
            Some(Component {
                control: controls.load(library, &sound.proxy)?,
                name: sound.proxy,
                child: child.name.clone(),
                index,
                offset: Vec3::new(x, y, z),
                place: sound.place,
                proxy: None,
                heard: 0,
            })
        })
        .collect()
}

/// How the steam sound of an engine has it puff.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chuffs {
    /// Metres from one to the next.
    pub apart: f32,
    /// Metres from the camera within which the sound runs, and the engine puffs with it.
    pub heard: f32,
}

/// The chuffs of each steam sound of an engine.
pub fn chuffs(library: &Library, path: &Path) -> Vec<Chuffs> {
    let all = components(library, path, &Controls::default());
    let chuffs = all.iter().filter_map(|sound| {
        Some(Chuffs {
            apart: sound.control.chuff_spacing?,
            heard: sound.control.activation_distance,
        })
    });
    chuffs.collect()
}

/// Where a bogie's axles are, metres forwards of its middle.
pub(super) fn axle_offsets(library: &Library, id: &BlueprintId) -> Vec<f32> {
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
    use world::SoundPlace;

    use super::audible_from;

    #[test]
    fn a_cab_sound_runs_only_in_the_cab() {
        assert!(audible_from(SoundPlace::Cab, Some(SoundPlace::Cab)));
        assert!(!audible_from(SoundPlace::Cab, Some(SoundPlace::Passenger)));
        assert!(!audible_from(SoundPlace::Cab, None));
    }

    #[test]
    fn a_passenger_sound_runs_only_in_the_passenger_view() {
        assert!(audible_from(
            SoundPlace::Passenger,
            Some(SoundPlace::Passenger)
        ));
        assert!(!audible_from(SoundPlace::Passenger, Some(SoundPlace::Cab)));
        assert!(!audible_from(SoundPlace::Passenger, None));
    }

    #[test]
    fn the_others_always_run() {
        for place in [SoundPlace::Ambient, SoundPlace::RailVehicle] {
            assert!(audible_from(place, None));
            assert!(audible_from(place, Some(SoundPlace::Passenger)));
        }
    }
}
