//! An animation of a vehicle's model that a control plays by itself, such as a door opening.

use world::AnimStyle;

/// How a control plays an animation of its vehicle's model by itself (spec: `animation.md`,
/// "Exterior animations"). Holds the state; the caller says when the control's value changes
/// and when time passes, and sets the animation to the time that comes back.
#[derive(Debug, Clone, PartialEq)]
pub struct Exterior {
    style: AnimStyle,
    length: f32,
    time: f32,
    reversed: bool,
    running: bool,
}

impl Exterior {
    /// For an animation `length` seconds long, at rest at the start.
    pub fn new(style: AnimStyle, length: f32) -> Self {
        Self {
            style,
            length,
            time: 0.0,
            reversed: false,
            running: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Where it rests for a control at `value`, for when a vehicle appears with the control
    /// already set: a toggle is at its end if the control is on. Returns the time to set.
    pub fn rest_for(&mut self, value: f32) -> f32 {
        self.time = if self.style == AnimStyle::Toggle && value != 0.0 {
            self.length
        } else {
            0.0
        };
        self.time
    }

    /// The control has a new value. Starts the animation if that is what it asks for and it is
    /// not already running; returns the time to set.
    pub fn value_changed(&mut self, value: f32) -> Option<f32> {
        if self.running {
            return None;
        }
        if value == 1.0 {
            self.time = 0.0;
            self.reversed = false;
        } else if self.style == AnimStyle::Toggle && value == 0.0 {
            self.time = self.length;
            self.reversed = true;
        } else {
            return None;
        }
        self.running = true;
        Some(self.time)
    }

    /// `seconds` pass while the control is at `value`. Returns the time to set, if running.
    pub fn step(&mut self, seconds: f32, value: f32) -> Option<f32> {
        if !self.running {
            return None;
        }
        let length = self.length;
        // How far along in the direction it is heading, once the step is taken.
        let progress = if self.reversed {
            length - self.time
        } else {
            self.time
        };
        let reach = progress + seconds;
        if reach <= length {
            self.time += if self.reversed { -seconds } else { seconds };
            return Some(self.time);
        }
        let finish = |this: &mut Self, at: f32| {
            this.running = false;
            this.time = at;
            Some(at)
        };
        // Past the end it was heading for: reflected back if it turns round there.
        let bounce = |this: &mut Self| {
            this.reversed = !this.reversed;
            this.time = if this.reversed {
                length - (reach - length)
            } else {
                reach - length
            };
            Some(this.time)
        };
        match self.style {
            AnimStyle::Once => finish(self, length),
            AnimStyle::Toggle => finish(self, if value != 0.0 { length } else { 0.0 }),
            AnimStyle::Continuous => {
                if value == 0.0 {
                    finish(self, length)
                } else {
                    self.time = seconds + self.time - length;
                    Some(self.time)
                }
            }
            AnimStyle::BackAndForthOnce => {
                if self.reversed {
                    finish(self, 0.0)
                } else {
                    bounce(self)
                }
            }
            AnimStyle::BackAndForthContinuous => {
                if self.reversed && value == 0.0 {
                    finish(self, 0.0)
                } else {
                    bounce(self)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toggle_goes_up_and_back_with_the_control() {
        let mut door = Exterior::new(AnimStyle::Toggle, 2.0);
        assert_eq!(door.value_changed(1.0), Some(0.0));
        assert_eq!(door.step(0.5, 1.0), Some(0.5));
        assert_eq!(door.step(1.0, 1.0), Some(1.5));
        // The last step passes the end: it stops there, because the control is on.
        assert_eq!(door.step(1.0, 1.0), Some(2.0));
        assert!(!door.is_running());
        assert_eq!(door.step(1.0, 1.0), None);

        assert_eq!(door.value_changed(0.0), Some(2.0));
        assert_eq!(door.step(0.5, 0.0), Some(1.5));
        assert_eq!(door.step(5.0, 0.0), Some(0.0));
        assert!(!door.is_running());
    }

    #[test]
    fn a_running_animation_ignores_the_control_until_it_ends() {
        let mut door = Exterior::new(AnimStyle::Toggle, 2.0);
        door.value_changed(1.0);
        assert_eq!(door.value_changed(0.0), None);
    }

    #[test]
    fn once_ignores_zero_and_stops_at_the_end() {
        let mut anim = Exterior::new(AnimStyle::Once, 1.0);
        assert_eq!(anim.value_changed(0.0), None);
        assert_eq!(anim.value_changed(1.0), Some(0.0));
        assert_eq!(anim.step(3.0, 1.0), Some(1.0));
        assert!(!anim.is_running());
    }

    #[test]
    fn continuous_wraps_while_on_and_finishes_when_off() {
        let mut fan = Exterior::new(AnimStyle::Continuous, 1.0);
        fan.value_changed(1.0);
        assert_eq!(fan.step(0.75, 1.0), Some(0.75));
        let wrapped = fan.step(0.5, 1.0).unwrap();
        assert!((wrapped - 0.25).abs() < 1e-6);
        assert!(fan.is_running());
        assert_eq!(fan.step(2.0, 0.0), Some(1.0));
        assert!(!fan.is_running());
    }

    #[test]
    fn back_and_forth_once_turns_at_the_end_and_stops_at_the_start() {
        let mut anim = Exterior::new(AnimStyle::BackAndForthOnce, 1.0);
        anim.value_changed(1.0);
        assert_eq!(anim.step(0.75, 1.0), Some(0.75));
        // 0.5 more is 0.25 past the end: back to 0.75.
        assert_eq!(anim.step(0.5, 1.0), Some(0.75));
        assert_eq!(anim.step(0.5, 1.0), Some(0.25));
        assert_eq!(anim.step(0.5, 1.0), Some(0.0));
        assert!(!anim.is_running());
    }

    #[test]
    fn back_and_forth_continuous_goes_on_while_the_control_is_on() {
        let mut anim = Exterior::new(AnimStyle::BackAndForthContinuous, 1.0);
        anim.value_changed(1.0);
        anim.step(0.75, 1.0);
        assert_eq!(anim.step(0.5, 1.0), Some(0.75));
        // 0.5 more: 0.25 past the start, so forwards again from 0.25.
        assert_eq!(anim.step(1.0, 1.0), Some(0.25));
        assert!(anim.is_running());
        anim.step(0.75, 1.0);
        anim.step(0.5, 0.0);
        // Turned round, heading back with the control off: ends at the start.
        assert_eq!(anim.step(2.0, 0.0), Some(0.0));
        assert!(!anim.is_running());
    }

    #[test]
    fn a_toggle_appears_at_the_end_when_on() {
        let mut door = Exterior::new(AnimStyle::Toggle, 2.0);
        assert_eq!(door.rest_for(1.0), 2.0);
        assert_eq!(door.rest_for(0.0), 0.0);
    }
}
