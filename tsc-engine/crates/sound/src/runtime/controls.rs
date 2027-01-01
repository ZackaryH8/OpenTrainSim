//! Setting the listener, the volumes and the controllers, and adding or removing proxies.

use super::*;

impl Controllers {
    /// A new controller starts with previous 0, so a first non-zero value counts as a change.
    pub(super) fn set(&mut self, name: &str, v: f32) {
        match self.0.get_mut(name) {
            Some(c) => c.0 = v,
            None => {
                self.0.insert(name.to_owned(), (v, 0.0));
            }
        }
    }

    pub(super) fn set_both(&mut self, name: &str, v: f32) {
        self.0.insert(name.to_owned(), (v, v));
    }

    pub(super) fn add(&mut self, name: &str, v: f32) {
        match self.0.get_mut(name) {
            Some(c) => c.0 += v,
            None => {
                self.0.insert(name.to_owned(), (v, 0.0));
            }
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<f32> {
        self.0.get(name).map(|c| c.0)
    }

    pub(super) fn pair(&self, name: &str) -> Option<(f32, f32)> {
        self.0.get(name).copied()
    }

    pub(super) fn end_frame(&mut self) {
        for c in self.0.values_mut() {
            c.1 = c.0;
        }
    }
}

impl SoundSystem {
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

    /// Turns the effects on or off: the cab's occlusion, what the air takes from sounds far away, and
    /// the reverb. They are the game's option `SoundEAX`, which it starts without.
    pub fn set_effects(&mut self, on: bool) {
        self.effects = on;
        if !on {
            if std::mem::take(&mut self.has_room) {
                self.link.push(Change::Room(None));
            }
        } else if !self.has_room {
            self.tune_room();
        }
    }

    /// The reverb of the place the listener is in (the track's `cReverbEffectBlueprint`), or none.
    /// What sounds in the old one goes on.
    pub fn set_reverb(&mut self, reverb: Option<Reverb>) {
        if self.reverb != reverb {
            self.reverb = reverb;
            if self.effects {
                self.tune_room();
            }
        }
    }

    fn tune_room(&mut self) {
        let Some(reverb) = &self.reverb else { return };
        let change = if std::mem::replace(&mut self.has_room, true) {
            Change::Tune(*reverb)
        } else {
            let room = ReverbUnit::new(reverb, self.config.sample_rate as f32);
            Change::Room(Some(Box::new(room)))
        };
        self.link.push(change);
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
        // Asked for now, to be there by the time they are to play.
        for (_, path) in control.sounds.iter().flat_map(|sound| &sound.samples) {
            self.source.is_ready(path);
        }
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
        self.instances.iter().any(|i| i.id == id && !i.finished())
    }
}
