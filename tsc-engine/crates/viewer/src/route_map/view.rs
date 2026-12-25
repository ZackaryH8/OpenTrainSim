//! Which part of the route the map shows, and how it moves there (spec: `route-map.md`, "View").

/// The narrowest and widest the map shows, kilometres from the left of the screen to the right.
pub const WIDTHS: [f64; 2] = [0.1, 100.0];
/// Seconds in which half of the way to where the view is wanted is gone.
const HALF_LIFE: f64 = 0.05;
/// How much of a flight a second is.
const FLIGHT_SPEED: f64 = 0.6;
/// Dots per metre of paper: the scale of the map is 1 : this / (pixels per metre).
const PAPER: f64 = 2834.646;

/// Going from one place to another, out and back in.
#[derive(Debug, Clone, Copy)]
struct Flight {
    /// 0 at the start, 1 at the end.
    along: f64,
    from: [f64; 2],
    from_width: f64,
}

/// Metres east and north, seen from above with north up.
#[derive(Debug, Clone)]
pub struct MapView {
    /// The size of the screen, pixels.
    size: [f64; 2],
    centre: [f64; 2],
    /// Kilometres across the screen.
    width: f64,
    target: [f64; 2],
    target_width: f64,
    flight: Option<Flight>,
    /// While zooming: the place kept where it is, and how far from the middle of the screen
    /// (pixels right and down).
    held: Option<([f64; 2], [f64; 2])>,
}

impl MapView {
    pub fn new() -> Self {
        Self {
            size: [1.0; 2],
            centre: [0.0; 2],
            width: 10.0,
            target: [0.0; 2],
            target_width: 10.0,
            flight: None,
            held: None,
        }
    }

    pub fn set_size(&mut self, (width, height): (u32, u32)) {
        self.size = [f64::from(width.max(1)), f64::from(height.max(1))];
    }

    pub fn centre(&self) -> [f64; 2] {
        self.centre
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    /// Shows this at once.
    pub fn jump(&mut self, centre: [f64; 2], width: f64) {
        let width = width.clamp(WIDTHS[0], WIDTHS[1]);
        (self.centre, self.target) = (centre, centre);
        (self.width, self.target_width) = (width, width);
        self.flight = None;
        self.held = None;
    }

    /// Flies there.
    pub fn fly(&mut self, centre: [f64; 2], width: f64) {
        self.target = centre;
        self.target_width = width.clamp(WIDTHS[0], WIDTHS[1]);
        self.held = None;
        self.flight = Some(Flight {
            along: 0.0,
            from: self.centre,
            from_width: self.width,
        });
    }

    /// Ends a flight where it is.
    pub fn stop(&mut self) {
        if self.flight.take().is_some() {
            self.target = self.centre;
            self.target_width = self.width;
        }
    }

    /// What is followed has moved: the view or the flight goes there.
    pub fn follow(&mut self, place: [f64; 2]) {
        self.held = None;
        self.target = place;
    }

    /// Moves the map by this many pixels right and down, as if pulled.
    pub fn pan(&mut self, pixels: [f64; 2]) {
        self.stop();
        self.held = None;
        let each = self.pixels_per_metre();
        self.target[0] -= pixels[0] / each;
        self.target[1] += pixels[1] / each;
    }

    /// Makes the map this many times as wide, keeping the place at `at` (pixels from the top
    /// left) where it is.
    pub fn zoom(&mut self, times: f64, at: [f64; 2]) {
        self.stop();
        let offset = [at[0] - self.size[0] / 2.0, at[1] - self.size[1] / 2.0];
        self.held = Some((self.place(at), offset));
        self.target_width = (self.target_width * times).clamp(WIDTHS[0], WIDTHS[1]);
    }

    /// Where the zoom is between its limits, 0 to 1.
    pub fn zoom_fraction(&self) -> f64 {
        (self.width / WIDTHS[0]).ln() / (WIDTHS[1] / WIDTHS[0]).ln()
    }

    pub fn set_zoom_fraction(&mut self, fraction: f64) {
        self.stop();
        self.held = None;
        self.target_width = WIDTHS[0] * (WIDTHS[1] / WIDTHS[0]).powf(fraction.clamp(0.0, 1.0));
    }

    pub fn update(&mut self, seconds: f64) {
        if let Some(flight) = &mut self.flight {
            flight.along = (flight.along + FLIGHT_SPEED * seconds).min(1.0);
            let Flight {
                along,
                from,
                from_width,
            } = *flight;
            if along >= 1.0 {
                self.flight = None;
                (self.centre, self.width) = (self.target, self.target_width);
                return;
            }
            let way = (((along + 1.0) * std::f64::consts::PI).cos() + 1.0) / 2.0;
            let (dx, dz) = (self.target[0] - from[0], self.target[1] - from[1]);
            self.centre = [from[0] + dx * way, from[1] + dz * way];
            // Far enough out in the middle to see both ends.
            let apart = dx.abs().max(dz.abs() * self.size[0] / self.size[1]) / 1000.0;
            let over = apart.clamp(WIDTHS[0], WIDTHS[1]) - from_width.max(self.target_width);
            let bump = over.max(0.0).sqrt() * (along * std::f64::consts::PI).sin().abs();
            let (a, b) = (from_width.sqrt(), self.target_width.sqrt());
            self.width = bump * bump + (a + (b - a) * along).powi(2);
            return;
        }
        let left = 0.5_f64.powf(seconds / HALF_LIFE);
        // The scale goes evenly, not the width.
        let (now, wanted) = (1.0 / self.width, 1.0 / self.target_width);
        self.width = 1.0 / (wanted + (now - wanted) * left);
        if let Some((place, offset)) = self.held {
            let each = self.pixels_per_metre();
            self.centre = [place[0] - offset[0] / each, place[1] + offset[1] / each];
            self.target = self.centre;
        } else {
            for axis in 0..2 {
                let wanted = self.target[axis];
                self.centre[axis] = wanted + (self.centre[axis] - wanted) * left;
            }
        }
    }

    pub fn pixels_per_metre(&self) -> f64 {
        self.size[0] / (self.width * 1000.0)
    }

    /// The map is 1 : this.
    pub fn scale(&self) -> f32 {
        (PAPER / self.pixels_per_metre()) as f32
    }

    /// Metres from the middle of the screen to a corner.
    pub fn reach(&self) -> f64 {
        self.size[0].hypot(self.size[1]) / 2.0 / self.pixels_per_metre()
    }

    /// Pixels from the top left.
    pub fn on_screen(&self, [x, z]: [f64; 2]) -> [f32; 2] {
        let each = self.pixels_per_metre();
        [
            ((self.size[0] / 2.0).floor() + (x - self.centre[0]) * each) as f32,
            ((self.size[1] / 2.0).floor() - (z - self.centre[1]) * each) as f32,
        ]
    }

    /// The place at a point of the screen.
    pub fn place(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let each = self.pixels_per_metre();
        [
            self.centre[0] + (x - self.size[0] / 2.0) / each,
            self.centre[1] - (y - self.size[1] / 2.0) / each,
        ]
    }

    /// Whether a place is on the screen or within `margin` metres of what can be.
    pub fn near(&self, [x, z]: [f64; 2], margin: f64) -> bool {
        (x - self.centre[0]).hypot(z - self.centre[1]) <= self.reach() + margin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> MapView {
        let mut view = MapView::new();
        view.set_size((1000, 500));
        view.jump([5000.0, 3000.0], 1.0);
        view
    }

    fn settle(view: &mut MapView) {
        for _ in 0..200 {
            view.update(1.0 / 60.0);
        }
    }

    #[test]
    fn north_is_up() {
        let view = view();
        assert_eq!(view.pixels_per_metre(), 1.0);
        assert_eq!(view.on_screen([5000.0, 3000.0]), [500.0, 250.0]);
        assert_eq!(view.on_screen([5010.0, 3020.0]), [510.0, 230.0]);
        assert_eq!(view.place([510.0, 230.0]), [5010.0, 3020.0]);
        assert!((view.scale() - 2834.646).abs() < 0.01);
    }

    #[test]
    fn zooming_keeps_the_place_under_the_pointer() {
        let mut view = view();
        let at = [900.0, 100.0];
        let place = view.place(at);
        view.zoom(1.25, at);
        for _ in 0..200 {
            view.update(1.0 / 60.0);
            let now = view.place(at);
            assert!((now[0] - place[0]).abs() < 1e-6 && (now[1] - place[1]).abs() < 1e-6);
        }
        assert!((view.width() - 1.25).abs() < 1e-6);
        // Never past the limits.
        view.zoom(1e6, at);
        settle(&mut view);
        assert!((view.width() - WIDTHS[1]).abs() < 1e-3);
        assert!((view.zoom_fraction() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn half_the_way_goes_in_a_twentieth_of_a_second() {
        let mut view = view();
        view.pan([-100.0, 0.0]);
        view.update(0.05);
        assert!((view.centre()[0] - 5050.0).abs() < 1e-9);
    }

    #[test]
    fn flights_go_out_and_back_in() {
        let mut view = view();
        view.fly([25_000.0, 3000.0], 1.0);
        view.update(0.5 / FLIGHT_SPEED);
        // Halfway, and wide enough to see both ends.
        assert!((view.centre()[0] - 15_000.0).abs() < 1e-6);
        assert!((view.width() - 20.0).abs() < 1e-6);
        view.update(1.0);
        assert!(view.flight.is_none());
        assert_eq!((view.centre(), view.width()), ([25_000.0, 3000.0], 1.0));
        // Stopped on the way, it stays there.
        view.fly([5000.0, 3000.0], 1.0);
        view.update(0.5);
        view.stop();
        let there = view.centre();
        settle(&mut view);
        assert_eq!(view.centre(), there);
    }
}
