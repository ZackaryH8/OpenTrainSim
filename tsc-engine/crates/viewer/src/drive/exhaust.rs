//! The emitters of vehicles, and what engines do with them: switching them with the engine, and
//! the puffs of a steam engine's chimney (spec: `particles.md`, "Engines").

use particles::{Control, Emitter, Quality, Seat};

use super::*;
use crate::audio::{self, Chuffs};

/// An emitter of a vehicle.
pub struct Pipe {
    /// Which of the vehicle's children it is.
    child: usize,
    /// Its key in [`VehicleObject::emitters`], which scripts and the engine write to.
    key: String,
    /// It is right on the vehicle, so the engine switches it.
    direct: bool,
    /// From it to the vehicle, with nothing moved.
    at_rest: glam::Mat4,
    pub emitter: Emitter,
    control: Control,
    /// How many of a script's restarts it has done.
    restarts: u32,
    pub place: DVec3,
    axes: Mat3,
    velocity: Vec3,
    /// `ActivateEntity` has not switched it off.
    pub on: bool,
}

impl Pipe {
    pub fn seat(&mut self) -> Seat<'_> {
        Seat {
            emitter: &mut self.emitter,
            control: &mut self.control,
            place: self.place,
            axes: self.axes,
            velocity: self.velocity,
        }
    }
}

/// What a kind of vehicle has in the way of emitters.
pub(super) struct Exhausts {
    pub emitters: Vec<(usize, glam::Mat4, Arc<world::EmitterSpec>)>,
    /// When its steam sounds have it puff, if it has a chimney that puffs.
    pub chuffs: Vec<Chuffs>,
}

/// The chimney that puffs, by its name.
const STACK: &str = "Main Smoke Stack";

impl Exhausts {
    pub fn of(library: &Library, path: &Path, children: Option<&Children>) -> Self {
        let emitters = children.map(Children::emitters).unwrap_or_default();
        let puffs = emitters.iter().any(|(child, ..)| {
            let child = children.and_then(|children| children.get(*child));
            child.is_some_and(|child| child.depth == 0 && child.name == STACK)
        });
        Self {
            chuffs: if puffs {
                audio::chuffs(library, path)
            } else {
                Vec::new()
            },
            emitters,
        }
    }
}

/// The emitters of one vehicle, and how its engine last left them.
pub(super) struct Exhaust {
    pub pipes: Vec<Pipe>,
    /// The engine has been switched on, and is again after `ActivateEntity` had it off.
    started: bool,
    /// What `Startup` last made of the emitters.
    running: bool,
    /// It had a driver when it was switched on, so the door of its firebox works the light there.
    firebox: bool,
    /// Seconds that the puff from the chimney still lasts.
    puff: f32,
    /// Metres since each steam sound last chuffed.
    since: Vec<f32>,
}

impl Exhaust {
    pub fn new(exhausts: &Exhausts, list: &[script::Child]) -> Self {
        let pipes = exhausts.emitters.iter().map(|(child, at_rest, spec)| {
            let own = &list[*child];
            Pipe {
                child: *child,
                key: script::child_key(Some(list), &own.path, &own.name),
                direct: own.depth == 0,
                at_rest: *at_rest,
                control: Control::of(spec),
                emitter: Emitter::new(spec.clone()),
                restarts: 0,
                place: DVec3::ZERO,
                axes: Mat3::IDENTITY,
                velocity: Vec3::ZERO,
                on: false,
            }
        });
        let pipes: Vec<_> = pipes.collect();
        let stack = pipes.iter().find(|pipe| list[pipe.child].name == STACK);
        Self {
            // The original uses the emitter's own clock for this.
            puff: stack.map_or(0.0, |stack| stack.emitter.spec().restart_after),
            pipes,
            started: false,
            running: false,
            firebox: false,
            since: vec![0.0; exhausts.chuffs.len()],
        }
    }

    /// The key of the chimney that puffs.
    fn stack(&self, object: &VehicleObject) -> Option<&Pipe> {
        let children = object.children.as_deref()?;
        let named = |pipe: &&Pipe| pipe.direct && children[pipe.child].name == STACK;
        self.pipes.iter().find(named)
    }

    fn switch(&self, object: &mut VehicleObject, on: bool) {
        for pipe in self.pipes.iter().filter(|pipe| pipe.direct) {
            if let Some(emitter) = object.emitters.get_mut(&pipe.key) {
                emitter.active = on;
            }
        }
    }

    /// The engine is switched on, which is before its scripts are loaded.
    fn start(&mut self, object: &mut VehicleObject, manned: bool) {
        self.started = true;
        self.firebox = manned;
        if manned {
            object.controls.set_target("Startup", 1.0);
        } else {
            self.running = false;
            self.switch(object, false);
        }
    }

    /// Runs the engine's part for a frame at `speed`. `scripted`: its script has the emitters to
    /// itself. `chuffs` is what its steam sounds have it puff by, and `away` the metres to the camera.
    fn work(
        &mut self,
        object: &mut VehicleObject,
        (manned, scripted): (bool, bool),
        (chuffs, away): (&[Chuffs], f32),
        speed: f32,
        seconds: f32,
    ) {
        if object.is_off(&[]) {
            self.started = false;
            return;
        }
        if !self.started {
            self.start(object, manned);
        }
        if manned && !object.state.is_dead {
            let startup = object.controls.value("Startup").filter(|_| !scripted);
            if let Some(startup) = startup
                && (startup > 0.0) != self.running
            {
                self.running = startup > 0.0;
                self.switch(object, self.running);
            }
            self.puff(object, (chuffs, away), speed.abs(), seconds);
        } else {
            object.controls.set_value("Startup", 0.0);
        }
        if let Some(door) = object.controls.value("FireboxDoor")
            && self.firebox
        {
            let children = object.children.clone();
            let light = children.as_deref().and_then(|children| {
                let lit = |child: &&script::Child| {
                    child.depth == 0 && child.name == "FireboxLight" && child.light.is_some()
                };
                let light = children.iter().find(lit)?;
                Some(script::child_key(Some(children), &light.path, &light.name))
            });
            if let Some(light) = light {
                let light = object.lights.entry(light).or_default();
                light.active = Some(door > 0.0);
                light.settled = true;
            }
        }
    }

    /// Lets the chimney puff with the wheels. The numbers are the original's, whatever the engine.
    fn puff(
        &mut self,
        object: &mut VehicleObject,
        (chuffs, away): (&[Chuffs], f32),
        speed: f32,
        seconds: f32,
    ) {
        /// Metres that a puff lasts, and from one to the next with two cylinders and six feet.
        const PUFF: f32 = 0.478_778_72;
        const APART: f32 = 1.436_336_2;
        /// So that rounding loses no frame of it.
        const SPARE: f32 = 1e-3;
        let Some(key) = self.stack(object).map(|pipe| pipe.key.clone()) else {
            return;
        };
        let Some(stack) = object.emitters.get_mut(&key) else {
            return;
        };
        // A script that wants it still sets a slow rate.
        if stack.rate > 10.0 {
            return;
        }
        (stack.active, stack.rate) = (true, 0.01);
        let mut chuffed = false;
        // A sound too far away to run does not chuff.
        let near = chuffs.iter().zip(&mut self.since);
        for (chuffs, since) in near.filter(|(chuffs, _)| away <= chuffs.heard) {
            *since += speed * seconds;
            chuffed |= *since >= chuffs.apart;
            *since %= chuffs.apart;
        }
        if !(speed > 0.1 && speed < 14.0) {
            return;
        }
        self.puff -= seconds;
        if chuffed {
            self.puff = PUFF / speed;
        }
        stack.active = self.puff > 0.0 && (self.puff * speed) % APART < PUFF + SPARE;
        if stack.active {
            stack.rate = (0.02 / speed).min(0.004);
        }
    }

    /// Takes in what scripts and the engine have set, and where the vehicle has its emitters now.
    fn ready(&mut self, object: &VehicleObject, axes: Mat3, velocity: Vec3, quality: Quality) {
        for pipe in &mut self.pipes {
            let Some(set) = object.emitters.get(&pipe.key) else {
                continue;
            };
            pipe.on = object
                .children
                .as_deref()
                .is_some_and(|list| !object.is_off(&list[pipe.child].path));
            pipe.control = Control {
                active: set.active,
                rate: set.rate,
                tint: set.colour,
                velocity: set.initial_velocity_multiplier,
            };
            if pipe.restarts != set.restarts {
                pipe.restarts = set.restarts;
                pipe.emitter.restart(quality);
            }
            let moved = object.follower.as_ref().map(|all| all.matrix(pipe.child));
            let to_vehicle = moved.map_or(pipe.at_rest, |m| glam::Mat4::from_cols_array_2d(&m));
            pipe.axes = axes * Mat3::from_mat4(to_vehicle);
            pipe.place =
                DVec3::from(object.position) + DVec3::from(axes * to_vehicle.w_axis.truncate());
            pipe.velocity = velocity;
        }
    }

    /// Passes on the rate, which is 0 for one that has run out, for the scripts to see.
    fn note(&self, object: &mut VehicleObject) {
        for pipe in &self.pipes {
            if let Some(emitter) = object.emitters.get_mut(&pipe.key) {
                emitter.rate = pipe.control.rate;
            }
        }
    }
}

impl Unit {
    /// Switches its engine on, if it is one. To be done before its scripts are loaded.
    pub(super) fn start_engine(&mut self, manned: bool) {
        if self.opened.blueprint.engine {
            self.exhaust.start(&mut self.object.borrow_mut(), manned);
        }
    }
}

impl Drive {
    /// The trains whose scripts run, each with whether it has a driver.
    fn running(&mut self) -> impl Iterator<Item = (&Consist, &mut Vec<Unit>, bool)> {
        let own = (&self.consist, &mut self.fleet, true);
        let others = self.others.iter_mut().filter(|other| other.awake);
        let others = others.map(|other| (&other.consist, &mut other.fleet, other.manned));
        std::iter::once(own).chain(others)
    }

    /// Lets the engines do with their emitters what they do each frame, and finds out where all of
    /// them are. `eye` is the camera.
    pub fn work_exhausts(&mut self, seconds: f32, eye: DVec3, quality: Quality) {
        for (consist, fleet, manned) in self.running() {
            for (index, unit) in fleet.iter_mut().enumerate() {
                let object = &mut *unit.object.borrow_mut();
                let speed = consist.car_speed(index) as f32;
                let kind = &unit.opened;
                if kind.blueprint.engine {
                    let away = DVec3::from(object.position).distance(eye) as f32;
                    let own = (manned, kind.blueprint.scripted_emitters);
                    unit.exhaust
                        .work(object, own, (&kind.exhausts.chuffs, away), speed, seconds);
                }
                let facing = if unit.flipped { -1.0 } else { 1.0 };
                let velocity = unit.axes.z_axis * speed * facing;
                unit.exhaust.ready(object, unit.axes, velocity, quality);
            }
        }
    }

    /// The emitters of the trains.
    pub fn pipes(&mut self) -> impl Iterator<Item = &mut Pipe> {
        let units = self.running().flat_map(|(_, fleet, _)| fleet);
        let pipes = units.flat_map(|unit| &mut unit.exhaust.pipes);
        pipes.filter(|pipe| pipe.on)
    }

    /// After the emitters have run: their scripts see which have run out.
    pub fn note_exhausts(&mut self) {
        for (_, fleet, _) in self.running() {
            for unit in fleet {
                unit.exhaust.note(&mut unit.object.borrow_mut());
            }
        }
    }
}

#[cfg(test)]
mod tests;
