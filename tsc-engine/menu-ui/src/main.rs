//! The game's own front-end menus, run in the Ruffle Flash player. Starting a drive opens the
//! viewer; the menu comes back when it is closed.

mod game;
mod menu;
mod script;
mod window;

/// What the viewer's `fleet`, which `game` borrows, expects to find here.
mod loader {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
}

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use game::Game;
use menu::Menu;

/// The size the movie is made for, which the window opens at.
const SIZE: (u32, u32) = (1280, 720);

/// The program drives are started with.
fn viewer() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/release/viewer")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::ERROR)
        .init();
    let game_folder = match std::env::args_os().nth(1) {
        Some(folder) => PathBuf::from(folder),
        None => Path::new(&std::env::var_os("HOME").ok_or("HOME is not set")?)
            .join(".local/share/Steam/steamapps/common/RailWorks"),
    };
    let movies = game_folder.join("data/scaleform");
    let game = Rc::new(RefCell::new(Game::new(&game_folder)));
    game.borrow().use_theme();
    ruffle_core::set_translations(game.borrow().strings.clone());
    match script::text() {
        Some(script) => script::run(&mut Menu::in_picture(game, &movies, SIZE)?, script),
        None => window::run(game, &movies),
    }
}
