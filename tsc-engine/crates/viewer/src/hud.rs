//! The driver's overlay as the game draws it, from its own dialogs and the pictures in
//! `data/textures/frontend` (spec: `hud.md`).
//!
//! As the user guide has it, F3 shows the minimal HUD and F4 the full one. `layout` picks the dialogs
//! by the vehicle and goes through their parts, `face` says how each part looks and `panel` draws it;
//! `monitor` is the line ahead. `control` has the controls by their numbers, `reading` and `track`
//! what both this HUD and ours ([`crate::dash`]) show.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use render::{Overlay, Renderer};

use crate::dlg::Widget;
use crate::frontend::Frontend;
use crate::target_sign::Icon;

pub mod control;
mod face;
mod layout;
mod monitor;
mod page;
mod panel;
mod reading;
mod track;

pub use layout::{Layouts, Look, Part, Walk, Zone, font_left};
pub(crate) use page::read_tga;
pub(crate) use reading::fitted;
pub use reading::{EngineKind, Lever, OwnLayouts, Reading};
pub use track::{Blob, Mark, MarkerKind, Track, fraction_at, trace};

use page::Page;
use panel::Picture;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Off,
    Minimal,
    Full,
}

impl Mode {
    /// The mode after the key for `wanted`: it turns that HUD on, or off if it is on already.
    pub fn toggle(self, wanted: Self) -> Self {
        if self == wanted { Self::Off } else { wanted }
    }

    /// The next one round, more of it or less (`CycleDriverInterfaceMode` 0x180D97060).
    pub fn next(self, more: bool) -> Self {
        match (self, more) {
            (Self::Off, true) | (Self::Full, false) => Self::Minimal,
            (Self::Minimal, true) | (Self::Off, false) => Self::Full,
            (Self::Full, true) | (Self::Minimal, false) => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Situation {
    /// Seconds since midnight.
    pub clock: f64,
    /// The route shows kilometres, not miles.
    pub metric: bool,
    pub reading: Reading,
    pub track: Track,
    /// The player is choosing on the train where to uncouple.
    pub uncoupling: bool,
    /// Where to go next.
    pub goal: Option<Goal>,
    /// What the train brake does, for a while after it has changed.
    pub brake_says: Option<String>,
}

impl Situation {
    /// The speed in the route's unit.
    pub fn speed(&self) -> f64 {
        let unit = if self.metric { 3.6 } else { 2.236_936 };
        self.reading.speed.abs() * unit
    }

    /// Whether that is over the limit, half a unit more being let go.
    pub fn is_speeding(&self) -> bool {
        let limit = self.track.limit;
        limit.is_some_and(|limit| self.speed() > f64::from(limit) + 0.5)
    }
}

/// Where the train is to go next.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    pub icon: Icon,
    /// The train need not stop there.
    pub via: bool,
    pub name: String,
    /// Metres to go; 0 once it is there.
    pub metres: Option<f32>,
    /// When to be there and when it will be, seconds since midnight.
    pub due: Option<u32>,
    pub eta: Option<u32>,
    /// How much of the loading there is done, 0 to 1, while the train loads.
    pub loaded: Option<f32>,
}

const WIDTH: f32 = 1024.0;
/// The window the track profile is in.
const PROFILE: u32 = 101;
/// Seconds that what the brake does stays on the HUD after a change.
const BRAKE_SHOWS: f64 = 5.0;

/// The game's HUD. Its dialogs and pictures are read when they are first needed; one that is missing
/// from the install is left out.
pub struct Hud {
    game: PathBuf,
    pub(crate) layouts: Layouts,
    /// By their names in lower case.
    pictures: HashMap<String, Option<Picture>>,
    /// The game's typefaces, once they have been loaded.
    fonts: Option<Frontend>,
    /// The icons of the track profile.
    profile: Option<render::Image>,
    /// The game's words for what the brake does, by its state.
    brake_words: Vec<String>,
    /// The state of the brake, and when it came to it.
    brake: Option<(usize, f64)>,
}

/// Where the HUD is in a window of `size` pixels: its left and top edge, and pixels per unit.
/// `None` if it is off.
pub fn place(size: (u32, u32), mode: Mode) -> Option<([f32; 2], f32)> {
    let height = match mode {
        Mode::Off => return None,
        Mode::Minimal => 115.0,
        Mode::Full => 197.0,
    };
    // The layouts are for a screen of 1024 by 768.
    let scale = (size.1 as f32 / 768.0).min(size.0 as f32 / WIDTH);
    let left = (size.0 as f32 - WIDTH * scale) / 2.0;
    Some(([left, size.1 as f32 - height * scale], scale))
}

/// The game's words for the states of the brake.
fn brake_words(game: &Path) -> Vec<String> {
    let table = assets::find_file(&game.join("Languages"), "en.lan")
        .and_then(|file| assets::read_file(&file).ok())
        .map(|bytes| world::read_strings(&bytes))
        .unwrap_or_default();
    let word = |state: &&str| {
        let whole = format!("rs_txt_{}", state.to_ascii_lowercase());
        // The game cuts its longer keys off.
        let keys = (12..=whole.len()).rev().filter_map(|end| whole.get(..end));
        let found = keys.filter_map(|key| table.get(key)).next();
        found.cloned().unwrap_or_else(|| (*state).to_owned())
    };
    controls::BRAKE_STATES.iter().map(word).collect()
}

impl Hud {
    /// `game` is the game's folder.
    pub fn new(game: &Path) -> Self {
        Self {
            game: game.to_owned(),
            layouts: Layouts::new(game),
            pictures: HashMap::new(),
            fonts: None,
            profile: None,
            brake_words: brake_words(game),
            brake: None,
        }
    }

    /// Loads the pictures of `widget` and its children. `own` is that of the vehicle.
    fn load_pictures(
        &mut self,
        widget: &Widget,
        own: Option<&Path>,
        overlay: &mut Overlay,
        renderer: &Renderer,
    ) {
        for sprite in &widget.sprites {
            let name = sprite.texture.to_ascii_lowercase();
            if name.is_empty() || self.pictures.contains_key(&name) {
                continue;
            }
            let is_it = |file: &&Path| {
                let stem = file.file_stem().and_then(|stem| stem.to_str());
                stem.is_some_and(|stem| stem.eq_ignore_ascii_case(&name))
            };
            let file = own.filter(is_it).map(Path::to_owned);
            let picture = self.load_picture(&name, file, overlay, renderer);
            self.pictures.insert(name, picture);
        }
        for child in &widget.children {
            self.load_pictures(child, own, overlay, renderer);
        }
    }

    fn load_picture(
        &self,
        name: &str,
        file: Option<PathBuf>,
        overlay: &mut Overlay,
        renderer: &Renderer,
    ) -> Option<Picture> {
        let folder = self.game.join("data/textures/frontend");
        let file = file.or_else(|| assets::find_file(&folder, &format!("{name}.tga")))?;
        let bytes = std::fs::read(&file).map_err(Into::into);
        let (width, height, rgba) = bytes
            .and_then(|bytes| read_tga(&bytes))
            .map_err(|error| eprintln!("{}: {error}", file.display()))
            .ok()?;
        Some(Picture {
            image: overlay.image(renderer, width, height, &rgba),
            size: [width as f32, height as f32],
        })
    }

    /// What the brake does, if that changed a short while ago.
    fn brake_says(&mut self, state: Option<usize>, clock: f64) -> Option<String> {
        let state = state?;
        let (_, since) = *self.brake.insert(match self.brake {
            Some((old, since)) if old == state && clock >= since => (old, since),
            _ => (state, clock),
        });
        let shows = clock - since < BRAKE_SHOWS;
        shows.then(|| self.brake_words.get(state).cloned())?
    }

    /// Draws the HUD along the bottom of a window of `size` pixels.
    pub fn draw(
        &mut self,
        overlay: &mut Overlay,
        renderer: &Renderer,
        size: (u32, u32),
        mode: Mode,
        look: Look,
        situation: &mut Situation,
    ) {
        let Some(([left, top], scale)) = place(size, mode) else {
            return;
        };
        if self.layouts.fit(mode, &situation.reading) {
            let layouts = self.layouts.of(mode, &situation.reading);
            let own = situation.reading.layouts.clone();
            let own = own.as_ref().and_then(|own| own.picture.as_deref());
            for widget in layouts.map(|widget| widget.cloned()).iter().flatten() {
                self.load_pictures(widget, own, overlay, renderer);
            }
            let icons = self.load_picture("trackprofile_icons", None, overlay, renderer);
            self.profile = icons.map(|picture| picture.image).or(self.profile);
        }
        if self.fonts.is_none() {
            self.fonts = Some(Frontend::load(&self.game, &[], overlay, renderer));
        }
        situation.brake_says = self.brake_says(situation.reading.brake_state, situation.clock);
        let [Some(frame), engine] = self.layouts.of(mode, &situation.reading) else {
            return;
        };
        let Some(fonts) = &self.fonts else {
            return;
        };
        let mut page = Page {
            fonts,
            overlay,
            scale,
            top,
            left,
            font: font_left(mode),
        };
        let walk = Walk {
            engine,
            situation,
            look,
            font: font_left(mode),
        };
        walk.go(frame, &mut |part, face| {
            self.part(&mut page, part, face);
            if part.zone == Zone::Frame && part.within.is_none() && part.widget.id == PROFILE {
                page.clipped(part.area, |page| self.monitor(page, part.area, situation));
            }
        });
    }
}

/// `HH:MM:SS` of the day.
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64 % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_toggle_the_two_huds() {
        assert_eq!(Mode::Full.toggle(Mode::Minimal), Mode::Minimal);
        assert_eq!(Mode::Minimal.toggle(Mode::Minimal), Mode::Off);
        assert_eq!(Mode::Off.toggle(Mode::Full), Mode::Full);
    }

    #[test]
    fn the_huds_go_round_both_ways() {
        let mut mode = Mode::Off;
        for next in [Mode::Minimal, Mode::Full, Mode::Off] {
            assert_eq!(next.next(false), mode);
            mode = mode.next(true);
            assert_eq!(mode, next);
        }
    }

    #[test]
    fn what_the_brake_does_shows_for_a_while() {
        let mut hud = Hud::new(Path::new("nowhere"));
        assert_eq!(hud.brake_says(Some(11), 100.0).as_deref(), Some("Release"));
        assert!(hud.brake_says(Some(11), 104.9).is_some());
        assert_eq!(hud.brake_says(Some(11), 105.0), None);
        assert_eq!(hud.brake_says(Some(3), 106.0).as_deref(), Some("Hold"));
        assert_eq!(hud.brake_says(None, 106.0), None);
    }

    #[test]
    fn times_wrap_at_midnight() {
        assert_eq!(clock(41_533.9), "11:32:13");
        assert_eq!(clock(86_401.0), "00:00:01");
    }
}
