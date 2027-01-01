//! The line under and ahead of the train, as both HUDs show it.

/// One vehicle on the track display.
#[derive(Debug, Clone, Copy)]
pub struct Blob {
    /// Metres from the leading end of the train to the vehicle's nearer end.
    pub behind: f32,
    pub length: f32,
    pub driven: bool,
    pub engine: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    /// A signal trains stop at. What it shows is left out, as in the game (spec: hud, rule 27).
    Signal,
    /// The limit from here on, in the route's unit.
    Limit(i32),
    /// A marker of the route: its name's place in [`Track::names`], what it is and how far its
    /// stretch of line reaches on from there, metres. The profile colours that stretch.
    Marker {
        name: usize,
        kind: MarkerKind,
        length: f32,
        /// Metres ahead to its middle, which may be behind the train.
        middle: f32,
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

/// What is on the line.
#[derive(Debug, Clone, Default)]
pub struct Track {
    pub cars: Vec<Blob>,
    /// Metres of train.
    pub length: f32,
    /// How many metres the track profile shows, the train among them. `marks` reach at least as far.
    pub reach: f32,
    /// Metres ahead of the leading end, nearest first. Markers under the train are negative.
    pub marks: Vec<(f32, Mark)>,
    /// The signals and limits of the game's track profile, which has them from the rear of the
    /// train on and goes by the signs of a route that has any.
    pub posts: Vec<(f32, Mark)>,
    /// The names of the markers in `marks`.
    pub names: Vec<String>,
    /// The height of the line, metres, at distances from the leading end (negative under the
    /// train), every few metres.
    pub profile: Vec<(f32, f32)>,
    /// The limit on the train now.
    pub limit: Option<i32>,
    /// Percent, positive uphill the way the train goes.
    pub gradient: f32,
    /// How the track rules have it told.
    pub gradient_unit: world::GradientUnit,
    /// 1 / radius under the train, positive bending to the right.
    pub curvature: f32,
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
