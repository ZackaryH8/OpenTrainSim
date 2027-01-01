//! How each part of the game's HUD layouts looks for what the train does, by its number.

use super::control;
use super::layout::{Look, Part, Zone};
use super::{Goal, Reading, Situation, clock};
use crate::camera::View;
use crate::dlg::Kind;
use crate::target_sign::Icon;

/// The target of the forces on the passengers, and the ball on it.
pub const FORCES: u32 = 206;
pub const BALL: u32 = 100;

/// What a part shows now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Face {
    pub text: Option<String>,
    /// A button is down, or a switch on.
    pub on: bool,
    /// Which picture a button with several shows.
    pub state: usize,
    /// Where a lever is, or how far a gauge is filled, 0 to 1.
    pub share: f32,
    /// Its first picture is only there up to `share`.
    pub fills: bool,
    /// Behind its text.
    pub back: Option<[f32; 4]>,
    /// The text is a warning.
    pub warns: bool,
    /// A tutorial points it out.
    pub pointed_out: bool,
}

/// How the forces push the ball from the middle of its target to the edge, -1 to 1 across and along:
/// down when speeding up, and sideways on bends.
pub fn forces(situation: &Situation) -> [f32; 2] {
    /// Metres per second squared at the edge.
    const FULL: f64 = 1.5;
    let speed = situation.reading.speed;
    let along = situation.reading.acceleration * speed.signum();
    let across = -f64::from(situation.track.curvature) * speed * speed;
    [across, along].map(|force| (force / FULL).clamp(-1.0, 1.0) as f32)
}

/// What `part` shows; `None` if it does not.
pub fn face(part: &Part, situation: &Situation, look: Look) -> Option<Face> {
    match part.zone {
        Zone::Frame => frame(part, situation, look),
        Zone::Engine => engine(part, situation),
    }
}

fn says(text: impl Into<String>) -> Option<Face> {
    Some(Face {
        text: Some(text.into()),
        ..Face::default()
    })
}

fn is_on(on: bool) -> Option<Face> {
    Some(Face {
        on,
        ..Face::default()
    })
}

fn frame(part: &Part, situation: &Situation, look: Look) -> Option<Face> {
    let (id, kind) = (part.widget.id, part.widget.kind);
    let plain = Some(Face::default());
    let goal = situation.goal.as_ref();
    let shown = |shows: bool| shows.then(Face::default);
    if part.within.is_some() {
        // The ball, and the two signs at the end of the loading bar.
        let done = goal.and_then(|goal| goal.loaded) >= Some(1.0);
        return match (kind, id) {
            (Kind::Text, 100) => shown(!done),
            (Kind::Text, 101) => shown(done),
            _ => plain,
        };
    }
    match (kind, id) {
        // The score and the lens are not shown; messages have a place of their own.
        (_, 205 | 2100 | 3000..=3006) => None,
        // Out of a map: there is none to go back from here.
        (_, 212 | 213) => None,
        (Kind::Window, _) => plain,
        (Kind::Button, _) => is_on(match id {
            105 => situation.uncoupling,
            111 => look.view == View::Cab,
            112 => look.view == View::Front,
            113 => look.view == View::Rear,
            114 => look.view == View::Trackside,
            115 => look.view == View::Passenger,
            116 => look.view == View::Coupling,
            117 => look.view == View::Yard,
            118 => look.view == View::Free,
            119 => look.view == View::HeadOut && look.left,
            120 => look.view == View::HeadOut && !look.left,
            _ => false,
        }),
        (Kind::Text, 200) => says(clock(situation.clock)),
        (Kind::Text, 201) => says(goal.map_or("No Current Destination", |goal| &goal.name)),
        (Kind::Text, 202..=204) => says(destination(id, goal, situation.metric)),
        (Kind::Text, 206) => goal?.loaded.map(|share| Face {
            share,
            fills: true,
            ..Face::default()
        }),
        (Kind::Text, 250..=255) => shown(goal.is_some_and(|goal| icon(goal) == id)),
        // The words between the figures; the others there are the tooltips of their places.
        // The game writes this one itself, over that of the minimal layout.
        (Kind::Text, 1207) => says("( ETA:".to_owned()),
        (Kind::Text, 1205..=1208) => says(part.widget.text.clone()),
        _ => None,
    }
}

/// The picture for what is to be done there.
fn icon(goal: &Goal) -> u32 {
    match goal.icon {
        _ if goal.via => 255,
        Icon::Fuel => 250,
        Icon::Passengers => 251,
        Icon::Freight => 252,
        Icon::Couple => 253,
        Icon::Stop => 254,
        Icon::Pass => 255,
    }
}

/// How far it is (202), when the train is due (203) and when it will be there (204).
fn destination(id: u32, goal: Option<&Goal>, metric: bool) -> String {
    let time = |at: Option<u32>| at.map_or_else(|| "--:--".to_owned(), |at| clock(f64::from(at)));
    match id {
        202 => goal.and_then(|goal| goal.metres).map_or_else(
            || "-".to_owned(),
            |metres| {
                let (metres_each, unit) = if metric {
                    (1000.0, "km")
                } else {
                    (1609.344, "Miles")
                };
                format!("{:.2} {unit}", metres / metres_each)
            },
        ),
        203 => time(goal.and_then(|goal| goal.due)),
        _ => time(goal.and_then(|goal| goal.eta)),
    }
}

fn engine(part: &Part, situation: &Situation) -> Option<Face> {
    let (id, kind) = (part.widget.id, part.widget.kind);
    let reading = &situation.reading;
    let plain = Some(Face::default());
    // The rail, the handle and the readout of a lever, by the lever.
    if let Some(lever) = part.within {
        let dial = reading.dial(lever.id)?;
        return match (lever.kind, kind, id) {
            (Kind::Slider, Kind::Rail { .. }, _) => Some(Face {
                share: dial.lever.fraction(),
                ..Face::default()
            }),
            // The rail of a readout that is dragged has nothing to see.
            (Kind::Drag { .. }, Kind::Rail { .. }, _) => None,
            (Kind::Slider | Kind::Drag { .. }, Kind::Text, 101) => Some(Face {
                text: Some(lever_text(lever.id, reading)),
                back: dial
                    .notch
                    .as_ref()
                    .map(|notch| notch.colour)
                    .filter(|colour| colour[3] > 0.0),
                ..Face::default()
            }),
            (_, Kind::Text, 1000) => says(part.widget.text.clone()),
            (_, Kind::Button, _) => plain,
            _ => None,
        };
    }
    match (kind, id) {
        (Kind::Window, _) => plain,
        (_, 1) => says(format!("{:.1}", situation.speed())),
        (_, 3) => Some(Face {
            text: Some(
                situation
                    .track
                    .limit
                    .map_or_else(|| "--".to_owned(), |limit| limit.to_string()),
            ),
            warns: situation.is_speeding(),
            ..Face::default()
        }),
        (_, 2) => reading.fuel.map(filled),
        (_, 8) => situation.brake_says.as_ref().and_then(says),
        // The brakes that can be taken in hand.
        (_, 20..=22) => {
            let brake = control::TRAIN_BRAKE + id - 20;
            let there = reading.brakes.contains(&brake);
            there.then(|| Face {
                on: reading.hand == Some(brake),
                ..Face::default()
            })
        }
        (_, 25) => reading.hand.map(|brake| Face {
            state: (brake - control::TRAIN_BRAKE) as usize,
            ..Face::default()
        }),
        (_, 26) => says(match reading.hand? {
            control::ENGINE_BRAKE => "Loco Brake",
            control::DYNAMIC_BRAKE => "Dynamic Brake",
            _ => "Train Brake",
        }),
        (Kind::Button, 10) => plain,
        // Steam engines do not run yet: their fire, water and injectors.
        (_, 5..=7 | 15 | 16 | 23 | 30..=40) => None,
        (Kind::Text, 1000) => says(part.widget.text.clone()),
        (_, 100..=159 | 500..) => control_face(part, reading),
        _ => None,
    }
}

/// The style of a button that stays down. Others, such as the horn's, never look switched on.
const TOGGLE: u32 = 2;

fn filled(share: f32) -> Face {
    Face {
        share: share.clamp(0.0, 1.0),
        fills: true,
        ..Face::default()
    }
}

/// A part that stands for a control of the vehicle.
fn control_face(part: &Part, reading: &Reading) -> Option<Face> {
    let (id, kind) = (part.widget.id, part.widget.kind);
    let dial = reading.dial(id)?;
    let share = dial.lever.fraction();
    let face = match kind {
        // A gauge, filled from its foot.
        Kind::Text if !part.widget.sprites.is_empty() => filled(share),
        Kind::Text => Face {
            text: Some(gauge_text(id, &part.widget.text, dial.lever.value, share)),
            ..Face::default()
        },
        _ => Face {
            on: part.widget.style & TOGGLE != 0 && share >= 0.5,
            state: (dial.lever.value + 0.5).max(0.0) as usize,
            ..Face::default()
        },
    };
    Some(Face {
        pointed_out: dial.pointed_out,
        ..face
    })
}

/// What a lever's readout says: the name of its notch, or 100 times its value.
fn lever_text(id: u32, reading: &Reading) -> String {
    let Some(dial) = reading.dial(id) else {
        return "-".to_owned();
    };
    if let Some(notch) = &dial.notch {
        return notch.name.clone();
    }
    // The gear lever counts its gears.
    if id == control::GEAR_LEVER {
        return format!("{}", dial.lever.value as i32);
    }
    // Whole percents, cut off as the game does.
    format!("{}%", dial.lever.percent(id == control::COMBINED) as i32)
}

/// A gauge in figures (0x180F02420).
fn gauge_text(id: u32, template: &str, value: f32, share: f32) -> String {
    if template.contains('%') {
        return format!("{} %", (share * 100.0) as i32);
    }
    let unit = match id {
        control::RPM => " RPM",
        control::AMMETER => " Amps",
        _ => "",
    };
    match value.abs() {
        size if size >= 100.0 => format!("{}{unit}", value as i32),
        size if size >= 10.0 || id == control::RPM => format!("{value:.1}{unit}"),
        _ => format!("{value:.2}{unit}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauges_have_fewer_figures_the_more_they_read() {
        let of = |id, value| gauge_text(id, "Amps", value, 0.0);
        assert_eq!(of(control::AMMETER, 432.9), "432 Amps");
        assert_eq!(of(control::AMMETER, -43.27), "-43.3 Amps");
        assert_eq!(of(control::AMMETER, 4.327), "4.33 Amps");
        assert_eq!(of(control::RPM, 0.0), "0.0 RPM");
        assert_eq!(gauge_text(141, "%d %%", 3.0, 0.755), "75 %");
    }

    #[test]
    fn the_destination_has_dashes_for_what_is_not_known() {
        let goal = Goal {
            icon: Icon::Stop,
            via: false,
            name: "Ely".into(),
            metres: Some(1609.344),
            due: None,
            eta: Some(3661),
            loaded: None,
        };
        let of = |id| destination(id, Some(&goal), false);
        assert_eq!([202, 203, 204].map(of), ["1.00 Miles", "--:--", "01:01:01"]);
        assert_eq!(destination(202, Some(&goal), true), "1.61 km");
        assert_eq!(
            [202, 203, 204].map(|id| destination(id, None, false)),
            ["-", "--:--", "--:--"]
        );
        assert_eq!(icon(&goal), 254);
        assert_eq!(icon(&Goal { via: true, ..goal }), 255);
    }

    #[test]
    fn the_ball_goes_no_further_than_the_edge() {
        let mut situation = Situation::default();
        situation.reading.speed = -20.0;
        situation.reading.acceleration = -0.75;
        situation.track.curvature = 1.0;
        assert_eq!(forces(&situation), [-1.0, 0.5]);
    }
}
