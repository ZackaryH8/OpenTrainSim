//! `SysCall`: the scenario and the global managers (spec: `lua-api/README.md`, "How SysCall finds its target").

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lua::{LResult, Value};

use crate::args::{b, n, num, s, text};
use crate::object::ObjectRef;

pub type ScenarioRef = Rc<RefCell<dyn Scenario>>;

/// What `SysCall("Target:Fn", ...)` reaches.
pub trait Scenario {
    /// `path` is the part before the last colon ("ScenarioManager", "PlayerEngine", "Obj:Child", or empty).
    fn syscall(&mut self, path: &str, func: &str, args: &[Value]) -> Option<LResult<Vec<Value>>>;
    /// A frame of `dt` seconds has passed.
    fn advance(&mut self, dt: f64);
    /// Deferred events that came due; the host calls `OnEvent(name)` for each.
    fn take_due_events(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// Conditions being tested; the host calls `TestCondition(name)` once per frame for each.
    fn active_conditions(&self) -> Vec<String> {
        Vec::new()
    }
    /// What `TestCondition` returned; non-zero ends the test (spec: lifecycle, scenario scripts).
    fn condition_result(&mut self, _name: &str, _result: i32) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MessageKind {
    Info,
    Alert,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub kind: MessageKind,
    /// Text, or the key of one in the language tables; so is `text`.
    pub title: String,
    pub text: String,
    /// Seconds on screen; 0 until dismissed.
    pub seconds: f32,
    /// The game waits while it is shown.
    pub pause: bool,
    /// Raised when it is dismissed.
    pub event: Option<String>,
}

impl Message {
    fn ending(title: &str, text: Option<String>) -> Self {
        Self {
            kind: MessageKind::Info,
            title: title.to_owned(),
            text: text.unwrap_or_default(),
            seconds: 0.0,
            pause: true,
            event: None,
        }
    }
}

struct Deferred {
    name: String,
    due: f64,
}

/// A working scenario model: clocks, conditions, deferred events, messages and named objects.
pub struct ScenarioState {
    /// Seconds since midnight.
    pub time_of_day: f64,
    /// Seconds since the scenario started.
    pub scenario_time: f64,
    /// Seconds since the game started simulating (never reset).
    pub simulation_time: f64,
    /// 0 spring, 1 summer, 2 autumn, 3 winter.
    pub season: i32,
    pub expert_mode: bool,
    /// `LockControls`: the player's keyboard and cab controls are out of use.
    pub controls_locked: bool,
    /// The scenario's named objects, searched first by `SysCall`.
    pub objects: HashMap<String, ObjectRef>,
    /// What `PlayerEngine` is, searched second.
    pub player: Option<ObjectRef>,
    /// The vehicles by running number, searched last.
    pub numbers: HashMap<String, ObjectRef>,
    pub messages: Vec<Message>,
    pub complete: bool,
    pub failed: Option<String>,
    pub weather: Weather,
    pub camera: String,
    pub sounds_playing: Vec<String>,
    pub highlighted: Vec<String>,
    pub stats: HashMap<String, f32>,
    /// The scored operational errors by type (`cErrorMonitor::RecordOperationalError`): 2 is a
    /// signal passed at danger. The amount is what was added up for that type.
    pub operational_errors: HashMap<i32, f32>,
    conditions: Vec<String>,
    condition_status: HashMap<String, i32>,
    deferred: Vec<Deferred>,
    due: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Weather {
    pub precipitation_type: i32,
    pub density: f32,
    pub speed: f32,
    /// The chain a script has asked for and the weather has not yet been told of.
    pub chain_request: Option<String>,
}

impl Default for ScenarioState {
    fn default() -> Self {
        ScenarioState {
            time_of_day: 12.0 * 3600.0,
            scenario_time: 0.0,
            simulation_time: 0.0,
            season: 1,
            expert_mode: true,
            controls_locked: false,
            objects: HashMap::new(),
            player: None,
            numbers: HashMap::new(),
            messages: Vec::new(),
            complete: false,
            failed: None,
            weather: Weather::default(),
            camera: String::new(),
            sounds_playing: Vec::new(),
            highlighted: Vec::new(),
            stats: HashMap::new(),
            operational_errors: HashMap::new(),
            conditions: Vec::new(),
            condition_status: HashMap::new(),
            deferred: Vec::new(),
            due: Vec::new(),
        }
    }
}

impl ScenarioState {
    pub fn new() -> ScenarioState {
        ScenarioState::default()
    }

    pub fn into_ref(self) -> Rc<RefCell<ScenarioState>> {
        Rc::new(RefCell::new(self))
    }

    /// Scores an operational error of `kind` worth `amount`.
    pub fn record_operational_error(&mut self, kind: i32, amount: f32) {
        *self.operational_errors.entry(kind).or_insert(0.0) += amount;
    }

    /// How many kinds of operational error have been scored.
    pub fn operational_error_kinds(&self) -> usize {
        self.operational_errors
            .values()
            .filter(|&&a| a != 0.0)
            .count()
    }

    /// The driver passed a signal at danger (signal message 14, `cEngine::vf14`). In a
    /// scenario this ends it as failed with the reason `GameOverSPAD`; the game also does so
    /// for any scenario or free roam when the player's `GameplayExitOnSPAD` option is on.
    /// Returns whether it ended the scenario.
    pub fn signal_passed_at_danger(&mut self) -> bool {
        if self.failed.is_some() || self.complete {
            return false;
        }
        self.failed = Some("GameOverSPAD".to_owned());
        self.messages.push(Message::ending(
            "Scenario failed",
            Some("Signal passed at danger".to_owned()),
        ));
        true
    }

    /// The player's train derailed (`cConsist::SetDerailed`): the scenario ends as failed with the
    /// reason `TRAINDERAILMENT`, and `text` says how it came to that. Returns whether it ended the
    /// scenario.
    pub fn train_derailed(&mut self, text: &str) -> bool {
        if self.failed.is_some() || self.complete {
            return false;
        }
        self.failed = Some("TRAINDERAILMENT".to_owned());
        self.messages
            .push(Message::ending("Derailed", Some(text.to_owned())));
        true
    }

    /// Has the script's `OnEvent(name)` called at the next frame.
    pub fn raise(&mut self, name: &str) {
        self.due.push(name.to_owned());
    }

    /// Names an object of the scenario that `SysCall` can address. `PlayerEngine` is the player's
    /// own engine, and sets it unless the scenario names an object so (`ResolveSysCallTarget`
    /// tries named objects, then `PlayerEngine`, then running numbers).
    pub fn add_object(&mut self, name: &str, o: ObjectRef) {
        if name == "PlayerEngine" {
            self.player = Some(o);
        } else {
            self.objects.insert(name.to_string(), o);
        }
    }

    /// Lets `SysCall` reach a vehicle by its running number.
    pub fn add_number(&mut self, number: &str, o: ObjectRef) {
        self.numbers.insert(number.to_string(), o);
    }

    fn resolve(&self, name: &str) -> Option<ObjectRef> {
        self.objects
            .get(name)
            .cloned()
            .or_else(|| self.player.clone().filter(|_| name == "PlayerEngine"))
            .or_else(|| self.numbers.get(name).cloned())
    }

    fn manager(&mut self, m: &str, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        let one = |v: Value| Some(vec![v]);
        match (m, func) {
            // ----- ScenarioManager -----
            ("ScenarioManager" | "", "GetTimeOfDay") => one(n(self.time_of_day as f32)),
            ("ScenarioManager" | "", "GetScenarioTime") => one(n(self.scenario_time as f32)),
            ("ScenarioManager" | "", "GetSimulationTime") => one(n(self.simulation_time as f32)),
            ("ScenarioManager" | "", "GetSeason") => one(n(self.season as f32)),
            ("ScenarioManager" | "", "IsExpertMode") => one(b(self.expert_mode)),
            (
                "ScenarioManager" | "",
                "ShowMessage" | "ShowInfoMessageExt" | "ShowAlertMessageExt",
            ) => {
                let alert = func == "ShowAlertMessageExt"
                    || func == "ShowMessage" && num(a, 2) == Some(1.0);
                self.messages.push(Message {
                    kind: if alert {
                        MessageKind::Alert
                    } else {
                        MessageKind::Info
                    },
                    title: text(a, 0).unwrap_or_default(),
                    text: text(a, 1).unwrap_or_default(),
                    seconds: if func == "ShowMessage" {
                        0.0
                    } else {
                        num(a, 2).unwrap_or(0.0)
                    },
                    pause: func == "ShowInfoMessageExt"
                        && a.get(5).is_some_and(|v| {
                            !matches!(v, Value::Nil | Value::Bool(false)) && num(a, 5) != Some(0.0)
                        }),
                    event: (func == "ShowAlertMessageExt")
                        .then(|| text(a, 3))
                        .flatten()
                        .filter(|event| !event.is_empty()),
                });
                Some(vec![])
            }
            ("ScenarioManager" | "", "TriggerScenarioComplete") => {
                self.complete = true;
                self.messages
                    .push(Message::ending("Scenario complete", text(a, 0)));
                Some(vec![])
            }
            ("ScenarioManager" | "", "TriggerScenarioFailure") => {
                self.failed = Some(text(a, 0).unwrap_or_default());
                self.messages
                    .push(Message::ending("Scenario failed", text(a, 0)));
                Some(vec![])
            }
            // False, and nothing changes, while the event is already waiting (public docs).
            ("ScenarioManager" | "", "TriggerDeferredEvent") => {
                let name = text(a, 0)?;
                let new = self.deferred.iter().all(|d| d.name != name);
                if new {
                    let delay = f64::from(num(a, 1).unwrap_or(0.0));
                    self.deferred.push(Deferred {
                        name,
                        due: self.simulation_time + delay,
                    });
                }
                one(b(new))
            }
            ("ScenarioManager" | "", "CancelDeferredEvent") => {
                let name = text(a, 0)?;
                let before = self.deferred.len();
                self.deferred.retain(|d| d.name != name);
                one(b(self.deferred.len() != before))
            }
            ("ScenarioManager" | "", "BeginConditionCheck") => {
                let c = text(a, 0)?;
                let new = !self.conditions.contains(&c);
                if new {
                    self.conditions.push(c.clone());
                    self.condition_status.insert(c, 0);
                }
                one(b(new))
            }
            ("ScenarioManager" | "", "EndConditionCheck") => {
                let c = text(a, 0)?;
                let before = self.conditions.len();
                self.conditions.retain(|x| *x != c);
                one(b(self.conditions.len() != before))
            }
            ("ScenarioManager" | "", "GetConditionStatus") => {
                let c = text(a, 0)?;
                one(n(self.condition_status.get(&c).copied().unwrap_or(0) as f32))
            }
            ("ScenarioManager" | "", "PlayDialogueSound") => {
                if let Some(f) = text(a, 0) {
                    self.sounds_playing.push(f);
                }
                Some(vec![])
            }
            ("ScenarioManager" | "", "StopDialogueSound") => {
                let f = text(a, 0);
                self.sounds_playing.retain(|x| Some(x) != f.as_ref());
                Some(vec![])
            }
            ("ScenarioManager" | "", "IsDialogueSoundPlaying") => {
                let f = text(a, 0)?;
                one(b(self.sounds_playing.contains(&f)))
            }
            ("ScenarioManager" | "", "IsVideoMessagePlaying") => one(b(false)),
            (
                "ScenarioManager" | "",
                "PlayVideoMessage"
                | "StopVideoMessage"
                | "UnhideDriverInstruction"
                | "RegisterRecordedMessage",
            ) => Some(vec![]),
            ("ScenarioManager" | "", "FormatString") => {
                // FormatString(format, ...): `%s`/`%d`-style substitution with the game's own text
                let f = text(a, 0)?;
                let mut out = String::new();
                let mut it = a[1..].iter();
                let mut chars = f.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '%' && chars.peek().is_some_and(|x| x.is_ascii_alphabetic()) {
                        chars.next();
                        out.push_str(&it.next().map(Value::to_display).unwrap_or_default());
                    } else {
                        out.push(c);
                    }
                }
                one(s(&out))
            }
            ("ScenarioManager" | "", "GetLocalisedString") => {
                one(s(&text(a, 0).unwrap_or_default()))
            }
            ("ScenarioManager" | "", "IsAtDestination") => one(b(false)),
            // ----- WeatherController -----
            ("WeatherController" | "", "GetCurrentPrecipitationType") => {
                one(n(self.weather.precipitation_type as f32))
            }
            ("WeatherController" | "", "GetPrecipitationDensity") => one(n(self.weather.density)),
            ("WeatherController" | "", "GetPrecipitationSpeed") => one(n(self.weather.speed)),
            ("WeatherController" | "", "SetCurrentWeatherEventChain") => {
                self.weather.chain_request = Some(text(a, 0).unwrap_or_default());
                Some(vec![])
            }
            // ----- CameraManager, WindowsManager -----
            ("CameraManager" | "", "ActivateCamera") => {
                self.camera = text(a, 0).unwrap_or_default();
                Some(vec![])
            }
            ("WindowsManager" | "", "HighlightControl") => {
                if let Some(c) = text(a, 0) {
                    self.highlighted.push(c);
                }
                Some(vec![])
            }
            ("WindowsManager" | "", "StopHighlightControl") => {
                let c = text(a, 0);
                self.highlighted.retain(|x| Some(x) != c.as_ref());
                Some(vec![])
            }
            // ----- AchievementManager -----
            ("AchievementManager" | "", "GetStatValueFloat" | "GetStatValueInt") => {
                let k = text(a, 0)?;
                one(n(self.stats.get(&k).copied().unwrap_or(0.0)))
            }
            ("AchievementManager" | "", "SetStatValueFloat" | "SetStatValueInt") => {
                let k = text(a, 0)?;
                self.stats.insert(k, num(a, 1).unwrap_or(0.0));
                Some(vec![])
            }
            _ => None,
        }
    }
}

const MANAGERS: [&str; 5] = [
    "ScenarioManager",
    "AchievementManager",
    "WeatherController",
    "CameraManager",
    "WindowsManager",
];

impl Scenario for ScenarioState {
    fn syscall(&mut self, path: &str, func: &str, args: &[Value]) -> Option<LResult<Vec<Value>>> {
        // managers are searched first, by name; with no name, every manager in turn
        if path.is_empty() || MANAGERS.contains(&path) {
            if let Some(r) = self.manager(path, func, args) {
                return Some(Ok(r));
            }
            if MANAGERS.contains(&path) {
                return None;
            }
        }
        // otherwise the path names an object of the scenario ("Obj" or "Obj:Child")
        let (obj, child) = path.split_once(':').unwrap_or((path, ""));
        let o = self.resolve(obj)?;
        let mut o = o.try_borrow_mut().ok()?;
        o.call(child, func, args)
    }

    fn advance(&mut self, dt: f64) {
        self.time_of_day = (self.time_of_day + dt) % 86400.0;
        self.scenario_time += dt;
        self.simulation_time += dt;
        let now = self.simulation_time;
        let mut i = 0;
        while i < self.deferred.len() {
            if self.deferred[i].due <= now {
                let d = self.deferred.remove(i);
                self.due.push(d.name);
            } else {
                i += 1;
            }
        }
    }

    fn take_due_events(&mut self) -> Vec<String> {
        std::mem::take(&mut self.due)
    }

    fn active_conditions(&self) -> Vec<String> {
        self.conditions.clone()
    }

    fn condition_result(&mut self, name: &str, result: i32) {
        if result != 0 {
            self.condition_status.insert(name.to_string(), result);
            self.conditions.retain(|c| c != name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operational_errors_add_up_by_kind() {
        let mut state = ScenarioState::new();
        state.record_operational_error(2, 1.0);
        state.record_operational_error(2, 1.0);
        state.record_operational_error(7, 0.5);
        assert_eq!(state.operational_errors[&2], 2.0);
        assert_eq!(state.operational_error_kinds(), 2);
    }

    #[test]
    fn a_signal_passed_at_danger_fails_the_scenario_once() {
        let mut state = ScenarioState::new();
        assert!(state.signal_passed_at_danger());
        assert_eq!(state.failed.as_deref(), Some("GameOverSPAD"));
        assert_eq!(state.messages.len(), 1);
        assert!(!state.signal_passed_at_danger());
        assert_eq!(state.messages.len(), 1);
    }

    #[test]
    fn a_derailment_fails_the_scenario_once() {
        let mut state = ScenarioState::new();
        assert!(state.train_derailed("why"));
        assert_eq!(state.failed.as_deref(), Some("TRAINDERAILMENT"));
        assert!(!state.train_derailed("why"));
        assert!(!state.signal_passed_at_danger());
        assert_eq!(state.messages.len(), 1);
    }
}
