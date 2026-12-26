//! The screen that asks where the game is: on a first launch that did not find it, and from
//! the settings.

use std::path::{Path, PathBuf};

use winit::keyboard::KeyCode;

use super::draw::*;

/// What the player is typing, and why it was not taken.
#[derive(Default)]
pub struct Folder {
    pub text: String,
    pub message: String,
    /// Whether there is no game to go back to, so that leaving ends the program.
    pub first: bool,
}

impl Folder {
    /// The game folder meant by what is typed, or a note of why there is none.
    pub fn accept(&mut self) -> Option<PathBuf> {
        let typed = self.text.trim().trim_matches('"');
        let found = (!typed.is_empty())
            .then(|| world::find_game_in(Path::new(typed)))
            .flatten();
        if found.is_none() {
            "That folder does not hold the game: it needs Content/Routes and Assets."
                .clone_into(&mut self.message);
        }
        found
    }

    /// Editing keys.
    pub fn key(&mut self, key: KeyCode, text: Option<&str>) {
        if key == KeyCode::Backspace {
            self.text.pop();
        } else if let Some(text) = text {
            self.text.extend(text.chars().filter(|c| !c.is_control()));
        }
        self.message.clear();
    }

    pub fn draw(&self, canvas: &mut Canvas, size: (u32, u32)) {
        let (wide, tall) = (canvas.s(720.0), canvas.s(280.0));
        let left = ((size.0 as f32 - wide) / 2.0).floor();
        let top = ((size.1 as f32 - tall) / 2.0).floor().max(0.0);
        canvas.card([left, top, wide, tall], PANEL);
        let pad = canvas.s(24.0);
        let (x, room) = (left + pad, wide - 2.0 * pad);
        let title = "Where is Train Simulator Classic?";
        canvas.bold(x, top + pad, 22.0, TEXT, title);
        let help = "Choose the game's RailWorks folder. In Steam: right-click the game, \
                    Manage, Browse local files.";
        let mut y = top + canvas.s(66.0);
        for line in canvas.wrap(14.0, room, help) {
            canvas.text(x, y, 14.0, DIM, &line);
            y += canvas.s(20.0);
        }
        let field = [x, top + canvas.s(120.0), room, canvas.s(36.0)];
        canvas.card(field, RAISED);
        // The end of a long path is the part being typed.
        let mut shown = format!("{}_", self.text);
        while canvas.width(15.0, &shown) > room - canvas.s(20.0) && shown.len() > 1 {
            shown.remove(0);
        }
        canvas.text(
            x + canvas.s(10.0),
            field[1] + canvas.s(9.0),
            15.0,
            TEXT,
            &shown,
        );
        canvas.text(x, top + canvas.s(170.0), 14.0, BAD, &self.message);

        let y = top + tall - pad - canvas.s(34.0);
        let button = [x, y, canvas.s(130.0), canvas.s(34.0)];
        canvas.button(button, "Browse...", Hit::Browse, false);
        let mut right = left + wide - pad;
        let leave = if self.first { "Quit" } else { "Cancel" };
        for (label, hit) in [("Use this folder", Hit::UseFolder), (leave, Hit::Leave)] {
            let width = canvas.s(150.0);
            right -= width;
            canvas.button([right, y, width, canvas.s(34.0)], label, hit, false);
            right -= canvas.s(8.0);
        }
    }
}
