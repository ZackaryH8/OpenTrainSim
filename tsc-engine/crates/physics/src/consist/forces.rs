//! The other forces on a consist: traction, the slope under it, and resistance.

use super::*;

impl Consist {
    /// Total force of the engines along the train, kN.
    pub(super) fn drive_force(&mut self, controls: Controls) -> f64 {
        // Forwards is the way the driver's vehicle faces.
        let facing = if self.cars.get(self.driver).is_some_and(|car| car.reversed) {
            -1.0
        } else {
            1.0
        };
        let direction = if controls.reverser > 0.0 {
            1.0
        } else if controls.reverser < 0.0 {
            -1.0
        } else {
            0.0
        } * facing;
        let throttle = controls.throttle.clamp(0.0, 1.0);
        for car in &mut self.cars {
            if let Some(Engine::Geared(engine)) = &mut car.engine {
                engine.update(
                    STEP as f32,
                    self.speed.abs() as f32,
                    throttle,
                    direction != 0.0,
                );
            }
        }
        let mut total = 0.0;
        let mut first = true;
        self.built.resize(self.cars.len(), 0.0);
        for (index, car) in self.cars.iter().enumerate() {
            let Some(engine) = &car.engine else { continue };
            // Brake cuts power (IDA 0x180bff7b0): either assembly's cylinder above the limit.
            let cut = car.power_cut.is_some_and(|limit| {
                [&car.brake_gear, &car.loco_gear]
                    .into_iter()
                    .flatten()
                    .any(|gear| gear.cylinder() > limit)
            });
            let mut wanted = car.pull(self.speed, throttle);
            if let Some((max_force, time)) = engine.ramp() {
                // Rising force builds up no faster than `MaxForce` per `TimeToGetToMaxForce`.
                let built = &mut self.built[index];
                let rise =
                    NEWTONS_PER_POUND_FORCE * max_force * STEP as f32 / time.max(f32::EPSILON);
                *built = if wanted > *built {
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
            let speed = self.speed.abs() as f32;
            let driving_on = force * self.speed as f32 > 0.0;
            let reduced = if driving_on && speed > 0.9 * top {
                force * (top - speed) / (0.1 * top)
            } else {
                force
            };
            total += f64::from(reduced);
        }
        if first {
            self.effort = 0.0;
        }
        total
    }

    /// Pull of gravity along the track, kN (spec: Gradient).
    pub(super) fn uniform_gradient_force(&self, slope: f32) -> f64 {
        if slope.is_nan() || slope.abs() < LEVEL_SLOPE {
            return 0.0;
        }
        let blueprint: f32 = self.cars.iter().map(Car::blueprint_mass).sum();
        f64::from(-slope * blueprint * GRAVITY)
    }

    /// Each bogie carries its share of the blueprint mass and has its own 1 in 150 limit.
    pub(super) fn bogie_gradient_force(&self, slopes: &[Vec<f32>]) -> f64 {
        let mut total = 0.0;
        for (car, slopes) in self.cars.iter().zip(slopes) {
            let share = car.blueprint_mass() / slopes.len().max(1) as f32;
            for &slope in slopes {
                if !slope.is_nan() && slope.abs() >= LEVEL_SLOPE {
                    total += f64::from(-slope * share * GRAVITY);
                }
            }
        }
        total
    }

    /// The rolling force and the drag per speed squared, summed over the cars, kN.
    pub(super) fn resistance(&self) -> (f64, f64) {
        let (mut rolling, mut drag) = (0.0, 0.0);
        let last = self.cars.len().saturating_sub(1);
        for (index, car) in self.cars.iter().enumerate() {
            rolling += f64::from(car.resistance.rolling * GRAVITY * car.total_mass());
            // The test uses each car's own direction of travel, not the train's.
            let own = if car.reversed {
                -self.speed
            } else {
                self.speed
            };
            let exposed = (index == 0 && own > 0.0) || (index == last && own < 0.0);
            let shape = if exposed { 1.0 } else { 0.6 };
            drag += f64::from(0.5 * 0.001_71 * car.resistance.drag * shape);
        }
        (rolling, drag)
    }
}
