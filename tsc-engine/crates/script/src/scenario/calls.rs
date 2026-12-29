//! The `SysCall` functions of the global managers (spec: `lua-api/`).

use lua::Value;

use super::{Deferred, Message, MessageKind, Recorded, Request, ScenarioState};
use crate::args::{b, flag, int, n, num, s, text};

impl ScenarioState {
    /// The words `text` stands for in the player's language.
    fn words(&self, text: &str) -> String {
        match &self.localise {
            Some(localise) => localise(text),
            None => text.to_owned(),
        }
    }

    pub(super) fn manager(&mut self, m: &str, func: &str, a: &[Value]) -> Option<Vec<Value>> {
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
                    text: text(a, 1).unwrap_or_else(|| format!("<Invalid arguments to {func}>")),
                    // `ShowMessage` takes no time: the original's box then keeps its own.
                    seconds: match func {
                        "ShowMessage" => 20.0,
                        "ShowAlertMessageExt" => num(a, 2).unwrap_or(5.0),
                        _ => num(a, 2).unwrap_or(10.0),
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
                let text = text(a, 0).unwrap_or_default();
                self.end(None, "Scenario complete", &text);
                Some(vec![])
            }
            ("ScenarioManager" | "", "TriggerScenarioFailure") => {
                let text = text(a, 0).unwrap_or_default();
                self.end(Some(&text), "Scenario failed", &text);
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
                    self.sounds_playing.push(f.clone());
                    self.requests.push(Request::PlayDialogue(f));
                }
                Some(vec![])
            }
            ("ScenarioManager" | "", "StopDialogueSound") => {
                let f = text(a, 0)?;
                self.sounds_playing.retain(|x| !x.eq_ignore_ascii_case(&f));
                self.requests.push(Request::StopDialogue(f));
                Some(vec![])
            }
            ("ScenarioManager" | "", "IsDialogueSoundPlaying") => {
                let f = text(a, 0)?;
                one(b(self
                    .sounds_playing
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&f))))
            }
            ("ScenarioManager" | "", "IsVideoMessagePlaying") => one(b(false)),
            // Videos are Flash, which nothing here plays: they end at once.
            ("ScenarioManager" | "", "PlayVideoMessage" | "StopVideoMessage") => Some(vec![]),
            ("ScenarioManager" | "", "UnhideDriverInstruction") => {
                if let Some(index) = int(a, 0).and_then(|index| usize::try_from(index).ok()) {
                    self.requests.push(Request::Unhide(index));
                }
                Some(vec![])
            }
            ("ScenarioManager" | "", "RegisterRecordedMessage") => {
                let name = |at| text(a, at).unwrap_or_default();
                let message = Recorded::Script {
                    play: name(0),
                    stop: name(1),
                };
                self.record(message, flag(a, 2));
                Some(vec![])
            }
            ("ScenarioManager" | "", "LockControls" | "UnlockControls") => {
                self.controls_locked = func == "LockControls";
                Some(vec![])
            }
            ("ScenarioManager" | "", "FormatString") => {
                let words = |at| self.words(&text(a, at).unwrap_or_default());
                let values: Vec<_> = (1..a.len()).map(words).collect();
                one(s(&fill(&words(0), &values)))
            }
            ("ScenarioManager" | "", "GetLocalisedString") => {
                one(s(&self.words(&text(a, 0).unwrap_or_default())))
            }
            ("ScenarioManager" | "", "IsAtDestination") => {
                let (service, place) = (text(a, 0)?, text(a, 1)?);
                let known = !service.is_empty() && !place.is_empty();
                let is_there = self.is_there.as_ref().filter(|_| known);
                one(b(
                    is_there.is_some_and(|is_there| is_there(&service, &place))
                ))
            }
            ("ScenarioManager" | "", "LookAtControl") => {
                let number = |at| num(a, at).unwrap_or(0.0);
                self.requests.push(Request::LookAtControl {
                    control: text(a, 0)?,
                    seconds: number(1),
                    stay: number(2),
                    zoom: number(3),
                });
                Some(vec![])
            }
            ("ScenarioManager" | "", "RestoreCameraToDefault") => {
                let seconds = num(a, 0).unwrap_or(0.0);
                self.requests.push(Request::RestoreCamera(seconds));
                Some(vec![])
            }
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
                let name = text(a, 0).filter(|name| !name.is_empty())?;
                let seconds = num(a, 1).unwrap_or(0.0);
                self.requests.push(Request::Camera { name, seconds });
                Some(vec![])
            }
            ("CameraManager" | "", "LookAt") => {
                let name = text(a, 0)?;
                let found = self.places.contains(&name) || self.numbers.contains_key(&name);
                if found {
                    self.requests.push(Request::LookAt(name));
                }
                one(b(found))
            }
            // Only the free camera can be moved.
            ("CameraManager" | "", "JumpTo") => {
                let to = [0, 1, 2].map(|at| num(a, at).unwrap_or(0.0));
                let free = |request: &Request| match request {
                    Request::Camera { name, .. } => Some(name.eq_ignore_ascii_case("FreeCamera")),
                    _ => None,
                };
                // The one asked for just before counts already.
                let asked = self.requests.iter().rev().find_map(free);
                let can = asked.unwrap_or(self.flying);
                if can {
                    self.requests.push(Request::JumpTo(to));
                }
                one(b(can))
            }
            ("WindowsManager" | "", "HighlightControl") => {
                let seconds = f64::from(num(a, 1).unwrap_or(0.0));
                self.highlighted.insert(text(a, 0)?, seconds);
                Some(vec![])
            }
            ("WindowsManager" | "", "StopHighlightControl") => {
                let control = text(a, 0)?;
                one(b(self.highlighted.remove(&control).is_some()))
            }
            // ----- AchievementManager -----
            ("AchievementManager" | "", "GetStatValueFloat" | "GetStatValueInt") => {
                let k = text(a, 0)?;
                one(n(self.stats.get(&k).copied().unwrap_or(0.0)))
            }
            ("AchievementManager" | "", "SetStatValueFloat" | "SetStatValueInt") => {
                let k = text(a, 1)?;
                self.stats.insert(k, num(a, 0).unwrap_or(0.0));
                Some(vec![])
            }
            _ => None,
        }
    }
}

/// `text` with `{0}`, `{1}` and so on replaced by the values. What follows a colon in one is
/// passed over, what is no number counts as 0, and two braces stand for one.
fn fill(text: &str, values: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..=at];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
        } else if brace == "}" {
            out.push('}');
        } else {
            // What is never closed is left out.
            let Some(end) = rest.find('}') else {
                return out;
            };
            let index = rest[..end].trim_start();
            let digits = index.find(|c: char| !c.is_ascii_digit());
            let index = index[..digits.unwrap_or(index.len())].parse();
            let value = values.get(index.unwrap_or(0));
            out.push_str(value.map_or("", String::as_str));
            rest = &rest[end + 1..];
        }
    }
    out.push_str(rest);
    out
}
