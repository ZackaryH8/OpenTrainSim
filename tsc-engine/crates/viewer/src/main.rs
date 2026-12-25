//! Shows one model, or a route with a train and the game's cameras.

mod animate;
mod args;
mod audio;
mod cab_input;
mod camera;
mod consist_sound;
mod coupler;
mod cursor;
mod dash;
mod drive;
mod fleet;
mod hud;
mod lamps;
mod loader;
mod panel;
mod place;
mod placed_sound;
mod points;
mod popup;
mod route;
mod route_map;
mod scenery;
mod screenshot;
mod signals;
mod surroundings;
mod timbers;
mod timetable;
mod track;
mod track_ahead;
mod track_sound;
mod ui;
mod window;
mod wires;
mod work;

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{}", args::USAGE);
            return Ok(());
        }
        Err(message) => return Err(format!("{message}\n\n{}", args::USAGE).into()),
    };
    match &args.screenshot {
        Some(output) => screenshot::run(&args, output),
        None => window::run(&args),
    }
}
