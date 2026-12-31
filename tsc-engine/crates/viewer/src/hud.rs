//! The driver's overlay, drawn with the game's own pictures from its `data/textures/frontend`.
//!
//! As the user guide has it, F3 shows the minimal HUD and F4 the full one. Places and picture
//! rectangles are those of `Dialogs/DriverInterface*.dlg` and `Dialogs/HUD/*.dlg`, 1024 units
//! across; how the groups sit beside each other follows the guide's pictures.

use crate::camera::View;
use controls::Notch;
use std::path::Path;

use render::{Image, Overlay, Renderer};

use crate::loader::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Off,
    Minimal,
    Full,
}

impl Reading {
    /// What is written on the power lever (0), the reverser (1) or the brake lever (2).
    pub(crate) fn label(&self, index: usize) -> String {
        if let Some(notch) = &self.notches[index] {
            return notch.name.clone();
        }
        let lever = [self.power, self.direction, self.brake][index];
        let Some(lever) = lever else {
            return "-".to_owned();
        };
        // Whole percents, cut off as the game does.
        format!("{}%", lever.percent(index == 0 && self.combined) as i32)
    }
}

impl Reading {
    /// What lies behind the lever's readout, if its notch has a colour.
    pub(crate) fn colour(&self, index: usize) -> Option<[f32; 4]> {
        let colour = self.notches[index].as_ref()?.colour;
        (colour[3] > 0.0).then_some(colour)
    }
}

/// `size`, or smaller so that a text `width` wide at that size fits in `room`.
pub(crate) fn fitted(size: f32, width: f32, room: f32) -> f32 {
    if width > room {
        size * room / width
    } else {
        size
    }
}

impl Mode {
    /// The mode after the key for `wanted`: it turns that HUD on, or off if it is on already.
    pub fn toggle(self, wanted: Self) -> Self {
        if self == wanted { Self::Off } else { wanted }
    }
}

/// A lever's place between its ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lever {
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

impl Lever {
    /// 0 at the minimum, 1 at the maximum.
    pub(crate) fn fraction(self) -> f32 {
        if self.max > self.min {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// What it reads without a notch name: 100 times its value, but for a lever that does power
    /// and brake -100 to 100 over its range (0x180f02420).
    pub(crate) fn percent(self, combined: bool) -> f32 {
        if combined && self.max > self.min {
            (self.value - self.min) * 200.0 / (self.max - self.min) - 100.0
        } else {
            self.value * 100.0
        }
    }
}

/// What the driven train reads.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    /// Metres per second, negative when going backwards.
    pub speed: f64,
    /// Metres per second squared.
    pub acceleration: f64,
    pub power: Option<Lever>,
    /// The separate train brake lever; `None` if the power lever brakes too.
    pub brake: Option<Lever>,
    /// The power lever is a `ThrottleAndBrake`.
    pub combined: bool,
    /// -1, 0 or 1.
    pub reverser: f32,
    /// The reverser's lever as it stands.
    pub direction: Option<Lever>,
    /// The notch the power lever, the reverser and the brake lever are in, for those whose
    /// blueprint shows its name.
    pub notches: [Option<Notch>; 3],
    /// Whether a tutorial points out the power lever, the reverser and the brake lever.
    pub pointed_out: [bool; 3],
    pub pipe_bar: f32,
    pub cylinder_bar: f32,
    pub rpm: Option<f32>,
    pub amps: Option<f32>,
}

/// One vehicle on the track display.
#[derive(Debug, Clone, Copy)]
pub struct Blob {
    /// Metres from the leading end of the train to the vehicle's nearer end.
    pub behind: f32,
    pub length: f32,
    pub driven: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    /// With its aspect: 0 clear, 1 warning, 2 stop.
    Signal(Option<i32>),
    /// The limit from here on, in the route's unit.
    Limit(i32),
    /// A marker of the route: its name's place in [`Track::names`], what it is and how far its
    /// stretch of line reaches on from there, metres. The profile colours that stretch.
    Marker {
        name: usize,
        kind: MarkerKind,
        length: f32,
    },
}

/// What a track marker is for, which sets the colour of its stretch on the track profile
/// (`cTrackMarkerComponent` 0x180AAC730).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    Platform,
    Siding,
    Destination,
}

impl MarkerKind {
    pub fn colour(self) -> [f32; 4] {
        match self {
            Self::Platform => [0.22, 0.93, 0.11, 1.0],
            Self::Siding => [1.0, 0.95, 0.04, 1.0],
            Self::Destination => [1.0, 0.52, 0.04, 1.0],
        }
    }
}

impl Track {
    /// The profile as fractions of the chart's height, by distance from the leading end
    /// (negative behind it): the lowest point minus 5 m at 15 %, a span of at least 100 m
    /// filling the next 50 % (`cTrackProfile`, 0x180F09B60).
    pub fn profile_fractions(&self) -> Vec<(f32, f32)> {
        let low = self.profile.iter().map(|p| p.1).fold(f32::MAX, f32::min) - 5.0;
        let high = self.profile.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let range = (high - low + 5.0).max(100.0);
        self.profile
            .iter()
            .map(|&(at, h)| (at, 0.15 + 0.5 * (h - low) / range))
            .collect()
    }
}

/// The fraction at a distance along a profile, linear between its samples.
pub fn fraction_at(points: &[(f32, f32)], at: f32) -> f32 {
    match points.iter().position(|p| p.0 >= at) {
        None => points.last().map_or(0.15, |p| p.1),
        Some(0) => points[0].1,
        Some(i) => {
            let (a, b) = (points[i - 1], points[i]);
            a.1 + (b.1 - a.1) * ((at - a.0) / (b.0 - a.0).max(1e-3))
        }
    }
}

/// A line along screen points, left to right, as a column of thin rectangles per pixel.
pub fn trace(points: &[[f32; 2]], thick: f32, mut rect: impl FnMut([f32; 4])) {
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let columns = (b[0] - a[0]).ceil().max(1.0) as usize;
        for i in 0..columns {
            let t = [i as f32 / columns as f32, (i + 1) as f32 / columns as f32];
            let y = [a[1] + (b[1] - a[1]) * t[0], a[1] + (b[1] - a[1]) * t[1]];
            let top = y[0].min(y[1]);
            rect([
                a[0] + (b[0] - a[0]) * t[0],
                top - thick / 2.0,
                (b[0] - a[0]) / columns as f32 + 0.5,
                (y[0] - y[1]).abs() + thick,
            ]);
        }
    }
}

/// What is on the line.
#[derive(Debug, Clone, Default)]
pub struct Track {
    pub cars: Vec<Blob>,
    /// Metres of train.
    pub length: f32,
    /// How far ahead `marks` reach, metres.
    pub reach: f32,
    /// Metres ahead of the leading end, nearest first. Markers under the train are negative.
    pub marks: Vec<(f32, Mark)>,
    /// The names of the markers in `marks`.
    pub names: Vec<String>,
    /// The height of the line, metres, at distances from the leading end (negative under the
    /// train), every few metres.
    pub profile: Vec<(f32, f32)>,
    /// The limit on the train now.
    pub limit: Option<i32>,
    /// Percent, positive uphill the way the train goes.
    pub gradient: f32,
    /// 1 / radius under the train, positive bending to the right.
    pub curvature: f32,
}

/// Which camera button is lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewpoint {
    Cab,
    Chase,
    Free,
}

impl Viewpoint {
    pub fn of(view: View) -> Self {
        match view {
            View::Cab => Self::Cab,
            View::Free => Self::Free,
            _ => Self::Chase,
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
}

/// The pictures; one that is missing from the install is left out.
pub struct Hud {
    diesel: Option<Image>,
    extra: Option<Image>,
    steam: Option<Image>,
    backdrop: Option<Image>,
    /// The icons of the track profile.
    profile: Option<Image>,
}

const WIDTH: f32 = 1024.0;
/// Where the station icon is in `trackprofile_icons.tga` (`cTrackProfile`).
const STATION_ICON: [f32; 4] = [28.0, 13.0, 35.0, 20.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// Behind a lever that a tutorial points out.
const POINTED_OUT: [f32; 4] = [1.0, 0.7, 0.2, 1.0];
const DIM: [f32; 4] = [0.7, 0.72, 0.76, 1.0];
const DARK: [f32; 4] = [0.09, 0.11, 0.15, 1.0];
const YELLOW: [f32; 4] = [0.95, 0.85, 0.15, 1.0];

/// Where the HUD is in a window of `size` pixels: its left and top edge, and pixels per unit.
/// `None` if it is off.
pub fn place(size: (u32, u32), mode: Mode) -> Option<([f32; 2], f32)> {
    let height = match mode {
        Mode::Off => return None,
        Mode::Minimal => 115.0,
        Mode::Full => 199.0,
    };
    let scale = (size.1 as f32 / 1080.0)
        .clamp(0.75, 2.0)
        .min(size.0 as f32 / WIDTH);
    let left = (size.0 as f32 - WIDTH * scale) / 2.0;
    Some(([left, size.1 as f32 - height * scale], scale))
}

/// Draws in the HUD's units: 1024 across, from the top of the bar.
struct Page<'a> {
    overlay: &'a mut Overlay,
    scale: f32,
    top: f32,
    left: f32,
}

impl Page<'_> {
    fn place(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let s = self.scale;
        [self.left + x * s, self.top + y * s, w * s, h * s]
    }

    fn rect(&mut self, area: [f32; 4], colour: [f32; 4]) {
        let [x, y, w, h] = self.place(area);
        self.overlay.rect(x, y, w, h, colour);
    }

    fn sprite(&mut self, image: Option<Image>, from: [f32; 4], to: [f32; 4], tint: [f32; 4]) {
        let to = self.place(to);
        match image {
            Some(image) => self.overlay.sprite(image, from, to, tint),
            None => self
                .overlay
                .rect(to[0], to[1], to[2], to[3], [0.2, 0.22, 0.26, 0.6]),
        }
    }

    /// A picture stretched to `to` with its `edge` pixels of border kept their shape.
    fn frame(&mut self, image: Option<Image>, from: [f32; 4], to: [f32; 4], edge: f32) {
        let cut = |start: f32, size: f32| {
            [
                (start, edge),
                (start + edge, size - 2.0 * edge),
                (start + size - edge, edge),
            ]
        };
        for (column, (fx, fw)) in cut(from[0], from[2]).into_iter().enumerate() {
            for (row, (fy, fh)) in cut(from[1], from[3]).into_iter().enumerate() {
                let (x, w) = cut(to[0], to[2])[column];
                let (y, h) = cut(to[1], to[3])[row];
                self.sprite(image, [fx, fy, fw, fh], [x, y, w, h], WHITE);
            }
        }
    }

    fn text(&mut self, x: f32, y: f32, size: f32, colour: [f32; 4], text: &str) {
        let [x, y, ..] = self.place([x, y, 0.0, 0.0]);
        self.overlay.text(x, y, size * self.scale, colour, text);
    }

    fn width(&self, size: f32, text: &str) -> f32 {
        self.overlay.text_width(size, text)
    }

    fn centred(&mut self, x: f32, y: f32, size: f32, colour: [f32; 4], text: &str) {
        let half = self.width(size, text) / 2.0;
        self.text(x - half, y, size, colour, text);
    }

    /// White text with its middle at `x`, no wider than `room`.
    fn fitted_centred(&mut self, [x, y]: [f32; 2], size: f32, room: f32, text: &str) {
        let size = fitted(size, self.width(size, text), room);
        self.centred(x, y, size, WHITE, text);
    }
}

impl Hud {
    /// `root` is the game's folder.
    pub fn load(root: &Path, overlay: &mut Overlay, renderer: &Renderer) -> Self {
        let mut picture = |name: &str| {
            let path = root.join("data/textures/frontend").join(name);
            std::fs::read(&path)
                .map_err(Into::into)
                .and_then(|bytes| read_tga(&bytes))
                .map(|(width, height, rgba)| overlay.image(renderer, width, height, &rgba))
                .map_err(|error| eprintln!("{}: {error}", path.display()))
                .ok()
        };
        Self {
            diesel: picture("DrivingInt_diesel.tga"),
            extra: picture("2013_DrivingInt_steam_Extra.tga"),
            steam: picture("DrivingInt_steam.tga"),
            backdrop: picture("DrivingInt_dieselbg.tga"),
            profile: picture("trackprofile_icons.tga"),
        }
    }

    /// Draws the HUD along the bottom of a window of `size` pixels.
    pub fn draw(
        &self,
        overlay: &mut Overlay,
        size: (u32, u32),
        mode: Mode,
        view: Viewpoint,
        situation: &Situation,
    ) {
        let Some(([left, top], scale)) = place(size, mode) else {
            return;
        };
        let mut page = Page {
            overlay,
            scale,
            top,
            left,
        };
        if mode == Mode::Full {
            self.full(&mut page, view, situation);
        } else {
            self.minimal(&mut page, situation);
        }
    }

    fn minimal(&self, page: &mut Page, situation: &Situation) {
        self.background(page, 26.0, 89.0);
        self.sprite_at(page, self.diesel, [2.0, 396.0, 231.0, 85.0], [0.0, 30.0]);
        page.text(147.0, 40.0, 18.0, WHITE, &clock(situation.clock));
        page.text(20.0, 68.0, 14.0, WHITE, "No Current Destination");
        self.speed(page, 235.0, situation);
        self.monitor(page, [296.0, 30.0, 636.0, 84.0], situation);
        self.sprite_at(page, self.diesel, [4.0, 309.0, 53.0, 83.0], [934.0, 30.0]);
        self.pause(page, [989.0, 43.0]);
        self.readouts(page, &situation.reading);
    }

    /// Power, reverser and brake as the minimal HUD has them, above the band
    /// (`Dialogs/HUD/Minimal.dlg`, in the window at 390 of `DriverInterfaceMinimal.dlg`).
    fn readouts(&self, page: &mut Page, reading: &Reading) {
        // Each with its icon's place in the picture and on the readout.
        let icons = [
            ([83.0, 318.0, 44.0, 17.0], [29.0, 8.0, 21.0, 10.0]),
            ([135.0, 318.0, 22.0, 17.0], [30.0, 6.0, 18.0, 12.0]),
            ([162.5, 318.0, 25.0, 17.0], [30.0, 6.0, 18.0, 12.0]),
        ];
        for (index, (from, [ix, iy, iw, ih])) in icons.into_iter().enumerate() {
            let x = 398.0 + 80.0 * index as f32;
            let tint = if reading.pointed_out[index] {
                POINTED_OUT
            } else {
                WHITE
            };
            let back = [98.0, 268.0, 79.0, 35.0];
            page.sprite(self.extra, back, [x, 0.0, 80.0, 32.0], tint);
            page.sprite(self.extra, from, [x + ix, iy, iw, ih], WHITE);
            if let Some(colour) = reading.colour(index) {
                page.rect([x, 18.0, 80.0, 14.0], colour);
            }
            page.fitted_centred([x + 40.0, 18.0], 12.0, 76.0, &reading.label(index));
        }
    }

    fn full(&self, page: &mut Page, view: Viewpoint, situation: &Situation) {
        let reading = &situation.reading;
        self.background(page, 0.0, 199.0);

        // The clock, the destination and the forces on the passengers.
        self.sprite_at(page, self.diesel, [2.0, 224.0, 287.0, 83.0], [6.0, 29.0]);
        self.forces(page, [21.0, 44.0], situation);
        let time = clock(situation.clock);
        let width = page.width(19.0, &time);
        page.text(281.0 - width, 36.0, 19.0, WHITE, &time);
        page.text(92.0, 65.0, 14.0, WHITE, "No Current Destination");

        self.speed(page, 296.0, situation);
        self.levers(page, 366.0, reading);
        self.brake_gauges(page, [624.0, 25.0], reading);
        // The emergency brake and the cab's switches.
        self.sprite_at(page, self.diesel, [6.0, 110.0, 33.0, 35.0], [674.0, 25.0]);
        self.sprite_at(page, self.diesel, [301.0, 1.0, 85.0, 83.0], [714.0, 24.0]);

        self.sprite_at(page, self.diesel, [4.0, 309.0, 53.0, 83.0], [8.0, 114.0]);
        self.monitor(page, [63.0, 114.0, 787.0, 83.0], situation);
        let cameras = [854.0, 114.0];
        self.sprite_at(page, self.diesel, [118.0, 308.0, 132.0, 83.0], cameras);
        // The lit copy of the button for the view in use.
        let (from, at) = match view {
            Viewpoint::Cab => ([283.0, 313.0], [28.0, 5.0]),
            Viewpoint::Chase => ([258.0, 338.0], [4.0, 30.0]),
            Viewpoint::Free => ([309.0, 363.0], [54.0, 55.0]),
        };
        self.sprite_at(
            page,
            self.diesel,
            [from[0], from[1], 25.0, 25.0],
            [cameras[0] + at[0], cameras[1] + at[1]],
        );
        self.pause(page, [989.0, 125.0]);
    }

    /// The see-through dark band everything sits on, right across the window.
    fn background(&self, page: &mut Page, from: f32, height: f32) {
        let left = -page.left / page.scale;
        page.sprite(
            self.backdrop,
            [842.0, 118.0, 180.0, 78.0],
            [left, from, WIDTH - 2.0 * left, height],
            WHITE,
        );
    }

    /// A picture at its own size.
    fn sprite_at(&self, page: &mut Page, image: Option<Image>, from: [f32; 4], at: [f32; 2]) {
        page.sprite(image, from, [at[0], at[1], from[2], from[3]], WHITE);
    }

    fn pause(&self, page: &mut Page, [x, y]: [f32; 2]) {
        self.sprite_at(page, self.steam, [200.0, 148.0, 33.0, 35.0], [x, y]);
        self.sprite_at(page, self.diesel, [114.0, 186.0, 33.0, 35.0], [x, y + 37.0]);
    }

    /// The speed dial, with the limit below the speed and the engine's readings under it.
    fn speed(&self, page: &mut Page, x: f32, situation: &Situation) {
        self.sprite_at(page, self.extra, [447.0, 69.0, 63.0, 87.0], [x, 28.0]);
        page.sprite(
            self.extra,
            [446.0, 0.0, 66.0, 66.0],
            [x + 1.0, 29.0, 61.0, 61.0],
            WHITE,
        );
        let unit = if situation.metric { 3.6 } else { 2.236_936 };
        let speed = format!("{:.1}", situation.reading.speed.abs() * unit);
        let middle = x + 31.5;
        page.centred(middle, 45.0, 19.0, WHITE, &speed);
        let limit = situation.track.limit;
        let over = limit.is_some_and(|l| situation.reading.speed.abs() * unit > f64::from(l) + 0.5);
        let colour = if over { [1.0, 0.3, 0.25, 1.0] } else { DIM };
        let limit = limit.map_or_else(|| "--".to_owned(), |l| l.to_string());
        page.centred(middle, 63.0, 14.0, colour, &limit);
        if let Some(rpm) = situation.reading.rpm {
            page.centred(middle, 91.0, 10.0, WHITE, &format!("{rpm:.0} RPM"));
        }
        if let Some(amps) = situation.reading.amps {
            page.centred(middle, 101.0, 10.0, WHITE, &format!("{amps:.0} Amps"));
        }
    }

    /// The white dot goes up when slowing, down when speeding up and sideways on bends.
    fn forces(&self, page: &mut Page, [x, y]: [f32; 2], situation: &Situation) {
        page.sprite(
            self.extra,
            [4.0, 268.0, 71.0, 71.0],
            [x, y, 52.0, 52.0],
            WHITE,
        );
        let speed = situation.reading.speed;
        // Metres per second squared at the edge of the target.
        const FULL: f64 = 1.5;
        let along = situation.reading.acceleration * speed.signum();
        let across = -f64::from(situation.track.curvature) * speed * speed;
        let offset = |force: f64| (force / FULL).clamp(-1.0, 1.0) as f32 * 22.0;
        page.sprite(
            self.extra,
            [78.0, 267.0, 16.0, 16.0],
            [
                x + 20.0 + offset(across),
                y + 20.0 + offset(along),
                12.0,
                12.0,
            ],
            WHITE,
        );
    }

    /// Power, reverser and brake, left to right.
    fn levers(&self, page: &mut Page, x: f32, reading: &Reading) {
        let back = [2.0, 2.0, 84.0, 102.0];
        for index in 0..3 {
            let x = x + 85.0 * index as f32;
            let tint = if reading.pointed_out[index] {
                POINTED_OUT
            } else {
                WHITE
            };
            page.sprite(self.diesel, back, [x, 7.0, back[2], back[3]], tint);
            let middle = x + 42.0;
            let value = match index {
                0 => reading.power.map(|lever| {
                    let y = 29.0 + (1.0 - lever.fraction()) * 39.0;
                    self.sprite_at(page, self.diesel, [92.0, 8.0, 74.0, 35.0], [x + 5.0, y]);
                    reading.label(0)
                }),
                1 => {
                    let y = 29.0 + (1.0 - (reading.reverser + 1.0) / 2.0) * 33.0;
                    page.sprite(
                        self.diesel,
                        [175.0, 7.0, 45.0, 48.0],
                        [x + 22.0, y, 40.0, 42.0],
                        WHITE,
                    );
                    Some(reading.label(1))
                }
                _ => reading.brake.map(|lever| {
                    let y = 29.0 + lever.fraction() * 33.0;
                    page.sprite(
                        self.diesel,
                        [105.0, 54.0, 49.0, 50.0],
                        [x + 21.0, y, 42.0, 43.0],
                        WHITE,
                    );
                    reading.label(2)
                }),
            };
            if let Some(colour) = reading.colour(index) {
                page.rect([middle - 25.5, 10.0, 51.0, 13.0], colour);
            }
            let value = value.as_deref().unwrap_or("-");
            page.fitted_centred([middle, 10.0], 12.0, 80.0, value);
        }
    }

    /// Brake cylinder and brake pipe pressure.
    fn brake_gauges(&self, page: &mut Page, [x, y]: [f32; 2], reading: &Reading) {
        self.sprite_at(page, self.diesel, [356.0, 224.0, 42.0, 83.0], [x, y]);
        for (left, bar, full) in [
            (9.0, reading.cylinder_bar, 5.0),
            (25.0, reading.pipe_bar, 6.0),
        ] {
            let filled = (bar / full).clamp(0.0, 1.0) * 41.0;
            page.rect(
                [x + left, y + 11.0 + 41.0 - filled, 8.0, filled],
                [0.3, 0.75, 0.95, 0.9],
            );
            // Over the icons at the foot of the panel, which would hide the figures.
            page.rect([x + left - 3.0, y + 60.0, 14.0, 13.0], DARK);
            page.centred(x + left + 4.0, y + 61.0, 10.0, WHITE, &format!("{bar:.1}"));
        }
    }

    /// The track ahead display: the train at the left, then signals and speed limits where
    /// they are, to scale.
    fn monitor(&self, page: &mut Page, area: [f32; 4], situation: &Situation) {
        page.frame(self.diesel, [2.0, 396.0, 230.0, 86.0], area, 12.0);
        let [x, y, w, h] = area;
        let track = &situation.track;
        let line = y + h - 23.0;
        let per_metre = (w - 40.0) / (track.length + track.reach).max(1.0);
        let front = x + 14.0 + track.length * per_metre;
        // The height profile, its base line the game's near-white, over a chart 40 high.
        let (bottom, tall) = (line + 16.0, 40.0);
        let fractions = track.profile_fractions();
        let screen =
            |distance: f32, fraction: f32| [front + distance * per_metre, bottom - fraction * tall];
        let flat = [[x + 12.0, line], [x + w - 12.0, line]];
        let points: Vec<[f32; 2]> = if fractions.len() < 2 {
            flat.to_vec()
        } else {
            fractions.iter().map(|&(d, f)| screen(d, f)).collect()
        };
        trace(&points, 1.5, |r| page.rect(r, [0.95, 0.95, 0.95, 1.0]));
        // Each marker's stretch in its colour over it.
        for &(distance, mark) in &track.marks {
            if let Mark::Marker { kind, length, .. } = mark {
                let end = distance + length.max(10.0);
                let mut part = vec![screen(distance, fraction_at(&fractions, distance))];
                part.extend(
                    fractions
                        .iter()
                        .filter(|p| p.0 > distance && p.0 < end)
                        .map(|&(d, f)| screen(d, f)),
                );
                part.push(screen(end, fraction_at(&fractions, end)));
                trace(&part, 3.0, |r| page.rect(r, kind.colour()));
            }
        }
        for car in &track.cars {
            let width = (car.length * per_metre - 1.5).max(2.0);
            let left = front - (car.behind + car.length) * per_metre;
            let line = screen(
                0.0,
                fraction_at(&fractions, -(car.behind + car.length / 2.0)),
            )[1] - 2.0;
            let colour = if car.driven {
                [0.8, 0.22, 0.25, 1.0]
            } else {
                [0.52, 0.6, 0.25, 1.0]
            };
            page.rect([left, line - 8.0, width, 7.0], colour);
        }
        // Labels of one kind that would run into each other are left out.
        // The names of markers may also stand under the train.
        let mut free = [front, front, x + 14.0];
        for &(distance, mark) in &track.marks {
            let at = front + distance * per_metre;
            let away = if situation.metric {
                distance / 1000.0
            } else {
                distance / 1609.344
            };
            let away = format!("{away:.2}");
            page.rect([at, y + 12.0, 1.0, line - y - 12.0], [1.0, 1.0, 1.0, 0.3]);
            match mark {
                Mark::Signal(aspect) => {
                    // Three lamps, red at the bottom as on a post, the aspect's one lit.
                    let lit = match aspect {
                        Some(0) => Some((0, [0.1, 0.9, 0.2, 1.0])),
                        Some(1) => Some((1, YELLOW)),
                        Some(2) => Some((2, [1.0, 0.15, 0.1, 1.0])),
                        _ => None,
                    };
                    for dot in 0..3 {
                        let colour = lit
                            .filter(|&(lamp, _)| lamp == dot)
                            .map_or(DIM, |(_, colour)| colour);
                        page.rect([at - 2.0, y + 13.0 + dot as f32 * 5.0, 5.0, 4.0], colour);
                    }
                    if at >= free[0] {
                        page.text(at + 6.0, y + 13.0, 11.0, WHITE, &away);
                        free[0] = at + 36.0;
                    }
                }
                Mark::Marker { name, kind, .. } => {
                    let platform = kind == MarkerKind::Platform;
                    // The marker's name, behind the station icon if it is a platform.
                    let label = track.names.get(name).map_or("", String::as_str);
                    let icon = if platform { 19.0 } else { 0.0 };
                    if at >= free[2] {
                        if platform {
                            let to = [at + 1.0, y + 47.0, 17.5, 10.0];
                            page.sprite(self.profile, STATION_ICON, to, WHITE);
                        }
                        page.text(at + 2.0 + icon, y + 46.0, 11.0, WHITE, label);
                        free[2] = at + icon + page.width(11.0, label) + 12.0;
                    }
                }
                Mark::Limit(limit) => {
                    let text = limit.to_string();
                    let width = page.width(11.0, &text) + 6.0;
                    if at >= free[1] {
                        page.rect([at - 1.0, y + 31.0, width, 13.0], YELLOW);
                        page.text(at + 2.0, y + 32.0, 11.0, [0.0, 0.0, 0.0, 1.0], &text);
                        page.text(at + width + 3.0, y + 32.0, 11.0, WHITE, &away);
                        free[1] = at + width + 30.0;
                    }
                }
            }
        }
        let gradient = format!("{:.1}%", track.gradient);
        page.text(x + 12.0, line + 4.0, 11.0, WHITE, &gradient);
    }
}

/// `HH:MM:SS` of the day.
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64 % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// An uncompressed 32-bit Targa picture, the only kind the HUD's are: width, height and RGBA
/// rows from the top.
pub(crate) fn read_tga(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let header = bytes.get(..18).ok_or("too short for a TGA picture")?;
    let number = |at: usize| u32::from(u16::from_le_bytes([header[at], header[at + 1]]));
    if header[1] != 0 || header[2] != 2 || header[16] != 32 {
        return Err("not an uncompressed 32-bit TGA picture".into());
    }
    let (width, height) = (number(12), number(14));
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!("a TGA picture of {width} × {height}").into());
    }
    let start = 18 + usize::from(header[0]);
    let row = width as usize * 4;
    let pixels = bytes
        .get(start..start + row * height as usize)
        .ok_or("the TGA picture is cut short")?;
    let from_top = header[17] & 0x20 != 0;
    let mut rgba = Vec::with_capacity(pixels.len());
    for index in 0..height as usize {
        let line = if from_top {
            index
        } else {
            height as usize - 1 - index
        };
        for &[b, g, r, a] in pixels[line * row..][..row].as_chunks::<4>().0 {
            rgba.extend([r, g, b, a]);
        }
    }
    Ok((width, height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_name_goes_before_the_percentage() {
        let lever = Lever {
            value: 0.5,
            min: 0.0,
            max: 1.0,
        };
        let mut reading = Reading {
            power: Some(lever),
            direction: Some(Lever {
                value: -1.0,
                min: -1.0,
                max: 1.0,
            }),
            ..Reading::default()
        };
        let labels = |reading: &Reading| [0, 1, 2].map(|i| reading.label(i));
        assert_eq!(labels(&reading), ["50%", "-100%", "-"]);
        reading.combined = true;
        assert_eq!(labels(&reading), ["0%", "-100%", "-"]);
        let notch = |name: &str, alpha| {
            Some(Notch {
                name: name.into(),
                value: 0.0,
                colour: [1.0, 0.0, 0.0, alpha],
            })
        };
        reading.notches = [notch("150 kN", 1.0), notch("Cab on", 0.0), None];
        let red = Some([1.0, 0.0, 0.0, 1.0]);
        assert_eq!([0, 1, 2].map(|i| reading.colour(i)), [red, None, None]);
        assert_eq!(
            [0, 1, 2].map(|i| reading.label(i)),
            ["150 kN", "Cab on", "-"]
        );
        assert_eq!(fitted(12.0, 100.0, 50.0), 6.0);
    }

    #[test]
    fn keys_toggle_the_two_huds() {
        assert_eq!(Mode::Full.toggle(Mode::Minimal), Mode::Minimal);
        assert_eq!(Mode::Minimal.toggle(Mode::Minimal), Mode::Off);
        assert_eq!(Mode::Off.toggle(Mode::Full), Mode::Full);
    }

    #[test]
    fn a_lever_with_braking_reads_below_zero() {
        let lever = Lever {
            value: -0.5,
            min: -1.0,
            max: 1.0,
        };
        assert_eq!((lever.fraction(), lever.percent(false)), (0.25, -50.0));
        // One lever for both, from 0 to 1: a quarter of the way is half the braking.
        let lever = Lever {
            value: 0.25,
            min: 0.0,
            max: 1.0,
        };
        assert_eq!((lever.percent(false), lever.percent(true)), (25.0, -50.0));
    }

    #[test]
    fn times_wrap_at_midnight() {
        assert_eq!(clock(41_533.9), "11:32:13");
        assert_eq!(clock(86_401.0), "00:00:01");
    }

    #[test]
    fn reads_a_picture_stored_bottom_up() {
        let mut bytes = vec![0; 18];
        (bytes[2], bytes[12], bytes[14], bytes[16]) = (2, 1, 2, 32);
        bytes.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        let (width, height, rgba) = read_tga(&bytes).unwrap();
        assert_eq!((width, height), (1, 2));
        assert_eq!(rgba, [7, 6, 5, 8, 3, 2, 1, 4]);
        bytes.pop();
        assert!(read_tga(&bytes).is_err());
    }
}
