//! Shows one model or a route with a free camera.

mod animate;
mod args;
mod audio;
mod cab_input;
mod chase;
mod consist_sound;
mod coupler;
mod cursor;
mod drive;
mod fleet;
mod hud;
mod loader;
mod menu;
mod panel;
mod place;
mod route;
mod scenery;
mod screenshot;
mod track;
mod track_sound;
mod window;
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
