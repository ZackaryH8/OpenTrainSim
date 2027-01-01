//! All the controls of one vehicle, and how a lever moves towards where it is sent.

use std::collections::{HashMap, HashSet};

use saves::Archive;

use crate::{Difficulty, Notch, Setting};

/// The longest time one frame moves levers for, seconds (spec: "A slow frame moves levers by
/// at most `s/15`").
pub const MAX_STEP: f64 = 1.0 / 15.0;

#[derive(Debug, Clone)]
struct Control {
    setting: Setting,
    value: f32,
    /// Where a moving lever is heading.
    target: Option<f32>,
    /// Where the first update sends it, until that has run: its default, unless the drive has
    /// put it somewhere else to start with.
    start: Option<f32>,
    /// The first update has just sent it off; it takes its first step in the next one.
    sent_off: bool,
    /// A link that drives it has taken it from the player (`DisableInput`).
    taken: bool,
}

impl Control {
    /// The values a moving control goes through in `seconds`, one for each of its levers. The
    /// movement is over once it gets past where it is sent. The values are not limited: a control
    /// sent out of its range never arrives, and is told of every frame (spec: controls.md, rule 17).
    fn steps(&mut self, seconds: f64) -> Vec<f32> {
        if std::mem::take(&mut self.sent_off) {
            return Vec::new();
        }
        let seconds = seconds.clamp(0.0, MAX_STEP) as f32;
        let mut value = self.value;
        let mut steps = Vec::new();
        for lever in &self.setting.levers {
            let Some(target) = self.target else { break };
            let step = lever.speed * seconds;
            let (next, arrived) = if target <= value {
                (value - step, value - step < target)
            } else {
                (value + step, value + step > target)
            };
            let next = if arrived || lever.speed <= 0.0 {
                self.target = None;
                target
            } else {
                next
            };
            steps.push(next);
            value = self.setting.limit(next);
        }
        steps
    }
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
    /// Where each is in `controls`, by name; the first, if two have the same.
    index: HashMap<String, usize>,
    /// What the player may use.
    level: Difficulty,
}

impl ControlSet {
    /// Every control starts at 0 (within its range) with no target. The first
    /// [`update`](Self::update) or [`propose`](Self::propose) sends each one with a lever off to
    /// its default, or to where [`set_value`](Self::set_value) has put it before then, whatever the
    /// scripts have done with it; the ones after that move it. A control without a lever stays at 0 until something sets it
    /// (`cControlContainer::UpdateControls`; spec: controls.md, rule 3a).
    pub fn new(settings: Vec<Setting>) -> Self {
        let mut index = HashMap::new();
        for (at, setting) in settings.iter().enumerate() {
            index.entry(setting.name.clone()).or_insert(at);
        }
        let taken: HashSet<String> = settings
            .iter()
            .flat_map(|setting| &setting.links)
            .filter(|link| link.disable_input)
            .map(|link| link.control.clone())
            .collect();
        let controls = settings
            .into_iter()
            .map(|setting| Control {
                value: setting.limit(0.0),
                start: Some(setting.limit(setting.default)),
                taken: false,
                setting,
                target: None,
                sent_off: false,
            })
            .collect();
        let mut set = Self {
            controls,
            index,
            level: Difficulty::Expert,
        };
        // Of two with one name, a link finds the first.
        for name in taken {
            if let Some(control) = set.find_mut(&name) {
                control.taken = true;
            }
        }
        set
    }

    /// Which controls the player may use.
    pub fn set_level(&mut self, level: Difficulty) {
        self.level = level;
    }

    fn find(&self, name: &str) -> Option<&Control> {
        self.controls.get(*self.index.get(name)?)
    }

    fn find_mut(&mut self, name: &str) -> Option<&mut Control> {
        self.controls.get_mut(*self.index.get(name)?)
    }

    pub fn exists(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Whether a link has taken this control from the player (`DisableInput`; spec: controls.md,
    /// rule 12). Scripts and the link still move it.
    pub fn taken(&self, name: &str) -> bool {
        self.find(name).is_some_and(|c| c.taken)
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
    /// fraction` of the way through it. It is there at once. `false` if there is no such lever.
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
        self.set_value("CombinedThrottleBrake", target);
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

    /// Puts a control somewhere: limited to the range, and ends any movement. Does nothing for
    /// an unknown control.
    pub fn set_value(&mut self, name: &str, value: f32) {
        self.write(name, |c| {
            c.value = c.setting.limit(value);
            c.target = None;
            c.start = c.start.and(Some(c.value));
        });
    }

    /// Before the first update: the control starts at its default after all, not where
    /// [`set_value`](Self::set_value) put it.
    pub fn start_at_default(&mut self, name: &str) {
        if let Some(c) = self.find_mut(name) {
            c.value = c.setting.limit(0.0);
            c.start = Some(c.setting.limit(c.setting.default));
        }
    }

    /// The player puts a control somewhere with the HUD's lever. It is there at once, and still
    /// counts as moving there, so that the scripts hear of it (spec: hud.md).
    pub fn place(&mut self, name: &str, value: f32) {
        self.write(name, |c| {
            c.value = c.setting.limit(value);
            c.target = Some(c.value);
            c.start = None;
        });
    }

    /// Puts every control where one of the game's own saves has it, by their order: the value, and
    /// where it is going if it is on its way.
    pub fn take_over(&mut self, saved: impl IntoIterator<Item = (f32, Option<f32>)>) {
        for (c, (value, target)) in self.controls.iter_mut().zip(saved) {
            c.value = c.setting.limit(value);
            c.target = target;
            c.start = None;
        }
    }

    /// Sends the value of the control at `at` on to the controls it drives, as every setting of
    /// a value does (spec rule 12): each gets the output as its value (within its range) and as
    /// its target, so it counts as moving there, and drives its own links in turn. `path` keeps
    /// links that go round in a circle from going on for ever.
    fn drive_links(&mut self, at: usize, path: &mut Vec<usize>) {
        path.push(at);
        for link in 0..self.controls[at].setting.links.len() {
            let from = &self.controls[at];
            let link = &from.setting.links[link];
            let out = link.output(from.value);
            let Some(&to) = self.index.get(&link.control) else {
                continue;
            };
            if path.contains(&to) {
                continue;
            }
            let driven = &mut self.controls[to];
            driven.value = driven.setting.limit(out);
            driven.target = Some(out);
            self.drive_links(to, path);
        }
        path.pop();
    }

    /// Changes the control called `name`, then moves what it drives.
    fn write(&mut self, name: &str, change: impl FnOnce(&mut Control)) {
        let Some(&at) = self.index.get(name) else {
            return;
        };
        change(&mut self.controls[at]);
        self.drive_links(at, &mut Vec::new());
    }

    /// `SetControlTargetValue`: starts a movement (rule 17). The target is not limited, but
    /// the value never leaves the range.
    pub fn set_target(&mut self, name: &str, target: f32) {
        if let Some(c) = self.find_mut(name) {
            c.target = Some(target);
        }
    }

    /// Ends any movement, leaving the value where it is (grabbing a lever with the mouse).
    pub fn stop(&mut self, name: &str) {
        if let Some(c) = self.find_mut(name) {
            c.target = None;
        }
    }

    /// `ToggleControl` (rule 11a): the target becomes the maximum if it is the minimum now,
    /// otherwise the minimum.
    pub fn toggle(&mut self, name: &str) {
        if let Some(c) = self.find_mut(name) {
            let minimum = c.setting.minimum;
            c.start = None;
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
        c.start = None;
        c.target = Some(if towards > 0.0 {
            c.setting.maximum
        } else {
            c.setting.minimum
        });
        true
    }

    /// The control whose notches count for the one at `at`: the last that its first
    /// multi-reference lever drives in a range its value is in, else itself (spec rule 9a).
    fn notches_of(&self, at: usize) -> &Setting {
        let own = &self.controls[at];
        let links = &own.setting.links[..own.setting.lending];
        links
            .iter()
            .rev()
            .filter(|link| own.value >= link.minimum && link.maximum >= own.value)
            .find_map(|link| self.setting(&link.control))
            .unwrap_or(&own.setting)
    }

    /// What the HUD writes on the lever `name` (`GetCurrentNotch`): the notch its value is in, of
    /// those of the control it drives there if it drives one. `None` without a name to show.
    pub fn shown_notch(&self, name: &str) -> Option<&Notch> {
        let at = *self.index.get(name)?;
        self.notches_of(at).shown_notch(self.controls[at].value)
    }

    /// The player lets go (rules 9 to 11, `cEngineSimController::StopControl` 0x180c40da0).
    pub fn release(&mut self, name: &str) {
        let Some(&at) = self.index.get(name) else {
            return;
        };
        let own = &self.controls[at];
        if own.setting.levers.is_empty() {
            return;
        }
        let target = match self.notches_of(at).notched() {
            // Even notches are spread over the control's own range.
            Some(lever) if lever.rest_in_notch => {
                own.setting.nearest_notch(&lever.notches, own.value)
            }
            Some(_) => None,
            // The first push button decides; one that does not spring back goes on moving.
            None => match own.setting.levers.iter().find(|lever| lever.button) {
                Some(button) if button.auto_release => Some(own.setting.minimum),
                Some(_) => own.target,
                None => None,
            },
        };
        self.controls[at].target = target;
    }

    /// The first update: every control with a lever heads for where it starts, even if it is
    /// there already, so that the scripts hear of it. Nothing moves yet: the steps come in the
    /// frames after it, so what a script set in its first `Update` is still there in its second
    /// (spec: controls.md, "Timing").
    fn start_new(&mut self) {
        for c in &mut self.controls {
            if let Some(start) = c.start.take()
                && !c.setting.levers.is_empty()
            {
                c.target = Some(start);
                c.sent_off = true;
            }
        }
    }

    /// Moves every moving lever for `seconds` (rule 4). The step is capped at [`MAX_STEP`].
    pub fn update(&mut self, seconds: f64) {
        self.start_new();
        for at in 0..self.controls.len() {
            if let Some(&value) = self.controls[at].steps(seconds).last() {
                self.controls[at].value = self.controls[at].setting.limit(value);
                self.drive_links(at, &mut Vec::new());
            }
        }
    }

    /// Like [`update`](Self::update), but nothing is applied: returns what each moving lever
    /// would become, so a script can see it in `OnControlValueChange` and apply it itself
    /// (spec rules 6 and 7). The movement ends when the value reaches its goal, whoever applies it.
    /// Each lever a control has moves it on; one without never gets anywhere.
    pub fn propose(&mut self, seconds: f64) -> Vec<(String, f32)> {
        (0..)
            .map_while(|at| self.propose_one(at, seconds))
            .flatten()
            .collect()
    }

    /// [`propose`](Self::propose) for the control at `at` alone, counting from 0; `None` past the
    /// last. A step is to be applied before the next control is asked for, as it may drive one
    /// that comes later (spec rule 12).
    pub fn propose_one(&mut self, at: usize, seconds: f64) -> Option<Vec<(String, f32)>> {
        if at == 0 {
            self.start_new();
        }
        let c = self.controls.get_mut(at)?;
        let steps = c.steps(seconds).into_iter();
        Some(steps.map(|value| (c.setting.name.clone(), value)).collect())
    }

    /// Puts `value` on a control without ending a movement in progress (the game does this when
    /// no script handles a lever step).
    pub fn apply(&mut self, name: &str, value: f32) {
        self.write(name, |c| c.value = c.setting.limit(value));
    }

    /// The controls of a saved game in order: the name, the value, and whether the scripts hear
    /// of it, which they do of those with a lever that is at rest (spec: `save-load.md`).
    pub fn restored(&self) -> Vec<(String, f32, bool)> {
        let mut out: Vec<(String, f32, bool)> = Vec::new();
        for c in &self.controls {
            // Of two with one name, only the first can be reached.
            if out.iter().all(|(name, ..)| *name != c.setting.name) {
                let told = c.target.is_none() && !c.setting.levers.is_empty();
                out.push((c.setting.name.clone(), c.value, told));
            }
        }
        out
    }

    /// Saves where every control is, or puts them back, by their names.
    pub fn keep(&mut self, archive: &mut Archive) {
        #[derive(Default)]
        struct Kept {
            name: String,
            value: f32,
            target: Option<f32>,
            start: Option<f32>,
        }
        let kept = self.controls.iter().map(|control| Kept {
            name: control.setting.name.clone(),
            value: control.value,
            target: control.target,
            start: control.start,
        });
        let mut kept: Vec<_> = kept.collect();
        archive.list("controls", &mut kept, Kept::default, |archive, kept| {
            archive.value("name", &mut kept.name);
            archive.value("value", &mut kept.value);
            archive.value("target", &mut kept.target);
            archive.value("start", &mut kept.start);
        });
        let mut left: Vec<_> = self.controls.iter_mut().collect();
        for kept in kept {
            let at = left.iter().position(|own| own.setting.name == kept.name);
            // The vehicle may have changed since.
            let Some(control) = at.map(|at| left.remove(at)) else {
                continue;
            };
            control.value = control.setting.limit(kept.value);
            control.target = kept.target;
            control.start = kept.start;
        }
    }

    /// Whether a lever is on its way somewhere.
    pub fn moving(&self, name: &str) -> bool {
        self.find(name).is_some_and(|c| c.target.is_some())
    }
}

#[cfg(test)]
mod tests;
