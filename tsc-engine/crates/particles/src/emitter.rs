//! One emitter: when it lets particles out, and how they move.

use std::sync::Arc;

use glam::{DVec3, Vec3};
use world::EmitterSpec;

use crate::{Dice, Quality, Seat};

/// What scripts and the engine set on an emitter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Control {
    /// It lets particles out. Those that are out move on without it.
    pub active: bool,
    /// Seconds between releases; 0 for none.
    pub rate: f32,
    /// Multiplies the colour of the particles that start from now on.
    pub tint: [f32; 4],
    /// Multiplies the velocity of the blueprint.
    pub velocity: f32,
}

impl Control {
    /// As an emitter is before anything is set.
    pub fn of(spec: &EmitterSpec) -> Self {
        Self {
            active: true,
            rate: spec.rate,
            tint: [1.0; 4],
            velocity: 1.0,
        }
    }
}

/// A particle that is out.
#[derive(Debug, Clone)]
pub(crate) struct Particle {
    pub place: DVec3,
    velocity: Vec3,
    /// Radians a second.
    pub spin: f32,
    /// Half its side at the start, metres.
    pub size: f32,
    pub life: f32,
    /// On the emitter's clock.
    pub born: f64,
    pub tint: [f32; 4],
    /// Which of the texture's pictures it has, and for how long.
    pub picture: u32,
    pub shown: f32,
}

/// An emitter and its particles.
#[derive(Debug, Clone)]
pub struct Emitter {
    pub(crate) spec: Arc<EmitterSpec>,
    /// Empty until it is first worked, and then as long as the quality has it from then on.
    pub(crate) slots: Vec<Option<Particle>>,
    prepared: bool,
    pub(crate) live: usize,
    /// The slot filled last.
    pub(crate) cursor: usize,
    /// How many start at each release now, and how many when it starts again.
    remaining: i32,
    release: i32,
    /// Seconds until it starts again or stops.
    countdown: f32,
    pub(crate) clock: f64,
    /// What `clock` read at the last release.
    released: f64,
    /// It has neither stopped nor was it out of view when last looked at.
    pub(crate) awake: bool,
    /// Metres from the camera when it was last drawn.
    pub(crate) away: f32,
    /// The tile the camera was in when it was last worked.
    seen_from: Option<[i64; 2]>,
}

impl Emitter {
    pub fn new(spec: Arc<EmitterSpec>) -> Self {
        Self {
            remaining: spec.release,
            countdown: spec.restart_after,
            spec,
            slots: Vec::new(),
            prepared: false,
            live: 0,
            cursor: 0,
            release: 0,
            clock: 0.0,
            released: 0.0,
            awake: true,
            away: 0.0,
            seen_from: None,
        }
    }

    pub fn spec(&self) -> &EmitterSpec {
        &self.spec
    }

    /// Metres from the camera when it was last drawn.
    pub fn away(&self) -> f32 {
        self.away
    }

    /// How many particles are out.
    pub fn count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub(crate) fn prepare(&mut self, quality: Quality) {
        if !self.prepared {
            self.prepared = true;
            // No installed file asks for 1000.
            let most = quality.share(self.spec.most).clamp(0, 10_000);
            self.slots.resize(most as usize, None);
            self.release = quality.share(self.spec.release);
        }
    }

    /// `RestartEmitter`: releases are whole again, and one that stopped is ready to go on.
    pub fn restart(&mut self, quality: Quality) {
        self.prepare(quality);
        self.remaining = self.release;
        self.awake = true;
    }

    /// Releases get smaller until they start again or the emitter stops.
    fn roll_off(&mut self, control: &mut Control, seconds: f32) {
        if self.spec.roll_off <= 0 {
            return;
        }
        if self.remaining != 0 {
            self.remaining = self.remaining.saturating_sub(self.spec.roll_off);
        }
        if self.countdown != 0.0 {
            self.countdown -= seconds;
        }
        if self.countdown > 0.0 {
            return;
        }
        if self.spec.restarts {
            self.countdown = self.spec.restart_after;
            self.remaining = self.release;
        } else {
            self.countdown = 0.0;
            control.rate = 0.0;
            self.awake = false;
        }
    }

    /// Moves what is out on, from when the clock read `before`, and drops what is past its time.
    fn blow(&mut self, before: f64, seconds: f32, air: Vec3) {
        for slot in &mut self.slots {
            let Some(particle) = slot else { continue };
            if before >= particle.born + f64::from(particle.life) {
                *slot = None;
                self.live = self.live.saturating_sub(1);
                continue;
            }
            particle.shown += seconds;
            particle.place += (particle.velocity * seconds).as_dvec3();
            particle.velocity += (air - particle.velocity) * seconds;
        }
    }

    /// The next slot that is free after the one filled last, which itself does not count.
    fn free_slot(&self) -> Option<usize> {
        let count = self.slots.len();
        let slots = (1..count).map(|step| (self.cursor + step) % count);
        { slots }.find(|&slot| self.slots[slot].is_none())
    }
}

impl Seat<'_> {
    pub(crate) fn step(
        &mut self,
        wind: Vec3,
        seconds: f32,
        eye: DVec3,
        quality: Quality,
        dice: &mut Dice,
    ) {
        if !self.emitter.awake {
            return;
        }
        self.emitter.follow(eye);
        let part = if self.control.active {
            quality.released(self.place.distance(eye) as f32)
        } else {
            1.0
        };
        if part < 0.0 {
            return;
        }
        let emitter = &mut *self.emitter;
        let before = emitter.clock;
        emitter.clock += f64::from(seconds);
        emitter.roll_off(self.control, seconds);
        let air = wind * emitter.spec.resistance + Vec3::from(emitter.spec.gravity);
        emitter.blow(before, seconds, air);
        if self.control.active {
            self.release(part.min(1.0), dice);
        } else {
            emitter.released = emitter.clock;
        }
    }

    /// Lets out what has come due since the last release, `part` of it.
    fn release(&mut self, part: f32, dice: &mut Dice) {
        let passed = (self.emitter.clock - self.emitter.released) as f32;
        let rate = self.control.rate;
        if passed <= rate {
            return;
        }
        let due = passed / rate * self.emitter.remaining as f32 * part;
        let whole = lowest_bits(due.floor());
        for _ in 0..whole {
            if self.emitter.live >= self.emitter.slots.len() {
                break;
            }
            let Some(slot) = self.emitter.free_slot() else {
                break;
            };
            self.emitter.slots[slot] = Some(self.particle(dice));
            self.emitter.live += 1;
            self.emitter.cursor = slot;
        }
        // Those there was no room for count as out.
        if due > 0.0 {
            self.emitter.released += f64::from(passed * (whole as f32 / due));
        }
    }

    fn particle(&self, dice: &mut Dice) -> Particle {
        let spec = &self.emitter.spec;
        let size = spec.size + dice.within(spec.size * 0.1);
        let life = spec.life + dice.within(spec.life * 0.1);
        let mut velocity =
            self.axes * Vec3::from(spec.velocity) * self.control.velocity + self.velocity;
        if spec.variance != 0.0 {
            velocity += dice.direction() * spec.variance;
        }
        let spin = if spec.spin == 0.0 {
            0.0
        } else {
            dice.within(spec.spin)
        };
        let aside = spec.spread.map(|across| f64::from(dice.place(across)));
        Particle {
            place: self.place + DVec3::new(aside[0], 0.0, aside[1]),
            velocity,
            spin,
            size,
            life,
            born: self.emitter.clock,
            tint: self.control.tint,
            picture: 0,
            shown: 0.0,
        }
    }
}

impl Emitter {
    /// Drops its particles if the camera has jumped far since it was last worked. In the original
    /// the places they took stay lost (`cEmitter::Update`).
    fn follow(&mut self, eye: DVec3) {
        const TILE: f64 = 1024.0;
        const FAR: i64 = 8;
        let here = [eye.x, eye.z].map(|at| (at / TILE).floor() as i64);
        let jumped = self.seen_from.is_some_and(|there| {
            let apart = |axis: usize| here[axis].abs_diff(there[axis]);
            apart(0).max(apart(1)) > FAR.unsigned_abs()
        });
        if jumped {
            self.slots.fill(None);
        }
        self.seen_from = Some(here);
    }
}

/// A count as the original takes it: the lower half of a 64 bit number, so that one below 0 is a
/// huge one. Nothing for what is too large for that, as when the rate is 0.
fn lowest_bits(count: f32) -> u32 {
    let fits = count.abs() < i64::MAX as f32;
    if fits { count as i64 as u32 } else { 0 }
}
