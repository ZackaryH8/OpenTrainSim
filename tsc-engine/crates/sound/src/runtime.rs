//! The runtime: which sounds play, how loud and how fast (spec: `sound.md`).
//!
//! Every rule here comes from the game's `kLoud` library and `SoundSystem.dll` code; the
//! addresses are in the spec.
//!
//! This file holds the types and the per-update loop. The children: `controls` sets the listener,
//! volumes and controllers, `proxies` runs each proxy's sounds, and `voices` plays and mixes instances.

use std::collections::HashMap;
use std::sync::Arc;

use crate::dav::Sample;
use crate::efx::{LowPass, Occlusion, Reverb};
use crate::mixer::{Limiter, Route, Send, Voice};
use crate::proxy::{
    Condition, GroupAction, ModifierKind, PlayState, ProxyControl, Revision, Sound, SoundKind,
    Trigger,
};
use crate::reverb::{Four, ReverbUnit, decode};
use crate::tone::Tone;

mod controls;
mod proxies;
mod voices;
use voices::*;

/// Where samples come from. `path` is as written in the sound control files: relative to
/// `Assets`, with `\` between folders, and with the ending.
pub trait SampleSource {
    fn load(&self, path: &str) -> Option<Arc<Sample>>;

    /// Whether `load` can answer now. A source that reads in the background starts on the sample
    /// here, and its sound does not play until it is ready.
    fn is_ready(&self, _path: &str) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// Output rate in Hz.
    pub sample_rate: u32,
    /// How many sounds can be heard at once. The game takes as many OpenAL sources as the sound
    /// device hands out, up to 256; the lowest-importance sound loses its voice when none is left.
    pub max_voices: usize,
    /// Seed of the random numbers. The game starts at 0.
    pub seed: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            max_voices: 256,
            seed: 0,
        }
    }
}

/// A listener: a camera. Axes are the rows of its matrix (X right, Y up, Z forwards).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            velocity: [0.0; 3],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
        }
    }
}

/// What a sound control knows about the object it belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceState {
    /// A source that is not alive is heard centred on the listener, at full distance volume;
    /// its control never goes to sleep from distance.
    pub alive: bool,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    /// Signed speed along the object, for the `Speed` and `AbsoluteSpeed` controllers.
    pub speed: f32,
}

impl Default for SourceState {
    fn default() -> Self {
        Self {
            alive: true,
            position: [0.0; 3],
            velocity: [0.0; 3],
            speed: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProxyId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    pub proxies: usize,
    pub active_proxies: usize,
    pub instances: usize,
}

/// A controller's value now and at the last update (`(current, previous)`).
#[derive(Debug, Clone, Default)]
struct Controllers(HashMap<String, (f32, f32)>);

struct Proxy {
    control: Arc<ProxyControl>,
    ctl: Controllers,
    source: SourceState,
    enabled: bool,
    registered: bool,
    dist_sq: f32,
    loop_instance: Vec<Option<InstanceId>>,
    loop_next: Vec<f32>,
    oneshot_next: Vec<f32>,
    /// Live instances of each instance group, oldest first.
    groups: Vec<Vec<InstanceId>>,
    /// Ambient loops' instances, and when each ambient oneshot is next due (`f32::MAX`: never).
    ambient_instance: Vec<Option<InstanceId>>,
    ambient_next: Vec<f32>,
    /// Which bank volume chains apply to this proxy's sounds (bit 1: `AmbientVolume`, bit 2:
    /// `PauseVolume`; bit 0 has no chain). The game gives proxies 1, and the weather,
    /// junction and a few other scenery proxies 7.
    mask: u32,
}

struct Instance {
    id: InstanceId,
    proxy: Option<ProxyId>,
    chain: Option<usize>,
    looped: bool,
    start_distance: f32,
    end_distance: f32,
    priority: u32,
    base_volume: f32,
    base_pitch: f32,
    mod_volume: f32,
    mod_pitch: f32,
    importance: f32,
    voice: Voice,
    /// Fixed volume for sounds without a control (dialogue, interface).
    direct: bool,
    /// Seconds-free handle for tests and for `Player` names.
    sound_name: String,
    route: Route,
    pitch: f32,
    /// Sent through the effects: the play state is not INSIDE alone (IDA `0x180d151e0`).
    efx: bool,
}

pub struct SoundSystem {
    config: Config,
    source: Box<dyn SampleSource>,
    cache: HashMap<String, Option<Arc<Sample>>>,
    listeners: Vec<Listener>,
    inside: bool,
    time: f64,
    rng: u32,
    globals: Controllers,
    /// The fade of the pause: it runs 0.5 to 0 while paused, and `PauseVolume` is twice it.
    paused: bool,
    pause_fade: f32,
    minute: Option<u32>,
    occlusion: Option<Occlusion>,
    /// The game's option `SoundEAX`: the occlusion, the air and the reverb. Off unless asked for.
    effects: bool,
    /// What the sounds send to now, if anything.
    reverb: Option<Reverb>,
    /// The reverb that sounds. It goes on when nothing is sent to it any more.
    room: Option<ReverbUnit>,
    wet: Vec<Four>,
    proxies: Vec<Option<Proxy>>,
    instances: Vec<Instance>,
    /// What was cut and is still fading out. It counts as gone.
    fading: Vec<Instance>,
    limiter: Limiter,
    next_instance: u64,
}

impl SoundSystem {
    pub fn new(config: Config, source: Box<dyn SampleSource>) -> Self {
        Self {
            rng: config.seed,
            config,
            source,
            cache: HashMap::new(),
            // The game always has the first listener.
            listeners: vec![Listener::default()],
            // `cRailSimSoundSystem` starts outside: the OUTSIDE state is set, INSIDE is not.
            inside: false,
            time: 0.0,
            globals: {
                // `cRailSimSoundSystem` start-up: both option volumes half, no pause.
                let mut g = Controllers::default();
                g.set_both("MasterVolume", 0.5);
                g.set_both("AmbientVolume", 0.5);
                g.set_both("PauseVolume", 1.0);
                g
            },
            paused: false,
            pause_fade: 0.5,
            minute: None,
            occlusion: None,
            effects: false,
            reverb: None,
            room: None,
            wet: Vec::new(),
            proxies: Vec::new(),
            instances: Vec::new(),
            fading: Vec::new(),
            limiter: Limiter::default(),
            next_instance: 1,
        }
    }

    pub fn config(&self) -> Config {
        self.config
    }

    // ------------------------------------------------------------------ random numbers

    /// The game's own generator (`cRailSimSoundSystem` at 0x180d14520): the Microsoft C one,
    /// scaled to a range.
    fn random(&mut self, min: f32, max: f32) -> f32 {
        self.rng = self.rng.wrapping_mul(214_013).wrapping_add(2_531_011);
        let r = ((self.rng >> 16) & 0x7FFF) as f32;
        r * 0.000_030_518_51 * (max - min) + min
    }

    fn sample(&mut self, path: &str) -> Option<Arc<Sample>> {
        let key = path.to_ascii_lowercase();
        if let Some(hit) = self.cache.get(&key) {
            return hit.clone();
        }
        if !self.source.is_ready(path) {
            return None;
        }
        let loaded = self.source.load(path);
        self.cache.insert(key, loaded.clone());
        loaded
    }

    /// Whether a sample has been read, or found to be unreadable. Asks for it if not.
    pub fn is_ready(&self, path: &str) -> bool {
        self.source.is_ready(path)
    }

    // ------------------------------------------------------------------ frame

    /// Moves the sound system on by `dt` seconds of simulation time: the proxies decide what
    /// plays, then what plays is brought up to date.
    pub fn update(&mut self, dt: f32) {
        self.time += f64::from(dt);
        // IDA `cSoundManager` per-frame update: the fade moves by the frame time; the control
        // changes only while it moves.
        let moving = if self.paused {
            self.pause_fade > 0.0
        } else {
            self.pause_fade < 0.5
        };
        if moving {
            let fade = if self.paused {
                (self.pause_fade - dt).max(0.0)
            } else {
                (self.pause_fade + dt).min(0.5)
            };
            self.pause_fade = fade;
            self.globals.set("PauseVolume", clamp_unit(2.0 * fade));
        }
        for i in 0..self.proxies.len() {
            self.update_proxy(ProxyId(i));
        }
        self.update_instances();
    }

    // ------------------------------------------------------------------ instances

    // ------------------------------------------------------------------ mixing
}

/// Whether a sound component is brought up to date this frame (IDA `cSoundManager` update): with
/// a stride of 1 or less every one is; otherwise those within 20 m of the listener are, and the
/// others one frame in `stride`, taking turns by their index (`counter` counts 0 to `stride - 1`).
pub fn component_due(index: usize, counter: usize, stride: usize, distance_sq: f32) -> bool {
    stride <= 1 || distance_sq < 400.0 || index % stride == counter
}

#[cfg(test)]
mod tests;
