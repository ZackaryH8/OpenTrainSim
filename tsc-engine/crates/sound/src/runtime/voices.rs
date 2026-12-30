//! Playing instances: building one, giving it a voice, refreshing its gains each update, and mixing.

use super::*;

impl SoundSystem {
    /// IDA `cSoundInstance` constructor (0x1807a8db0) and `play`.
    pub(super) fn build(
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
    pub(super) fn admit(&mut self, instance: Instance) -> Option<InstanceId> {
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
            let mut lost = self.instances.remove(lowest);
            lost.voice.cut();
            self.fading.push(lost);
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

    pub(super) fn update_instances(&mut self) {
        let gone = self.instances.extract_if(.., |i| i.voice.finished());
        self.fading.extend(gone.filter(|i| i.voice.fading()));
        let mut instances = std::mem::take(&mut self.instances);
        for i in &mut instances {
            self.refresh(i, false);
        }
        self.instances = instances;
    }

    /// IDA `0x1807a96c0`: distance and importance, the modifier chain, then the source's
    /// volume, pitch and place.
    pub(super) fn refresh(&self, i: &mut Instance, _first: bool) {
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

    /// Renders `out.len() / 2` frames of interleaved stereo and moves the sounds on.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let rate = self.config.sample_rate as f32;
        self.wet.clear();
        self.wet.resize(out.len() / 2, 0.0);
        for i in self.instances.iter_mut().chain(&mut self.fading) {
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
        self.fading.retain(|i| i.voice.fading());
        if let Some(reverb) = &mut self.reverb {
            for (n, w) in self.wet.iter().enumerate() {
                let y = reverb.tick(*w);
                out[n * 2] += y[0];
                out[n * 2 + 1] += y[1];
            }
        }
        self.limiter.process(out, rate);
    }
}

/// The gain in each ear of a sound from `[right, forward]` (a unit direction, or zero for a sound
/// at the listener), as the game's OpenAL Soft 1.20.1 (`OpenAL64.dll`) gives it on stereo output
/// without HRTF: first-order horizontal ambisonics, N3D, with its stereo decoder
/// `W 0.5, Y ±0.288675, X 0.0552306` (read from the DLL). A sound to one side is silent in the
/// other ear; one in front is a little louder than one behind.
pub(super) fn ears([right, forward]: [f32; 2]) -> [f32; 2] {
    let n3d = 3f32.sqrt();
    let (y, x) = (-right * n3d, forward * n3d);
    let (w, side, front) = (0.5, 0.288_675_13, 0.055_230_564);
    [w + side * y + front * x, w - side * y + front * x]
}

pub(super) fn clamp_unit(v: f32) -> f32 {
    if v >= 0.0 { v.min(1.0) } else { 0.0 }
}

pub(super) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

pub(super) fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = sub(a, b);
    dot(d, d)
}
