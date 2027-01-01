//! The row of buttons over our HUD's line ahead.

use super::{ACCENT, DIM, PANEL, Pen, TEXT, TRACK};
use crate::hud::{Situation, control};
use crate::hud_mouse::Spot;

/// The top and the height of the row, in layout units.
const TOP: f32 = -100.0;
const TALL: f32 = 24.0;
const GAP: f32 = 4.0;

pub struct Button {
    name: &'static str,
    pub spot: Spot,
    /// What it switches is on.
    on: bool,
    /// In layout units.
    pub area: [f32; 4],
}

/// The switches of the cab that have a button, if the vehicle has them.
const SWITCHES: [(u32, &str); 9] = [
    (control::HORN, "Horn"),
    (control::BELL, "Bell"),
    (control::AWS_RESET, "AWS"),
    (control::LIGHTS, "Lights"),
    (control::WIPERS, "Wipers"),
    (control::SANDER, "Sand"),
    (control::PANTOGRAPH, "Panto"),
    (control::START, "Engine"),
    (control::EMERGENCY_BRAKE, "Emergency"),
];

/// The buttons there are for this train: its own from the left, the game's from the right.
pub fn buttons(situation: &Situation) -> Vec<Button> {
    let wide = |name: &str| 16.0 + 7.0 * name.len() as f32;
    let mut row = Vec::new();
    let mut add = |x: f32, name, spot, on| {
        row.push(Button {
            name,
            spot,
            on,
            area: [x, TOP, wide(name), TALL],
        });
    };
    let mut x = 0.0;
    for (id, name) in SWITCHES {
        let Some(dial) = situation.reading.dial(id) else {
            continue;
        };
        // A horn of two tones rests between them.
        let on = match id {
            control::HORN => dial.lever.value != 0.0,
            _ => dial.lever.fraction() > 0.0,
        };
        add(x, name, Spot::Switch(id), on);
        x += wide(name) + GAP;
    }
    add(x, "Load", Spot::Load, false);
    let mut x = super::FULL;
    for (name, spot) in [
        ("Pause", Spot::Pause),
        ("Camera", Spot::NextCamera),
        ("Tasks", Spot::Tasks),
        ("Map", Spot::Map),
    ] {
        x -= wide(name);
        add(x, name, spot, false);
        x -= GAP;
    }
    row
}

pub(super) fn draw(pen: &mut Pen, situation: &Situation) {
    for button in buttons(situation) {
        let [x, y, wide, tall] = button.area;
        pen.card(button.area, PANEL);
        let inner = [x + 2.0, y + 2.0, wide - 4.0, tall - 4.0];
        pen.card(inner, if button.on { ACCENT } else { TRACK });
        let colour = match (button.on, button.spot) {
            (true, _) => PANEL,
            (_, Spot::Switch(_)) => TEXT,
            _ => DIM,
        };
        pen.middle(x + wide / 2.0, y + 5.0, 12.0, colour, button.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::Lever;
    use crate::hud::control::Dial;

    #[test]
    fn they_all_fit_side_by_side() {
        let mut situation = Situation::default();
        let lever = Lever {
            value: 1.0,
            min: 0.0,
            max: 1.0,
        };
        let dial = |(id, _)| {
            let dial = Dial {
                lever,
                notch: None,
                pointed_out: false,
            };
            (id, dial)
        };
        situation.reading.dials = SWITCHES.map(dial).into();
        let mut row = buttons(&situation);
        assert_eq!(row.len(), 14);
        row.sort_by(|a, b| a.area[0].total_cmp(&b.area[0]));
        for pair in row.windows(2) {
            assert!(pair[0].area[0] + pair[0].area[2] <= pair[1].area[0]);
        }
        assert!(row[0].on && !row[13].on);
    }
}
