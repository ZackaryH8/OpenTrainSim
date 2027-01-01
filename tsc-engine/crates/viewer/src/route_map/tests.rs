//! What the mouse does on the map.

use world::{MapSize, MapSprite, Network};

use super::*;
use chart::Points;

const SIZE: (u32, u32) = (1024, 768);
/// A place of the screen that only the map is on.
const FREE: [f64; 2] = [512.0, 384.0];

fn chart() -> Chart {
    let mut chart = Chart::default();
    chart.points = vec![
        Points {
            junction: 0,
            at: [100.0, 200.0],
            manual: false,
            ways: Vec::new(),
        },
        Points {
            junction: 7,
            at: [100.0, 200.0],
            manual: true,
            ways: Vec::new(),
        },
    ];
    chart
}

fn live<'a>(chart: &'a Chart, graph: &'a TrackGraph) -> Live<'a> {
    Live {
        chart,
        graph,
        signals: None,
        vehicles: vec![Vehicle {
            at: [100.0, 200.0],
            heading: [0.0, 1.0],
            length: 20.0,
            engine: true,
        }],
        others: Vec::new(),
        driver: 0,
        front: TrackFollower {
            ribbon: Guid([1, 0]),
            at: 0.0,
            forward: true,
        },
        service: String::new(),
        free_roam: false,
        career: false,
        timetable: None,
        turns: Vec::new(),
    }
}

fn map() -> RouteMap {
    let look = MapBlueprint {
        junction: MapSprite {
            size: MapSize {
                largest: 16.0,
                smallest: 4.0,
                large_until: 500.0,
                small_from: 4000.0,
            },
            fade: [30_000.0, 40_000.0],
            texture: Some("dot".into()),
            ..MapSprite::default()
        },
        ..MapBlueprint::default()
    };
    RouteMap {
        look,
        words: Words::default(),
        art: Art::none(),
        view: MapView::new(),
        open: false,
        seen: false,
        rows: Vec::new(),
        selected: None,
        list_focused: false,
        scroll: Scroll::default(),
        follow: false,
        drag: Drag::default(),
        pointer: FREE,
        held: None,
        repeat: 0.0,
        label: None,
        clock: 0.0,
    }
}

/// Runs `check` on a map that has opened, with what it shows.
fn opened(check: impl FnOnce(&mut RouteMap, &mut Live)) {
    let chart = chart();
    let graph = TrackGraph::new(&Network::default());
    let mut live = live(&chart, &graph);
    let mut map = map();
    map.open(&live, SIZE);
    map.view.jump([100.0, 200.0], 1.0);
    check(&mut map, &mut live);
}

fn click(map: &mut RouteMap, live: &Live, button: Click, control: bool) -> Option<Reply> {
    map.press(button, SIZE, live);
    map.release(button, control, SIZE, live)
}

#[test]
fn it_opens_at_the_origin_and_then_where_it_was() {
    opened(|map, live| {
        map.seen = false;
        map.open(live, SIZE);
        // There is no task.
        assert_eq!(map.view.centre(), [0.0; 2]);
        assert_eq!(map.view.width(), 10.0);
        map.view.jump([5.0, 6.0], 3.0);
        map.close();
        map.open(live, SIZE);
        assert_eq!((map.view.centre(), map.view.width()), ([5.0, 6.0], 3.0));
    });
}

#[test]
fn a_click_switches_points_worked_by_hand() {
    opened(|map, live| {
        assert_eq!(map.pointer(false, SIZE, live), Pointer::Lever);
        assert_eq!(click(map, live, Click::Left, false), Some(Reply::Switch(7)));
        // In free roam any will do, and the first is taken.
        live.free_roam = true;
        assert_eq!(click(map, live, Click::Left, false), Some(Reply::Switch(0)));
        map.point([600.0, 500.0], SIZE);
        assert_eq!(click(map, live, Click::Left, false), None);
        assert_eq!(map.pointer(false, SIZE, live), Pointer::Arrow);
        assert_eq!(map.pointer(true, SIZE, live), Pointer::Cross);
    });
}

#[test]
fn control_flies_to_the_place_clicked() {
    opened(|map, live| {
        map.point([612.0, 384.0], SIZE);
        let place = map.view.place(map.pointer);
        assert_eq!(click(map, live, Click::Left, true), None);
        map.update(5.0, live, SIZE);
        assert_eq!(map.view.centre(), place);
    });
}

#[test]
fn a_drag_is_not_a_click_and_the_map_runs_on() {
    opened(|map, live| {
        for button in [Click::Left, Click::Right] {
            map.view.jump([100.0, 200.0], 1.0);
            map.point(FREE, SIZE);
            map.press(button, SIZE, live);
            for step in 1..=10 {
                map.point([FREE[0] + f64::from(step) * 10.0, FREE[1]], SIZE);
            }
            assert_eq!(map.release(button, false, SIZE, live), None);
            let speed = map.drag.speed[0];
            assert!(speed > 9.0 && speed < 10.0);
            // 20 pixels a second go each fifth of one: it stops in a tenth.
            map.update(0.05, live, SIZE);
            assert!((map.drag.speed[0] - (speed - 5.0)).abs() < 1e-6);
            map.update(0.05, live, SIZE);
            assert_eq!(map.drag.speed, [0.0; 2]);
            // The place under the pointer went with it, to the right.
            map.update(2.0, live, SIZE);
            assert!(map.view.centre()[0] < 0.0);
        }
    });
}

#[test]
fn the_map_goes_on_the_same_way_at_any_frame_rate() {
    // One second after the release, at `frames` frames of `seconds` each.
    let run = |frames: usize, seconds: f64| {
        let mut centre = [0.0; 2];
        opened(|map, live| {
            map.point(FREE, SIZE);
            map.press(Click::Left, SIZE, live);
            for step in 1..=10 {
                map.point([FREE[0] + f64::from(step) * 10.0, FREE[1]], SIZE);
            }
            assert_eq!(map.release(Click::Left, false, SIZE, live), None);
            for _ in 0..frames {
                map.update(seconds, live, SIZE);
            }
            centre = map.view.centre();
        });
        centre
    };
    let sixty = run(60, 1.0 / 60.0);
    for (frames, seconds) in [(30, 1.0 / 30.0), (50, 1.0 / 50.0), (144, 1.0 / 144.0)] {
        let other = run(frames, seconds);
        assert!((other[0] - sixty[0]).abs() < 1e-3 && (other[1] - sixty[1]).abs() < 1e-3);
    }
}

#[test]
fn a_right_click_and_the_back_button_close_it() {
    opened(|map, live| {
        assert_eq!(click(map, live, Click::Right, false), Some(Reply::Close));
        map.point([60.0, 700.0], SIZE);
        assert_eq!(click(map, live, Click::Left, false), Some(Reply::Close));
        // Let go beside the button.
        map.press(Click::Left, SIZE, live);
        map.point(FREE, SIZE);
        assert_eq!(map.release(Click::Left, false, SIZE, live), None);
    });
}

#[test]
fn following_ends_with_a_drag() {
    opened(|map, live| {
        map.point([600.0, 700.0], SIZE);
        click(map, live, Click::Left, false);
        assert!(map.follow);
        live.vehicles[0].at = [900.0, 900.0];
        map.update(5.0, live, SIZE);
        map.update(5.0, live, SIZE);
        let [x, z] = map.view.centre();
        assert!((x - 900.0).abs() < 0.01 && (z - 900.0).abs() < 0.01);
        assert_eq!(map.view.width(), TRAIN_WIDTH);
        map.point(FREE, SIZE);
        map.press(Click::Left, SIZE, live);
        map.point([FREE[0] + 5.0, FREE[1]], SIZE);
        assert!(!map.follow);
    });
}

#[test]
fn the_wheel_and_the_zoom_bar_change_the_width() {
    opened(|map, live| {
        map.wheel(120.0);
        map.update(5.0, live, SIZE);
        assert!((map.view.width() - 0.8).abs() < 1e-6);
        map.wheel(-120.0);
        map.update(5.0, live, SIZE);
        assert!((map.view.width() - 1.0).abs() < 1e-6);
        let layout = Layout::new(SIZE, &[], 18.0);
        let [x, y, w, _] = layout.zoom_bar();
        // At the bottom of what the thumb goes along.
        map.point([f64::from(x + w / 2.0), f64::from(y + 145.0)], SIZE);
        map.press(Click::Left, SIZE, live);
        map.update(5.0, live, SIZE);
        assert!((map.view.width() - 100.0).abs() < 1e-3);
    });
}

#[test]
fn arrows_step_while_they_are_held() {
    opened(|map, live| {
        let layout = Layout::new(SIZE, &[], 18.0);
        let [x, y, ..] = layout.zoom_bar();
        map.point([f64::from(x + 5.0), f64::from(y + 5.0)], SIZE);
        let before = map.zoom_percent();
        map.press(Click::Left, SIZE, live);
        // The steps are from where the bar is, so the map has to get there.
        map.update(0.3, live, SIZE);
        assert_eq!(map.zoom_percent(), before - 1.0);
        map.update(0.1, live, SIZE);
        map.update(0.2, live, SIZE);
        assert_eq!(map.zoom_percent(), before - 2.0);
        map.release(Click::Left, false, SIZE, live);
        map.update(1.0, live, SIZE);
        assert_eq!(map.zoom_percent(), before - 2.0);
    });
}

#[test]
fn the_way_goes_on_from_both_ends_of_the_train() {
    let ribbon = |id| world::Ribbon {
        id: Guid([id, 0]),
        length: 2000.0,
        heights: Vec::new(),
        properties: Vec::new(),
        curves: Vec::new(),
        superelevated: false,
        one_way: None,
        edits: 0,
    };
    let node = |a: (u64, End), b: (u64, End)| world::Node {
        connections: [a, b]
            .map(|(id, end)| world::Connection {
                ribbon: Guid([id, 0]),
                end,
            })
            .into(),
        junction: None,
    };
    let network = Network {
        ribbons: (1..=5).map(ribbon).collect(),
        nodes: vec![
            node((1, End::Finish), (2, End::Start)),
            node((2, End::Finish), (3, End::Finish)),
            node((3, End::Start), (4, End::Start)),
            node((1, End::Start), (5, End::Start)),
        ],
        ..Network::default()
    };
    let (chart, graph) = (Chart::default(), TrackGraph::new(&network));
    let way = live(&chart, &graph).way(3000.0);
    // Two of 2000 m ahead make up the 3000, then what there is behind.
    assert_eq!(way, [1, 2, 3, 5].map(|id| Guid([id, 0])));
}

#[test]
fn career_scenarios_show_no_signals() {
    let object = Guid([1, 0]);
    let setups = signalling::Setups {
        signals: vec![signalling::Setup {
            guid: object,
            stopping: true,
            ..Default::default()
        }],
        junctions: Vec::new(),
        sounds: Vec::new(),
    };
    let chart = chart();
    let graph = TrackGraph::new(&Network::default());
    let library = std::sync::Arc::new(Library::new("no such folder"));
    let signals = Signals::start(setups, graph.clone(), Vec::new(), &library, None, &[], true);
    let mut live = live(&chart, &graph);
    live.signals = Some(&signals);
    assert!(live.signal(object).is_some());
    live.career = true;
    assert!(live.signal(object).is_none());
}
