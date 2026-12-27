//! The sound files a scenario's script plays (`PlayDialogueSound`): at the listener, several at
//! once, each until it ends or is stopped.

use std::path::Path;

use sound::InstanceId;

use super::Audio;

/// A file that is playing, by the name the script gave it.
pub(super) struct Line {
    name: String,
    id: InstanceId,
}

impl Audio {
    /// Plays the file at `path`, which the script calls `name`. False if it cannot be played.
    pub fn say(&mut self, name: &str, path: &Path) -> bool {
        let Some(id) = self.desk.system.play_direct(&path.to_string_lossy(), 1.0) else {
            return false;
        };
        self.dialogue.push(Line {
            name: name.to_owned(),
            id,
        });
        true
    }

    /// Stops every playing of the file the script calls `name`.
    pub fn hush(&mut self, name: &str) {
        for line in &self.dialogue {
            if line.name.eq_ignore_ascii_case(name) {
                self.desk.system.stop(line.id);
            }
        }
    }

    /// The names of the files that have ended since the last call.
    pub fn said(&mut self) -> Vec<String> {
        let system = &self.desk.system;
        let ended = self
            .dialogue
            .extract_if(.., |line| !system.is_playing(line.id));
        ended.map(|line| line.name).collect()
    }
}
