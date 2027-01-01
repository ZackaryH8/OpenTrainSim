//! Playing instances: building one, giving it a voice, and refreshing its gains each update.

use std::f32::consts::FRAC_PI_2;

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
        let stereo = sample.channels >= 2;
        let outro = !sample.parts().outro.is_empty();
        let voice = Voice::new(sample, sound.looped);
        let ended = Arc::new(AtomicBool::new(voice.finished()));
        let route = Route {
            gains: [[0.0; 2]; 2],
            filter: LowPass::NONE,
            send: None,
        };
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
            stereo,
            outro,
            cut: false,
            ended: ended.clone(),
            direct: false,
            sound_name: sound.name.clone(),
            route,
            pitch: 1.0,
            told: (route, 1.0),
            efx: false,
        };
        self.refresh(&mut instance, true);
        let (route, pitch) = (instance.route, instance.pitch);
        instance.told = (route, pitch);
        self.admit(instance)?;
        self.link.push(Change::Start(Some(Box::new(Playing {
            id,
            voice,
            route,
            pitch,
            ended,
        }))));
        Some(id)
    }

    /// Gives an instance a voice, taking one from the least important sound if none is free.
    /// IDA `0x1807b1280`: a new sound that is less important than that one is the one that is lost.
    pub(super) fn admit(&mut self, instance: Instance) -> Option<InstanceId> {
        if !self.link.has_room() {
            return None;
        }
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
            let lost = self.instances.remove(lowest);
            self.link.push(Change::Cut(lost.id));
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
            if i.looped && i.outro {
                self.link.push(Change::StopLoop(id));
            } else {
                i.cut = true;
                self.link.push(Change::Cut(id));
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
        self.instances.retain(|i| !i.finished());
        let mut instances = std::mem::take(&mut self.instances);
        for i in &mut instances {
            self.refresh(i, false);
            let (route, pitch) = (i.route, i.pitch);
            if i.told != (route, pitch) {
                i.told = (route, pitch);
                let id = i.id;
                self.link.push(Change::Aim { id, route, pitch });
            }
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
        let mut sent = volume;
        let mut air = Tone::FLAT;
        let mut on_the_way = Tone::FLAT;
        // Where the sound comes from, in the listener's axes (right, up, forward). At the listener it
        // is straight ahead. Only a mono sample has a place: OpenAL Soft plays a stereo one as it
        // is, without distance, direction or Doppler shift.
        let mut toward = [0.0, 0.0, 1.0];
        let mono = !i.stereo;
        if mono && !i.direct && source.alive {
            let listener = self.listeners.first().copied().unwrap_or_default();
            // OpenAL's inverse-distance-clamped model. Version 2 controls leave the rest to
            // their modifier chains: roll-off 1 and no far limit.
            let (reference, rolloff, far) = match revision {
                Revision::Version2 => (i.start_distance, 1.0, f32::MAX),
                Revision::Legacy => (i.start_distance, 1.5, i.end_distance),
            };
            let rel = sub(source.position, listener.position);
            let d = length(rel);
            // A far limit nearer than the reference switches the clamping off.
            let clamped = if far >= reference {
                d.clamp(reference, far)
            } else {
                d
            };
            let denominator = reference + rolloff * (clamped - reference);
            if reference > 0.0 && denominator > 0.0 {
                volume *= reference / denominator;
            }
            // The air takes from the high frequencies on both ways; the sound sent to the room has
            // lost what the room's sound loses by then, but not what distance takes.
            let metres = (clamped - reference) * rolloff;
            if self.effects && metres > 0.0 {
                air.high = AIR.powf(metres);
            }
            if let Some(room) = &self.reverb {
                let denominator = reference + room.room_rolloff_factor * (clamped - reference);
                if reference > 0.0 && denominator > 0.0 {
                    sent *= reference / denominator;
                }
                if metres > 0.0 {
                    let (left, tone) = room.on_the_way(metres);
                    sent *= left;
                    on_the_way = tone;
                }
            }
            if d > f32::EPSILON {
                toward =
                    [listener.right, listener.up, listener.forward].map(|axis| dot(rel, axis) / d);
                let along = [-rel[0] / d, -rel[1] / d, -rel[2] / d];
                pitch *= doppler(dot(listener.velocity, along), dot(source.velocity, along));
            }
        }
        // A stereo sample's channels are heard from the sides.
        let from = if mono {
            [ambisonic(toward), [0.0; 4]]
        } else {
            [ambisonic([-1.0, 0.0, 0.0]), ambisonic([1.0, 0.0, 0.0])]
        };
        i.pitch = pitch;
        // Effects (IDA 0x180d151e0): in the cab with an occlusion, the direct sound and the send
        // are filtered; the send exists while a reverb is loaded.
        let (direct, room) = match self.occlusion {
            Some(occlusion) if self.effects && self.inside && i.efx => occlusion.filters(),
            _ => (LowPass::NONE, LowPass::NONE),
        };
        i.route = Route {
            gains: from.map(|channel| decode(channel).map(|ear| ear * volume)),
            filter: LowPass {
                gain: direct.gain,
                gain_hf: direct.gain_hf * air.high,
            },
            send: (self.effects && i.efx && self.reverb.is_some()).then(|| Send {
                gains: from.map(|channel| channel.map(|x| x * sent * room.gain)),
                tone: Tone {
                    high: room.gain_hf * air.high * on_the_way.high,
                    low: on_the_way.low,
                },
            }),
        };
    }
}

/// OpenAL's Doppler shift with the game's factor and speed of sound, for the speeds of the listener
/// and the source from the source towards the listener. A listener that outruns the sound hears
/// nothing move; a source that does is as fast as OpenAL Soft goes.
pub(super) fn doppler(listener: f32, source: f32) -> f32 {
    let (factor, c) = (0.75, 343.2);
    let (vl, vs) = (factor * listener, factor * source);
    if vl >= c {
        0.0
    } else if vs >= c {
        255.0
    } else {
        (c - vl) / (c - vs)
    }
}

/// A mono sound from the unit direction `[right, up, forward]` in first-order ambisonics (N3D), as
/// the game's OpenAL Soft 1.20.1 (`OpenAL64.dll`) places it on stereo output without HRTF. In the
/// front half the angle from straight ahead counts one and a half times, up to a full side. A sound
/// to one side is silent in the other ear.
pub(super) fn ambisonic([right, up, forward]: [f32; 3]) -> Four {
    let flat = right.hypot(forward);
    let mut angle = right.atan2(forward);
    if angle.abs() < FRAC_PI_2 {
        angle = (1.5 * angle).clamp(-FRAC_PI_2, FRAC_PI_2);
    }
    let flat = flat * 3f32.sqrt();
    [
        1.0,
        -angle.sin() * flat,
        up * 3f32.sqrt(),
        angle.cos() * flat,
    ]
}

/// What the air leaves of the high frequencies over a metre (OpenAL's -0.05 dB).
const AIR: f32 = 0.994_26;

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
