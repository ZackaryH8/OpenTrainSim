//! Shows one model, or a route with a train and the game's cameras.

mod animate;
mod args;
mod audio;
mod backstage;
mod budget;
mod cab_input;
mod camera;
mod career;
mod consist_sound;
mod coupler;
mod cursor;
mod dash;
mod dlg;
mod drive;
mod fittings;
mod fleet;
mod frontend;
mod gamepad;
mod garage;
mod gauge;
mod gpu_report;
mod hud;
mod hud_mouse;
mod lamps;
mod lettering;
mod loader;
mod marshalling;
mod measure;
mod panel;
mod picture_file;
mod place;
mod placed_sound;
mod points;
mod popup;
mod route;
mod route_map;
mod saved;
mod scenery;
mod screenshot;
mod signals;
mod surroundings;
mod target_sign;
mod task_list;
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
    use_chosen_game_dir();
    if let Some(seconds) = args.measure {
        return measure::run(&args, seconds);
    }
    match &args.screenshot {
        Some(output) => screenshot::run(&args, output),
        None => window::run(&args).inspect_err(|error| report(&error.to_string())),
    }
}

/// The folder chosen in the program, unless `RAILWORKS_DIR` says otherwise or it has gone.
fn use_chosen_game_dir() {
    if std::env::var_os("RAILWORKS_DIR").is_some() {
        return;
    }
    let chosen = std::path::PathBuf::from(ui::settings::Settings::load().game);
    if world::is_game_dir(&chosen) {
        world::set_install_dir(chosen);
    }
}

/// On Windows the console closes with the program, so a failure is also shown in a box.
fn report(message: &str) {
    if cfg!(windows) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("OpenTrainSim")
            .set_description(message)
            .show();
    }
}
