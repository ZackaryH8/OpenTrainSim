//! How fast a train gets away, stops and goes (spec: `ai-traffic.md`, "What a train can do").

/// Newtons in a pound-force: `MaxForce` is in thousands of them.
const POUND_FORCE: f32 = 4.448_22;

/// What a train is given where its blueprints say nothing of use, such as a steam engine's as long
/// as its simulation is not read: braking and pulling, m/s², and going, m/s.
const FALLBACK: Performance = Performance {
    acceleration: 0.25,
    deceleration: 0.5,
    top_speed: 27.0,
};

/// What one vehicle adds to its train.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hauled {
    /// Tonnes, with what it carries.
    pub mass: f32,
    /// `MaxForce`, thousands of pounds-force. 0 for one without an engine.
    pub max_force: f32,
    /// Its brake's greatest force, kN.
    pub brake_force: f32,
    /// `MaxSpeed` of its engine, m/s.
    pub max_speed: Option<f32>,
    /// Of its engine, kW. 0 where that is not known.
    pub power: f32,
    /// `RollingFrictionCoefficient`.
    pub rolling: f32,
}

/// What a whole train can do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Performance {
    /// m/s².
    pub acceleration: f32,
    /// m/s², above 0.
    pub deceleration: f32,
    /// m/s.
    pub top_speed: f32,
}

impl Performance {
    /// `drag` is the first vehicle's `DragCoefficient` times its width times its height.
    pub fn of(vehicles: &[Hauled], drag: f32) -> Self {
        let sum = |part: fn(&Hauled) -> f32| vehicles.iter().map(part).sum::<f32>();
        let mass = sum(|vehicle| vehicle.mass).max(1.0);
        let braking = sum(|vehicle| vehicle.brake_force) / (1.5 * mass);
        let speeds = vehicles.iter().filter_map(|vehicle| vehicle.max_speed);
        let fastest = speeds.fold(0.0, f32::max);
        let rolling = sum(|vehicle| vehicle.rolling * 9.8 * vehicle.mass * 1000.0);
        let pulling = sum(|vehicle| vehicle.max_force) * POUND_FORCE / (2.0 * mass);
        let or = |found: f32, else_this: f32| if found > 0.01 { found } else { else_this };
        let fastest = or(fastest, FALLBACK.top_speed);
        Self {
            acceleration: or(pulling, FALLBACK.acceleration),
            deceleration: or(braking, FALLBACK.deceleration),
            top_speed: balancing(
                fastest,
                sum(|vehicle| vehicle.power) * 1000.0,
                rolling,
                drag,
            ),
        }
    }
}

/// The speed up to `fastest` at which `power`, watts, is all used up by the rolling resistance,
/// newtons, and the air.
fn balancing(fastest: f32, power: f32, rolling: f32, drag: f32) -> f32 {
    /// Near enough, m/s.
    const CLOSE: f32 = 0.07;
    let needed = |speed: f32| (0.5 * 1.22 * 1.2 * drag * speed * speed + rolling) * speed;
    if power <= 0.0 || needed(fastest) <= power {
        return fastest;
    }
    let (mut slow, mut fast) = (0.0, fastest);
    while fast - slow > CLOSE {
        let middle = (slow + fast) / 2.0;
        if needed(middle) > power {
            fast = middle;
        } else {
            slow = middle;
        }
    }
    slow
}

/// The greatest speed from which a train that brakes at `deceleration` is down to `speed` after
/// `metres`.
pub fn braking_from(speed: f32, deceleration: f32, metres: f32) -> f32 {
    (speed * speed + 2.0 * deceleration * metres.max(0.0)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 100 t engine that pulls 60 000 lbf, with two 50 t wagons.
    fn train() -> Vec<Hauled> {
        let wagon = Hauled {
            mass: 50.0,
            brake_force: 45.0,
            ..Hauled::default()
        };
        let engine = Hauled {
            mass: 100.0,
            max_force: 60.0,
            brake_force: 60.0,
            max_speed: Some(40.0),
            ..Hauled::default()
        };
        vec![engine, wagon, wagon]
    }

    #[test]
    fn a_train_is_as_good_as_its_forces_and_mass() {
        let it = Performance::of(&train(), 0.0);
        assert!((it.acceleration - 60.0 * 4.44822 / 400.0).abs() < 1e-4);
        assert!((it.deceleration - 150.0 / 300.0).abs() < 1e-4);
        assert_eq!(it.top_speed, 40.0);
    }

    #[test]
    fn a_weak_engine_does_not_get_to_its_top_speed() {
        let mut vehicles = train();
        vehicles[0].power = 500.0;
        vehicles[1].rolling = 0.05;
        // 24.5 kN of rolling resistance use up 500 kW at 20.4 m/s.
        let it = Performance::of(&vehicles, 0.0);
        assert!((it.top_speed - 20.4).abs() < 0.1, "{}", it.top_speed);
    }

    #[test]
    fn without_brakes_or_vehicles_nothing_divides_by_zero() {
        let it = Performance::of(&[], 0.0);
        assert_eq!(it, FALLBACK);
    }

    #[test]
    fn braking_from_a_speed_takes_its_distance() {
        // 20 m/s at 0.5 m/s² takes 400 m.
        assert!((braking_from(0.0, 0.5, 400.0) - 20.0).abs() < 1e-4);
        assert_eq!(braking_from(7.0, 0.5, -3.0), 7.0);
    }
}
