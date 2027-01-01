//! The other forces on a consist: traction, the slope under it, and resistance.

use super::*;

impl Consist {
    /// Whether the driver faces the back of the train, which is forwards for the reverser
    /// (`cRailVehicle::getDriveDirection`).
    pub fn driver_turned(&self) -> bool {
        let reversed = self.cars.get(self.driver).is_some_and(|car| car.reversed);
        reversed != self.rear_cab
    }

    /// The force of each car's engine along the train, kN.
    pub(super) fn drive_forces(&mut self, controls: Controls) -> Vec<f64> {
        let facing = if self.driver_turned() { -1.0 } else { 1.0 };
        let direction = if controls.reverser > 0.0 {
            1.0
        } else if controls.reverser < 0.0 {
            -1.0
        } else {
            0.0
        } * facing;
        let throttle = controls.throttle.clamp(0.0, 1.0);
        for (car, speed) in self.cars.iter_mut().zip(&self.speeds) {
            if let Some(Engine::Geared(engine)) = &mut car.engine {
                engine.update(STEP as f32, speed.abs() as f32, throttle, direction != 0.0);
            }
        }
        let mut forces = vec![0.0; self.cars.len()];
        let mut first = true;
        self.built.resize(self.cars.len(), 0.0);
        for (index, car) in self.cars.iter().enumerate() {
            let Some(engine) = &car.engine else { continue };
            let own_speed = self.speeds[index];
            // Brake cuts power (IDA 0x180bff7b0): either assembly's cylinder above the limit.
            let cut = car.power_cut.is_some_and(|limit| {
                [&car.brake_gear, &car.loco_gear]
                    .into_iter()
                    .flatten()
                    .any(|gear| gear.cylinder() > limit)
            });
            let mut wanted = car.pull(own_speed, throttle);
            if let Some((max_force, time)) = engine.ramp() {
                // Rising force builds up no faster than `MaxForce` per `TimeToGetToMaxForce`.
                // With no time the game takes `dt` of what is left, each step.
                let built = &mut self.built[index];
                let rise = if time > 0.0 {
                    NEWTONS_PER_POUND_FORCE * max_force * STEP as f32 / time
                } else {
                    (wanted - *built) * STEP as f32
                };
                *built = if wanted > *built && max_force > 0.0 {
                    wanted.min(*built + rise)
                } else {
                    wanted
                };
                wanted = *built;
            }
            let force = if cut { 0.0 } else { direction * wanted };
            if first {
                let max = NEWTONS_PER_POUND_FORCE * engine.max_force();
                self.effort = if max > 0.0 { force / max } else { 0.0 };
                first = false;
            }
            if !car.powered {
                continue;
            }
            // Near top speed the force fades, and above it pushes back.
            let top = engine.max_speed() / MPH_FACTOR;
            let speed = own_speed.abs() as f32;
            let driving_on = force * own_speed as f32 > 0.0;
            let reduced = if driving_on && speed > 0.9 * top {
                force * (top - speed) / (0.1 * top)
            } else {
                force
            };
            forces[index] = f64::from(reduced);
        }
        if first {
            self.effort = 0.0;
        }
        forces
    }

    /// Pull of gravity on each car along the track, kN (spec: Gradient).
    pub(super) fn uniform_gradient_forces(&self, slope: f32) -> Vec<f64> {
        self.cars
            .iter()
            .map(|car| slope_force(slope, car.blueprint_mass()))
            .collect()
    }

    /// Each bogie carries its share of the blueprint mass and has its own 1 in 150 limit.
    pub(super) fn bogie_gradient_forces(&self, slopes: &[Vec<f32>]) -> Vec<f64> {
        self.cars
            .iter()
            .zip(slopes)
            .map(|(car, slopes)| {
                let share = car.blueprint_mass() / slopes.len().max(1) as f32;
                slopes.iter().map(|&slope| slope_force(slope, share)).sum()
            })
            .collect()
    }

    /// The rolling force and the drag per speed squared of each car, kN.
    pub(super) fn resistances(&self) -> Vec<(f64, f64)> {
        let last = self.cars.len().saturating_sub(1);
        self.cars
            .iter()
            .zip(&self.speeds)
            .enumerate()
            .map(|(index, (car, &speed))| {
                let rolling = f64::from(car.resistance.rolling * GRAVITY * car.total_mass());
                // The test uses each car's own direction of travel, not the train's.
                let own = if car.reversed { -speed } else { speed };
                let exposed = (index == 0 && own > 0.0) || (index == last && own < 0.0);
                let shape = if exposed { 1.0 } else { 0.6 };
                let drag = f64::from(0.5 * 0.001_71 * car.resistance.drag * shape);
                (rolling, drag)
            })
            .collect()
    }
}

/// Pull of gravity on `mass` tonnes, kN: none where the track counts as level.
fn slope_force(slope: f32, mass: f32) -> f64 {
    if slope.is_nan() || slope.abs() < LEVEL_SLOPE {
        0.0
    } else {
        f64::from(-slope * mass * GRAVITY)
    }
}
