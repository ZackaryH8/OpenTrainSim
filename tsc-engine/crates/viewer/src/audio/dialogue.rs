//! The sound files a scenario's script plays (`PlayDialogueSound`): at the listener, several at
//! once, each until it ends or is stopped.

use std::path::{Path, PathBuf};

use sound::InstanceId;

use super::Audio;

/// A file that is playing or about to, by the name the script gave it.
pub(super) struct Line {
    name: String,
    /// Still to be read.
    waiting: Option<PathBuf>,
    id: Option<InstanceId>,
}

impl Audio {
    /// Plays the file at `path`, which the script calls `name`. False if it cannot be played.
    pub fn say(&mut self, name: &str, path: &Path) -> bool {
        if !path.is_file() {
            return false;
        }
        self.desk.system.is_ready(&path.to_string_lossy());
        self.dialogue.push(Line {
            name: name.to_owned(),
            waiting: Some(path.to_owned()),
            id: None,
        });
        true
    }

    /// Starts the files that have been read by now.
    pub(super) fn start_lines(&mut self) {
        let system = &mut self.desk.system;
        for line in &mut self.dialogue {
            let read = |path: &mut PathBuf| system.is_ready(&path.to_string_lossy());
            if let Some(path) = line.waiting.take_if(read) {
                line.id = system.play_direct(&path.to_string_lossy(), 1.0);
            }
        }
    }

    /// Stops every playing of the file the script calls `name`.
    pub fn hush(&mut self, name: &str) {
        for line in &mut self.dialogue {
            if line.name.eq_ignore_ascii_case(name) {
                line.waiting = None;
                if let Some(id) = line.id {
                    self.desk.system.stop(id);
                }
            }
        }
    }

    /// The names of the files that have ended since the last call.
    pub fn said(&mut self) -> Vec<String> {
        let system = &self.desk.system;
        let ended = self.dialogue.extract_if(.., |line| {
            line.waiting.is_none() && line.id.is_none_or(|id| !system.is_playing(id))
        });
        ended.map(|line| line.name).collect()
    }
}
