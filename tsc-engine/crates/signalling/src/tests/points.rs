//! A signal that guards points it comes to from behind.

use super::*;
use world::Junction;

/// The line, ribbons 2 then 1, with a siding, 3, joining it:
///
/// ```text
/// ── 2 ──┬── 1 ──
///    3 ──┘
/// ```
fn siding() -> Signalling {
    let ends = [(1, End::Start), (2, End::Finish), (3, End::Finish)];
    let ends = ends.map(|(id, end)| (Guid([id, 0]), end));
    let graph = TrackGraph::new(&Network {
        ribbons: vec![ribbon(1), ribbon(2), ribbon(3)],
        nodes: vec![Node {
            connections: ends
                .map(|(ribbon, end)| Connection { ribbon, end })
                .to_vec(),
            junction: Some((0, 0)),
        }],
        junctions: vec![Junction {
            kind: "cTurnoutPattern".into(),
            state: "straightOnState".into(),
            manual: false,
            transition_time: 0.0,
            entities: vec![],
        }],
    });
    let junctions = vec![ends.to_vec()];
    let mut signals = Signalling::new(graph, junctions, ScenarioState::new().into_ref(), |p| {
        (p == "Signal.lua").then(|| SCRIPT.as_bytes().to_vec())
    });
    // The siding's starter with its link past the points, and the next signal on the line.
    signals.load(vec![
        signal(&[place(3, 900.0), place(1, 50.0)]),
        signal(&[place(1, 500.0)]),
    ]);
    signals.start(&[]);
    signals
}

/// The link the starter is connected to, and what a message sent on from it comes to.
fn leads_to(signals: &mut Signalling) -> [String; 3] {
    let code = "link = Call('GetConnectedLink', '10', 1, 0)
        found, ended = Call('SendSignalMessage', -1, '', 1, 1, 0)";
    tell(signals, 0, code);
    ["link", "found", "ended"].map(|name| signals.global(0, name).to_display())
}

#[test]
fn the_track_ends_at_points_set_against_a_signal_from_behind() {
    let mut signals = siding();
    assert_eq!(leads_to(&mut signals), ["-1", "0", "1"]);
    signals.set_points(0, 1, 2.0);
    // On the move they lead nowhere yet.
    assert_eq!(leads_to(&mut signals), ["-1", "0", "1"]);
    signals.frame(2.1);
    assert_eq!(leads_to(&mut signals), ["1", "1", "0"]);
    // Told at load and each time they arrive, whichever way they are set.
    signals.set_points(0, 0, 2.0);
    signals.frame(2.1);
    assert_eq!(leads_to(&mut signals), ["-1", "0", "1"]);
    let told = heard(&signals, 0);
    assert_eq!(told.matches("2/0/1/0").count(), 3, "{told}");
}

#[test]
fn a_train_waiting_behind_points_set_against_it_does_not_hold_the_line() {
    let mut signals = siding();
    let front = place(3, 950.0);
    let train = Train {
        front,
        length: 20.0,
        trail: &[],
        speed: 0.0,
        class: 0,
    };
    signals.occupy(1, &train);
    assert!(!heard(&signals, 1).contains("10/"));
}
