//! `SysCall`: the scenario and the global managers (spec: `lua-api/README.md`, "How SysCall finds its target").

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lua::{LResult, Value};
use saves::Archive;

use crate::object::ObjectRef;

mod calls;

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
    /// What the condition's test came to: 0 while it has not been met or failed.
    fn condition_status(&self, _name: &str) -> i32 {
        0
    }
    /// Functions of the scenario's script to call now, without arguments.
    fn take_calls(&mut self) -> Vec<String> {
        Vec::new()
    }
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

/// What a script asks of the parts of the game outside this crate.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Shows a target the task list had hidden: its place among those of all the player's
    /// instructions, from 0.
    Unhide(usize),
    /// Goes to a camera, by the game's name or a scenario object's; back to the last one after
    /// `seconds`, if above 0.
    Camera {
        name: String,
        seconds: f32,
    },
    /// Points the camera in use at a scenario object or a vehicle.
    LookAt(String),
    /// Moves the free camera: longitude, latitude, and metres above the ground.
    JumpTo([f32; 3]),
    /// Turns the cab camera to a control in `seconds`, for `stay` seconds. `zoom` is how
    /// far the lens is in: 0 not at all, 1 all the way.
    LookAtControl {
        control: String,
        seconds: f32,
        stay: f32,
        zoom: f32,
    },
    /// Turns the cab camera back in so many seconds.
    RestoreCamera(f32),
    /// Plays a sound file of the scenario.
    PlayDialogue(String),
    StopDialogue(String),
}

/// A message the player can play again (`RegisterRecordedMessage`, or the text of an instruction
/// that says so).
#[derive(Clone, Debug, PartialEq)]
pub enum Recorded {
    /// The functions of the scenario's script that start and stop it.
    Script { play: String, stop: String },
    /// Title and text.
    Text(String, String),
}

impl Recorded {
    fn keep(&mut self, archive: &mut Archive) {
        let mut script = matches!(self, Self::Script { .. });
        archive.value("script", &mut script);
        let (Self::Script {
            play: one,
            stop: two,
        }
        | Self::Text(one, two)) = self;
        archive.value("one", one);
        archive.value("two", two);
        let [one, two] = [one, two].map(std::mem::take);
        *self = match script {
            true => Self::Script {
                play: one,
                stop: two,
            },
            false => Self::Text(one, two),
        };
    }
}

/// Whether a train, by its service's name, is at a destination.
pub type IsThere = Box<dyn Fn(&str, &str) -> bool>;
/// The words a key stands for, or the text itself.
pub type Localise = Box<dyn Fn(&str) -> String>;

#[derive(Default)]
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
    /// The free camera is in use, which `JumpTo` can move.
    pub flying: bool,
    /// Sound files of `PlayDialogueSound` that have not ended. The player of them takes them out.
    pub sounds_playing: Vec<String>,
    /// Controls a tutorial points out, and the seconds each still has.
    pub highlighted: HashMap<String, f64>,
    /// What scripts have asked for and nothing has dealt with yet.
    pub requests: Vec<Request>,
    /// The messages that can be played again, oldest first, with the scenario time of each.
    pub recorded: Vec<(f64, Recorded)>,
    /// Which of them is playing.
    playing: Option<usize>,
    /// The scenario's own names for things on the map, which `LookAt` finds.
    pub places: HashSet<String>,
    pub is_there: Option<IsThere>,
    pub localise: Option<Localise>,
    pub stats: HashMap<String, f32>,
    /// The scored operational errors by type (`cErrorMonitor::RecordOperationalError`): 2 is a
    /// signal passed at danger. The amount is what was added up for that type.
    pub operational_errors: HashMap<i32, f32>,
    conditions: Vec<String>,
    condition_status: HashMap<String, i32>,
    deferred: Vec<Deferred>,
    due: Vec<String>,
    /// Functions of the script to call.
    calls: Vec<String>,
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
            flying: false,
            sounds_playing: Vec::new(),
            highlighted: HashMap::new(),
            requests: Vec::new(),
            recorded: Vec::new(),
            playing: None,
            places: HashSet::new(),
            is_there: None,
            localise: None,
            stats: HashMap::new(),
            operational_errors: HashMap::new(),
            conditions: Vec::new(),
            condition_status: HashMap::new(),
            deferred: Vec::new(),
            due: Vec::new(),
            calls: Vec::new(),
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

    /// Saves what the scenario's script has set going and what was scored, or puts it back.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.value("scenario-time", &mut self.scenario_time);
        archive.value("simulation-time", &mut self.simulation_time);
        archive.value("controls-locked", &mut self.controls_locked);
        archive.value("complete", &mut self.complete);
        archive.value("failed", &mut self.failed);
        archive.table("stats", &mut self.stats);
        archive.table("errors", &mut self.operational_errors);
        archive.values("conditions", &mut self.conditions);
        archive.table("met", &mut self.condition_status);
        let new = Deferred::default;
        archive.list("deferred", &mut self.deferred, new, |archive, event| {
            archive.value("name", &mut event.name);
            archive.value("due", &mut event.due);
        });
        archive.values("due", &mut self.due);
        archive.values("calls", &mut self.calls);
        let new = || (0.0, Recorded::Text(String::new(), String::new()));
        archive.list("recorded", &mut self.recorded, new, |archive, own| {
            archive.value("at", &mut own.0);
            own.1.keep(archive);
        });
        archive.value("playing", &mut self.playing);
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

    /// Whether the scenario is over.
    pub fn is_over(&self) -> bool {
        self.complete || self.failed.is_some()
    }

    /// Ends the scenario, once, with a message; `failed` is the reason it failed for. Returns
    /// whether it was still running.
    pub fn end(&mut self, failed: Option<&str>, title: &str, text: &str) -> bool {
        if self.is_over() {
            return false;
        }
        match failed {
            Some(reason) => self.failed = Some(reason.to_owned()),
            None => self.complete = true,
        }
        self.messages.push(Message {
            kind: MessageKind::Info,
            title: title.to_owned(),
            text: text.to_owned(),
            seconds: 0.0,
            pause: true,
            event: None,
        });
        true
    }

    /// The driver passed a signal at danger (signal message 14, `cEngine::OnSignalPassedAtDanger`)
    /// in a career scenario, or with the player's `GameplayExitOnSPAD` option on: that ends the
    /// scenario or free roam as failed with the reason `GameOverSPAD`. Returns whether it did.
    pub fn signal_passed_at_danger(&mut self) -> bool {
        let text = "Signal passed at danger";
        self.end(Some("GameOverSPAD"), "Scenario failed", text)
    }

    /// The player's train derailed (`cConsist::SetDerailed`): the scenario ends as failed with the
    /// reason `TRAINDERAILMENT`, and `text` says how it came to that. Returns whether it ended the
    /// scenario.
    pub fn train_derailed(&mut self, text: &str) -> bool {
        self.end(Some("TRAINDERAILMENT"), "Derailed", text)
    }

    /// Keeps a message for the player to play again. `now` stops the one playing and plays it.
    pub fn record(&mut self, message: Recorded, now: bool) {
        self.recorded.push((self.scenario_time, message));
        if now {
            self.play_recorded(self.recorded.len() - 1);
        }
    }

    /// Plays a recorded message, in place of the one playing.
    pub fn play_recorded(&mut self, index: usize) {
        if let Some((_, Recorded::Script { stop, .. })) =
            self.playing.take().and_then(|at| self.recorded.get(at))
        {
            self.calls.push(stop.clone());
        }
        match self.recorded.get(index) {
            Some((_, Recorded::Script { play, .. })) => self.calls.push(play.clone()),
            Some((_, Recorded::Text(title, text))) => self.messages.push(Message {
                kind: MessageKind::Info,
                title: title.clone(),
                text: text.clone(),
                seconds: 0.0,
                pause: false,
                event: None,
            }),
            None => return,
        }
        self.playing = Some(index);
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
        self.highlighted.retain(|_, left| {
            *left -= dt;
            *left > 0.0
        });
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

    fn condition_status(&self, name: &str) -> i32 {
        self.condition_status.get(name).copied().unwrap_or(0)
    }

    fn take_calls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.calls)
    }

    fn condition_result(&mut self, name: &str, result: i32) {
        if result != 0 {
            self.condition_status.insert(name.to_string(), result);
            self.conditions.retain(|c| c != name);
        }
    }
}

#[cfg(test)]
mod tests;
