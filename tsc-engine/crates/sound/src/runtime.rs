//! The runtime: which sounds play, how loud and how fast (spec: `sound.md`).
//!
//! Every rule here comes from the game's `kLoud` library and `SoundSystem.dll` code; the
//! addresses are in the spec.

use std::collections::HashMap;
use std::sync::Arc;

use crate::dav::Sample;
use crate::efx::{LowPass, Occlusion, Reverb, ReverbUnit};
use crate::mixer::{Gains, Voice};
use crate::proxy::{
    Condition, GroupAction, ModifierKind, PlayState, ProxyControl, Revision, Sound, SoundKind,
    Trigger,
};

/// Where samples come from. `path` is as written in the sound control files: relative to
/// `Assets`, with `\` between folders, and with the ending.
pub trait SampleSource {
    fn load(&self, path: &str) -> Option<Arc<Sample>>;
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
            max_voices: 64,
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

impl Controllers {
    /// A new controller starts with previous 0, so a first non-zero value counts as a change.
    fn set(&mut self, name: &str, v: f32) {
        match self.0.get_mut(name) {
            Some(c) => c.0 = v,
            None => {
                self.0.insert(name.to_owned(), (v, 0.0));
            }
        }
    }
    fn set_both(&mut self, name: &str, v: f32) {
        self.0.insert(name.to_owned(), (v, v));
    }
    fn add(&mut self, name: &str, v: f32) {
        match self.0.get_mut(name) {
            Some(c) => c.0 += v,
            None => {
                self.0.insert(name.to_owned(), (v, 0.0));
            }
        }
    }
    fn get(&self, name: &str) -> Option<f32> {
        self.0.get(name).map(|c| c.0)
    }
    fn pair(&self, name: &str) -> Option<(f32, f32)> {
        self.0.get(name).copied()
    }
    fn end_frame(&mut self) {
        for c in self.0.values_mut() {
            c.1 = c.0;
        }
    }
}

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
    gain: Gains,
    pitch: f32,
    /// Sent through the effects: the play state is not INSIDE alone (IDA `0x180d151e0`).
    efx: bool,
    filter: LowPass,
    send: f32,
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
    reverb: Option<ReverbUnit>,
    wet: Vec<f32>,
    proxies: Vec<Option<Proxy>>,
    instances: Vec<Instance>,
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
            reverb: None,
            wet: Vec::new(),
            proxies: Vec::new(),
            instances: Vec::new(),
            next_instance: 1,
        }
    }

    pub fn config(&self) -> Config {
        self.config
    }

    pub fn set_listener(&mut self, index: usize, listener: Listener) {
        if self.listeners.len() <= index {
            self.listeners.resize(index + 1, Listener::default());
        }
        self.listeners[index] = listener;
    }

    /// Whether the camera is in the driver's cab (`INSIDE`) or not (`OUTSIDE`): the cab camera
    /// turns it on and off.
    pub fn set_in_cab(&mut self, inside: bool) {
        self.inside = inside;
    }

    pub fn in_cab(&self) -> bool {
        self.inside
    }

    /// The sound options, 0 to 1 (the game divides the option's 0 to 100 by 100). The master
    /// volume is only a global controller: nothing in the game's own code reads it.
    pub fn set_master_volume(&mut self, v: f32) {
        self.globals.set("MasterVolume", clamp_unit(v));
    }

    /// Volume of ambient sounds (proxies whose group mask has bit 1).
    pub fn set_ambient_volume(&mut self, v: f32) {
        self.globals.set("AmbientVolume", clamp_unit(v));
    }

    /// Pausing the game fades the sounds with the pause bit out over half a second.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// The time of day, in seconds since midnight. Ambient sounds read it in minutes
    /// (`Minutes_Since_Midnight`); the global is changed when the minute does.
    pub fn set_time_of_day(&mut self, seconds: f64) {
        let minute = (60.0 * (seconds / 3600.0).floor() + (seconds / 60.0).floor() % 60.0) as u32;
        if self.minute != Some(minute) {
            self.minute = Some(minute);
            self.globals.set("Minutes_Since_Midnight", minute as f32);
        }
    }

    /// 0 spring, 1 summer, 2 autumn, 3 winter (`Current_Season`).
    pub fn set_season(&mut self, season: i32) {
        self.globals.set("Current_Season", season as f32);
    }

    /// The weather pattern's type (`Weather_Type`): 0 clear, 1 overcast, 2 rain, 3 storm, the order
    /// of an ambient sound's weather flags.
    pub fn set_weather_type(&mut self, weather: i32) {
        self.globals.set("Weather_Type", weather as f32);
    }

    /// The cab's occlusion (the vehicle's `cCabOcclusionBlueprint`), or none. It acts on sounds
    /// whose play state is not INSIDE alone while the camera is in the cab.
    pub fn set_cab_occlusion(&mut self, occlusion: Option<Occlusion>) {
        self.occlusion = occlusion;
    }

    /// The reverb of the place the listener is in (the track's `cReverbEffectBlueprint`), or none.
    pub fn set_reverb(&mut self, reverb: Option<Reverb>) {
        self.reverb = reverb.map(|r| ReverbUnit::new(r, self.config.sample_rate as f32));
    }

    /// Which bank chains act on a proxy's sounds. See [`Proxy`]'s `mask`.
    pub fn set_group_mask(&mut self, id: ProxyId, mask: u32) {
        if let Some(Some(p)) = self.proxies.get_mut(id.0) {
            p.mask = mask;
        }
    }

    /// A controller every proxy can read when a modifier says `ControllerIsGlobal`.
    pub fn set_global(&mut self, name: &str, value: f32) {
        self.globals.set(name, value);
    }

    pub fn add_proxy(&mut self, control: Arc<ProxyControl>, source: SourceState) -> ProxyId {
        let proxy = Proxy {
            ctl: Controllers::default(),
            source,
            enabled: true,
            registered: false,
            dist_sq: 0.0,
            loop_instance: vec![None; control.loops.len()],
            loop_next: vec![0.0; control.loops.len()],
            oneshot_next: vec![0.0; control.oneshots.len()],
            groups: vec![Vec::new(); control.groups.len()],
            ambient_instance: vec![None; control.ambient_loops.len()],
            ambient_next: vec![f32::MAX; control.ambient_oneshots.len()],
            mask: 1,
            control,
        };
        let slot = self.proxies.iter().position(Option::is_none);
        match slot {
            Some(i) => {
                self.proxies[i] = Some(proxy);
                ProxyId(i)
            }
            None => {
                self.proxies.push(Some(proxy));
                ProxyId(self.proxies.len() - 1)
            }
        }
    }

    /// Takes a proxy away; what it is playing is stopped.
    pub fn remove_proxy(&mut self, id: ProxyId) {
        if self.proxies.get(id.0).is_some_and(Option::is_some) {
            let ids: Vec<InstanceId> = self
                .instances
                .iter()
                .filter(|i| i.proxy == Some(id))
                .map(|i| i.id)
                .collect();
            for i in ids {
                self.stop(i);
            }
            self.proxies[id.0] = None;
        }
    }

    pub fn set_source(&mut self, id: ProxyId, source: SourceState) {
        if let Some(Some(p)) = self.proxies.get_mut(id.0) {
            p.source = source;
        }
    }

    /// Turns a proxy on or off (`cSoundComponent` does this when it is out of range of the camera).
    pub fn set_enabled(&mut self, id: ProxyId, enabled: bool) {
        if let Some(Some(p)) = self.proxies.get_mut(id.0) {
            p.enabled = enabled;
        }
    }

    /// Sets a controller. A controller that is new starts with previous value 0.
    pub fn set_controller(&mut self, id: ProxyId, name: &str, value: f32) {
        if let Some(Some(p)) = self.proxies.get_mut(id.0) {
            p.ctl.set(name, value);
        }
    }

    /// Sets a controller's current and previous value alike, so it is not a change. This is how
    /// the game starts every control off.
    pub fn set_controller_both(&mut self, id: ProxyId, name: &str, value: f32) {
        if let Some(Some(p)) = self.proxies.get_mut(id.0) {
            p.ctl.set_both(name, value);
        }
    }

    pub fn add_to_controller(&mut self, id: ProxyId, name: &str, delta: f32) {
        if let Some(Some(p)) = self.proxies.get_mut(id.0) {
            p.ctl.add(name, delta);
        }
    }

    pub fn controller(&self, id: ProxyId, name: &str) -> Option<f32> {
        self.proxies.get(id.0)?.as_ref()?.ctl.get(name)
    }

    /// The controllers a proxy's loops, oneshots and modifiers read that nobody has set, for
    /// finding what the sound is missing.
    pub fn unset_controllers(&self, id: ProxyId) -> Vec<String> {
        let Some(Some(p)) = self.proxies.get(id.0) else {
            return Vec::new();
        };
        let c = &p.control;
        let own_modifiers = c
            .chains
            .iter()
            .flat_map(|chain| &chain.modifiers)
            .filter(|m| !m.global)
            .map(|m| &m.controller);
        let mut names: Vec<String> = c
            .loops
            .iter()
            .map(|l| &l.controller)
            .chain(c.oneshots.iter().map(|o| &o.controller))
            .chain(own_modifiers)
            .filter(|name| !name.is_empty() && p.ctl.get(name).is_none())
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn stats(&self) -> Stats {
        let live = self.proxies.iter().flatten();
        Stats {
            proxies: live.clone().count(),
            active_proxies: live.filter(|p| p.registered).count(),
            instances: self.instances.len(),
        }
    }

    /// The names of the sounds that are playing.
    pub fn playing(&self) -> Vec<&str> {
        self.instances
            .iter()
            .map(|i| i.sound_name.as_str())
            .collect()
    }

    pub fn is_playing(&self, id: InstanceId) -> bool {
        self.instances
            .iter()
            .any(|i| i.id == id && !i.voice.finished())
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
        let loaded = self.source.load(path);
        self.cache.insert(key, loaded.clone());
        loaded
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

    fn update_proxy(&mut self, id: ProxyId) {
        let Some(mut proxy) = self.proxies[id.0].take() else {
            return;
        };
        let control = proxy.control.clone();
        if proxy.source.alive {
            if let Some(l) = self.listeners.first() {
                proxy.dist_sq = dist_sq(l.position, proxy.source.position);
            }
            proxy.ctl.set("ListenerDistanceSquared", proxy.dist_sq);
            proxy.ctl.set("Speed", proxy.source.speed);
            proxy.ctl.set("AbsoluteSpeed", proxy.source.speed.abs());
        }
        let wanted = proxy.enabled
            && (!proxy.source.alive
                || control.activation_distance * control.activation_distance > proxy.dist_sq);
        if wanted && !proxy.registered {
            proxy.registered = true;
            self.ambient_activate(&mut proxy);
        } else if !wanted && proxy.registered {
            proxy.registered = false;
            for i in 0..proxy.loop_instance.len() {
                if let Some(inst) = proxy.loop_instance[i].take() {
                    self.stop(inst);
                }
            }
            for i in 0..proxy.ambient_instance.len() {
                if let Some(inst) = proxy.ambient_instance[i].take() {
                    self.stop(inst);
                }
            }
        }
        // Instance groups forget what has finished.
        let live: Vec<InstanceId> = self.instances.iter().map(|i| i.id).collect();
        for group in &mut proxy.groups {
            group.retain(|i| live.contains(i));
        }
        if proxy.registered {
            self.run_control(id, &mut proxy);
            proxy.ctl.end_frame();
        }
        self.proxies[id.0] = Some(proxy);
    }

    fn run_control(&mut self, id: ProxyId, proxy: &mut Proxy) {
        let control = proxy.control.clone();
        for (n, l) in control.loops.iter().enumerate() {
            self.run_loop(id, proxy, n, l);
        }
        for (n, o) in control.oneshots.iter().enumerate() {
            self.run_oneshot(id, proxy, n, o);
        }
        self.run_ambient(id, proxy);
    }

    /// The three globals ambient sounds look at; 0 when the game has not set them.
    fn ambient_clock(&self) -> (u32, i32, i32) {
        let g = |n: &str| self.globals.get(n).unwrap_or(0.0);
        (
            g("Minutes_Since_Midnight") as u32,
            g("Weather_Type") as i32,
            g("Current_Season") as i32,
        )
    }

    /// IDA `cAmbientAudioControl` activation (0x180d262a0): one oneshot that is allowed now is
    /// picked at random and scheduled.
    fn ambient_activate(&mut self, proxy: &mut Proxy) {
        if let Some(pick) = self.pick_ambient(&proxy.control.clone()) {
            self.schedule_ambient(proxy, pick);
        }
    }

    /// IDA 0x180d26700: among the oneshots allowed now, a random one. (The game seeds its own
    /// generator from the performance counter here; the sound system's generator is used instead.)
    fn pick_ambient(&mut self, control: &ProxyControl) -> Option<usize> {
        let (minute, weather, season) = self.ambient_clock();
        let ok: Vec<usize> = control
            .ambient_oneshots
            .iter()
            .enumerate()
            .filter(|(_, a)| a.allows(minute, weather, season))
            .map(|(i, _)| i)
            .collect();
        if ok.is_empty() {
            return None;
        }
        self.rng = self.rng.wrapping_mul(214_013).wrapping_add(2_531_011);
        Some(ok[((self.rng >> 16) & 0x7FFF) as usize % ok.len()])
    }

    /// IDA 0x180d25d50: due at now + delay, give or take the variation.
    fn schedule_ambient(&mut self, proxy: &mut Proxy, n: usize) {
        let a = &proxy.control.ambient_oneshots[n];
        let (delay, var) = (a.delay, a.delay_variation);
        let jitter = self.random(-var, var);
        proxy.ambient_next[n] = jitter + (self.time as f32 + delay);
    }

    /// IDA `cAmbientAudioControl` update (0x180d25e80), with `cAmbientSoundLooped` (0x180d258c0)
    /// and the oneshot's firing (0x180d25ca0).
    fn run_ambient(&mut self, id: ProxyId, proxy: &mut Proxy) {
        let control = proxy.control.clone();
        let (minute, weather, season) = self.ambient_clock();
        for (n, a) in control.ambient_loops.iter().enumerate() {
            let mut instance = proxy.ambient_instance[n].filter(|i| self.is_playing(*i));
            // A controller that is named and exists keeps the sound to its range.
            let in_range = a.controller.is_empty()
                || proxy
                    .ctl
                    .get(&a.controller)
                    .is_none_or(|v| a.start <= v && v <= a.end);
            let stop = |this: &mut Self, instance: &mut Option<InstanceId>| {
                if let Some(i) = instance.take() {
                    this.stop(i);
                }
            };
            if !in_range || !a.play_state.allows(self.inside) || !a.allows(minute, weather, season)
            {
                stop(self, &mut instance);
            } else if instance.is_none()
                && let Some(sound) = a.sound
            {
                instance = self.create(id, proxy, sound, a.chain, None, a.play_state);
            }
            proxy.ambient_instance[n] = instance;
        }
        for n in 0..control.ambient_oneshots.len() {
            let a = &control.ambient_oneshots[n];
            if (self.time as f32) < proxy.ambient_next[n] || !a.play_state.allows(self.inside) {
                continue;
            }
            if let Some(sound) = a.sound {
                self.create(id, proxy, sound, a.chain, None, a.play_state);
            }
            proxy.ambient_next[n] = f32::MAX;
            if let Some(pick) = self.pick_ambient(&control) {
                self.schedule_ambient(proxy, pick);
            }
        }
    }

    /// IDA `kLoud::cControlledLoop` update (0x1807add30).
    fn run_loop(&mut self, id: ProxyId, proxy: &mut Proxy, n: usize, l: &crate::proxy::Loop) {
        let Some(sound) = l.sound else {
            return;
        };
        // A controller that does not exist (yet) leaves everything as it is.
        let Some((cur, prev)) = proxy.ctl.pair(&l.controller) else {
            return;
        };
        let now = self.time as f32;
        let mut instance = proxy.loop_instance[n].filter(|i| self.is_playing(*i));
        let state_ok = l.play_state.allows(self.inside);
        if state_ok {
            let changing = match l.condition {
                Condition::ValueInRange => false,
                Condition::ValueIsChangingUp => cur > prev,
                Condition::ValueIsChangingDown => prev > cur,
                Condition::ValueIsChanging => cur != prev,
            };
            let stop;
            match (instance, l.condition) {
                (None, Condition::ValueInRange) => {
                    if !(cur < l.start || l.end < cur) {
                        instance = self.create(id, proxy, sound, l.chain, l.group, l.play_state);
                    }
                    stop = false;
                }
                (None, _) => {
                    if changing {
                        proxy.loop_next[n] = now + l.gate_time;
                        instance = self.create(id, proxy, sound, l.chain, l.group, l.play_state);
                    }
                    stop = false;
                }
                (Some(_), Condition::ValueInRange) => {
                    stop = l.start > cur || cur > l.end;
                }
                (Some(_), _) => {
                    // Still changing: the gate restarts. Stopped changing: the sound goes on
                    // until the gate time since the last change has passed.
                    if changing {
                        proxy.loop_next[n] = now + l.gate_time;
                        stop = false;
                    } else {
                        stop = proxy.loop_next[n] <= now;
                    }
                }
            }
            if let Some(i) = instance.filter(|_| stop) {
                instance = None;
                self.stop(i);
            }
        } else if let Some(i) = instance.take() {
            self.stop(i);
        }
        proxy.loop_instance[n] = instance;
    }

    /// IDA `kLoud::cTriggeredOneshot` update (0x1807ae610).
    fn run_oneshot(&mut self, id: ProxyId, proxy: &mut Proxy, n: usize, o: &crate::proxy::Oneshot) {
        let Some(sound) = o.sound else {
            return;
        };
        let Some((cur, prev)) = proxy.ctl.pair(&o.controller) else {
            return;
        };
        if !o.play_state.allows(self.inside) {
            return;
        }
        let v = o.value;
        // The multiples the value crosses next. The division is cut to a whole number first.
        let up = |prev: f32| ((prev / v) as i32 as f32 + 1.0) * v;
        let down = |prev: f32| ((prev / v) as i32 as f32 - 1.0) * v;
        let fire = match o.trigger {
            Trigger::ValueIncreasePast => v > prev && cur >= v,
            Trigger::ValueDecreasePast => prev > v && v >= cur,
            Trigger::ValueMovesPast => {
                if prev > v && v >= cur {
                    true
                } else {
                    v > prev && cur >= v
                }
            }
            Trigger::EveryTriggerValueIncreasing => {
                cur > prev && {
                    let b = up(prev);
                    b > prev && cur >= b
                }
            }
            Trigger::EveryTriggerValueDecreasing => {
                prev > cur && {
                    let b = down(prev);
                    prev > b && b >= cur
                }
            }
            Trigger::EveryTriggerValueMovingPast => {
                if cur > prev {
                    let b = up(prev);
                    b > prev && cur >= b
                } else if prev > cur {
                    let b = down(prev);
                    prev > b && b >= cur
                } else {
                    false
                }
            }
            Trigger::ValueIsChangingUp
            | Trigger::ValueIsChangingDown
            | Trigger::ValueIsChanging => {
                let now = self.time as f32;
                if now <= proxy.oneshot_next[n] {
                    return;
                }
                let changed = match o.trigger {
                    Trigger::ValueIsChangingUp => cur > prev,
                    Trigger::ValueIsChangingDown => prev > cur,
                    _ => prev != cur,
                };
                if changed
                    && self
                        .create(id, proxy, sound, o.chain, o.group, o.play_state)
                        .is_some()
                {
                    proxy.oneshot_next[n] = now + o.gate_time;
                }
                return;
            }
        };
        if fire {
            self.create(id, proxy, sound, o.chain, o.group, o.play_state);
        }
    }

    // ------------------------------------------------------------------ instances

    /// IDA `kLoud::cSingleSampleSound` / `cRandomSampleSound` creation (0x1807af420).
    fn create(
        &mut self,
        id: ProxyId,
        proxy: &mut Proxy,
        sound: usize,
        chain: Option<usize>,
        group: Option<usize>,
        play_state: PlayState,
    ) -> Option<InstanceId> {
        let control = proxy.control.clone();
        let sound = control.sounds.get(sound)?;
        let path = self.pick(sound)?;
        let sample = self.sample(&path)?;
        // The loop's or oneshot's own group wins over the sound's.
        let group = group.or(sound.group);
        if let Some(g) = group
            && !self.group_allows(proxy, &control, g)
        {
            return None;
        }
        let iid = self.build(Some(id), sound, chain, sample)?;
        if let Some(i) = self.instances.iter_mut().find(|i| i.id == iid) {
            i.efx = play_state.effects();
        }
        if let Some(g) = group {
            let limit = control
                .groups
                .get(g)
                .map_or(0, |g| g.max_instances as usize);
            if let Some(list) = proxy.groups.get_mut(g)
                && list.len() < limit
            {
                list.push(iid);
            }
        }
        Some(iid)
    }

    /// Which sample a sound plays now.
    fn pick(&mut self, sound: &Sound) -> Option<String> {
        match sound.kind {
            SoundKind::Single => sound.samples.first().map(|s| s.1.clone()),
            SoundKind::Random => {
                let total: f32 = sound.samples.iter().map(|s| s.0).sum();
                let r = self.random(0.0, total);
                let mut sum = 0.0;
                for (likelihood, path) in &sound.samples {
                    sum += likelihood;
                    if sum > r {
                        return Some(path.clone());
                    }
                }
                // Nothing went over the number: the last one.
                sound.samples.last().map(|s| s.1.clone())
            }
        }
    }

    /// IDA `0x1807ac950`: room in the group, or make room.
    fn group_allows(&mut self, proxy: &mut Proxy, control: &ProxyControl, g: usize) -> bool {
        let Some(def) = control.groups.get(g) else {
            return true;
        };
        let Some(list) = proxy.groups.get_mut(g) else {
            return true;
        };
        if list.len() < def.max_instances as usize {
            return true;
        }
        let victim = match def.action {
            GroupAction::RejectNew => return false,
            GroupAction::StopOldest => (!list.is_empty()).then(|| list.remove(0)),
            GroupAction::StopNewest => list.pop(),
        };
        match victim {
            Some(v) => {
                self.stop(v);
                true
            }
            None => false,
        }
    }

    /// IDA `cSoundInstance` constructor (0x1807a8db0) and `play`.
    fn build(
        &mut self,
        proxy: Option<ProxyId>,
        sound: &Sound,
        chain: Option<usize>,
        sample: Arc<Sample>,
    ) -> Option<InstanceId> {
        let mut volume = sound.volume;
        if sound.volume_variation > 0.0 {
            let r = self.random(-sound.volume_variation, sound.volume_variation);
            volume = (volume + r).clamp(0.0, 1.0);
        }
        let mut pitch = sound.pitch;
        if sound.pitch_variation > 0.0 {
            // The variation is in octaves.
            let r = self.random(-sound.pitch_variation, sound.pitch_variation);
            pitch = (2f32.powf(r) * pitch).max(0.0);
        }
        let id = InstanceId(self.next_instance);
        let mut instance = Instance {
            id,
            proxy,
            chain,
            looped: sound.looped,
            start_distance: sound.start_distance,
            end_distance: sound.end_distance,
            priority: sound.priority,
            base_volume: volume,
            base_pitch: pitch,
            mod_volume: 1.0,
            mod_pitch: 1.0,
            importance: 0.0,
            voice: Voice::new(sample, sound.looped),
            direct: false,
            sound_name: sound.name.clone(),
            gain: [[0.0; 2]; 2],
            pitch: 1.0,
            efx: false,
            filter: LowPass::NONE,
            send: 0.0,
        };
        self.refresh(&mut instance, true);
        self.admit(instance)
    }

    /// Gives an instance a voice, taking one from the least important sound if none is free.
    /// IDA `0x1807b1280`: a new sound that is less important than that one is the one that is lost.
    fn admit(&mut self, instance: Instance) -> Option<InstanceId> {
        if self.instances.len() >= self.config.max_voices {
            let (lowest, importance) = self
                .instances
                .iter()
                .enumerate()
                .map(|(i, x)| (i, x.importance))
                .min_by(|a, b| a.1.total_cmp(&b.1))?;
            if instance.importance < importance {
                return None;
            }
            self.instances.remove(lowest);
        }
        let id = instance.id;
        self.next_instance += 1;
        self.instances.push(instance);
        Some(id)
    }

    /// Stops an instance. A looped sound finishes its pass and plays its outro, if it has one;
    /// any other stops at once (IDA `0x1807b3160`).
    pub fn stop(&mut self, id: InstanceId) {
        if let Some(i) = self.instances.iter_mut().find(|i| i.id == id) {
            if i.looped {
                i.voice.stop_loop();
            } else {
                i.voice.cut();
            }
        }
    }

    /// Plays a file at the listener without a control: dialogue, interface sounds. Not looped.
    pub fn play_direct(&mut self, path: &str, volume: f32) -> Option<InstanceId> {
        let sample = self.sample(path)?;
        let sound = Sound {
            name: path.to_owned(),
            kind: SoundKind::Single,
            looped: false,
            priority: 100,
            volume: volume.clamp(0.0, 1.0),
            volume_variation: 0.0,
            pitch: 1.0,
            pitch_variation: 0.0,
            start_distance: 1.0,
            end_distance: f32::MAX,
            group: None,
            samples: Vec::new(),
        };
        let id = self.build(None, &sound, None, sample)?;
        if let Some(i) = self.instances.iter_mut().find(|i| i.id == id) {
            i.direct = true;
        }
        Some(id)
    }

    fn update_instances(&mut self) {
        self.instances.retain(|i| !i.voice.finished());
        let mut instances = std::mem::take(&mut self.instances);
        for i in &mut instances {
            self.refresh(i, false);
        }
        self.instances = instances;
    }

    /// IDA `0x1807a96c0`: distance and importance, the modifier chain, then the source's
    /// volume, pitch and place.
    fn refresh(&self, i: &mut Instance, _first: bool) {
        let proxy = i.proxy.and_then(|p| self.proxies.get(p.0)?.as_ref());
        let (source, revision) = match proxy {
            Some(p) => (p.source, p.control.revision),
            None => (
                SourceState {
                    alive: false,
                    ..SourceState::default()
                },
                Revision::Version2,
            ),
        };
        // Importance: nearest listener, flat distance (X and Z only), against at most 2000 m.
        let flat = self
            .listeners
            .iter()
            .map(|l| {
                let (dx, dz) = (
                    source.position[0] - l.position[0],
                    source.position[2] - l.position[2],
                );
                (dx * dx + dz * dz).sqrt()
            })
            .fold(f32::MAX, f32::min);
        i.importance = (1.0 - (flat / i.end_distance.min(2000.0)).min(1.0)) * i.priority as f32;
        // Modifier chain.
        i.mod_volume = 1.0;
        i.mod_pitch = 1.0;
        if let (Some(p), Some(chain)) = (proxy, i.chain)
            && let Some(chain) = p.control.chains.get(chain)
        {
            {
                for m in &chain.modifiers {
                    let value = if m.global {
                        self.globals.get(&m.controller)
                    } else {
                        p.ctl.get(&m.controller)
                    };
                    // A controller that is missing multiplies by 1 for every kind of modifier.
                    let Some(value) = value else {
                        continue;
                    };
                    match m.kind {
                        // Each volume factor is held to 0..1 on its own, before the product.
                        ModifierKind::LinearVolume => i.mod_volume *= value.clamp(0.0, 1.0),
                        ModifierKind::Volume | ModifierKind::Pitch => {
                            let Some(curve) = m.curve.and_then(|c| p.control.curves.get(c)) else {
                                continue;
                            };
                            let y = curve.eval(value);
                            if m.kind == ModifierKind::Volume {
                                i.mod_volume *= y.clamp(0.0, 1.0);
                            } else {
                                i.mod_pitch *= y;
                            }
                        }
                    }
                }
            }
        }
        // The bank chains the proxy's group mask selects (IDA 0x1807ab580): linear volumes on the
        // global controllers.
        if let Some(p) = proxy {
            for (bit, name) in [(1, "AmbientVolume"), (2, "PauseVolume")] {
                if p.mask & (1 << bit) != 0
                    && let Some(v) = self.globals.get(name)
                {
                    i.mod_volume *= v;
                }
            }
        }
        // Volume and pitch are products, each part held to its range (IDA 0x1807b33a0).
        let mut volume = i.base_volume.clamp(0.0, 1.0) * i.mod_volume.clamp(0.0, 1.0);
        let mut pitch = i.base_pitch.max(0.0) * i.mod_pitch.max(0.0);
        // Where the sound comes from, in the listener's axes (right, forward); none at the listener.
        let mut toward = [0.0, 0.0];
        if !i.direct {
            let listener = self.listeners.first().copied().unwrap_or_default();
            if source.alive {
                // OpenAL's inverse-distance-clamped model. Version 2 controls leave the rest to
                // their modifier chains: roll-off 1 and no far limit.
                let (reference, rolloff, far) = match revision {
                    Revision::Version2 => (i.start_distance, 1.0, f32::MAX),
                    Revision::Legacy => (i.start_distance, 1.5, i.end_distance),
                };
                let rel = sub(source.position, listener.position);
                let d = length(rel);
                let clamped = d.clamp(reference.min(far), far.max(reference));
                let denominator = reference + rolloff * (clamped - reference);
                if denominator > 0.0 {
                    volume *= reference / denominator;
                } else if reference <= 0.0 && d > 0.0 {
                    volume = 0.0;
                }
                if d > 1e-4 {
                    toward = [dot(rel, listener.right) / d, dot(rel, listener.forward) / d];
                    // OpenAL's Doppler shift, with the game's factor and speed of sound.
                    let toward = [-rel[0] / d, -rel[1] / d, -rel[2] / d];
                    let vl = dot(listener.velocity, toward);
                    let vs = dot(source.velocity, toward);
                    let (factor, c) = (0.75, 343.2);
                    let vl = vl.min(c / factor - 1.0);
                    let vs = vs.min(c / factor - 1.0);
                    pitch *= (c - factor * vl) / (c - factor * vs);
                }
            }
        }
        i.gain = if i.voice.stereo() {
            // OpenAL Soft keeps the channels of a stereo sample 30° either side of straight
            // ahead, wherever the source is.
            let (side, ahead) = (0.5, 0.75f32.sqrt());
            let [l, r] = [ears([-side, ahead]), ears([side, ahead])];
            [
                [l[0] * volume, l[1] * volume],
                [r[0] * volume, r[1] * volume],
            ]
        } else {
            let e = ears(toward);
            [[e[0] * volume, e[1] * volume], [0.0; 2]]
        };
        i.pitch = pitch;
        // Effects (IDA 0x180d151e0): in the cab with an occlusion, the direct sound and the send
        // are filtered; the send exists while a reverb is loaded.
        let occluded = if self.inside && i.efx {
            self.occlusion.map(|o| o.filters())
        } else {
            None
        };
        i.filter = occluded.map_or(LowPass::NONE, |(d, _)| d);
        i.send = if i.efx && self.reverb.is_some() {
            occluded.map_or(1.0, |(_, room)| room.gain)
        } else {
            0.0
        };
    }

    // ------------------------------------------------------------------ mixing

    /// Renders `out.len() / 2` frames of interleaved stereo and moves the sounds on.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let rate = self.config.sample_rate as f32;
        self.wet.clear();
        self.wet.resize(out.len() / 2, 0.0);
        for i in &mut self.instances {
            i.voice.mix_fx(
                out,
                Some(&mut self.wet),
                i.gain,
                i.pitch,
                rate,
                i.filter,
                i.send,
            );
        }
        if let Some(reverb) = &mut self.reverb {
            for (n, w) in self.wet.iter().enumerate() {
                let y = reverb.tick(*w);
                out[n * 2] += y[0];
                out[n * 2 + 1] += y[1];
            }
        }
    }
}

/// The gain in each ear of a sound from `[right, forward]` (a unit direction, or zero for a sound
/// at the listener), as the game's OpenAL Soft 1.20.1 (`OpenAL64.dll`) gives it on stereo output
/// without HRTF: first-order horizontal ambisonics, N3D, with its stereo decoder
/// `W 0.5, Y ±0.288675, X 0.0552306` (read from the DLL). A sound to one side is silent in the
/// other ear; one in front is a little louder than one behind.
fn ears([right, forward]: [f32; 2]) -> [f32; 2] {
    let n3d = 3f32.sqrt();
    let (y, x) = (-right * n3d, forward * n3d);
    let (w, side, front) = (0.5, 0.288_675_13, 0.055_230_564);
    [w + side * y + front * x, w - side * y + front * x]
}

fn clamp_unit(v: f32) -> f32 {
    if v >= 0.0 { v.min(1.0) } else { 0.0 }
}

/// Whether a sound component is brought up to date this frame (IDA `cSoundManager` update): with
/// a stride of 1 or less every one is; otherwise those within 20 m of the listener are, and the
/// others one frame in `stride`, taking turns by their index (`counter` counts 0 to `stride - 1`).
pub fn component_due(index: usize, counter: usize, stride: usize, distance_sq: f32) -> bool {
    stride <= 1 || distance_sq < 400.0 || index % stride == counter
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = sub(a, b);
    dot(d, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Curve;
    use crate::proxy::{Chain, Group, Loop, Modifier, Oneshot, PlayState};

    struct Mem;
    impl SampleSource for Mem {
        fn load(&self, _path: &str) -> Option<Arc<Sample>> {
            Some(Arc::new(Sample {
                rate: 1000,
                channels: 1,
                data: vec![16384; 1000],
                loop_points: None,
            }))
        }
    }

    fn sound(looped: bool) -> Sound {
        Sound {
            name: "s".into(),
            kind: SoundKind::Single,
            looped,
            priority: 50,
            volume: 1.0,
            volume_variation: 0.0,
            pitch: 1.0,
            pitch_variation: 0.0,
            start_distance: 50.0,
            end_distance: f32::MAX,
            group: None,
            samples: vec![(1.0, "a.dav".into())],
        }
    }

    fn control() -> ProxyControl {
        ProxyControl {
            class: "cGenericAudioControl".into(),
            revision: Revision::Version2,
            activation_distance: 100.0,
            sounds: vec![sound(true), sound(false)],
            curves: vec![Curve {
                name: "c".into(),
                points: vec![(0.0, 0.0), (1.0, 1.0)],
            }],
            chains: vec![Chain {
                name: "c".into(),
                modifiers: vec![Modifier {
                    kind: ModifierKind::Volume,
                    controller: "Vol".into(),
                    global: false,
                    curve: Some(0),
                }],
            }],
            groups: vec![Group {
                name: "g".into(),
                max_instances: 1,
                action: GroupAction::StopOldest,
            }],
            loops: vec![],
            oneshots: vec![],
            ambient_loops: vec![],
            ambient_oneshots: vec![],
        }
    }

    fn shot(trigger: Trigger, value: f32) -> Oneshot {
        Oneshot {
            name: "o".into(),
            play_state: PlayState::BOTH,
            sound: Some(1),
            chain: None,
            controller: "X".into(),
            trigger,
            value,
            gate_time: 0.0,
            group: None,
        }
    }

    fn system(c: ProxyControl) -> (SoundSystem, ProxyId) {
        let mut s = SoundSystem::new(Config::default(), Box::new(Mem));
        let id = s.add_proxy(Arc::new(c), SourceState::default());
        (s, id)
    }

    /// Steps `X` to each value and counts the sounds started at each step.
    fn fires(trigger: Trigger, v: f32, path: &[f32]) -> Vec<usize> {
        let mut c = control();
        c.oneshots.push(shot(trigger, v));
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", path[0]);
        s.update(0.01);
        let mut out = Vec::new();
        for x in &path[1..] {
            let before = s.stats().instances;
            s.set_controller(id, "X", *x);
            s.update(0.01);
            out.push(s.stats().instances - before);
        }
        out
    }

    #[test]
    fn oneshot_past_a_value() {
        assert_eq!(
            fires(Trigger::ValueIncreasePast, 1.0, &[0.0, 0.5, 1.0, 2.0]),
            [0, 1, 0]
        );
        assert_eq!(
            fires(Trigger::ValueDecreasePast, 1.0, &[2.0, 1.5, 1.0, 0.0]),
            [0, 1, 0]
        );
        assert_eq!(
            fires(Trigger::ValueMovesPast, 1.0, &[0.0, 2.0, 0.0]),
            [1, 1]
        );
    }

    #[test]
    fn oneshot_every_multiple() {
        assert_eq!(
            fires(
                Trigger::EveryTriggerValueIncreasing,
                1.0,
                &[0.0, 0.5, 1.2, 1.5, 2.0]
            ),
            [0, 1, 0, 1]
        );
        assert_eq!(
            fires(
                Trigger::EveryTriggerValueMovingPast,
                1.0,
                &[0.0, 1.5, 2.0, 0.5]
            ),
            [1, 1, 1]
        );
        // The game's quirk, kept: going down from a value that is not a multiple skips the
        // nearest multiple below it (1.5 -> 0.5 passes 1.0 without a sound).
        assert_eq!(
            fires(Trigger::EveryTriggerValueDecreasing, 1.0, &[1.5, 0.5]),
            [0]
        );
    }

    #[test]
    fn oneshot_changing_is_gated() {
        let mut c = control();
        let mut o = shot(Trigger::ValueIsChanging, 0.0);
        o.gate_time = 1.0;
        c.oneshots.push(o);
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.0);
        s.update(0.1);
        s.set_controller(id, "X", 1.0);
        s.update(0.1);
        assert_eq!(s.stats().instances, 1);
        s.set_controller(id, "X", 2.0);
        s.update(0.1);
        assert_eq!(s.stats().instances, 1, "inside the gate");
        s.set_controller(id, "X", 3.0);
        s.update(1.5);
        assert_eq!(s.stats().instances, 2);
    }

    #[test]
    fn loop_in_range_starts_and_stops() {
        let mut c = control();
        c.loops.push(Loop {
            name: "l".into(),
            play_state: PlayState::BOTH,
            sound: Some(0),
            chain: Some(0),
            controller: "X".into(),
            condition: Condition::ValueInRange,
            start: 0.5,
            end: 1.0,
            gate_time: 0.0,
            group: None,
        });
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0);
        s.set_controller(id, "X", 0.7);
        s.update(0.01);
        assert_eq!(s.stats().instances, 1);
        s.update(0.01);
        assert_eq!(s.stats().instances, 1, "keeps going");
        s.set_controller(id, "X", 1.5);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0);
    }

    #[test]
    fn play_state_gates_and_cuts() {
        let mut c = control();
        c.loops.push(Loop {
            name: "l".into(),
            play_state: PlayState::OUTSIDE_ONLY,
            sound: Some(0),
            chain: None,
            controller: "X".into(),
            condition: Condition::ValueInRange,
            start: 0.0,
            end: 1.0,
            gate_time: 0.0,
            group: None,
        });
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.5);
        s.update(0.01);
        assert_eq!(s.stats().instances, 1);
        s.set_in_cab(true);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0);
    }

    #[test]
    fn modifier_chain_scales_volume() {
        let mut c = control();
        c.loops.push(Loop {
            name: "l".into(),
            play_state: PlayState::BOTH,
            sound: Some(0),
            chain: Some(0),
            controller: "X".into(),
            condition: Condition::ValueInRange,
            start: 0.0,
            end: 1.0,
            gate_time: 0.0,
            group: None,
        });
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.5);
        s.set_controller_both(id, "Vol", 0.5);
        s.update(0.01);
        let g = s.instances[0].gain[0];
        // Source at the listener: full distance gain; volume 0.5; no direction, so W alone.
        let expect = 0.5 * 0.5;
        assert!(
            (g[0] - expect).abs() < 1e-3 && (g[1] - expect).abs() < 1e-3,
            "{g:?}"
        );
    }

    #[test]
    fn each_volume_factor_is_held_to_its_range_before_the_product() {
        let mut c = control();
        c.curves[0].points = vec![(0.0, 0.0), (1.0, 4.0)];
        c.chains[0].modifiers.push(Modifier {
            kind: ModifierKind::LinearVolume,
            controller: "Lin".into(),
            global: false,
            curve: None,
        });
        c.loops.push(Loop {
            name: "l".into(),
            play_state: PlayState::BOTH,
            sound: Some(0),
            chain: Some(0),
            controller: "X".into(),
            condition: Condition::ValueInRange,
            start: 0.0,
            end: 1.0,
            gate_time: 0.0,
            group: None,
        });
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.5);
        // The curve gives 4, which counts as 1, not 4; and a linear 3 counts as 1 too.
        s.set_controller_both(id, "Vol", 1.0);
        s.set_controller_both(id, "Lin", 0.25);
        s.update(0.01);
        let quarter = s.instances[0].gain[0][0];
        s.set_controller_both(id, "Lin", 3.0);
        s.update(0.01);
        let full = s.instances[0].gain[0][0];
        assert!((quarter * 4.0 - full).abs() < 1e-3, "{quarter} {full}");
        assert!(full <= 0.5 + 1e-3, "{full}");
    }

    #[test]
    fn groups_stop_the_oldest() {
        let mut c = control();
        c.sounds[1].group = Some(0);
        c.oneshots.push(shot(Trigger::ValueIsChanging, 0.0));
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.0);
        s.update(0.01);
        for k in 1..4 {
            s.set_controller(id, "X", k as f32);
            s.update(0.01);
            assert_eq!(s.stats().instances, 1);
        }
    }

    #[test]
    fn far_proxies_sleep() {
        let mut c = control();
        c.oneshots.push(shot(Trigger::ValueIsChanging, 0.0));
        let (mut s, id) = system(c);
        s.set_source(
            id,
            SourceState {
                position: [500.0, 0.0, 0.0],
                ..SourceState::default()
            },
        );
        s.set_controller_both(id, "X", 0.0);
        s.update(0.01);
        s.set_controller(id, "X", 1.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0);
        assert_eq!(s.stats().active_proxies, 0);
    }

    #[test]
    fn random_numbers_follow_the_games_generator() {
        let mut s = SoundSystem::new(Config::default(), Box::new(Mem));
        // seed 0 -> 2531011 -> (seed >> 16) & 0x7fff = 38
        let r = s.random(0.0, 1.0);
        assert!((r - 38.0 * 0.000_030_518_51).abs() < 1e-9);
    }

    #[test]
    fn panning_follows_openal_soft() {
        let close =
            |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
        assert!(
            close(ears([1.0, 0.0]), [0.0, 1.0]),
            "{:?}",
            ears([1.0, 0.0])
        );
        assert!(close(ears([-1.0, 0.0]), [1.0, 0.0]));
        assert!(close(ears([0.0, 1.0]), [0.595_66, 0.595_66]));
        assert!(close(ears([0.0, -1.0]), [0.404_34, 0.404_34]));
        assert!(close(ears([0.0, 0.0]), [0.5, 0.5]));
    }

    #[test]
    fn the_quietest_sound_loses_its_voice() {
        let mut s = SoundSystem::new(
            Config {
                max_voices: 1,
                ..Config::default()
            },
            Box::new(Mem),
        );
        assert!(s.play_direct("a.dav", 1.0).is_some());
        assert_eq!(s.stats().instances, 1);
        // Equal importance is allowed to replace.
        assert!(s.play_direct("b.dav", 1.0).is_some());
        assert_eq!(s.stats().instances, 1);
    }

    fn ambient(controller: &str, start: f32, end: f32) -> crate::Ambient {
        crate::Ambient {
            play_state: PlayState::BOTH,
            sound: Some(1),
            chain: None,
            weathers: [true; 4],
            seasons: [true; 4],
            delay: 5.0,
            delay_variation: 0.0,
            start_minute: 8 * 60,
            end_minute: 18 * 60,
            controller: controller.into(),
            start,
            end,
        }
    }

    #[test]
    fn ambient_allows_by_clock_weather_and_season() {
        let mut a = ambient("", 0.0, 0.0);
        a.weathers = [true, false, false, false];
        a.seasons = [false, true, false, false];
        assert!(a.allows(480, 0, 1));
        assert!(a.allows(1080, 0, 1), "the end minute is included");
        assert!(!a.allows(479, 0, 1));
        assert!(!a.allows(1081, 0, 1));
        assert!(!a.allows(600, 1, 1));
        assert!(!a.allows(600, 0, 0));
        assert!(
            !a.allows(600, 4, 1),
            "a weather outside 0..3 allows nothing"
        );
        assert!(!a.allows(600, 0, 4));
    }

    #[test]
    fn ambient_loop_follows_clock_and_controller() {
        let mut c = control();
        c.sounds[1].looped = true;
        c.ambient_loops.push(ambient("People", 1.0, 50.0));
        let (mut s, id) = system(c);
        s.set_time_of_day(12.0 * 3600.0);
        s.set_controller_both(id, "People", 10.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 1);
        s.set_controller(id, "People", 80.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0, "out of the controller's range");
        s.set_controller(id, "People", 10.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 1);
        s.set_time_of_day(20.0 * 3600.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0, "after the end hour");
    }

    #[test]
    fn ambient_oneshot_waits_its_delay_then_repeats() {
        let mut c = control();
        c.ambient_oneshots.push(ambient("", 0.0, 0.0));
        let (mut s, _id) = system(c);
        s.set_time_of_day(9.0 * 3600.0);
        s.update(0.01);
        assert_eq!(s.stats().instances, 0);
        s.update(4.0);
        assert_eq!(s.stats().instances, 0, "not due before the delay");
        s.update(1.5);
        assert_eq!(s.stats().instances, 1);
    }

    #[test]
    fn bank_volumes_follow_the_group_mask() {
        let mut c = control();
        c.loops.push(Loop {
            name: "l".into(),
            play_state: PlayState::BOTH,
            sound: Some(0),
            chain: None,
            controller: "X".into(),
            condition: Condition::ValueInRange,
            start: 0.0,
            end: 1.0,
            gate_time: 0.0,
            group: None,
        });
        let (mut s, id) = system(c);
        s.set_controller_both(id, "X", 0.5);
        s.set_ambient_volume(0.5);
        s.update(0.01);
        let plain = s.instances[0].gain[0][0];
        s.set_group_mask(id, 7);
        s.update(0.01);
        let masked = s.instances[0].gain[0][0];
        assert!((masked - plain * 0.5).abs() < 1e-4, "{plain} {masked}");
    }

    #[test]
    fn pause_fades_in_half_a_second() {
        let (mut s, _) = system(control());
        s.set_paused(true);
        s.update(0.25);
        assert!((s.globals.get("PauseVolume").unwrap() - 0.5).abs() < 1e-6);
        s.update(0.5);
        assert_eq!(s.globals.get("PauseVolume"), Some(0.0));
        s.set_paused(false);
        s.update(0.25);
        assert!((s.globals.get("PauseVolume").unwrap() - 0.5).abs() < 1e-6);
        s.update(0.5);
        assert_eq!(s.globals.get("PauseVolume"), Some(1.0));
    }

    #[test]
    fn time_of_day_becomes_minutes() {
        let (mut s, _) = system(control());
        s.set_time_of_day(13.0 * 3600.0 + 7.0 * 60.0 + 59.0);
        assert_eq!(s.globals.get("Minutes_Since_Midnight"), Some(787.0));
    }

    #[test]
    fn components_far_away_take_turns() {
        assert!(component_due(3, 0, 1, 1e6));
        assert!(component_due(3, 0, 4, 399.0));
        assert!(!component_due(3, 0, 4, 400.0));
        assert!(component_due(4, 0, 4, 400.0));
    }
}
