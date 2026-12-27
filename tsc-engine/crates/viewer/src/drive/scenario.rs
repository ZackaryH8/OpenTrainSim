//! The scenario's side of the train: its script, and what it asks for.

use script::Request;

use super::*;

impl Drive {
    /// Loads the `ScenarioScript` of the scenario in `folder`, if it has one. Its
    /// `PlayerEngine` is the driven vehicle.
    pub fn load_scenario_script(&mut self, folder: &Path) {
        let found = ["out", "luac", "lua"].iter().find_map(|extension| {
            let path = folder.join(format!("ScenarioScript.{extension}"));
            Some((assets::read_file(&path).ok()?, path))
        });
        let Some((bytes, path)) = found else {
            return;
        };
        let mut scenario = self.scenario.borrow_mut();
        // Scripts name vehicles by their running numbers too. The player's own are given last,
        // so that they win.
        let others = self.others.iter().flat_map(|other| &other.fleet);
        for unit in others.chain(&self.fleet) {
            let number = unit.number();
            if !number.is_empty() {
                scenario.add_number(&number, unit.object.clone());
            }
        }
        let player: script::ObjectRef = self.vehicle.clone();
        scenario.add_object("PlayerEngine", player);
        drop(scenario);
        let name = path.display().to_string();
        match self.host.load(&name, &bytes, ScriptKind::Scenario, None) {
            Ok(_) => {
                println!("scenario script: {name}");
                self.show_log();
            }
            Err(error) => eprintln!("script: {error}"),
        }
    }

    /// The messages the scenario's script has shown since the last call.
    pub fn take_messages(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.scenario.borrow_mut().messages)
    }

    /// Has the scenario script's `OnEvent(name)` called.
    pub fn raise_event(&mut self, name: &str) {
        self.scenario.borrow_mut().raise(name);
    }

    /// What the scenario's script says of a condition: 0 not yet, 1 met, 2 failed.
    pub fn test_condition(&mut self, name: &str) -> i32 {
        let status = self.host.test_condition(name);
        self.show_log();
        status
    }

    /// What scripts have asked of the camera, the task list and the sound since the last call.
    pub fn take_requests(&mut self) -> Vec<Request> {
        let ended = self.audio.as_mut().map_or(Vec::new(), Audio::said);
        for file in ended {
            self.ended(&file);
        }
        std::mem::take(&mut self.scenario.borrow_mut().requests)
    }

    /// Plays a sound file for the script, which calls it `file`. `path` is `None` if there is none.
    pub fn say(&mut self, file: &str, path: Option<&Path>) {
        let audio = self.audio.as_mut();
        let plays = path.is_some_and(|path| audio.is_some_and(|audio| audio.say(file, path)));
        if !plays {
            self.ended(file);
        }
    }

    /// Stops a sound file of the script's.
    pub fn hush(&mut self, file: &str) {
        if let Some(audio) = &mut self.audio {
            audio.hush(file);
        }
    }

    /// A sound file plays no more.
    fn ended(&mut self, file: &str) {
        let playing = &mut self.scenario.borrow_mut().sounds_playing;
        let at = playing
            .iter()
            .position(|own| own.eq_ignore_ascii_case(file));
        at.map(|at| playing.remove(at));
    }

    /// Whether the scenario has taken the controls from the player (`LockControls`).
    pub fn is_locked(&self) -> bool {
        self.scenario.borrow().controls_locked
    }

    /// The scenario stops the train (`TriggerTrainStop`), which is not scored against the driver.
    pub fn stop_train(&mut self) {
        let mut controls = self.vehicle.borrow_mut();
        let controls = &mut controls.controls;
        if controls.value("EmergencyBrake").is_some_and(|v| v < 0.1) {
            controls.set_value("EmergencyBrake", 1.0);
            self.conduct.cause = Cause::Scenario;
        }
    }
}
