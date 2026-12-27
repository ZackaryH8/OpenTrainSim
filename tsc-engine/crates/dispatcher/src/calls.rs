//! What a train has to do, from its driver's instructions (spec: `ai-traffic.md`, "Where it goes").

use world::{Driver, InstructionKind, Target};

use crate::{MPH, Performance, Stretch};

/// Seconds loading takes at least.
const LOADING: f64 = 35.0;
/// Seconds a stop without passengers takes.
const STANDING_TIME: f64 = 20.0;
/// The `Duration` a target has when nobody set it.
const DURATION_UNSET: i32 = 10;
/// The speed of someone walking the platform there and back, metres per second, as the game
/// counts the time a plain marker takes.
const WALKING: f32 = 17.9;
/// How fast a train goes into a portal, m/s: 40 mph.
const INTO_PORTAL: f32 = 17.9;

/// A place on the route a train can be sent to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub stretches: Vec<Stretch>,
    /// Its `WaitTime`, seconds.
    pub wait: i32,
    /// Metres, if it is a plain marker: not a platform, siding or destination.
    pub plain_length: Option<f32>,
    /// Trains leave the route here.
    pub portal: bool,
}

/// One place a train goes to or by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub stretches: Vec<Stretch>,
    /// It only says which way to go.
    pub waypoint: bool,
    /// The speed to be there with, m/s. 0 to stand.
    pub speed: f32,
    /// Seconds to stand.
    pub stay: f64,
    /// Seconds after the scenario's start before which the train does not leave.
    pub earliest: f64,
    /// How much of the line speed is used on the way here, 0 to 1.
    pub performance: f32,
    /// The train may turn round on the way here.
    pub reversing: bool,
    /// The train is taken off the route here.
    pub portal: bool,
}

/// A train the computer drives.
#[derive(Debug, Clone, PartialEq)]
pub struct Service {
    pub calls: Vec<Call>,
    /// Seconds after the scenario's start.
    pub start: f64,
    /// The speed it has then, m/s.
    pub start_speed: f32,
    /// The driver's `ServiceClass`.
    pub class: i32,
    /// It needs wires or a live rail.
    pub electric: bool,
    pub performance: Performance,
}

/// Seconds loading at `target` takes: its `Duration` if that is over [`LOADING`], else the
/// marker's own `wait` if it has one, else [`LOADING`].
pub fn loading_time(target: &Target, wait: i32) -> f64 {
    let duration = f64::from(target.duration);
    if duration > LOADING {
        duration
    } else if wait > 0 {
        f64::from(wait)
    } else {
        LOADING
    }
}

/// Seconds a stop without passengers is due to take. `plain_length` is that of a plain marker.
pub fn standing_time(target: &Target, wait: i32, plain_length: Option<f32>) -> f64 {
    if let Some(length) = plain_length {
        f64::from(wait) + f64::from(2.0 * length / WALKING).trunc()
    } else if target.min_speed > 0 {
        0.0
    } else if target.duration_set || target.duration != DURATION_UNSET {
        f64::from(target.duration)
    } else {
        STANDING_TIME
    }
}

/// Seconds from the scenario's start to a time of day. One already past is tomorrow's.
pub fn starts_in(time_of_day: f32, scenario_start: f32) -> f64 {
    f64::from(time_of_day - scenario_start).rem_euclid(86_400.0)
}

/// What `driver` has to do, in order. Places that `find` does not know are left out.
pub fn calls(driver: &Driver, find: impl Fn(&str) -> Option<Place>) -> Vec<Call> {
    let active = driver.instructions.iter().filter(|of| of.active);
    let mut targets: Vec<_> = active
        .flat_map(|of| of.targets.iter().map(move |target| (Some(of.kind), target)))
        .collect();
    let last = targets.last().map(|(_, target)| *target);
    if let Some(end) = &driver.destination
        && last.is_none_or(|last| last.entity != end.entity)
    {
        targets.push((None, end));
    }
    let count = targets.len();
    let made = targets.into_iter().enumerate();
    let made = made.filter_map(|(at, (kind, target))| {
        let place = find(&target.entity)?;
        let portal = place.portal && at + 1 == count;
        let stands = !matches!(kind, None | Some(InstructionKind::StopAt));
        let speed = if portal {
            INTO_PORTAL
        } else if stands || at + 1 == count {
            // ASSUMPTION(Q118): a train whose last target is to be passed at speed stops there,
            // as it has no way to go on by.
            0.0
        } else {
            target.min_speed.max(0) as f32 * MPH
        };
        let stay = if kind == Some(InstructionKind::PickUpPassengers) {
            loading_time(target, place.wait)
        } else {
            standing_time(target, place.wait, place.plain_length)
        };
        Some(Call {
            stretches: place.stretches,
            waypoint: target.waypoint && !portal,
            speed,
            stay,
            earliest: f64::from(target.earliest_departure),
            performance: match target.performance {
                percent @ 1..=100 => percent as f32 / 100.0,
                _ => 1.0,
            },
            reversing: target.reversing,
            portal,
        })
    });
    made.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(entity: &str) -> Target {
        Target {
            entity: entity.into(),
            duration: DURATION_UNSET,
            performance: 75,
            ..Target::default()
        }
    }

    fn driver(targets: Vec<(InstructionKind, Target)>, destination: Option<Target>) -> Driver {
        let instructions = targets
            .into_iter()
            .map(|(kind, target)| world::Instruction {
                kind,
                targets: vec![target],
                text: Default::default(),
                success_text: Default::default(),
                failure_text: Default::default(),
                kept: [false; 3],
                success_event: String::new(),
                failure_event: String::new(),
                delay_seconds: 0,
                in_order: false,
                active: true,
                activation_level: 0,
                condition: String::new(),
                stops_train: false,
                arrive: 0,
                depart: 0,
            });
        Driver {
            service: Default::default(),
            player: false,
            start_time: 0.0,
            start_speed: 0.0,
            end_speed: 0.0,
            service_class: 3,
            vehicles: Vec::new(),
            destination,
            instructions: instructions.collect(),
        }
    }

    fn find(name: &str) -> Option<Place> {
        (name != "Nowhere").then(|| Place {
            portal: name.starts_with("Portal"),
            ..Place::default()
        })
    }

    #[test]
    fn a_service_stops_passes_and_leaves_by_a_portal() {
        let passed = Target {
            min_speed: 50,
            ..target("Junction")
        };
        let by = Target {
            waypoint: true,
            ..target("Fast line")
        };
        let stop = Target {
            duration: 60,
            earliest_departure: 900.0,
            ..target("Platform 1")
        };
        let targets = vec![
            (InstructionKind::PickUpPassengers, stop),
            (InstructionKind::StopAt, by),
            (InstructionKind::StopAt, target("Nowhere")),
            (InstructionKind::StopAt, passed),
        ];
        let calls = calls(&driver(targets, Some(target("Portal North"))), find);
        assert_eq!(calls.len(), 4);
        assert_eq!((calls[0].speed, calls[0].stay), (0.0, 60.0));
        assert_eq!((calls[0].earliest, calls[0].performance), (900.0, 0.75));
        assert!(calls[1].waypoint);
        assert!((calls[2].speed - 22.352).abs() < 1e-3);
        assert!(calls[3].portal && calls[3].speed == INTO_PORTAL);
    }

    #[test]
    fn a_destination_that_is_the_last_target_counts_once() {
        let targets = vec![(InstructionKind::StopAt, target("Siding"))];
        let calls = calls(&driver(targets, Some(target("Siding"))), find);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].stay, 20.0);
    }

    #[test]
    fn a_time_before_the_scenario_is_the_next_days() {
        assert_eq!(starts_in(43_260.0, 43_200.0), 60.0);
        assert_eq!(starts_in(100.0, 86_300.0), 200.0);
    }
}
