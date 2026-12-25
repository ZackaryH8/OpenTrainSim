//! All the controls of one vehicle, and how a lever moves towards where it is sent.

use crate::{Difficulty, Setting};

/// The longest time one frame moves levers for, seconds (spec: "A slow frame moves levers by
/// at most `s/15`").
pub const MAX_STEP: f64 = 1.0 / 15.0;

#[derive(Debug, Clone)]
struct Control {
    setting: Setting,
    value: f32,
    /// Where a moving lever is heading.
    target: Option<f32>,
    /// Nothing has moved or set it yet: the first update sends it to its default (Q14).
    new: bool,
}

/// All the controls of one vehicle, by name.
///
/// Names are looked up case-sensitively, as the game does. When a vehicle has two controls
/// with one name, the first is meant (`index` 0 in the Lua API).
/// The identifier of the combined lever's power notch.
const THROTTLE_NOTCH: &str = "Throttle";

#[derive(Debug, Clone)]
pub struct ControlSet {
    controls: Vec<Control>,
    /// What the player may use.
    level: Difficulty,
}

impl ControlSet {
    /// Every control starts at 0 (within its range) with no target. The first
    /// [`update`](Self::update) or [`propose`](Self::propose) sets its target to the default and
    /// the normal movement runs, unless something has set or moved the control before then
    /// (`cControlContainer::UpdateControls`; spec: controls.md).
    pub fn new(settings: Vec<Setting>) -> Self {
        let controls = settings
            .into_iter()
            .map(|setting| Control {
                value: setting.limit(0.0),
                setting,
                target: None,
                new: true,
            })
            .collect();
        Self {
            controls,
            level: Difficulty::Expert,
        }
    }

    /// Which controls the player may use.
    pub fn set_level(&mut self, level: Difficulty) {
        self.level = level;
    }

    fn find(&self, name: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.setting.name == name)
    }

    fn find_mut(&mut self, name: &str) -> Option<&mut Control> {
        self.controls.iter_mut().find(|c| c.setting.name == name)
    }

    pub fn exists(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.controls.iter().map(|c| c.setting.name.as_str())
    }

    pub fn setting(&self, name: &str) -> Option<&Setting> {
        self.find(name).map(|c| &c.setting)
    }

    /// How much power the driver is asking for, 0 to 1: what the physics reads
    /// (`GetRegulatorFraction`, IDA 0x180bec980).
    ///
    /// With a `Regulator` control it is the value over the maximum, 0 if either is not above 0.
    /// Without one, a `CombinedThrottleBrake` control counts: in its notch called `Throttle` the
    /// fraction is 1 minus how far through the notch it is, in any other notch 0. With neither
    /// it is 0. Nothing here splits `ThrottleAndBrake`: only a vehicle's script does that.
    pub fn throttle_fraction(&self) -> f32 {
        if let Some(c) = self.find("Regulator") {
            let (value, maximum) = (c.value, c.setting.maximum);
            return if value <= 0.0 || maximum <= 0.0 {
                0.0
            } else {
                value / maximum
            };
        }
        match self
            .find("CombinedThrottleBrake")
            .and_then(|c| c.setting.current_notch(c.value))
        {
            Some((THROTTLE_NOTCH, within)) => 1.0 - within,
            _ => 0.0,
        }
    }

    /// Asks for `fraction` of the power (0 to 1) as `cEngineSimBrakeControl::
    /// setCombinedThrottleBrakeValue` does: the `Throttle` notch of the combined lever, `1 -
    /// fraction` of the way through it, becomes the target. `false` if there is no such lever.
    pub fn set_combined_throttle(&mut self, fraction: f32) -> bool {
        let Some(c) = self.find("CombinedThrottleBrake") else {
            return false;
        };
        let Some(target) = c
            .setting
            .notch_value(THROTTLE_NOTCH, 1.0 - fraction.clamp(0.0, 1.0))
        else {
            return false;
        };
        self.set_target("CombinedThrottleBrake", target);
        true
    }

    /// `GetControlValue`. `None` for an unknown control (rule 16).
    pub fn value(&self, name: &str) -> Option<f32> {
        self.find(name).map(|c| c.value)
    }

    /// `GetControlTargetValue`: the value itself when the lever is not moving.
    pub fn target(&self, name: &str) -> Option<f32> {
        self.find(name).map(|c| c.target.unwrap_or(c.value))
    }

    pub fn minimum(&self, name: &str) -> Option<f32> {
        self.find(name).map(|c| c.setting.minimum)
    }

    pub fn maximum(&self, name: &str) -> Option<f32> {
        self.find(name).map(|c| c.setting.maximum)
    }

    /// `SetControlValue`: limited to the range, and ends any movement. Does nothing for an
    /// unknown control.
    pub fn set_value(&mut self, name: &str, value: f32) {
        if let Some(c) = self.find_mut(name) {
            c.value = c.setting.limit(value);
            c.target = None;
            c.new = false;
        }
    }

    /// `SetControlTargetValue`: starts a movement (rule 17). The target is not limited, but
    /// the value never leaves the range.
    pub fn set_target(&mut self, name: &str, target: f32) {
        if let Some(c) = self.find_mut(name) {
            c.target = Some(target);
            c.new = false;
        }
    }

    /// Ends any movement, leaving the value where it is (grabbing a lever with the mouse).
    pub fn stop(&mut self, name: &str) {
        if let Some(c) = self.find_mut(name) {
            c.target = None;
            c.new = false;
        }
    }

    /// `ToggleControl` (rule 11a): the target becomes the maximum if it is the minimum now,
    /// otherwise the minimum.
    pub fn toggle(&mut self, name: &str) {
        if let Some(c) = self.find_mut(name) {
            c.new = false;
            let minimum = c.setting.minimum;
            c.target = Some(if c.target.unwrap_or(c.value) == minimum {
                c.setting.maximum
            } else {
                minimum
            });
        }
    }

    /// The player holds a lever towards its maximum (`towards` > 0) or minimum (rule 3).
    /// Returns whether the player has such a lever.
    pub fn hold(&mut self, name: &str, towards: f32) -> bool {
        let level = self.level;
        let Some(c) = self.find_mut(name) else {
            return false;
        };
        if c.setting.lever_for(level).is_none() {
            return false;
        }
        c.new = false;
        c.target = Some(if towards > 0.0 {
            c.setting.maximum
        } else {
            c.setting.minimum
        });
        true
    }

    /// The player lets go (rules 9 to 11).
    pub fn release(&mut self, name: &str) {
        let level = self.level;
        let Some(c) = self.find_mut(name) else { return };
        let Some(lever) = c.setting.lever_for(level) else {
            return;
        };
        c.new = false;
        c.target = if lever.rest_in_notch
            && let Some(notch) = c.setting.nearest_notch(&lever.notches, c.value)
        {
            Some(notch)
        } else if lever.auto_release {
            Some(c.setting.minimum)
        } else {
            None
        };
    }

    /// The first update: controls nobody has touched head for their default.
    fn start_new(&mut self) {
        for c in &mut self.controls {
            if std::mem::take(&mut c.new) {
                let default = c.setting.limit(c.setting.default);
                if default != c.value && c.target.is_none() {
                    c.target = Some(default);
                }
            }
        }
    }

    /// Moves every moving lever for `seconds` (rule 4). The step is capped at [`MAX_STEP`].
    pub fn update(&mut self, seconds: f64) {
        self.start_new();
        let seconds = seconds.clamp(0.0, MAX_STEP) as f32;
        let level = self.level;
        for c in &mut self.controls {
            let Some(target) = c.target else { continue };
            let goal = c.setting.limit(target);
            let speed = c.setting.lever_for(level).map_or(0.0, |l| l.speed);
            let step = speed * seconds;
            c.value = if speed <= 0.0 || (goal - c.value).abs() <= step {
                goal
            } else {
                c.value + step * (goal - c.value).signum()
            };
            if c.value == goal {
                c.target = None;
            }
        }
    }

    /// Like [`update`](Self::update), but nothing is applied: returns what each moving lever
    /// would become, so a script can see it in `OnControlValueChange` and apply it itself
    /// (spec rules 6 and 7). The movement ends when the value reaches its goal, whoever applies it.
    pub fn propose(&mut self, seconds: f64) -> Vec<(String, f32)> {
        self.start_new();
        let seconds = seconds.clamp(0.0, MAX_STEP) as f32;
        let level = self.level;
        let mut out = Vec::new();
        for c in &mut self.controls {
            let Some(target) = c.target else { continue };
            let goal = c.setting.limit(target);
            let speed = c.setting.lever_for(level).map_or(0.0, |l| l.speed);
            let step = speed * seconds;
            let next = if speed <= 0.0 || (goal - c.value).abs() <= step {
                goal
            } else {
                c.value + step * (goal - c.value).signum()
            };
            if next == goal {
                c.target = None;
            }
            out.push((c.setting.name.clone(), next));
        }
        out
    }

    /// Puts `value` on a control without ending a movement in progress (the game does this when
    /// no script handles a lever step).
    pub fn apply(&mut self, name: &str, value: f32) {
        if let Some(c) = self.find_mut(name) {
            c.value = c.setting.limit(value);
        }
    }

    /// Whether a lever is on its way somewhere.
    pub fn moving(&self, name: &str) -> bool {
        self.find(name).is_some_and(|c| c.target.is_some())
    }
}

#[cfg(test)]
mod tests {
    fn named(name: &str, min: f32, max: f32, notches: &[(&str, f32)]) -> Setting {
        let mut setting = Setting::new(name, min, max, min);
        setting.identifiers = notches.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
        setting
    }

    #[test]
    fn a_new_control_runs_in_to_its_default() {
        let mut slow = Setting::new("Lamp", 0.0, 1.0, 1.0);
        slow.levers.clear();
        let mut set = ControlSet::new(vec![slow, Setting::new("Other", 0.0, 1.0, 0.5)]);
        // Starts at 0 and nothing moves until the first update.
        assert_eq!(set.value("Lamp"), Some(0.0));
        assert!(!set.moving("Lamp"));
        let proposed = set.propose(0.01);
        assert!(proposed.iter().any(|(name, _)| name == "Lamp"));
        // A control set before the first update is left alone.
        let mut set = ControlSet::new(vec![Setting::new("Other", 0.0, 1.0, 0.5)]);
        set.set_value("Other", 0.0);
        set.update(1.0);
        assert_eq!(set.value("Other"), Some(0.0));
    }

    #[test]
    fn apply_clamps_and_leaves_the_movement_alone() {
        let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0)]);
        set.set_target("A", 1.0);
        set.apply("A", 7.0);
        assert_eq!(set.value("A"), Some(1.0));
        assert!(set.moving("A"));
        set.apply("A", -0.5);
        assert_eq!(set.value("A"), Some(0.0));
        assert_eq!(set.target("A"), Some(1.0));
    }

    #[test]
    fn regulator_is_value_over_maximum() {
        let mut set = ControlSet::new(vec![Setting::new("Regulator", 0.0, 2.0, 0.0)]);
        set.set_value("Regulator", 0.5);
        assert_eq!(set.throttle_fraction(), 0.25);
        let mut set = ControlSet::new(vec![Setting::new("Regulator", -1.0, 1.0, -1.0)]);
        set.set_value("Regulator", -0.5);
        assert_eq!(set.throttle_fraction(), 0.0);
    }

    #[test]
    fn a_combined_lever_alone_gives_no_power() {
        // Only a script turns `ThrottleAndBrake` into `Regulator`.
        let mut set = ControlSet::new(vec![Setting::new("ThrottleAndBrake", 0.0, 1.0, 0.0)]);
        set.set_value("ThrottleAndBrake", 1.0);
        assert_eq!(set.throttle_fraction(), 0.0);
    }

    #[test]
    fn combined_throttle_brake_reads_its_throttle_notch() {
        let lever = named(
            "CombinedThrottleBrake",
            0.0,
            1.0,
            &[("Apply", 0.0), ("Release", 0.4), ("Throttle", 0.5)],
        );
        let mut set = ControlSet::new(vec![lever]);
        // The last notch runs from 0.5 to the maximum 1: a quarter of the way through is 0.625.
        set.set_value("CombinedThrottleBrake", 0.625);
        assert_eq!(set.throttle_fraction(), 0.75);
        set.set_value("CombinedThrottleBrake", 0.25);
        assert_eq!(set.throttle_fraction(), 0.0);
    }

    #[test]
    fn asking_for_power_sets_the_throttle_notch_target() {
        let lever = named(
            "CombinedThrottleBrake",
            0.0,
            1.0,
            &[("Apply", 0.0), ("Throttle", 0.5)],
        );
        let mut set = ControlSet::new(vec![lever]);
        assert!(set.set_combined_throttle(0.75));
        // 1 - 0.75 = a quarter of the way through the notch: 0.5 + 0.25 * 0.5.
        assert_eq!(set.target("CombinedThrottleBrake"), Some(0.625));
        assert!(!ControlSet::new(Vec::new()).set_combined_throttle(1.0));
    }

    #[test]
    fn a_value_below_the_first_notch_reads_as_the_last() {
        let lever = named("C", 0.0, 1.0, &[("A", 0.2), ("B", 0.6)]);
        assert_eq!(lever.current_notch(0.1).map(|(n, _)| n), Some("B"));
        let (name, within) = lever.current_notch(0.4).unwrap();
        assert_eq!(name, "A");
        assert!((within - 0.5).abs() < 1e-5);
    }

    use super::*;
    use crate::setting::tests::class_166;
    use crate::{Lever, Notches};

    fn lever(speed: f32, notches: Notches, rest: bool, auto: bool) -> Lever {
        Lever {
            difficulty: Difficulty::StopGo,
            speed,
            notches,
            rest_in_notch: rest,
            auto_release: auto,
        }
    }

    fn run(set: &mut ControlSet, seconds: f64) {
        for _ in 0..(seconds * 60.0).round() as usize {
            set.update(1.0 / 60.0);
        }
    }

    #[test]
    fn reverser_takes_a_second() {
        // Range -1 to 1, speed 1 (spec rule 5).
        let mut set = ControlSet::new(vec![
            Setting::new("Reverser", -1.0, 1.0, 0.0).with_lever(lever(
                1.0,
                Notches::None,
                false,
                false,
            )),
        ]);
        assert!(set.hold("Reverser", 1.0));
        run(&mut set, 0.5);
        assert!((set.value("Reverser").unwrap() - 0.5).abs() < 1e-3);
        run(&mut set, 0.6);
        assert_eq!(set.value("Reverser"), Some(1.0));
        assert!(!set.moving("Reverser"));
    }

    #[test]
    fn a_lever_without_notches_stays_where_let_go() {
        let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0).with_lever(lever(
            1.0,
            Notches::None,
            false,
            false,
        ))]);
        set.hold("A", 1.0);
        run(&mut set, 0.3);
        set.release("A");
        run(&mut set, 1.0);
        assert!((set.value("A").unwrap() - 0.3).abs() < 1e-3);
    }

    #[test]
    fn a_notched_lever_settles_in_a_notch() {
        let mut set = ControlSet::new(vec![class_166()]);
        set.set_value("ThrottleAndBrake", 0.25);
        set.hold("ThrottleAndBrake", 1.0);
        run(&mut set, 0.5); // 0.25 + 0.5 = 0.75 on the way up
        set.release("ThrottleAndBrake");
        run(&mut set, 1.0);
        assert_eq!(set.value("ThrottleAndBrake"), Some(0.75));
    }

    #[test]
    fn a_spring_button_goes_back() {
        let mut set = ControlSet::new(vec![Setting::new("Horn", 0.0, 1.0, 0.0).with_lever(lever(
            4.0,
            Notches::None,
            false,
            true,
        ))]);
        set.hold("Horn", 1.0);
        run(&mut set, 1.0);
        assert_eq!(set.value("Horn"), Some(1.0));
        set.release("Horn");
        run(&mut set, 1.0);
        assert_eq!(set.value("Horn"), Some(0.0));
    }

    #[test]
    fn speed_zero_jumps() {
        let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0).with_lever(lever(
            0.0,
            Notches::None,
            false,
            false,
        ))]);
        set.hold("A", 1.0);
        set.update(0.001);
        assert_eq!(set.value("A"), Some(1.0));
    }

    #[test]
    fn a_slow_frame_is_capped() {
        let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 100.0, 0.0).with_lever(lever(
            1.0,
            Notches::None,
            false,
            false,
        ))]);
        set.hold("A", 1.0);
        set.update(5.0);
        assert!((set.value("A").unwrap() - 1.0 / 15.0).abs() < 1e-6);
    }

    #[test]
    fn values_are_limited_and_unknown_names_are_quiet() {
        let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 5.0)]);
        assert_eq!(set.value("A"), Some(0.0));
        set.update(1.0);
        assert_eq!(set.value("A"), Some(1.0));
        set.set_value("A", -3.0);
        assert_eq!(set.value("A"), Some(0.0));
        set.set_value("Nope", 1.0);
        assert_eq!(set.value("Nope"), None);
        assert!(!set.hold("A", 1.0), "no lever, so the player cannot use it");
    }

    #[test]
    fn a_target_beyond_the_range_ends_at_the_limit() {
        let mut set = ControlSet::new(vec![Setting::new("A", 0.0, 1.0, 0.0).with_lever(lever(
            1.0,
            Notches::None,
            false,
            false,
        ))]);
        set.set_target("A", 3.0);
        run(&mut set, 2.0);
        assert_eq!(set.value("A"), Some(1.0));
        assert!(!set.moving("A"));
    }
}
