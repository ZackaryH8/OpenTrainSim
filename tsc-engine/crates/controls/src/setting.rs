//! What a control is: its levers, notches and the difficulty it works at.

/// Who may use a control (spec rule 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    StopGo,
    StopGoOnly,
    Intermediate,
    #[default]
    Expert,
}

impl Difficulty {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "StopGo" => Self::StopGo,
            "StopGoOnly" => Self::StopGoOnly,
            "Intermediate" => Self::Intermediate,
            "Expert" => Self::Expert,
            _ => return None,
        })
    }

    /// Whether a player at level `level` can use a control of this setting. The level is
    /// one of `StopGoOnly` (simple), `Intermediate` and `Expert`.
    pub fn usable_at(self, level: Self) -> bool {
        use Difficulty::*;
        match self {
            StopGo => true,
            StopGoOnly => level == StopGoOnly,
            Intermediate => matches!(level, Intermediate | Expert),
            Expert => level == Expert,
        }
    }
}

/// The detents of a lever.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Notches {
    #[default]
    None,
    /// `N` positions spread evenly from the minimum to the maximum.
    Even(u32),
    /// The values written in the blueprint, in file order.
    Listed(Vec<f32>),
}

/// How the player moves a control: one element of the blueprint's `InterfaceElements`.
#[derive(Debug, Clone, PartialEq)]
pub struct Lever {
    pub difficulty: Difficulty,
    /// Value units per second (`DigitalInputSensitivity`); 0 jumps straight to the target.
    pub speed: f32,
    pub notches: Notches,
    /// Moves to the nearest notch when let go.
    pub rest_in_notch: bool,
    /// A push button. One that does not spring back goes on moving when let go.
    pub button: bool,
    /// A button that goes back to its minimum when let go.
    pub auto_release: bool,
}

/// A notch as the HUD names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Notch {
    /// In the game's language; empty for none.
    pub name: String,
    /// Where it is, in the control's units.
    pub value: f32,
    /// Red, green, blue and alpha behind the name; all 0 for none.
    pub colour: [f32; 4],
}

/// Another control that follows one (`ControlReference` of a `cInteriorMultiRefLever`).
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// The control that is driven (`ReferenceName`).
    pub control: String,
    pub minimum: f32,
    pub maximum: f32,
    pub output_at_min: f32,
    pub output_at_max: f32,
    /// The player can no longer use the driven control (`DisableInput`).
    pub disable_input: bool,
}

impl Link {
    /// What the driven control gets when the driving one is at `value`: linear between the two
    /// outputs inside the range, the nearer one outside it (spec rule 12).
    pub fn output(&self, value: f32) -> f32 {
        if value > self.maximum {
            self.output_at_max
        } else if value <= self.minimum {
            self.output_at_min
        } else {
            let ratio = (value - self.minimum) / (self.maximum - self.minimum);
            self.output_at_min + (self.output_at_max - self.output_at_min) * ratio
        }
    }
}

/// One control of a vehicle, as the blueprint describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub name: String,
    pub minimum: f32,
    pub maximum: f32,
    pub default: f32,
    /// The ways to move it. Empty for gauges and for values only scripts set.
    pub levers: Vec<Lever>,
    /// The named notches of the first irregular notched lever, as (identifier, value where it
    /// starts) in file order. Empty if the control has none. The engine reads a control's state
    /// as the notch it is in (spec: controls, "Notch state").
    pub identifiers: Vec<(String, f32)>,
    /// What the HUD calls the notches, in file order. Empty if it shows a
    /// percentage (spec: dlg.md, "Lever readouts").
    pub shown: Vec<Notch>,
    /// `ApplyToConsist`: the driven vehicle's value goes to the other vehicles of the train.
    pub apply_to_consist: bool,
    /// The controls this one drives (spec rule 12).
    pub links: Vec<Link>,
    /// How many of `links`, from the first, are of its first multi-reference lever: those lend
    /// it the notches of the control they drive (spec rule 9a).
    pub lending: usize,
}

impl Setting {
    /// A control with no lever.
    pub fn new(name: &str, minimum: f32, maximum: f32, default: f32) -> Self {
        Self {
            name: name.to_owned(),
            minimum,
            maximum,
            default,
            levers: Vec::new(),
            identifiers: Vec::new(),
            shown: Vec::new(),
            apply_to_consist: false,
            links: Vec::new(),
            lending: 0,
        }
    }

    /// The notch `value` is in and how far through it, 0 to 1
    /// (`cEngineSimCabControls::GetCurrentNotch`). A notch runs from its own value to the next
    /// notch's, the last to the control's maximum. A value below the first notch reads as the
    /// last notch, as the original does. `None` for a control without named notches.
    pub fn current_notch(&self, value: f32) -> Option<(&str, f32)> {
        let last = self.identifiers.last()?;
        let mut found = (last.0.as_str(), (value - last.1) / (self.maximum - last.1));
        for pair in self.identifiers.windows(2) {
            if value >= pair[0].1 && pair[1].1 > value {
                found = (
                    pair[0].0.as_str(),
                    (value - pair[0].1) / (pair[1].1 - pair[0].1),
                );
                break;
            }
        }
        Some(found)
    }

    /// What the HUD writes on the lever at `value` (`GetCurrentNotch`, the branch with a
    /// name): of the first two neighbouring notches, in file order, that `value` lies between,
    /// the nearer one, the first in a tie; the last notch if there are none. Not the same rule
    /// as [`current_notch`](Self::current_notch). `None` without a name to show.
    pub(crate) fn shown_notch(&self, value: f32) -> Option<&Notch> {
        let mut found = self.shown.last()?;
        for pair in self.shown.windows(2) {
            let (first, second) = (pair[0].value, pair[1].value);
            if (value >= first && second > value) || (first >= value && value > second) {
                let nearer = (value - second).abs() < (value - first).abs();
                found = &pair[usize::from(nearer)];
                break;
            }
        }
        Some(found).filter(|notch| !notch.name.is_empty())
    }

    /// The value that puts the control `within` (0 to 1) the way through the notch called
    /// `name` (`cEngineSimCabControls::SetCurrentNotch`, which puts it there at once).
    pub fn notch_value(&self, name: &str, within: f32) -> Option<f32> {
        let index = self.identifiers.iter().position(|(n, _)| n == name)?;
        let start = self.identifiers[index].1;
        let end = self
            .identifiers
            .get(index + 1)
            .map_or(self.maximum, |next| next.1);
        Some(start + within * (end - start))
    }

    pub fn with_lever(mut self, lever: Lever) -> Self {
        self.levers.push(lever);
        self
    }

    /// The lever a player at `level` uses: the first one allowed at that level.
    pub fn lever_for(&self, level: Difficulty) -> Option<&Lever> {
        self.levers
            .iter()
            .find(|lever| lever.difficulty.usable_at(level))
    }

    /// The lever whose notches the control settles in, whatever its difficulty: the first with
    /// even notches, else the first with listed ones.
    pub(crate) fn notched(&self) -> Option<&Lever> {
        let first = |wanted: fn(&Notches) -> bool| self.levers.iter().find(|l| wanted(&l.notches));
        first(|notches| matches!(notches, Notches::Even(_)))
            .or_else(|| first(|notches| matches!(notches, Notches::Listed(_))))
    }

    /// Limits a value to the range (rule 1). A broken range (min above max) gives the minimum.
    pub fn limit(&self, value: f32) -> f32 {
        if self.minimum >= self.maximum {
            return self.minimum;
        }
        value.clamp(self.minimum, self.maximum)
    }

    /// Where a lever let go at `value` settles, if it rests in notches (rule 9).
    pub fn nearest_notch(&self, notches: &Notches, value: f32) -> Option<f32> {
        match notches {
            Notches::None => None,
            Notches::Even(count) if *count >= 2 => {
                let span = self.maximum - self.minimum;
                let last = (*count - 1) as f32;
                let position = if span > 0.0 {
                    (value - self.minimum) / span
                } else {
                    1.0
                };
                let k = (position * last + 0.5).floor().clamp(0.0, last);
                Some(self.minimum + k / last * span)
            }
            Notches::Even(_) => None,
            Notches::Listed(list) => {
                // Of the first two neighbours in the list that the value lies between, the nearer
                // one, the earlier in a tie; without such a pair, the last.
                let between = |pair: &&[f32]| {
                    (value >= pair[0] && pair[1] > value) || (pair[0] >= value && value > pair[1])
                };
                match list.windows(2).find(between) {
                    Some(pair) if (value - pair[1]).abs() < (value - pair[0]).abs() => {
                        Some(pair[1])
                    }
                    Some(pair) => Some(pair[0]),
                    None => list.last().copied(),
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The Class 166 throttle, spec "Checks for an implementation".
    pub fn class_166() -> Setting {
        Setting::new("ThrottleAndBrake", 0.0, 1.0, 0.25).with_lever(Lever {
            difficulty: Difficulty::Expert,
            speed: 1.0,
            notches: Notches::Listed(vec![
                0.0, 0.08, 0.18, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.9, 1.0,
            ]),
            rest_in_notch: true,
            button: false,
            auto_release: false,
        })
    }

    #[test]
    fn listed_notches_follow_the_spec() {
        let setting = class_166();
        let notches = &setting.levers[0].notches;
        for (at, settles) in [
            (0.669, 0.65),
            (0.798, 0.75),
            (0.928, 0.9),
            (0.731, 0.75),
            (0.511, 0.55),
        ] {
            assert_eq!(setting.nearest_notch(notches, at), Some(settles), "{at}");
        }
    }

    #[test]
    fn a_tie_goes_to_the_first_listed() {
        let setting = Setting::new("X", 0.0, 1.0, 0.0);
        let notches = Notches::Listed(vec![0.0, 1.0]);
        assert_eq!(setting.nearest_notch(&notches, 0.5), Some(0.0));
    }

    #[test]
    fn even_notches_round_half_up() {
        let setting = Setting::new("X", -1.0, 1.0, 0.0);
        let notches = Notches::Even(5);
        assert_eq!(setting.nearest_notch(&notches, 0.2), Some(0.0));
        assert_eq!(setting.nearest_notch(&notches, 0.3), Some(0.5));
        assert_eq!(setting.nearest_notch(&notches, 0.25), Some(0.5));
        assert_eq!(setting.nearest_notch(&notches, -1.0), Some(-1.0));
        assert_eq!(setting.nearest_notch(&notches, 5.0), Some(1.0));
    }

    #[test]
    fn difficulty_table() {
        use Difficulty::*;
        assert!(StopGoOnly.usable_at(StopGoOnly) && !StopGoOnly.usable_at(Expert));
        assert!(Intermediate.usable_at(Expert) && !Intermediate.usable_at(StopGoOnly));
        assert!(Expert.usable_at(Expert) && !Expert.usable_at(Intermediate));
        assert!(StopGo.usable_at(StopGoOnly) && StopGo.usable_at(Intermediate));
    }

    #[test]
    fn the_hud_takes_the_nearer_of_the_notches_around_the_value() {
        let mut setting = Setting::new("VirtualThrottle", 0.0, 1.0, 0.0);
        assert_eq!(setting.shown_notch(0.5), None);
        // Out of order, as some blueprints have it.
        setting.shown = [
            ("Off", 0.0),
            ("90 kN", 0.3),
            ("130 kN", 0.2),
            ("", 0.6),
            ("Max", 1.0),
        ]
        .map(|(name, value)| Notch {
            name: name.to_owned(),
            value,
            colour: [0.0; 4],
        })
        .to_vec();
        for (value, name) in [
            (0.0, Some("Off")),
            (0.15, Some("Off")),
            (0.16, Some("90 kN")),
            (0.3, Some("90 kN")),
            (0.62, None),
            (0.9, Some("Max")),
            (1.0, Some("Max")),
            (-0.5, Some("Max")),
        ] {
            let found = setting.shown_notch(value).map(|notch| notch.name.as_str());
            assert_eq!(found, name, "{value}");
        }
    }
}
