//! What of the driver's HUD is under the mouse, in either style. What it does to the train is in
//! `drive/hud_input.rs`.

use crate::camera::{Arrow, View};
use crate::dash;
use crate::dlg::Kind;
use crate::hud::{self, Layouts, Look, Mode, Part, Situation, Walk, Zone, control};

/// A lever of the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudLever {
    Power,
    Reverser,
    Brake,
    /// The one the game's layouts have by this number.
    Numbered(u32),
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

/// A readout that is dragged up or down from where it was taken: its lever goes on that way for as
/// long as it is held, the faster the further (`cDragSlider::update` 0x1807FA150).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// Where it was taken, pixels from the top.
    pub from: f32,
    /// How many pixels off it goes fastest.
    reach: f32,
    /// What it adds to the lever in a second then.
    fastest: f32,
}

impl Turn {
    /// What the lever gains in `seconds` with the pointer at `y`.
    pub fn gain(&self, y: f32, seconds: f32) -> f32 {
        ((self.from - y) / self.reach).clamp(-1.0, 1.0) * self.fastest * seconds
    }
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    Lever(HudLever, Slider),
    Turn(HudLever, Turn),
    /// A place of the reverser: 0 backwards, 0.5 neutral, 1 forwards.
    Direction(f32),
    /// The button of the control with this number (`hud::control`).
    Switch(u32),
    /// Takes this brake in hand, or the next one.
    Brake(Option<u32>),
    Load,
    Camera(View),
    /// Leans out, to the left or the right.
    Lean(bool),
    /// The next camera of the ring.
    NextCamera,
    /// What an arrow key does to the camera, with Control or without.
    Arrow(Arrow, bool),
    /// Turns the lens, in notches of the wheel.
    Zoom(f32),
    Map,
    Tasks,
    Picture,
    Pause,
    /// The HUD, but nothing to click. What is behind it is out of reach.
    Panel,
}

fn within([x, y]: [f32; 2], [left, top, wide, tall]: [f32; 4]) -> bool {
    (left..left + wide).contains(&x) && (top..top + tall).contains(&y)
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
    if full
        && let Some(button) = dash::buttons(situation)
            .iter()
            .find(|button| within([x, y], button.area))
    {
        return Some(button.spot);
    }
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
    layouts: &Layouts,
    size: (u32, u32),
    mode: Mode,
    look: Look,
    situation: &Situation,
    at: [f32; 2],
) -> Option<Spot> {
    let ([left, top], scale) = hud::place(size, mode)?;
    let at_page = [(at[0] - left) / scale, (at[1] - top) / scale];
    if at_page[1] < 0.0 {
        return None;
    }
    let [Some(frame), engine] = layouts.of(mode, &situation.reading) else {
        return None;
    };
    let walk = Walk {
        engine,
        situation,
        look,
        font: hud::font_left(mode),
    };
    // The one in front comes last.
    let mut found = Spot::Panel;
    walk.go(frame, &mut |part, face| {
        if within(at_page, part.area)
            && let Some(spot) = spot_of(part, face.share, [top, scale, at[1]])
        {
            found = spot;
        }
    });
    Some(found)
}

/// What a click on `part` is for. `y` is where the pointer is, in pixels from the top as the HUD's
/// own `top`; a unit is `scale` pixels.
fn spot_of(part: &Part, share: f32, [top, scale, y]: [f32; 3]) -> Option<Spot> {
    let id = part.widget.id;
    let kind = part.widget.kind;
    if let Some(lever) = part.within {
        // The rail has the handle's place, which its lever gives it.
        let handle = part.widget.children.first()?.area[3];
        let Kind::Rail { .. } = kind else { return None };
        let [_, from, _, tall] = part.area;
        let ends = [from + tall - handle / 2.0, from + handle / 2.0];
        let ends = ends.map(|at| top + at * scale);
        let slider = Slider::grab(ends, share, handle / 2.0 * scale, y);
        return Some(Spot::Lever(HudLever::Numbered(lever.id), slider));
    }
    Some(match (part.zone, kind, id) {
        (_, Kind::Drag { seconds }, _) => {
            let rail = part.widget.children.iter().find_map(|child| {
                let Kind::Rail { reach } = child.kind else {
                    return None;
                };
                Some((child.area[3], reach, child.children.first()?.area[3]))
            });
            let (tall, reach, handle) = rail?;
            // Its readout counts in hundredths, but for the gears.
            let unit = if id == control::GEAR_LEVER { 1.0 } else { 0.01 };
            let turn = Turn {
                from: y,
                reach: (tall - handle) / 2.0 * scale,
                fastest: reach / tall / seconds * unit,
            };
            Spot::Turn(HudLever::Numbered(id), turn)
        }
        (Zone::Frame, Kind::Button, id) => match id {
            102 => Spot::Map,
            // The list has the buttons for coupling and the rest beside it.
            103 | 105 => Spot::Tasks,
            106 => Spot::Picture,
            107 => Spot::Pause,
            111 => Spot::Camera(View::Cab),
            112 => Spot::Camera(View::Front),
            113 => Spot::Camera(View::Rear),
            114 => Spot::Camera(View::Trackside),
            115 => Spot::Camera(View::Passenger),
            116 => Spot::Camera(View::Coupling),
            117 => Spot::Camera(View::Yard),
            118 => Spot::Camera(View::Free),
            119 => Spot::Lean(true),
            120 => Spot::Lean(false),
            130 => Spot::Arrow(Arrow::Right, false),
            131 => Spot::Arrow(Arrow::Left, true),
            132 => Spot::Arrow(Arrow::Right, true),
            133 => Spot::Zoom(1.0),
            134 => Spot::Zoom(-1.0),
            _ => return None,
        },
        (Zone::Engine, Kind::Button, 10) => Spot::Load,
        (Zone::Engine, Kind::Button, 20..=22) => Spot::Brake(Some(control::TRAIN_BRAKE + id - 20)),
        (Zone::Engine, Kind::States, 25) => Spot::Brake(None),
        // The count of the warnings is only to be seen: the button to answer them lies over it.
        (Zone::Engine, Kind::Button, control::AWS_COUNT) => return None,
        (Zone::Engine, Kind::Button | Kind::States, 100..) => Spot::Switch(id),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dlg::Widget;
    use crate::dlg::test::widget;
    use crate::hud::Lever;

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
    fn our_buttons_are_over_the_line_ahead() {
        let mut situation = situation();
        situation.reading.dials = vec![(control::HORN, dial(0.0))];
        let buttons = dash::buttons(&situation);
        let horn = buttons
            .iter()
            .find(|button| button.spot == Spot::Switch(control::HORN))
            .unwrap();
        let [x, y, ..] = horn.area;
        let at = [12.0 + x + 2.0, 492.0 + y + 2.0];
        let spot = |mode| on_dash((884, 600), 1.0, mode, &situation, at);
        assert_eq!(spot(Mode::Full), Some(horn.spot));
        assert_eq!(spot(Mode::Minimal), None);
        // What the vehicle does not have has no button.
        let bell = Spot::Switch(control::BELL);
        assert!(buttons.iter().all(|button| button.spot != bell));
    }

    fn dial(value: f32) -> control::Dial {
        control::Dial {
            lever: Lever {
                value,
                min: 0.0,
                max: 1.0,
            },
            notch: None,
            pointed_out: false,
        }
    }

    fn part<'a>(widget: &'a Widget, zone: Zone, within: Option<&'a Widget>) -> Part<'a> {
        Part {
            widget,
            zone,
            within,
            font: 0,
            area: widget.area,
        }
    }

    #[test]
    fn a_slider_in_pictures_is_taken_by_its_handle() {
        let handle = widget(Kind::Button, 1000, [0.0, 0.0, 40.0, 20.0], vec![]);
        let rail = Kind::Rail { reach: 100.0 };
        let rail = widget(rail, 100, [0.0, 30.0, 40.0, 70.0], vec![handle]);
        let lever = widget(Kind::Slider, control::TRAIN_BRAKE, [0.0; 4], vec![]);
        let part = part(&rail, Zone::Engine, Some(&lever));
        let spot = spot_of(&part, 0.5, [100.0, 2.0, 230.0]);
        let Some(Spot::Lever(HudLever::Numbered(control::TRAIN_BRAKE), slider)) = spot else {
            panic!("no brake lever");
        };
        // Its middle goes from 90 at the minimum up to 40, two pixels each, below 100.
        assert_eq!(slider.share(230.0), 0.5);
        assert_eq!(slider.share(180.0), 1.0);
        assert_eq!(slider.share(280.0), 0.0);
    }

    #[test]
    fn a_readout_goes_on_while_it_is_held_off() {
        let handle = widget(Kind::Button, 1000, [0.0, 0.0, 24.0, 18.0], vec![]);
        let rail = widget(
            Kind::Rail { reach: 5.0 },
            100,
            [60.0, 0.0, 0.0, 56.0],
            vec![handle],
        );
        let kind = Kind::Drag { seconds: 0.01 };
        let readout = widget(kind, control::REGULATOR, [0.0; 4], vec![rail]);
        let spot = spot_of(&part(&readout, Zone::Engine, None), 0.0, [0.0, 1.0, 50.0]);
        let Some(Spot::Turn(HudLever::Numbered(control::REGULATOR), turn)) = spot else {
            panic!("no throttle");
        };
        assert_eq!(turn.gain(50.0, 1.0), 0.0);
        // 19 pixels up is the furthest: 5 of 56 in a hundredth of a second, as percent.
        let fastest = 5.0 / 56.0;
        assert!((turn.gain(31.0, 1.0) - fastest).abs() < 1e-5);
        assert!((turn.gain(0.0, 2.0) - 2.0 * fastest).abs() < 1e-5);
        assert!((turn.gain(59.5, 1.0) + fastest / 2.0).abs() < 1e-5);
    }

    #[test]
    fn the_same_number_is_another_button_in_each_dialog() {
        let button = widget(Kind::Button, 107, [0.0; 4], vec![]);
        let of = |zone| spot_of(&part(&button, zone, None), 0.0, [0.0, 1.0, 0.0]);
        assert_eq!(of(Zone::Frame), Some(Spot::Pause));
        assert_eq!(
            of(Zone::Engine),
            Some(Spot::Switch(control::EMERGENCY_BRAKE))
        );
    }
}
