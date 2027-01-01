//! Freight and fuel on the vehicles: what they weigh, what the engines burn, and filling and
//! emptying them at a transfer point (spec: `scenarios.md`, "Freight and fuel").

use saves::Archive;
use world::{Cargo, FuelUse, Hold, TransferPoint};

use super::*;

/// Seconds a crane takes over a container, whose own times are those of its animation.
// The spec has the clips: `MoveToContainer`, `MoveToTransfer` and `MoveToDefault`.
const CRANE: f32 = 30.0;

/// Slower than this, metres per second, a vehicle stands still.
const STANDING: f64 = 0.1;

/// What a vehicle's blueprints say about what it holds and burns.
pub(super) struct Stores {
    pub holds: Vec<Hold>,
    pub fuel: FuelUse,
}

/// One hold of a vehicle and what is in it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Load {
    hold: Hold,
    /// In the hold's own unit: tonnes of freight, kilograms of fuel.
    level: f32,
    /// What a transfer point adds each second, while one works on it.
    rate: Option<f32>,
}

impl Load {
    pub(super) fn keep(&mut self, archive: &mut Archive) {
        archive.value("level", &mut self.level);
        archive.value("rate", &mut self.rate);
        self.fill(self.level);
    }

    /// How much is in it, as a save of the game's own has it.
    pub(super) fn fill(&mut self, level: f32) {
        self.level = level.clamp(0.0, self.hold.capacity.max(0.0));
    }

    /// Whether `point` can start to work on it.
    fn takes(&self, point: &TransferPoint, filling: bool) -> bool {
        self.rate.is_none() && point.serves(&self.hold, self.level, filling)
    }

    /// Whether `point` fills it (rather than empties it) if nothing says which, or neither.
    fn offered(&self, point: &TransferPoint) -> Option<bool> {
        let filling = !self.hold.is_full(self.level);
        self.takes(point, filling).then_some(filling)
    }

    /// How full it is, 0 to 1, if `cargo` is what it holds.
    pub(super) fn share_of(&self, cargo: Cargo) -> Option<f32> {
        let hold = &self.hold;
        (hold.cargo == cargo && hold.capacity > 0.0).then_some(self.level / hold.capacity)
    }

    fn is_fuel(&self) -> bool {
        !matches!(self.hold.cargo, Cargo::Container | Cargo::Bulk)
    }

    fn tonnes(&self) -> f32 {
        self.level / if self.is_fuel() { 1000.0 } else { 1.0 }
    }

    /// A transfer goes on for `seconds`. It ends when the hold is full or empty.
    fn advance(&mut self, seconds: f32) {
        let Some(rate) = self.rate else { return };
        self.level = (self.level + rate * seconds).clamp(0.0, self.hold.capacity);
        if self.level <= 0.0 || self.level >= self.hold.capacity {
            self.rate = None;
        }
    }
}

/// The holds of a vehicle as it starts. `saved` is what a scenario says: whether its freight is
/// loaded, and the level of each hold. Without one the tanks are full and the wagons empty.
pub(super) fn loads(holds: &[Hold], saved: Option<&(bool, Vec<f32>)>) -> Vec<Load> {
    let load = |(at, &hold): (usize, &Hold)| {
        let mut load = Load {
            hold,
            level: 0.0,
            rate: None,
        };
        load.level = match saved {
            Some((_, levels)) if load.is_fuel() => levels.get(at).copied().unwrap_or(hold.capacity),
            Some((loaded, _)) => f32::from(u8::from(*loaded)) * hold.capacity,
            None => f32::from(u8::from(load.is_fuel())) * hold.capacity,
        };
        load.level = load.level.clamp(0.0, hold.capacity.max(0.0));
        load
    };
    holds.iter().enumerate().map(load).collect()
}

/// What the cargo of a vehicle weighs, tonnes.
pub(super) fn weight(loads: &[Load]) -> f32 {
    loads.iter().map(Load::tonnes).sum()
}

impl Drive {
    /// Burns fuel and works the transfers for `seconds`. Returns how much the driven engine used,
    /// as the score of a career counts it, and whether a vehicle was moved while it was loaded,
    /// which ends its transfer.
    pub(super) fn work_stores(&mut self, seconds: f32) -> (f32, bool) {
        let throttle = Controls::read(&self.controls()).throttle.abs();
        let mut used = 0.0;
        let mut moved = false;
        let speeds: Vec<f64> = (0..self.fleet.len())
            .map(|index| self.consist.car_speed(index).abs())
            .collect();
        for (index, unit) in self.fleet.iter_mut().enumerate() {
            let still = speeds[index] < STANDING;
            let mut object = unit.object.borrow_mut();
            let Some(car) = self.consist.cars.get_mut(index) else {
                continue;
            };
            let share = |rpm: [f32; 2]| match object.controls.value("RPM") {
                Some(now) if rpm[1] > rpm[0] => (now - rpm[0]) / (rpm[1] - rpm[0]),
                _ => throttle,
            };
            let fuel = &unit.opened.stores.fuel;
            let burnt = match &car.engine {
                Some(Engine::Electric(_)) | None => 0.0,
                Some(_) => fuel.at(share(fuel.rpm)) * seconds / 3600.0,
            };
            if index == self.driver {
                // An electric engine counts what it draws.
                let amps = object.controls.value("Ammeter").unwrap_or(0.0).abs();
                used = match &car.engine {
                    Some(Engine::Electric(_)) => amps * seconds * 1e-4,
                    _ => burnt,
                };
            }
            let mut tank = None;
            for load in &mut unit.loads {
                if load.rate.is_some() && !still {
                    load.rate = None;
                    moved = true;
                }
                load.advance(seconds);
                if load.hold.cargo == Cargo::Diesel {
                    load.level = (load.level - burnt).max(0.0);
                    tank = Some((load.level, load.hold.capacity));
                }
            }
            if let Some((level, capacity)) = tank {
                (object.state.fuel_level, object.state.fuel_capacity) = (level, capacity);
            }
            car.cargo = weight(&unit.loads);
        }
        (used, moved)
    }

    /// Whether `point` would fill the vehicle by itself, or empty it: a full hold is emptied, any
    /// other filled, if the point can do that. `None` while the train moves.
    pub fn offered(&self, vehicle: usize, point: &TransferPoint) -> Option<bool> {
        if self.consist.speed().abs() >= STANDING {
            return None;
        }
        let mut loads = self.fleet.get(vehicle)?.loads.iter();
        loads.find_map(|load| load.offered(point))
    }

    /// Starts to fill the vehicle at the place `point` (or, not `filling`, to empty it). False if
    /// it has nothing for the point to do, or does it already.
    pub fn transfer(&mut self, vehicle: usize, point: &TransferPoint, filling: bool) -> bool {
        let Some(unit) = self.fleet.get_mut(vehicle) else {
            return false;
        };
        let mut loads = unit.loads.iter_mut();
        let load = loads.find(|load| load.takes(point, filling));
        let Some(load) = load else { return false };
        let rate = match load.hold.cargo {
            Cargo::Container => load.hold.capacity / CRANE,
            _ => point.rate,
        };
        load.rate = Some(if filling { rate } else { -rate });
        true
    }

    /// The numbers of the vehicles being filled, or with `filling` false emptied.
    pub fn transferring(&self, filling: bool) -> Vec<String> {
        let works = |unit: &Unit| {
            let mut loads = unit.loads.iter();
            loads.any(|load| load.rate.is_some_and(|rate| (rate > 0.0) == filling))
        };
        let served = self.fleet.iter().filter(|unit| works(unit));
        served.map(|unit| unit.number()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAGON: Hold = Hold {
        cargo: Cargo::Bulk,
        capacity: 50.0,
    };
    const TANK: Hold = Hold {
        cargo: Cargo::Diesel,
        capacity: 1030.0,
    };

    #[test]
    fn a_wagon_starts_empty_and_a_tank_full() {
        let own = loads(&[WAGON, TANK], None);
        assert_eq!((own[0].level, own[1].level), (0.0, 1030.0));
        // The Class 166's three tanks add 3.09 t.
        assert!((weight(&own) - 1.03).abs() < 1e-6);
        let saved = loads(&[WAGON, TANK], Some(&(true, vec![0.0, 515.0])));
        assert!((weight(&saved) - 50.515).abs() < 1e-4);
        // Nonsense in a file does no harm.
        let odd = loads(&[TANK], Some(&(true, vec![-4.0])));
        assert_eq!(weight(&odd), 0.0);
    }

    #[test]
    fn a_point_takes_only_what_it_can_work_on() {
        let point = TransferPoint {
            cargo: Cargo::Bulk,
            rate: 4.0,
            loads: true,
            unloads: true,
        };
        let mut load = loads(&[WAGON], None).remove(0);
        assert!(load.takes(&point, true) && !load.takes(&point, false));
        load.rate = Some(4.0);
        assert!(!load.takes(&point, true));
        assert!(!loads(&[TANK], None)[0].takes(&point, false));
    }

    #[test]
    fn a_full_hold_is_emptied_and_any_other_filled() {
        let point = |loads, unloads| TransferPoint {
            cargo: Cargo::Bulk,
            rate: 4.0,
            loads,
            unloads,
        };
        let mut load = loads(&[WAGON], None).remove(0);
        let mut at = |level, point: TransferPoint| {
            load.fill(level);
            load.offered(&point)
        };
        assert_eq!(at(0.0, point(true, true)), Some(true));
        assert_eq!(at(20.0, point(true, true)), Some(true));
        assert_eq!(at(50.0, point(true, true)), Some(false));
        // Not if the point only does the other.
        assert_eq!(at(20.0, point(false, true)), None);
        assert_eq!(at(50.0, point(true, false)), None);
    }

    #[test]
    fn a_transfer_ends_when_the_hold_is_full() {
        let mut load = loads(&[WAGON], None).remove(0);
        load.rate = Some(4.0);
        load.advance(10.0);
        assert_eq!((load.level, load.rate), (40.0, Some(4.0)));
        load.advance(10.0);
        assert_eq!((load.level, load.rate), (50.0, None));
        load.rate = Some(-25.0);
        load.advance(2.0);
        assert_eq!((load.level, load.rate), (0.0, None));
    }
}
