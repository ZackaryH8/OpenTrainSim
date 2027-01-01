//! Trains that meet, couple and part (spec: `consist.md`, "When trains couple").

use super::*;

/// Trains nearer than this may couple, metres.
const COUPLING_GAP: f64 = 0.1;
/// Both trains and the difference between them must be slower than this to couple, m/s.
const COUPLING_SPEED: f64 = 2.7;
/// Trains nearer than this can collide, metres.
const COLLISION_GAP: f64 = 0.5;
/// They do when they close at this speed or more, m/s.
const COLLISION_SPEED: f64 = 6.75;

/// Two trains that face each other on the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Metres between their coupling pivots; negative if they overlap.
    pub gap: f64,
    /// The speed of the first train towards the second, m/s.
    pub first: f64,
    /// The speed of the second train the same way.
    pub second: f64,
}

/// What comes of a [`Contact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meeting {
    /// Nothing but a push, if they touch.
    Bump,
    /// Near and slow enough to couple.
    Couple,
    /// Too hard: the player's train derails.
    Collision,
}

impl Contact {
    /// How fast the trains come together, m/s; negative if they part.
    pub fn closing(&self) -> f64 {
        self.first - self.second
    }

    pub fn meeting(&self) -> Meeting {
        let slow = |speed: f64| speed.abs() < COUPLING_SPEED;
        if self.gap < COUPLING_GAP && slow(self.first) && slow(self.second) && slow(self.closing())
        {
            Meeting::Couple
        } else if self.gap < COLLISION_GAP && self.closing().abs() >= COLLISION_SPEED {
            Meeting::Collision
        } else {
            Meeting::Bump
        }
    }
}

impl Consist {
    /// Adds the vehicles of `other` behind these, `gap` metres from the last. Every vehicle keeps
    /// its speed and brakes; the driver stays in this train.
    pub fn join_behind(&mut self, mut other: Self, coupler: Coupler, gap: f64) {
        if other.cars.is_empty() {
            return;
        }
        self.settle();
        other.settle();
        if !self.cars.is_empty() {
            self.couplers.push(coupler);
            self.gaps.push(coupler.limit(gap));
        }
        self.cars.append(&mut other.cars);
        self.speeds.append(&mut other.speeds);
        self.couplers.append(&mut other.couplers);
        self.gaps.append(&mut other.gaps);
        self.built.append(&mut other.built);
    }

    /// Adds the vehicles of `other` in front of these, its last `gap` metres from the first.
    pub fn join_ahead(&mut self, mut other: Self, coupler: Coupler, gap: f64) {
        let driver = other.cars.len() + self.driver;
        let own_rear_cab = self.rear_cab;
        let own = std::mem::replace(self, Self::new(Vec::new()));
        // What belongs to the driven train and not to its vehicles.
        other.spare = own.spare;
        other.acceleration = own.acceleration;
        other.effort = own.effort;
        other.in_emergency = own.in_emergency;
        other.emergency_events.clone_from(&own.emergency_events);
        other.unmanned = own.unmanned;
        other.join_behind(own, coupler, gap);
        other.driver = driver;
        other.rear_cab = own_rear_cab;
        *self = other;
    }

    /// Parts the train in front of vehicle `at` and returns the part the driver is not in, or
    /// `None` if there is nothing on one side. Both keep their speeds and brakes.
    pub fn split(&mut self, at: usize) -> Option<Self> {
        if at == 0 || at >= self.cars.len() {
            return None;
        }
        self.settle();
        let mut behind = Self::new(self.cars.split_off(at));
        behind.unmanned = true;
        behind.speeds = self.speeds.split_off(at);
        behind.couplers = self.couplers.split_off(at);
        behind.gaps = self.gaps.split_off(at);
        behind.built = self.built.split_off(at);
        // The coupler that is undone.
        self.couplers.pop();
        self.gaps.pop();
        if self.driver < at {
            return Some(behind);
        }
        behind.unmanned = false;
        let mut ahead = Self::new(std::mem::take(&mut self.cars));
        ahead.unmanned = true;
        ahead.speeds = std::mem::replace(&mut self.speeds, behind.speeds);
        ahead.couplers = std::mem::replace(&mut self.couplers, behind.couplers);
        ahead.gaps = std::mem::replace(&mut self.gaps, behind.gaps);
        ahead.built = std::mem::replace(&mut self.built, behind.built);
        self.cars = behind.cars;
        self.driver -= at;
        Some(ahead)
    }

    /// Counts the vehicles from the other end. Nothing moves: every vehicle faces the other way
    /// from the new front, and speeds change sign with it.
    pub fn reverse(&mut self) {
        self.settle();
        self.cars.reverse();
        for car in &mut self.cars {
            car.reversed = !car.reversed;
        }
        self.speeds.reverse();
        for speed in &mut self.speeds {
            *speed = -*speed;
        }
        self.couplers.reverse();
        self.gaps.reverse();
        self.built.reverse();
        self.acceleration = -self.acceleration;
        self.effort = -self.effort;
        self.driver = self.cars.len().saturating_sub(1 + self.driver);
    }

    /// The speed of the vehicle at the front, or at the back.
    pub fn end_speed(&self, front: bool) -> f64 {
        let end = if front {
            self.speeds.first()
        } else {
            self.speeds.last()
        };
        end.copied().unwrap_or(0.0)
    }

    /// The end of this train at its front or back pushes against that end of another: the two
    /// vehicles that touch go on together, and the couplers pass it to the rest.
    pub fn push(&mut self, front: bool, other: &mut Self, other_front: bool) {
        self.settle();
        other.settle();
        let index = |train: &Self, front: bool| if front { 0 } else { train.cars.len() - 1 };
        if self.cars.is_empty() || other.cars.is_empty() {
            return;
        }
        let (own, theirs) = (index(self, front), index(other, other_front));
        // Which way the other's speeds count as seen from this train.
        let sign = if front == other_front { -1.0 } else { 1.0 };
        let masses = [&self.cars[own], &other.cars[theirs]].map(|c| f64::from(c.total_mass()));
        let total = masses[0] + masses[1];
        if total <= 0.0 {
            return;
        }
        let momentum = masses[0] * self.speeds[own] + masses[1] * sign * other.speeds[theirs];
        self.speeds[own] = momentum / total;
        other.speeds[theirs] = sign * momentum / total;
    }

    /// Whether every vehicle stands still.
    pub fn is_still(&self) -> bool {
        self.speeds.iter().all(|&speed| speed == 0.0)
    }

    /// Leaves the train standing with every brake fully on, as the game has them on a train it
    /// does not simulate (`cConsist::setBrakesUnsimulated`: empty pipes, a brake fraction of 1).
    pub fn park(&mut self) {
        self.unmanned = true;
        self.halt();
        for car in &mut self.cars {
            if let Some(gear) = &mut car.brake_gear {
                gear.apply_fully();
            }
        }
    }

    /// Gives every list its full length.
    fn settle(&mut self) {
        if self.cars.is_empty() {
            return;
        }
        self.match_cars();
        self.built.resize(self.cars.len(), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(mass: f32) -> Car {
        Car {
            mass,
            cargo: 0.0,
            resistance: Resistance {
                drag: 0.0,
                rolling: 0.0,
            },
            brake: 0.0,
            brake_gear: None,
            loco_gear: None,
            loco_lever: None,
            dynamic_brake: None,
            power_cut: None,
            anti_slip_pressure: 0.0,
            engine: None,
            powered: false,
            reversed: false,
        }
    }

    fn train(masses: &[f32], speed: f64) -> Consist {
        let mut train = Consist::new(masses.iter().map(|&mass| car(mass)).collect());
        train.speeds.fill(speed);
        train.set_couplers(vec![SLACK; masses.len() - 1]);
        train
    }

    const SLACK: Coupler = Coupler::RIGID;

    fn chain() -> Coupler {
        Coupler::new(0.0, 0.05, 0.025, 0.0, 50.0)
    }

    fn masses(train: &Consist) -> Vec<f32> {
        train.cars.iter().map(|car| car.mass).collect()
    }

    fn momentum(train: &Consist) -> f64 {
        let cars = train.cars.iter().zip(&train.speeds);
        cars.map(|(car, speed)| f64::from(car.mass) * speed).sum()
    }

    fn meets(gap: f64, first: f64, second: f64) -> Meeting {
        Contact { gap, first, second }.meeting()
    }

    #[test]
    fn coupling_needs_a_small_gap_and_low_speeds() {
        assert_eq!(meets(0.099, 1.0, 0.0), Meeting::Couple);
        assert_eq!(meets(0.1, 1.0, 0.0), Meeting::Bump);
        assert_eq!(meets(-0.02, 1.0, 0.0), Meeting::Couple);
        assert_eq!(meets(0.0, 2.69, 0.0), Meeting::Couple);
        assert_eq!(meets(0.0, 2.7, 0.0), Meeting::Bump);
        assert_eq!(meets(0.0, 0.0, -2.69), Meeting::Couple);
        assert_eq!(meets(0.0, 0.0, -2.7), Meeting::Bump);
        // Each is slow, but not the difference.
        assert_eq!(meets(0.0, 1.34, -1.35), Meeting::Couple);
        assert_eq!(meets(0.0, 1.35, -1.36), Meeting::Bump);
    }

    #[test]
    fn a_collision_needs_a_small_gap_and_a_high_speed() {
        assert_eq!(meets(0.49, 6.75, 0.0), Meeting::Collision);
        assert_eq!(meets(0.5, 6.75, 0.0), Meeting::Bump);
        assert_eq!(meets(0.0, 6.74, 0.0), Meeting::Bump);
        assert_eq!(meets(0.0, 3.375, -3.375), Meeting::Collision);
        // Fast, but together.
        assert_eq!(meets(0.0, 20.0, 19.0), Meeting::Bump);
    }

    #[test]
    fn joining_keeps_the_momentum_and_then_the_cars_run_together() {
        let mut player = train(&[80.0, 40.0], 1.0);
        let before = momentum(&player);
        player.join_behind(train(&[30.0, 30.0, 20.0], 0.0), chain(), 0.04);
        assert_eq!(player.cars.len(), 5);
        assert_eq!(player.gaps(), [0.0, 0.04, 0.0, 0.0]);
        assert_eq!(player.driver, 0);
        assert!((momentum(&player) - before).abs() < 1e-9);
        for _ in 0..600 {
            player.advance(STEP, Controls::default(), 0.0);
        }
        assert!((momentum(&player) - before).abs() < 1e-6);
        for car in 0..5 {
            assert!((player.car_speed(car) - 0.6).abs() < 1e-6);
        }
    }

    #[test]
    fn vehicles_added_ahead_move_the_driver_back() {
        let mut player = train(&[80.0, 40.0], -1.0);
        player.driver = 1;
        player.join_ahead(train(&[30.0, 20.0, 10.0], 0.0), chain(), 0.2);
        assert_eq!(masses(&player), [30.0, 20.0, 10.0, 80.0, 40.0]);
        assert_eq!(player.driver, 4);
        assert_eq!(player.speed(), -1.0);
        // No further open than the coupler goes.
        assert!((player.gaps()[2] - 0.05).abs() < 1e-6);
    }

    #[test]
    fn joining_and_parting_gives_back_both_trains() {
        let (mut ahead, own) = (train(&[30.0, 20.0], 0.0), train(&[80.0, 40.0, 10.0], 0.5));
        ahead.unmanned = true;
        let mut joined = own.clone();
        joined.driver = 1;
        joined.join_ahead(ahead.clone(), chain(), 0.03);
        let mut loose = joined.split(2).unwrap();
        loose.built.clear();
        assert_eq!(loose, ahead);
        assert_eq!(joined.driver, 1);
        assert_eq!((&joined.cars, &joined.gaps), (&own.cars, &own.gaps));
        assert_eq!(joined.speeds, own.speeds);
        // And with the driver in the front part.
        joined.join_behind(ahead.clone(), chain(), 0.03);
        let mut loose = joined.split(3).unwrap();
        loose.built.clear();
        assert_eq!(loose, ahead);
        assert_eq!(masses(&joined), [80.0, 40.0, 10.0]);
        assert!(joined.split(0).is_none() && joined.split(3).is_none());
    }

    #[test]
    fn reversing_turns_every_vehicle_and_moves_none() {
        let mut turned = train(&[80.0, 40.0, 10.0], 0.0);
        turned.speeds = vec![1.0, 2.0, 3.0];
        turned.set_couplers(vec![chain(), SLACK]);
        turned.gaps = vec![0.04, 0.0];
        turned.cars[2].reversed = true;
        let before = turned.clone();
        turned.reverse();
        assert_eq!(masses(&turned), [10.0, 40.0, 80.0]);
        assert_eq!(turned.speeds, [-3.0, -2.0, -1.0]);
        assert_eq!(turned.gaps(), [0.0, 0.04]);
        assert_eq!(turned.driver, 2);
        let reversed: Vec<_> = turned.cars.iter().map(|car| car.reversed).collect();
        assert_eq!(reversed, [false, true, true]);
        turned.reverse();
        turned.built.clear();
        assert_eq!(turned, before);
    }

    /// A car with a plain air brake that holds with its own weight.
    fn braked(mass: f32) -> Car {
        let data = crate::AirBrakeData {
            equipment_type: 2,
            graduated_release: false,
            max_release_rate: 20.0,
            max_application_rate: 40.0,
            max_cylinder_pressure: 60.0,
            pressure_for_max_force: 50.0,
            max_system_pressure: 90.0,
            min_system_pressure: 0.0,
            triple_valve_ratio: 2.5,
            retainer_type: 0,
            retainer_slow_release_rate: 1.0,
            pressure_gain: 1.0,
            auxiliary: None,
            emergency: None,
            distributor: None,
        };
        let mut car = car(mass);
        car.brake_gear = Some(BrakeGear::new(data, 1.0));
        car
    }

    #[test]
    fn a_parked_train_holds_and_a_loose_one_keeps_its_brakes_as_they_were() {
        const STEEP: f32 = 0.03;
        let run = |train: &mut Consist| {
            for _ in 0..300 {
                train.advance(STEP, Controls::default(), STEEP);
            }
        };
        let mut parked = Consist::new(vec![braked(20.0), braked(20.0)]);
        parked.park();
        run(&mut parked);
        assert!(parked.is_still());
        // Cut off with the brakes released it rolls away downhill.
        let mut train = Consist::new(vec![braked(80.0), braked(20.0), braked(20.0)]);
        let mut loose = train.split(1).unwrap();
        run(&mut loose);
        assert!(loose.speed() < -0.5, "{}", loose.speed());
        // With them on it stays.
        let mut train = Consist::new(vec![braked(80.0), braked(20.0)]);
        train.cars[1].brake_gear.as_mut().unwrap().apply_fully();
        let mut loose = train.split(1).unwrap();
        run(&mut loose);
        assert!(loose.is_still());
    }

    #[test]
    fn a_push_shares_the_momentum_of_the_ends() {
        let (mut player, mut other) = (train(&[60.0], 2.0), train(&[20.0], 0.0));
        // Front to front: the other is pushed backwards.
        player.push(true, &mut other, true);
        assert!((player.end_speed(true) - 1.5).abs() < 1e-9);
        assert!((other.end_speed(true) + 1.5).abs() < 1e-9);
        let mut third = train(&[60.0], 0.0);
        player.push(true, &mut third, false);
        assert!((third.end_speed(false) - 0.75).abs() < 1e-9);
        assert!(!third.is_still());
    }

    #[test]
    fn parting_undoes_the_right_coupler() {
        let mut own = train(&[1.0, 2.0, 3.0, 4.0], 0.0);
        own.set_couplers(vec![chain(), SLACK, chain()]);
        own.driver = 3;
        let loose = own.split(2).unwrap();
        assert_eq!(masses(&loose), [1.0, 2.0]);
        assert_eq!(loose.couplers, [chain()]);
        assert_eq!(own.couplers, [chain()]);
        assert_eq!(own.driver, 1);
    }
}
