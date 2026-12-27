//! How well the train is driven: the emergency brake, the horn, speeding and rough riding, for the
//! operational errors every scenario counts and the score of a career one
//! (spec: `scenarios.md`, "Operational errors").

use physics::{EmergencyEvent, Passenger};
use saves::Archive;

use super::*;
use crate::career::Riding;

/// The kinds of operational error, as the game numbers them.
mod error {
    pub const MOVED_WHILE_LOADING: i32 = 1;
    pub const EMERGENCY_BUTTON: i32 = 3;
    pub const STOPPED_BY_SAFETY: i32 = 4;
    pub const SPEEDING: i32 = 5;
    pub const ROUGH_RIDE: i32 = 6;
    pub const HORN_AT_NIGHT: i32 = 8;
    pub const WHISTLE_IGNORED: i32 = 9;
}

/// Above this a control counts as used.
const USED: f32 = 0.01;

const GRAVITY: f32 = 9.81;

/// What is round the train.
#[derive(Debug, Clone, Copy, Default)]
pub struct Around {
    /// Between sunset and sunrise.
    pub dark: bool,
    /// The front is within reach of a whistle board that faces it.
    pub whistle_board: bool,
    /// Of the track under the driver, 1 / metres, to either side.
    pub curvature: f32,
    /// Rise per metre in the direction the train runs.
    pub slope: f32,
    /// Speeds are signed in kilometres per hour.
    pub metric: bool,
}

/// What happened since the last look.
#[derive(Debug, Clone, Default)]
pub struct Watched {
    pub riding: Riding,
    /// The driver pressed the emergency brake button.
    pub emergency_button: bool,
    /// The train went by a whistle board in silence.
    pub whistle_ignored: bool,
    /// A vehicle was moved while freight went in or out.
    pub moved_while_loading: bool,
}

/// What put the emergency brake on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Cause {
    #[default]
    Driver,
    /// AWS, TPWS and the like.
    Safety,
    /// The scenario, which nobody is blamed for.
    Scenario,
}

/// What is remembered from one look to the next.
#[derive(Debug, Default)]
pub(super) struct Conduct {
    pub cause: Cause,
    pressed: bool,
    in_emergency: bool,
    passenger: Passenger,
    /// The horn sounds, and it has been scored for doing so at night.
    horn: bool,
    at_board: bool,
    /// The horn has not sounded at this board yet.
    silent: bool,
    /// Since the last look.
    pub fuel: f32,
    pub moved: bool,
}

impl Conduct {
    pub fn keep(&mut self, archive: &mut Archive) {
        const CAUSES: [Cause; 3] = [Cause::Driver, Cause::Safety, Cause::Scenario];
        let mut cause = self.cause as usize;
        archive.value("cause", &mut cause);
        self.cause = CAUSES.get(cause).copied().unwrap_or_default();
        archive.value("pressed", &mut self.pressed);
        archive.value("in-emergency", &mut self.in_emergency);
        archive.section("passenger", |archive| self.passenger.keep(archive));
        archive.value("horn", &mut self.horn);
        archive.value("at-board", &mut self.at_board);
        archive.value("silent", &mut self.silent);
        archive.value("fuel", &mut self.fuel);
        archive.value("moved", &mut self.moved);
    }

    /// The button's part: what to score when it goes down.
    fn button(&mut self, value: f32) -> Option<i32> {
        let pressed = value > 0.0;
        if pressed == self.pressed {
            return None;
        }
        self.pressed = pressed;
        if !pressed {
            self.cause = Cause::Driver;
            return None;
        }
        match self.cause {
            Cause::Driver => Some(error::EMERGENCY_BUTTON),
            Cause::Safety => Some(error::STOPPED_BY_SAFETY),
            Cause::Scenario => None,
        }
    }

    /// The horn's part: at a whistle board it has to sound, elsewhere it must not at night. What
    /// to score.
    fn horn(&mut self, value: f32, board: bool, dark: bool) -> Option<i32> {
        if board && !self.at_board {
            self.silent = true;
        }
        let ignored = self.at_board && !board && std::mem::take(&mut self.silent);
        self.at_board = board;
        let sounds = value > USED;
        if sounds && board {
            self.silent = false;
        }
        let disturbs = sounds && !board && dark && !self.horn;
        self.horn = sounds && (self.horn || disturbs);
        if ignored {
            Some(error::WHISTLE_IGNORED)
        } else {
            disturbs.then_some(error::HORN_AT_NIGHT)
        }
    }
}

impl Drive {
    /// Looks at what the driver and the train do, and counts the operational errors.
    pub fn watch(&mut self, seconds: f64, around: &Around) -> Watched {
        let value = |name| self.controls().value(name).unwrap_or(0.0);
        let (button, horn) = (value("EmergencyBrake"), value("Horn"));
        let speed = self.consist.speed() as f32;
        let acceleration = self.consist.acceleration() as f32;
        let limit = self.vehicle.borrow().state.track_speed_limit;
        for event in self.consist.take_emergency_events() {
            self.conduct.in_emergency = event == EmergencyEvent::Entered;
        }
        let mut watched = Watched {
            moved_while_loading: std::mem::take(&mut self.conduct.moved),
            ..Watched::default()
        };
        let time = seconds as f32;
        let mut errors = Vec::new();
        if watched.moved_while_loading {
            errors.push((error::MOVED_WHILE_LOADING, 1.0));
        }
        if let Some(kind) = self.conduct.button(button) {
            watched.emergency_button = kind == error::EMERGENCY_BUTTON;
            errors.push((kind, 1.0));
        }
        let horn = (self.conduct).horn(horn, around.whistle_board, around.dark);
        if let Some(kind) = horn {
            watched.whistle_ignored = kind == error::WHISTLE_IGNORED;
            errors.push((kind, 1.0));
        }
        let over = limit.and_then(|limit| speeding(speed, limit, around.metric));
        if over.is_some() {
            errors.push((error::SPEEDING, time));
        }
        if speed.abs() > 0.5 && self.is_rough(acceleration) {
            errors.push((error::ROUGH_RIDE, time));
        }
        let push = [
            speed * speed * around.curvature,
            acceleration + GRAVITY * around.slope,
        ];
        self.conduct.passenger.advance(time, push);
        let [lateral_g, along_g] = self.conduct.passenger.felt();
        watched.riding = Riding {
            speed,
            over,
            lateral_g,
            along_g,
            emergency_brake: self.conduct.in_emergency,
            // The physics has no wheel slip.
            wheel_slip: false,
            fuel: std::mem::take(&mut self.conduct.fuel),
        };
        let mut scenario = self.scenario.borrow_mut();
        for (kind, amount) in errors {
            scenario.record_operational_error(kind, amount);
        }
        watched
    }

    /// Whether the train speeds up or slows down at over twice what its passengers put up with.
    fn is_rough(&self, acceleration: f32) -> bool {
        let own = self.fleet.iter().map(|unit| {
            let comfortable = unit.opened.blueprint.comfortable;
            if comfortable > 0.01 {
                comfortable
            } else {
                f32::MAX
            }
        });
        let least = own.fold(f32::MAX, f32::min);
        least < f32::MAX && acceleration.abs() > 2.0 * least
    }
}

/// The speed and the limit in the units they are signed in, if whole units of speed are over it.
/// Both are given in metres per second.
fn speeding(speed: f32, limit: f32, metric: bool) -> Option<(f32, f32)> {
    let units = if metric { 3.6 } else { 2.236_936 };
    let (speed, limit) = (speed.abs() * units, (limit * units).round());
    (speed.floor() > limit).then_some((speed, limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_units_over_the_limit_are_speeding() {
        let mph = |speed: f32| speed / 2.236_936;
        assert_eq!(speeding(mph(50.9), mph(50.0), false), None);
        let (speed, limit) = speeding(-mph(51.2), mph(50.0), false).unwrap();
        assert!((speed - 51.2).abs() < 1e-3 && limit == 50.0);
        assert!(speeding(102.0 / 3.6, 100.0 / 3.6, true).is_some());
    }

    #[test]
    fn the_emergency_button_is_scored_by_who_pressed_it() {
        let mut conduct = Conduct::default();
        assert_eq!(conduct.button(1.0), Some(error::EMERGENCY_BUTTON));
        assert_eq!(conduct.button(1.0), None);
        assert_eq!(conduct.button(0.0), None);
        conduct.cause = Cause::Safety;
        assert_eq!(conduct.button(1.0), Some(error::STOPPED_BY_SAFETY));
        conduct.button(0.0);
        conduct.cause = Cause::Scenario;
        assert_eq!(conduct.button(1.0), None);
        // The next one is the driver's again.
        conduct.button(0.0);
        assert_eq!(conduct.button(1.0), Some(error::EMERGENCY_BUTTON));
    }

    #[test]
    fn a_whistle_board_wants_the_horn() {
        let mut conduct = Conduct::default();
        assert_eq!(conduct.horn(0.0, true, false), None);
        assert_eq!(
            conduct.horn(0.0, false, false),
            Some(error::WHISTLE_IGNORED)
        );
        assert_eq!(conduct.horn(0.0, false, false), None);
        conduct.horn(1.0, true, true);
        conduct.horn(0.0, true, true);
        assert_eq!(conduct.horn(0.0, false, true), None);
    }

    #[test]
    fn the_horn_at_night_counts_once_each_time() {
        let mut conduct = Conduct::default();
        assert_eq!(conduct.horn(1.0, false, false), None);
        // Still held when it gets dark.
        assert_eq!(conduct.horn(1.0, false, true), Some(error::HORN_AT_NIGHT));
        assert_eq!(conduct.horn(1.0, false, true), None);
        conduct.horn(0.0, false, true);
        assert_eq!(conduct.horn(1.0, false, true), Some(error::HORN_AT_NIGHT));
    }

    #[test]
    fn a_saved_drive_knows_who_put_the_brake_on() {
        let mut first = Conduct {
            cause: Cause::Safety,
            at_board: true,
            silent: true,
            fuel: 0.5,
            ..Conduct::default()
        };
        first.button(1.0);
        let mut second = Conduct::default();
        let (before, after) = saves::transfer(&mut first, &mut second, Conduct::keep);
        assert_eq!(before, after);
        assert!(second.cause == Cause::Safety && second.pressed && second.silent);
        assert_eq!(second.button(1.0), None);
    }
}
