//! The brakes of a consist: brake force, cylinders, reservoirs and pipes, and failures.

use super::*;

impl Consist {
    /// Runs every vehicle's brake for one step and returns the force of each, kN.
    ///
    /// The first vehicle with a driver's valve works the pipe. Each tick its pressures and how
    /// far its brake is applied are handed from vehicle to vehicle outwards from it, with no lag
    /// (IDA 0x180c330b0 and 0x180c08ee0). A vehicle's force is the largest of its train brake,
    /// loco brake and dynamic brake. With no train brake gear anywhere the cars brake by the old
    /// lever x percent stand-in (Q17). In a train that nobody drives nothing is handed on: every
    /// brake works from its own pipe as it was left (spec: consist.md, rule 20).
    pub(super) fn brake_forces(&mut self, controls: Controls) -> Vec<f64> {
        let dt = STEP as f32;
        let emergency = controls
            .brake_lever
            .is_some_and(|lever| lever.state == controls::EMERGENCY);
        if emergency != self.in_emergency {
            self.in_emergency = emergency;
            self.emergency_events.push(if emergency {
                EmergencyEvent::Entered
            } else {
                EmergencyEvent::Left
            });
        }
        // A dual brake works on air unless some vehicle only has vacuum (IDA 0x180bea4c0).
        let use_air = !self.cars.iter().any(|car| {
            car.brake_gear
                .as_ref()
                .is_some_and(BrakeGear::is_vacuum_only)
        });
        let has_valve = |car: &Car| {
            car.brake_gear
                .as_ref()
                .is_some_and(|gear| gear.valve.is_some())
        };
        let lead = if self.unmanned {
            None
        } else if self.cars.get(self.driver).is_some_and(has_valve) {
            Some(self.driver)
        } else {
            self.cars.iter().position(has_valve)
        };
        for car in &mut self.cars {
            for gear in [&mut car.brake_gear, &mut car.loco_gear]
                .into_iter()
                .flatten()
            {
                gear.use_air = use_air;
                let floor = if controls.anti_slip {
                    car.anti_slip_pressure
                } else {
                    0.0
                };
                if let Some(air) = &mut gear.air {
                    air.state.target_cylinder = floor;
                }
            }
        }

        let mut forces = vec![0.0f32; self.cars.len()];
        let mut supply = 0.0;
        if let Some(lead) = lead {
            let mass = self.cars[lead].blueprint_mass();
            let gear = self.cars[lead].brake_gear.as_mut().expect("a gear");
            let valve = gear.valve.as_mut().expect("a valve");
            valve.run_compressor(dt);
            supply = valve.reservoir;
            gear.pipes.main = supply;
            forces[lead] = gear.step(dt, mass);
            let lever = controls.brake_lever.unwrap_or(controls::BrakeLever {
                state: 0,
                fraction: controls.brake.clamp(0.0, 1.0),
            });
            gear.work_valve(dt, lever, None);
        }
        // Outwards from the lead: backwards along the train, then forwards.
        let start = lead.unwrap_or(0);
        let behind = start + usize::from(lead.is_some())..self.cars.len();
        for order in [behind.collect::<Vec<_>>(), (0..start).rev().collect()] {
            let mut ahead: Option<(Pipes, f32)> = lead
                .and_then(|lead| self.cars[lead].brake_gear.as_ref())
                .map(|gear| (gear.pipes, gear.fraction()));
            for index in order {
                let car = &mut self.cars[index];
                let mass = car.blueprint_mass();
                let Some(gear) = &mut car.brake_gear else {
                    continue;
                };
                if let Some((pipes, fraction)) = ahead {
                    gear.pipes = pipes;
                    gear.set_fraction(fraction);
                }
                forces[index] = gear.step(dt, mass);
                if ahead.is_some() {
                    ahead = Some((gear.pipes, gear.fraction()));
                }
            }
        }

        let any_gear = self.cars.iter().any(|car| car.brake_gear.is_some());
        let lever = controls.brake.clamp(0.0, 1.0);
        let mut totals = Vec::with_capacity(self.cars.len());
        for (index, (car, force)) in self.cars.iter_mut().zip(forces).enumerate() {
            let speed = self.speeds[index] as f32;
            // The game sets the full force once, from the blueprint's `Mass`: cargo adds none.
            let mass = car.blueprint_mass();
            let mut force = if any_gear {
                force
            } else {
                lever * car.brake * mass
            };
            if let Some(mut loco) = car.loco_gear.take() {
                // It brakes with the cylinder of the last step; the valves then set the next.
                force = force.max(loco.step(dt, mass));
                // Every loco with a loco brake works its own valve; only the driven vehicle's
                // lever is moved by the driver.
                let handle = if Some(index) == lead {
                    controls.loco_lever
                } else {
                    car.loco_lever
                };
                if let Some(handle) = handle {
                    let valve = car.brake_gear.as_mut().and_then(|g| g.valve.as_mut());
                    loco.work_valve(dt, handle, valve);
                }
                if let Some(train) = &car.brake_gear {
                    loco.follow_train_brake(train, supply);
                }
                car.loco_gear = Some(loco);
            }
            if let Some(dynamic) = &mut car.dynamic_brake {
                force = force.max(dynamic.step(dt, speed, controls.dynamic_brake));
            }
            totals.push(f64::from(force));
        }
        totals
    }

    /// The train brake of car `index`.
    pub(super) fn gear(&self, index: usize) -> Option<&BrakeGear> {
        self.cars.get(index).and_then(|car| car.brake_gear.as_ref())
    }

    /// The brake cylinder pressure (or vacuum chamber) of car `index`'s train brake, in the
    /// blueprint's units.
    pub fn cylinder(&self, index: usize) -> f32 {
        self.gear(index).map_or(0.0, BrakeGear::cylinder)
    }

    /// The loco brake cylinder pressure of car `index`.
    pub fn loco_cylinder(&self, index: usize) -> f32 {
        self.cars
            .get(index)
            .and_then(|car| car.loco_gear.as_ref())
            .map_or(0.0, BrakeGear::cylinder)
    }

    /// The pressures in the pipes at car `index`.
    pub fn pipes(&self, index: usize) -> Pipes {
        self.gear(index).map_or(Pipes::default(), |gear| gear.pipes)
    }

    /// The main reservoir of the first vehicle with a driver's valve, psi.
    pub fn reservoir(&self) -> f32 {
        self.cars
            .iter()
            .filter_map(|car| car.brake_gear.as_ref()?.valve.as_ref())
            .map(|valve| valve.reservoir)
            .next()
            .unwrap_or(0.0)
    }

    /// [`Self::cylinder`] in bar.
    pub fn cylinder_bar(&self, index: usize) -> f32 {
        self.cylinder(index) * BAR_PER_PSI
    }

    /// [`Self::reservoir`] in bar.
    pub fn reservoir_bar(&self) -> f32 {
        self.reservoir() * BAR_PER_PSI
    }

    /// The air brake pipe pressure at car `index`, bar.
    pub fn pipe_bar(&self, index: usize) -> f32 {
        self.pipes(index).air * BAR_PER_PSI
    }

    /// Sets the hand brake of car `index`, 0 to 1: each vehicle works its own `HandBrake`.
    pub fn set_hand_brake(&mut self, index: usize, setting: f32) {
        let Some(car) = self.cars.get_mut(index) else {
            return;
        };
        for gear in [&mut car.brake_gear, &mut car.loco_gear]
            .into_iter()
            .flatten()
        {
            gear.hand_brake = setting;
        }
    }

    /// Sets the `BRAKE_FADE` and `BRAKE_LOCK` failure values of car `index`'s train brake.
    pub fn set_brake_failure(&mut self, index: usize, fade: f32, lock: f32) {
        if let Some(gear) = self
            .cars
            .get_mut(index)
            .and_then(|car| car.brake_gear.as_mut())
        {
            gear.fade = fade;
            gear.lock = lock;
        }
    }
}
