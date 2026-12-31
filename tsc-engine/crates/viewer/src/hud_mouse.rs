//! What of the driver's HUD is under the mouse, in either style. What it does to the train is in
//! `drive/hud_input.rs`.

use crate::camera::View;
use crate::dash;
use crate::hud::{self, Lever, Mode, Situation};

/// A lever of the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudLever {
    Power,
    Reverser,
    Brake,
}

/// A switch of the cab that the HUD has a button for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudSwitch {
    EmergencyBrake,
    Wipers,
    Lights,
    Sander,
    Horn,
    Bell,
}

/// How far a lever's handle goes on the screen, in pixels from the top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slider {
    /// Where the handle's middle is with the lever at its minimum and at its maximum.
    ends: [f32; 2],
    /// From the pointer to the handle's middle, kept while the lever is dragged.
    grip: f32,
}

impl Slider {
    /// A pointer at `y` takes hold of a lever that is at `share`. On the handle, `reach` either
    /// side of its middle, the lever stays where it is; elsewhere it comes to the pointer.
    fn grab(ends: [f32; 2], share: f32, reach: f32, y: f32) -> Self {
        let off = ends[0] + (ends[1] - ends[0]) * share - y;
        let grip = if off.abs() <= reach { off } else { 0.0 };
        Self { ends, grip }
    }

    /// Where the lever is with the pointer at `y`: 0 at its minimum, 1 at its maximum.
    pub fn share(&self, y: f32) -> f32 {
        let [from, to] = self.ends;
        ((y + self.grip - from) / (to - from)).clamp(0.0, 1.0)
    }
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    Lever(HudLever, Slider),
    /// A place of the reverser: 0 backwards, 0.5 neutral, 1 forwards.
    Direction(f32),
    Switch(HudSwitch),
    Camera(View),
    Tasks,
    Pause,
    /// The HUD, but nothing to click. What is behind it is out of reach.
    Panel,
}

fn within([x, y]: [f32; 2], [left, top, wide, tall]: [f32; 4]) -> bool {
    (left..left + wide).contains(&x) && (top..top + tall).contains(&y)
}

/// The column and row of the 25 unit cells of a button panel whose first cell is at `corner`.
fn cell([x, y]: [f32; 2], [left, top]: [f32; 2]) -> Option<(u32, u32)> {
    let [column, row] = [(x - left) / 25.0, (y - top) / 25.0];
    (column >= 0.0 && row >= 0.0).then_some((column as u32, row as u32))
}

/// What of our own HUD is at `at`, pixels from the top left.
pub fn on_dash(
    size: (u32, u32),
    scale: f32,
    mode: Mode,
    situation: &Situation,
    at: [f32; 2],
) -> Option<Spot> {
    let (corner, scale, wide) = dash::bar(size, scale, mode)?;
    let [x, y] = [0, 1].map(|axis| (at[axis] - corner[axis]) / scale);
    let full = mode == Mode::Full;
    if full && within([x, y], [0.0, -70.0, wide, 66.0]) && situation.track.reach > 0.0 {
        // The train on it is there to uncouple.
        return (!situation.uncoupling).then_some(Spot::Panel);
    }
    if !within([x, y], [0.0, 0.0, wide, 96.0]) {
        return None;
    }
    let reading = &situation.reading;
    let levers = [
        (HudLever::Power, dash::POWER, reading.power),
        (HudLever::Brake, dash::BRAKE, reading.brake),
    ];
    for (which, left, lever) in levers {
        let [top, tall] = dash::LEVER;
        if let Some(lever) = lever
            && within([x, y], [left, top - 6.0, 34.0, tall + 12.0])
        {
            let ends = [top + tall, top].map(|y| corner[1] + y * scale);
            let slider = Slider::grab(ends, lever.fraction(), 5.0 * scale, at[1]);
            return Some(Spot::Lever(which, slider));
        }
    }
    let place = [1.0, 0.5, 0.0]
        .into_iter()
        .zip(0u8..)
        .find(|&(_, index)| within([x, y], dash::direction(index)));
    Some(place.map_or(Spot::Panel, |(share, _)| Spot::Direction(share)))
}

/// What of the HUD in the game's pictures is at `at`, pixels from the top left.
pub fn on_pictures(
    size: (u32, u32),
    mode: Mode,
    situation: &Situation,
    at: [f32; 2],
) -> Option<Spot> {
    let ([left, top], scale) = hud::place(size, mode)?;
    let at_page @ [x, y] = [(at[0] - left) / scale, (at[1] - top) / scale];
    // The band behind it all goes right across the window.
    let from = if mode == Mode::Full { 0.0 } else { 26.0 };
    if y < from {
        // The minimal HUD's lever readouts stand above the band.
        let readouts = mode == Mode::Minimal && within(at_page, [398.0, 0.0, 240.0, 32.0]);
        return readouts.then_some(Spot::Panel);
    }
    let pause = |top: f32| within(at_page, [989.0, top, 33.0, 35.0]);
    let tasks = |left: f32, top: f32| within(at_page, [left, top + 28.0, 53.0, 27.0]);
    if mode == Mode::Minimal {
        return Some(if pause(43.0) {
            Spot::Pause
        } else if tasks(934.0, 30.0) {
            Spot::Tasks
        } else {
            Spot::Panel
        });
    }
    let reading = &situation.reading;
    let reverser = Lever {
        value: reading.reverser,
        min: -1.0,
        max: 1.0,
    };
    // Where the middle of each handle is at the lever's minimum and maximum, and half its height,
    // as `Hud::levers` draws them: the brake comes down as it goes on.
    let levers = [
        (HudLever::Power, reading.power, [85.5, 46.5], 17.5),
        (HudLever::Reverser, Some(reverser), [83.0, 50.0], 21.0),
        (HudLever::Brake, reading.brake, [50.5, 83.5], 21.5),
    ];
    for (index, (which, lever, ends, reach)) in levers.into_iter().enumerate() {
        if let Some(lever) = lever
            && within(at_page, [366.0 + 85.0 * index as f32, 24.0, 84.0, 85.0])
        {
            let ends = ends.map(|y| top + y * scale);
            let slider = Slider::grab(ends, lever.fraction(), reach * scale, at[1]);
            return Some(Spot::Lever(which, slider));
        }
    }
    if within(at_page, [674.0, 25.0, 33.0, 35.0]) {
        return Some(Spot::Switch(HudSwitch::EmergencyBrake));
    }
    let spot = if within(at_page, [714.0, 24.0, 85.0, 83.0]) {
        match cell([x, y], [718.0, 28.0]) {
            Some((0, 0)) => Spot::Switch(HudSwitch::Wipers),
            Some((1, 0)) => Spot::Switch(HudSwitch::Lights),
            Some((1, 1)) => Spot::Switch(HudSwitch::Sander),
            Some((0, 2)) => Spot::Switch(HudSwitch::Horn),
            Some((1, 2)) => Spot::Switch(HudSwitch::Bell),
            _ => Spot::Panel,
        }
    } else if within(at_page, [854.0, 114.0, 132.0, 83.0]) {
        // Only the buttons whose pictures leave no doubt; the globe is lit for the free camera.
        match cell([x, y], [858.0, 119.0]) {
            Some((0 | 2, 0)) => Spot::Camera(View::HeadOut),
            Some((1, 0)) => Spot::Camera(View::Cab),
            Some((0, 1)) => Spot::Camera(View::Front),
            Some((1, 1)) => Spot::Camera(View::Rear),
            Some((2, 1)) => Spot::Camera(View::Passenger),
            Some((0, 2)) => Spot::Camera(View::Coupling),
            Some((2, 2)) => Spot::Camera(View::Free),
            _ => Spot::Panel,
        }
    } else if pause(125.0) {
        Spot::Pause
    } else if tasks(8.0, 114.0) {
        Spot::Tasks
    } else {
        Spot::Panel
    };
    Some(spot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn situation() -> Situation {
        let lever = |value, min| {
            Some(Lever {
                value,
                min,
                max: 1.0,
            })
        };
        let mut situation = Situation::default();
        situation.reading.power = lever(0.0, -1.0);
        situation.reading.brake = lever(0.0, 0.0);
        situation
    }

    /// Our bar in a window of 884 by 600 is at 12, 492, one pixel a unit.
    fn dash(x: f32, y: f32) -> Option<Spot> {
        on_dash(
            (884, 600),
            1.0,
            Mode::Full,
            &situation(),
            [12.0 + x, 492.0 + y],
        )
    }

    /// The pictures in a window of 1024 by 1080 start at 0, 881, one pixel a unit.
    fn pictures(x: f32, y: f32) -> Option<Spot> {
        on_pictures((1024, 1080), Mode::Full, &situation(), [x, 881.0 + y])
    }

    #[test]
    fn our_levers_come_to_the_pointer() {
        let Some(Spot::Lever(HudLever::Power, slider)) = dash(221.0, 28.0) else {
            panic!("no power lever");
        };
        assert_eq!(slider.share(492.0 + 28.0), 1.0);
        assert_eq!(slider.share(492.0 + 72.0), 0.0);
        assert_eq!(slider.share(0.0), 1.0);
        assert!(matches!(
            dash(277.0, 50.0),
            Some(Spot::Lever(HudLever::Brake, _))
        ));
    }

    #[test]
    fn taking_hold_of_a_handle_does_not_move_it() {
        // Halfway up, 50 from the top; taken 3 above that.
        let Some(Spot::Lever(_, slider)) = dash(221.0, 47.0) else {
            panic!("no power lever");
        };
        assert_eq!(slider.share(492.0 + 47.0), 0.5);
        assert!(slider.share(492.0 + 40.0) > 0.5);
    }

    #[test]
    fn our_reverser_has_a_button_for_each_place() {
        assert_eq!(dash(335.0, 45.0), Some(Spot::Direction(1.0)));
        assert_eq!(dash(365.0, 45.0), Some(Spot::Direction(0.5)));
        assert_eq!(dash(395.0, 45.0), Some(Spot::Direction(0.0)));
    }

    #[test]
    fn the_rest_of_our_bar_hides_what_is_behind_it() {
        assert_eq!(dash(600.0, 50.0), Some(Spot::Panel));
        assert_eq!(dash(600.0, -200.0), None);
        assert_eq!(dash(-5.0, 50.0), None);
        let off = on_dash((884, 600), 1.0, Mode::Off, &situation(), [300.0, 550.0]);
        assert_eq!(off, None);
    }

    #[test]
    fn our_minimal_bar_has_the_levers_too() {
        let at = |x: f32, y: f32| {
            let at = [12.0 + x, 492.0 + y];
            on_dash((884, 600), 1.0, Mode::Minimal, &situation(), at)
        };
        assert!(matches!(
            at(221.0, 50.0),
            Some(Spot::Lever(HudLever::Power, _))
        ));
        assert_eq!(at(335.0, 45.0), Some(Spot::Direction(1.0)));
        assert_eq!(at(460.0, 50.0), Some(Spot::Panel));
    }

    #[test]
    fn a_missing_lever_is_not_there_to_take() {
        let mut situation = situation();
        situation.reading.brake = None;
        let at = [12.0 + 277.0, 492.0 + 50.0];
        let spot = on_dash((884, 600), 1.0, Mode::Full, &situation, at);
        assert_eq!(spot, Some(Spot::Panel));
    }

    #[test]
    fn the_brake_in_pictures_comes_down_as_it_goes_on() {
        let Some(Spot::Lever(HudLever::Brake, slider)) = pictures(578.0, 50.5) else {
            panic!("no brake lever");
        };
        assert_eq!(slider.share(881.0 + 50.5), 0.0);
        assert_eq!(slider.share(881.0 + 83.5), 1.0);
        let Some(Spot::Lever(HudLever::Reverser, slider)) = pictures(493.0, 66.5) else {
            panic!("no reverser");
        };
        assert_eq!(slider.share(881.0 + 50.0), 1.0);
    }

    #[test]
    fn the_buttons_in_pictures_are_where_their_icons_are() {
        let switch = |x, y| match pictures(x, y) {
            Some(Spot::Switch(switch)) => Some(switch),
            _ => None,
        };
        assert_eq!(switch(690.0, 40.0), Some(HudSwitch::EmergencyBrake));
        assert_eq!(switch(730.0, 40.0), Some(HudSwitch::Wipers));
        assert_eq!(switch(755.0, 40.0), Some(HudSwitch::Lights));
        assert_eq!(switch(755.0, 65.0), Some(HudSwitch::Sander));
        assert_eq!(switch(730.0, 90.0), Some(HudSwitch::Horn));
        assert_eq!(switch(755.0, 90.0), Some(HudSwitch::Bell));
        assert_eq!(pictures(895.0, 131.0), Some(Spot::Camera(View::Cab)));
        assert_eq!(pictures(870.0, 156.0), Some(Spot::Camera(View::Front)));
        assert_eq!(pictures(1005.0, 140.0), Some(Spot::Pause));
        assert_eq!(pictures(30.0, 155.0), Some(Spot::Tasks));
        assert_eq!(pictures(400.0, 150.0), Some(Spot::Panel));
        assert_eq!(pictures(400.0, -5.0), None);
    }
}
