//! The trains the player does not drive: standing on the route, moved by the computer, joined to the driven one and cut from it
//! (spec: `consist.md`, "When trains couple").

use dispatcher::{Hauled, Motion, Performance};
use physics::{Car, Contact};
use world::Compatibility;

use super::*;

mod coupling_jobs;

/// A train the player does not drive.
pub(super) struct Other {
    pub consist: Consist,
    pub fleet: Vec<Unit>,
    /// Its scripts are loaded.
    pub awake: bool,
    /// For how many more frames its scripts are told that it stands: see [`Drive::wake`].
    pub settling: u8,
    /// Metres it rolled since its wheels were last turned.
    pub moved: f64,
    /// How it goes with the computer driving it.
    pub able: Performance,
    /// Its head and tail lights, once it has set off.
    pub lit: Option<headlights::Driven>,
    /// It has a driver, though it may not have set off yet.
    pub manned: bool,
    /// Its speed at the last step, for the gauges.
    pub last_speed: f32,
    /// What it sounds like, while it is heard.
    pub sound: Option<TrainSound>,
    /// The number of its sound while that is being read.
    pub sound_asked: Option<u64>,
}

impl Other {
    /// What the sound needs of its vehicles.
    pub fn voices(&self) -> Vec<AudioVehicle> {
        self.fleet.iter().map(Unit::voice).collect()
    }

    /// Gives its scripts the speed of each vehicle.
    pub fn tell_speeds(&self) {
        for (index, unit) in self.fleet.iter().enumerate() {
            let facing = if unit.flipped { -1.0 } else { 1.0 };
            let state = &mut unit.object.borrow_mut().state;
            state.speed = if self.settling > 0 {
                0.0
            } else {
                self.consist.car_speed(index) as f32 * facing
            };
        }
    }
}

/// What a train can do, from what its blueprints say (`cConsist::CalculatePerformance`).
fn able(consist: &Consist, fleet: &[Unit]) -> Performance {
    let hauled = consist.cars.iter().map(|car| {
        let (max_force, max_speed, power) = match &car.engine {
            Some(Engine::Electric(it)) => (it.max_force, Some(it.max_speed), 0.0),
            Some(Engine::Diesel(it)) => (it.max_force, Some(it.max_speed), it.power),
            Some(Engine::Geared(it)) => (it.max_force, Some(it.max_speed), 0.0),
            None => (0.0, None, 0.0),
        };
        Hauled {
            mass: car.mass + car.cargo,
            max_force,
            brake_force: car.brake * car.mass,
            max_speed: max_speed.map(|mph| mph * 0.447_04),
            power,
            rolling: car.resistance.rolling,
        }
    });
    let hauled: Vec<_> = hauled.collect();
    let mut drag = 0.0;
    if let (Some(unit), Some(car)) = (fleet.first(), consist.cars.first()) {
        let size = &unit.opened.blueprint;
        drag = car.resistance.drag * size.collision_width * size.collision_height;
    }
    Performance::of(&hauled, drag)
}

/// Whether an engine of the train needs electricity.
fn needs_wires(consist: &Consist) -> bool {
    let electric = |car: &Car| matches!(car.engine, Some(Engine::Electric(_)));
    consist.cars.iter().any(electric)
}

/// How two trains go together when one end of the driven one meets an end of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Join {
    /// The driven train is counted from its other end first.
    pub turn_own: bool,
    /// The other is.
    pub turn_other: bool,
    /// The other then goes in front, not behind.
    pub ahead: bool,
}

impl Join {
    /// `own_front`: it is the front of the driven train that meets; `other_front` likewise.
    pub fn of(own_front: bool, other_front: bool) -> Self {
        Self {
            turn_own: own_front && other_front,
            turn_other: !own_front && !other_front,
            ahead: own_front && !other_front,
        }
    }

    /// Joins two lists, front to back, as the trains are; `turn` turns one thing round.
    pub fn apply<T>(self, own: &mut Vec<T>, mut other: Vec<T>, turn: impl Fn(&mut T)) {
        if self.turn_own {
            own.reverse();
            own.iter_mut().for_each(&turn);
        }
        if self.turn_other {
            other.reverse();
            other.iter_mut().for_each(&turn);
        }
        if self.ahead {
            std::mem::swap(own, &mut other);
        }
        own.append(&mut other);
    }
}

/// Which of the vehicles asked for can be cut off, in the order to do it. A cut is in front of
/// the vehicle at its index; those further from the driver come first, so that a cut leaves the
/// others' places alone (`cConsistManager::Update`).
pub fn cutting_order(mut cuts: Vec<usize>, driver: usize) -> Vec<usize> {
    cuts.sort_unstable();
    cuts.dedup();
    let behind = cuts.partition_point(|&cut| cut <= driver);
    // A cut ahead of the driver takes what is before it away, and those left count from there.
    let mut order: Vec<usize> = cuts[behind..].iter().rev().copied().collect();
    let mut gone = 0;
    for &cut in &cuts[..behind] {
        order.push(cut - gone);
        gone = cut;
    }
    order
}

impl Drive {
    /// Adds trains standing on the route, their brakes on. Those that cannot be read are left out;
    /// returns which are there.
    pub fn add_trains(&mut self, trains: &[Vec<Vehicle>]) -> Vec<bool> {
        let there = trains
            .iter()
            .map(|vehicles| {
                let opened = self.open_other(vehicles);
                match opened {
                    Ok(other) => {
                        self.others.push(other);
                        true
                    }
                    Err(error) => {
                        eprintln!("a train is left out: {error}");
                        false
                    }
                }
            })
            .collect();
        self.list_trains();
        there
    }

    /// Takes a train off the route.
    pub fn remove_train(&mut self, other: usize) {
        if other < self.others.len() {
            self.take_other(other);
            self.list_trains();
        }
    }

    /// Takes a train out of the list, its sound off.
    fn take_other(&mut self, other: usize) -> Other {
        let mut train = self.others.remove(other);
        if let (Some(audio), Some(mut sound)) = (&mut self.audio, train.sound.take()) {
            audio.silence(&mut sound);
        }
        train
    }

    fn open_other(&mut self, vehicles: &[Vehicle]) -> Result<Other> {
        let mut consist = self.opener.consist(vehicles)?;
        consist.park();
        let fleet = vehicles
            .iter()
            .map(|vehicle| self.opener.unit(vehicle, None))
            .collect::<Result<Vec<_>>>()?;
        let able = able(&consist, &fleet);
        Ok(Other {
            consist,
            fleet,
            able,
            awake: false,
            settling: 0,
            moved: 0.0,
            lit: None,
            manned: false,
            last_speed: 0.0,
            sound: None,
            sound_asked: None,
        })
    }

    /// Tells the script host which vehicles are in one train.
    pub(super) fn list_trains(&mut self) {
        let others = self.others.iter().map(|other| &other.fleet);
        let trains = std::iter::once(&self.fleet).chain(others);
        self.host
            .set_consists(trains.map(|fleet| fleet.iter().map(Unit::listed).collect::<Vec<_>>()));
    }

    /// Loads the scripts of a train that has come into view. Their looks (numbers, loads) are the
    /// work of their scripts.
    ///
    /// The game loads them with the scenario, while every train stands. Scripts count on that: the
    /// first update of the controls moves them all to their defaults, whatever a script did before
    /// (spec: `controls.md`, rule 3a), so the AP Class 365 that is loaded on the move would never
    /// get its tail lamps off. It is told that it stands until that is over.
    ///
    /// They are all loaded in one frame, though that takes a few milliseconds: a message along the
    /// train (`SendConsistMessage`) is lost on a vehicle whose script is not there yet, so none may
    /// have its first `Update` before the last has had its `Initialise`.
    pub fn wake(&mut self, other: usize) {
        let Some(train) = self.others.get_mut(other).filter(|train| !train.awake) else {
            return;
        };
        train.awake = true;
        for unit in &mut train.fleet {
            unit.start_engine(train.manned);
            unit.object.borrow_mut().state.near_camera = true;
            unit.load_script(&mut self.host, ScriptKind::Engine);
        }
        if self.resumed {
            self.host.resume_vehicles(&objects(&train.fleet));
        } else {
            train.settling = 2;
            train.tell_speeds();
        }
        // Ahead of when it is heard, or coupled to the driven train.
        if let Some(audio) = &mut self.audio {
            train.sound_asked = Some(audio.order_train(train.voices()));
        }
        self.show_log();
    }

    /// The vehicles of a train: `None` is the driven one.
    pub(super) fn units(&self, train: Option<usize>) -> &[Unit] {
        match train {
            None => &self.fleet,
            Some(other) => self.others.get(other).map_or(&[], |other| &other.fleet),
        }
    }

    fn consist_of(&self, train: Option<usize>) -> Option<&Consist> {
        match train {
            None => Some(&self.consist),
            Some(other) => Some(&self.others.get(other)?.consist),
        }
    }

    /// The running numbers of a train, front to back.
    pub fn numbers(&self, train: Option<usize>) -> Vec<String> {
        self.units(train).iter().map(Unit::number).collect()
    }

    /// How far each vehicle of a train stands from the next.
    pub fn gaps_of(&self, train: Option<usize>) -> &[f64] {
        self.consist_of(train).map_or(&[], Consist::gaps)
    }

    /// The speed of a train at its front, metres per second forwards.
    pub fn speed_of(&self, train: Option<usize>) -> f64 {
        self.consist_of(train).map_or(0.0, |c| c.end_speed(true))
    }

    /// Whether a train without a driver rolls.
    pub fn is_rolling(&self, other: usize) -> bool {
        let train = self.others.get(other);
        train.is_some_and(|other| !other.consist.is_still())
    }

    /// Moves a train without a driver on and returns how far its front went.
    pub fn roll(&mut self, other: usize, seconds: f64, slope: f32) -> f64 {
        let Some(train) = self.others.get_mut(other) else {
            return 0.0;
        };
        let levers = Controls::default();
        let moved = train.consist.advance(seconds, levers, slope);
        train.moved += moved;
        train.tell_speeds();
        moved
    }

    /// As [`Self::abilities`], of a train that is not on the route yet.
    pub fn performance_of(&mut self, vehicles: &[Vehicle]) -> Result<(Performance, bool)> {
        let train = self.open_other(vehicles)?;
        Ok((train.able, needs_wires(&train.consist)))
    }

    /// As [`Self::abilities`], of the player's train.
    pub fn own_abilities(&self) -> (Performance, bool) {
        (able(&self.consist, &self.fleet), needs_wires(&self.consist))
    }

    /// Moves the player's train as the computer drives it.
    pub fn carry_driven(&mut self, speed: f32) {
        let speed = f64::from(speed);
        self.consist.start_moving(self.fleet.iter().map(|_| speed));
    }

    /// What a train without the player can do, and whether it needs electricity.
    pub fn abilities(&self, other: usize) -> Option<(Performance, bool)> {
        let train = self.others.get(other)?;
        Some((train.able, needs_wires(&train.consist)))
    }

    /// Moves a train the computer drives: all its vehicles go as fast as each other.
    pub fn carry(&mut self, other: usize, motion: Motion) {
        if let Some(train) = self.others.get_mut(other) {
            let speed = f64::from(motion.speed);
            train
                .consist
                .start_moving(train.fleet.iter().map(|_| speed));
            train.moved += f64::from(motion.metres);
            train.tell_speeds();
        }
    }

    /// Lights the ends of a train the computer drives; `leading` is whether its front goes first,
    /// or `None` if nobody drives it.
    pub fn light_ends(&mut self, other: usize, leading: Option<bool>) {
        let Some(train) = self.others.get_mut(other) else {
            return;
        };
        if train.lit.as_ref().map(|lit| lit.front) == leading {
            if let Some(lit) = &mut train.lit {
                lit.held = true;
            }
            return;
        }
        train.lit = leading.map(|front| {
            let flipped: Vec<_> = train.fleet.iter().map(|unit| unit.flipped).collect();
            let maximum = |unit: &Unit| unit.object.borrow().controls.maximum("Headlights");
            // ASSUMPTION(Q126): its driver sits in the first vehicle with the control.
            let maximum = if front {
                train.fleet.iter().find_map(maximum)
            } else {
                train.fleet.iter().rev().find_map(maximum)
            };
            // An engine without the control counts as one that does not go to 2.
            let engine = train.consist.cars.iter().any(|car| car.engine.is_some());
            let request = headlights::Request::Driving {
                forward: front != flipped.first().copied().unwrap_or(false),
                state: headlights::driven_state(maximum.or(engine.then_some(0.0))),
            };
            headlights::Driven {
                front,
                channels: request.channels(&flipped, 0),
                held: true,
            }
        });
    }

    /// The computer has no way to go on by for a train: its lights stay as they are, and are left
    /// to its scripts.
    pub fn leave_lights(&mut self, other: usize) {
        let train = self.others.get_mut(other);
        if let Some(lit) = train.and_then(|train| train.lit.as_mut()) {
            lit.held = false;
        }
    }

    /// Stops a train at the end of the track.
    pub fn halt_other(&mut self, other: usize) {
        if let Some(train) = self.others.get_mut(other) {
            train.consist.halt();
        }
    }

    /// Two trains whose ends face each other, `gap` metres apart. The ends are the front if true.
    pub fn contact(
        &self,
        (first, first_front): (Option<usize>, bool),
        (second, second_front): (Option<usize>, bool),
        gap: f32,
    ) -> Option<Contact> {
        let outwards = |train, front: bool| {
            let speed = self.consist_of(train)?.end_speed(front);
            Some(if front { speed } else { -speed })
        };
        Some(Contact {
            gap: f64::from(gap),
            first: outwards(first, first_front)?,
            second: -outwards(second, second_front)?,
        })
    }

    /// The ends push against each other.
    pub fn push(
        &mut self,
        (first, first_front): (Option<usize>, bool),
        (second, second_front): (usize, bool),
    ) {
        let Some(first) = first else {
            if let Some(other) = self.others.get_mut(second) {
                self.consist
                    .push(first_front, &mut other.consist, second_front);
            }
            return;
        };
        if let Ok([one, two]) = self.others.get_disjoint_mut([first, second]) {
            one.consist
                .push(first_front, &mut two.consist, second_front);
        }
    }

    /// Whether the couplings of the driven train and another can be joined where they meet.
    pub fn compatibility(&self, own_front: bool, (other, front): (usize, bool)) -> Compatibility {
        let end = |units: &[Unit], front: bool| {
            let unit = if front { units.first() } else { units.last() };
            unit.and_then(|unit| unit.coupling(front)).cloned()
        };
        Compatibility::between(
            end(&self.fleet, own_front).as_ref(),
            end(self.units(Some(other)), front).as_ref(),
            self.couple_any,
        )
    }

    /// Couples another train to the driven one (`cConsistManager::Couple`). Its number is free
    /// afterwards: those after it move up.
    pub fn couple(&mut self, own_front: bool, (other, other_front): (usize, bool), gap: f32) {
        if other >= self.others.len() {
            return;
        }
        // Its vehicles act as the player's from now on.
        self.wake(other);
        let mut other = self.take_other(other);
        let join = Join::of(own_front, other_front);
        if join.turn_own {
            self.consist.reverse();
        }
        if join.turn_other {
            other.consist.reverse();
        }
        let kept = (0..self.fleet.len()).map(Some).collect::<Vec<_>>();
        let mut sounds = kept;
        join.apply(&mut sounds, vec![None; other.fleet.len()], |_| {});
        let joint = if join.ahead {
            other.fleet.len()
        } else {
            self.fleet.len()
        };
        join.apply(&mut self.fleet, other.fleet, |unit| {
            unit.flipped = !unit.flipped;
        });
        let coupler = coupler_between(
            self.fleet[joint - 1].coupling(false),
            self.fleet[joint].coupling(true),
        );
        let gap = f64::from(gap);
        if join.ahead {
            self.consist.join_ahead(other.consist, coupler, gap);
        } else {
            self.consist.join_behind(other.consist, coupler, gap);
        }
        for unit in &self.fleet {
            unit.object.borrow_mut().state.is_player = true;
            unit.load_script(&mut self.host, ScriptKind::EngineSim);
        }
        self.regroup(&sounds);
        if let Some(audio) = &mut self.audio {
            audio.coupling(joint, true);
        }
    }

    /// Whether the coupling in front of a vehicle is one that is never undone.
    pub fn is_fixed(&self, at: usize) -> bool {
        let coupling = self.fleet.get(at).and_then(|unit| unit.coupling(true));
        coupling.is_some_and(world::CouplingBlueprint::is_fixed)
    }

    /// Cuts the driven train in front of the vehicle at `at` (`cConsistManager::AttemptUncoupling`).
    /// The part without the driver becomes the last of the other trains. Returns whether that is
    /// the part ahead; `None` if nothing can be cut there.
    pub fn uncouple(&mut self, at: usize) -> Option<bool> {
        if self.is_fixed(at) {
            return None;
        }
        let ahead = at <= self.driver;
        let consist = self.consist.split(at)?;
        let mut fleet = self.fleet.split_off(at);
        if ahead {
            std::mem::swap(&mut fleet, &mut self.fleet);
        }
        for unit in &fleet {
            unit.object.borrow_mut().state.is_player = false;
        }
        self.others.push(Other {
            // Nobody drives it.
            able: Performance::of(&[], 0.0),
            lit: None,
            consist,
            fleet,
            awake: true,
            settling: 0,
            moved: 0.0,
            manned: false,
            last_speed: 0.0,
            sound: None,
            sound_asked: None,
        });
        let first = if ahead { at } else { 0 };
        let sounds: Vec<_> = (first..first + self.fleet.len()).map(Some).collect();
        self.regroup(&sounds);
        if let Some(audio) = &mut self.audio {
            audio.coupling(if ahead { 0 } else { self.fleet.len() }, false);
        }
        Some(ahead)
    }

    /// Brings everything that goes by the vehicles' places in the train up to date. `sounds` has
    /// for each vehicle its place before, if it was in this train.
    fn regroup(&mut self, sounds: &[Option<usize>]) {
        // The places of the vehicles are others now, so the old cab cannot be kept in view.
        self.enter_cab();
        let in_own_cab = self.inside.seat.vehicle == self.driver;
        self.driver = self.consist.driver;
        if in_own_cab {
            self.inside.seat = self.seat();
        } else {
            self.look_from(self.seat());
            self.enter_cab();
        }
        self.length = self.fleet.iter().map(|unit| unit.opened.length()).sum();
        self.bogie_slopes = None;
        self.line = None;
        // The ends of the train may be other vehicles now.
        self.headlights = None;
        self.list_trains();
        let vehicles: Vec<_> = self.fleet.iter().map(Unit::voice).collect();
        if let Some(audio) = &mut self.audio {
            audio.regroup(&self.opener.library, &vehicles, sounds);
        }
    }

    /// The driven train derailed, and why.
    pub fn derail(&mut self, reason: &str) {
        self.consist.halt();
        self.derailed = true;
        if let Some(audio) = &mut self.audio {
            audio.stop_reverb();
        }
        self.scenario.borrow_mut().train_derailed(reason);
    }
}

impl Opened {
    pub(super) fn length(&self) -> f32 {
        (self.blueprint.front_pivot - self.blueprint.back_pivot).abs()
    }
}

impl Unit {
    /// What the sound needs of it.
    pub(super) fn voice(&self) -> AudioVehicle {
        AudioVehicle {
            path: self.path.clone(),
            blueprint: self.opened.blueprint.clone(),
            flipped: self.flipped,
            disabled: self.object.borrow().state.is_dead,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each vehicle as a number, negative when it faces the back.
    fn joined(own_front: bool, other_front: bool) -> Vec<i32> {
        let mut own = vec![1, 2];
        Join::of(own_front, other_front).apply(&mut own, vec![5, 6], |car| *car = -*car);
        own
    }

    #[test]
    fn trains_join_as_the_ends_that_meet() {
        assert_eq!(joined(true, false), [5, 6, 1, 2]);
        assert_eq!(joined(false, true), [1, 2, 5, 6]);
        // Front to front turns the driven train round, back to back the other.
        assert_eq!(joined(true, true), [-2, -1, 5, 6]);
        assert_eq!(joined(false, false), [1, 2, -6, -5]);
    }

    #[test]
    fn cuts_far_from_the_driver_come_first() {
        assert_eq!(cutting_order(vec![3, 5, 3], 1), [5, 3]);
        // In front of the driver the numbers left count from the cut before.
        assert_eq!(cutting_order(vec![4, 2], 4), [2, 2]);
        assert_eq!(cutting_order(vec![1, 6, 3], 3), [6, 1, 2]);
        assert_eq!(cutting_order(vec![], 0), Vec::<usize>::new());
    }
}
