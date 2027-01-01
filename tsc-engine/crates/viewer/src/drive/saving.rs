//! Saving how the trains run and what their scripts have set, and going on from it
//! (spec: `save-load.md`).

use saves::Archive;

use super::*;

/// The vehicles' objects, as the script host knows them.
pub(super) fn objects(fleet: &[Unit]) -> Vec<script::ObjectRef> {
    fleet.iter().map(|unit| unit.listed().0).collect()
}

impl Aws {
    fn keep(&mut self, archive: &mut Archive) {
        let mut braking = *self == Self::Braking;
        let mut warning = match self {
            Self::Warning(left) => Some(*left),
            _ => None,
        };
        archive.value("braking", &mut braking);
        archive.value("warning", &mut warning);
        *self = match warning {
            _ if braking => Self::Braking,
            Some(left) => Self::Warning(left),
            None => Self::Idle,
        };
    }
}

impl Unit {
    fn keep(&mut self, archive: &mut Archive) {
        self.object.borrow_mut().keep(archive);
        archive.each("load", &mut self.loads, |archive, load| load.keep(archive));
    }
}

/// How a train moves, and its vehicles.
fn keep_train(archive: &mut Archive, consist: &mut Consist, fleet: &mut [Unit]) {
    archive.section("physics", |archive| consist.keep(archive));
    archive.each("vehicle", fleet, |archive, unit| unit.keep(archive));
}

impl Drive {
    /// The game is about to be saved, which the vehicles' scripts are told first.
    pub fn before_saving(&mut self) {
        self.host.save();
        self.show_log();
    }

    /// Saves the trains, the scenario's script and the driving, or puts them back. The same trains
    /// have to be there, in the same order.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.section("driven", |archive| {
            keep_train(archive, &mut self.consist, &mut self.fleet);
        });
        if archive.is_reading() {
            self.look_from(self.seat());
            self.enter_cab();
        }
        archive.each("train", &mut self.others, |archive, other| {
            keep_train(archive, &mut other.consist, &mut other.fleet);
        });
        archive.section("script", |archive| {
            self.scenario.borrow_mut().keep(archive);
        });
        archive.section("aws", |archive| self.aws.keep(archive));
        archive.section("conduct", |archive| self.conduct.keep(archive));
        archive.value("derailed", &mut self.derailed);
        archive.value("last-throttle", &mut self.last_throttle);
    }

    /// The driven train is on the move as the scenario starts (spec: "Rolling starts"). The other
    /// trains and the scenario's script are not told of anything.
    pub fn start_rolling(&mut self, start: &world::RollingStart) {
        self.consist.start_moving(start.speeds());
        // Vehicles without controls or without holds are not in the lists.
        let mut controls = start.controls.iter();
        let mut cargo = start.cargo.iter();
        for unit in &mut self.fleet {
            let mut object = unit.object.borrow_mut();
            if object.controls.names().next().is_some()
                && let Some(saved) = controls.next()
            {
                let saved = saved.iter().map(|saved| (saved.value, saved.target));
                object.controls.take_over(saved);
            }
            if !unit.loads.is_empty()
                && let Some(levels) = cargo.next()
            {
                for (load, level) in unit.loads.iter_mut().zip(levels) {
                    load.fill(*level);
                }
            }
        }
        self.host.resume_vehicles(&objects(&self.fleet));
        self.show_log();
    }

    /// Everything of a saved game is back: tells the scripts so.
    pub fn resume(&mut self) {
        self.resumed = true;
        let awake = self.others.iter().filter(|other| other.awake);
        let awake = awake.flat_map(|other| objects(&other.fleet));
        let vehicles: Vec<_> = objects(&self.fleet).into_iter().chain(awake).collect();
        self.host.resume_vehicles(&vehicles);
        self.host.resume_scenario();
        self.show_log();
    }

    /// What each vehicle of a train is: its blueprint file, whether it faces the back, its
    /// number, and whether it is an engine out of use.
    pub fn stock(&self, train: Option<usize>) -> Vec<(PathBuf, bool, String, bool)> {
        let units = self.units(train).iter();
        units
            .map(|unit| {
                let disabled = unit.object.borrow().state.is_dead;
                (unit.path.clone(), unit.flipped, unit.number(), disabled)
            })
            .collect()
    }
}
