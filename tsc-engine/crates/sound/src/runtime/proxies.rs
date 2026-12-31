//! Running a proxy each update: its controls, ambient sounds, loops and one-shots, and when a sound is created.

use super::*;

impl SoundSystem {
    pub(super) fn update_proxy(&mut self, id: ProxyId) {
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

    pub(super) fn run_control(&mut self, id: ProxyId, proxy: &mut Proxy) {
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
    pub(super) fn ambient_clock(&self) -> (u32, i32, i32) {
        let g = |n: &str| self.globals.get(n).unwrap_or(0.0);
        (
            g("Minutes_Since_Midnight") as u32,
            g("Weather_Type") as i32,
            g("Current_Season") as i32,
        )
    }

    /// IDA `cAmbientAudioControl` activation (0x180d262a0): one oneshot that is allowed now is
    /// picked at random and scheduled.
    pub(super) fn ambient_activate(&mut self, proxy: &mut Proxy) {
        if let Some(pick) = self.pick_ambient(&proxy.control.clone()) {
            self.schedule_ambient(proxy, pick);
        }
    }

    /// IDA 0x180d26700: among the oneshots allowed now, a random one. (The game seeds its own
    /// generator from the performance counter here; the sound system's generator is used instead.)
    pub(super) fn pick_ambient(&mut self, control: &ProxyControl) -> Option<usize> {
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
    pub(super) fn schedule_ambient(&mut self, proxy: &mut Proxy, n: usize) {
        let a = &proxy.control.ambient_oneshots[n];
        let (delay, var) = (a.delay, a.delay_variation);
        let jitter = self.random(-var, var);
        proxy.ambient_next[n] = jitter + (self.time as f32 + delay);
    }

    /// IDA `cAmbientAudioControl` update (0x180d25e80), with `cAmbientSoundLooped` (0x180d258c0)
    /// and the oneshot's firing (0x180d25ca0).
    pub(super) fn run_ambient(&mut self, id: ProxyId, proxy: &mut Proxy) {
        let control = proxy.control.clone();
        let (minute, weather, season) = self.ambient_clock();
        for (n, a) in control.ambient_loops.iter().enumerate() {
            // Kept when it has finished, as in `run_loop`.
            let mut instance = proxy.ambient_instance[n];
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
    pub(super) fn run_loop(
        &mut self,
        id: ProxyId,
        proxy: &mut Proxy,
        n: usize,
        l: &crate::proxy::Loop,
    ) {
        let Some(sound) = l.sound else {
            return;
        };
        // A controller that does not exist (yet) leaves everything as it is.
        let Some((cur, prev)) = proxy.ctl.pair(&l.controller) else {
            return;
        };
        let now = self.time as f32;
        // A sound that has finished still holds its place: one that is not looped plays once each
        // time the condition starts to hold.
        let mut instance = proxy.loop_instance[n];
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
    pub(super) fn run_oneshot(
        &mut self,
        id: ProxyId,
        proxy: &mut Proxy,
        n: usize,
        o: &crate::proxy::Oneshot,
    ) {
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
        let up = |prev: f32| (truncate(prev / v).wrapping_add(1) as f32) * v;
        let down = |prev: f32| (truncate(prev / v).wrapping_sub(1) as f32) * v;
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

    /// IDA `kLoud::cSingleSampleSound` / `cRandomSampleSound` creation (0x1807af420).
    pub(super) fn create(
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
    pub(super) fn pick(&mut self, sound: &Sound) -> Option<String> {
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
    pub(super) fn group_allows(
        &mut self,
        proxy: &mut Proxy,
        control: &ProxyControl,
        g: usize,
    ) -> bool {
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
}

/// Cuts to a whole number as the processor does: what does not fit gives `i32::MIN`.
fn truncate(x: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&x) {
        x as i32
    } else {
        i32::MIN
    }
}
