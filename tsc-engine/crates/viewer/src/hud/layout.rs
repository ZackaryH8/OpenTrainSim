//! The game's HUD layouts: which one a train has, and going through the parts of it that show.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::face::{Face, face};
use super::{EngineKind, Mode, Reading, Situation};
use crate::camera::View;
use crate::dlg::{self, Kind, Widget};

/// The window of the frame that the engine's layout goes in.
const ENGINE: u32 = 100;

/// Which of the two dialogs of the HUD a part is of; the same numbers mean other things in each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// `DriverInterface*.dlg`: the clock, the destination, the line ahead and the cameras.
    Frame,
    /// `HUD/*.dlg`: the vehicle's controls.
    Engine,
}

/// A part that shows.
pub struct Part<'a> {
    pub widget: &'a Widget,
    pub zone: Zone,
    /// The part it is in, if that is no mere window.
    pub within: Option<&'a Widget>,
    /// The number of the game's font it writes in: its own, or that of what it is in.
    pub font: u32,
    /// Where it is on the HUD.
    pub area: [f32; 4],
}

/// The camera in use, for its button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub view: View,
    /// Leaning out, it is out of the left side.
    pub left: bool,
}

/// The font of texts that no part round them names one for, such as the lever readouts and the
/// gradient. The game leaves the one it used last; these are what its pictures at 1080p show.
pub fn font_left(mode: Mode) -> u32 {
    if mode == Mode::Minimal { 2 } else { 1 }
}

/// The dialogs, each read once. Those that cannot be read are `None`.
pub struct Layouts {
    folder: PathBuf,
    read: HashMap<PathBuf, Option<Widget>>,
}

/// The game's layout for a vehicle with these controls (0x180EFE220).
pub fn name_of(engine: EngineKind, combined: bool, mode: Mode) -> &'static str {
    match (mode, engine, combined) {
        (Mode::Minimal, EngineKind::Geared, false) => "MinimalGeared",
        (Mode::Minimal, EngineKind::Geared, true) => "MinimalCombiGeared",
        (Mode::Minimal, _, false) => "Minimal",
        (Mode::Minimal, _, true) => "MinimalCombi",
        (_, EngineKind::Electric, false) => "Electric",
        (_, EngineKind::Electric, true) => "ElectricCombi",
        (_, EngineKind::Diesel, false) => "DieselElectric",
        (_, EngineKind::Diesel, true) => "DieselElectricCombi",
        (_, EngineKind::Geared, _) => "DieselGeared",
        (_, EngineKind::Steam, _) => "Steam",
    }
}

impl Layouts {
    /// `game` is the game's folder.
    pub fn new(game: &Path) -> Self {
        Self {
            folder: assets::find_file(game, "Dialogs").unwrap_or_else(|| game.join("Dialogs")),
            read: HashMap::new(),
        }
    }

    /// The files of the frame and of the engine's controls.
    fn files(&self, mode: Mode, reading: &Reading) -> [PathBuf; 2] {
        let frame = match mode {
            Mode::Minimal => "DriverInterfaceMinimal.dlg",
            _ => "DriverInterface.dlg",
        };
        let own = reading.layouts.as_ref().and_then(|own| match mode {
            Mode::Minimal => own.minimal.clone(),
            _ => own.full.clone(),
        });
        let engine = own.unwrap_or_else(|| {
            let name = name_of(reading.engine, reading.combined, mode);
            self.folder.join("HUD").join(name).with_extension("dlg")
        });
        [self.folder.join(frame), engine]
    }

    /// Reads the dialogs this HUD needs. True if there are new ones.
    pub fn fit(&mut self, mode: Mode, reading: &Reading) -> bool {
        let mut new = false;
        for file in self.files(mode, reading) {
            self.read.entry(file).or_insert_with_key(|file| {
                new = true;
                let read = assets::read_file(file).map_err(Into::into);
                read.and_then(|bytes| dlg::read(&bytes))
                    .map_err(|error| eprintln!("{}: {error}", file.display()))
                    .ok()
            });
        }
        new
    }

    /// The frame and the engine's controls, if they have been read.
    pub fn of(&self, mode: Mode, reading: &Reading) -> [Option<&Widget>; 2] {
        self.files(mode, reading)
            .map(|file| self.read.get(&file).and_then(Option::as_ref))
    }
}

/// Goes through the parts that show, those behind first.
pub struct Walk<'a, 'b> {
    pub engine: Option<&'a Widget>,
    pub situation: &'b Situation,
    pub look: Look,
    /// The typeface of texts that do not name one.
    pub font: u32,
}

impl<'a> Walk<'a, '_> {
    /// Calls `visit` for each part of `frame`.
    pub fn go(&self, frame: &'a Widget, visit: &mut dyn FnMut(&Part<'a>, &Face)) {
        // Where the frame itself is belongs to the game's screen.
        let root = [0.0, 0.0, frame.area[2], frame.area[3]];
        self.part(frame, Zone::Frame, None, self.font, root, visit);
    }

    fn part(
        &self,
        widget: &'a Widget,
        zone: Zone,
        within: Option<&'a Widget>,
        font: u32,
        area: [f32; 4],
        visit: &mut dyn FnMut(&Part<'a>, &Face),
    ) {
        let font = match widget.font {
            u32::MAX => font,
            own => own,
        };
        let part = Part {
            widget,
            zone,
            within,
            font,
            area,
        };
        let Some(face) = face(&part, self.situation, self.look) else {
            return;
        };
        visit(&part, &face);
        let [left, top, ..] = area;
        if zone == Zone::Frame && within.is_none() && widget.id == ENGINE {
            if let Some(engine) = self.engine {
                let [x, y, wide, tall] = engine.area;
                let area = [left + x, top + y, wide, tall];
                self.part(engine, Zone::Engine, None, font, area, visit);
            }
            return;
        }
        let inside = match widget.kind {
            Kind::Window if widget.id != super::face::FORCES => within,
            Kind::Rail { .. } => within,
            _ => Some(widget),
        };
        for child in &widget.children {
            let [x, mut y, wide, tall] = child.area;
            // A slider's handle is at the top with the lever at its maximum.
            if matches!(widget.kind, Kind::Rail { .. }) {
                y += (1.0 - face.share) * (area[3] - tall);
            }
            let mut place = [left + x, top + y, wide, tall];
            // The ball of the forces target.
            if widget.id == super::face::FORCES && child.id == super::face::BALL {
                let [across, along] = super::face::forces(self.situation);
                place[0] += across * x;
                place[1] += along * y;
            }
            self.part(child, zone, inside, font, place, visit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_engine_has_its_layout() {
        use EngineKind::{Diesel, Electric, Geared, Steam};
        let full = |engine, combined| name_of(engine, combined, Mode::Full);
        assert_eq!(full(Electric, true), "ElectricCombi");
        assert_eq!(full(Diesel, false), "DieselElectric");
        assert_eq!(full(Geared, true), "DieselGeared");
        assert_eq!(full(Steam, false), "Steam");
        let minimal = |engine, combined| name_of(engine, combined, Mode::Minimal);
        assert_eq!(minimal(Electric, true), "MinimalCombi");
        assert_eq!(minimal(Geared, true), "MinimalCombiGeared");
        assert_eq!(minimal(Steam, false), "Minimal");
    }
}
