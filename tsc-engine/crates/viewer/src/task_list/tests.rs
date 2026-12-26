use super::flow::flow;
use super::*;
use crate::route_map::tasks::State;

const A: [f32; 4] = [1.0; 4];
const B: [f32; 4] = [0.5; 4];

fn wide(text: &str) -> f32 {
    text.chars().count() as f32
}

#[test]
fn text_of_several_colours_breaks_at_spaces() {
    let lines = flow(
        &[("Stop at ", A), ("Didcot Parkway", B), (", now", A)],
        15.0,
        wide,
    );
    let said: Vec<Vec<_>> = lines
        .iter()
        .map(|line| line.iter().map(|p| (p.left, p.text.as_str())).collect())
        .collect();
    // The comma stays with the word before it.
    assert_eq!(
        said,
        [
            vec![(0.0, "Stop"), (5.0, "at"), (8.0, "Didcot")],
            vec![(0.0, "Parkway"), (7.0, ","), (9.0, "now")],
        ]
    );
    assert_eq!(lines[1][0].colour, B);
    assert_eq!(lines[1][1].colour, A);
}

#[test]
fn a_word_too_wide_has_its_own_line() {
    let lines = flow(&[("a Llanfairpwll b", A)], 5.0, wide);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1][0].left, 0.0);
}

fn row(instruction: usize, state: State) -> Row {
    Row {
        text: String::new(),
        place: String::new(),
        sentence: String::new(),
        at: None,
        state,
        around: Default::default(),
        times: None,
        instruction,
        target: 0,
    }
}

/// A list of three rows of 50, of which 80 show, with a button beside it.
fn list() -> TaskList {
    let mut list = TaskList::with(Frontend::none(), Words::default());
    list.toggle();
    list.rows = vec![row(0, State::Success), row(4, State::Pending)];
    list.spans = vec![[0.0, 50.0], [50.0, 100.0], [100.0, 150.0]];
    list.list.fit(150.0, 80.0);
    list.offers = vec![Offer {
        action: Action::Points { behind: true },
        enabled: false,
    }];
    list.parts = vec![
        ([0.0, 0.0, 100.0, 200.0], Part::Panel),
        ([0.0, 100.0, 90.0, 80.0], Part::List),
        ([0.0, 100.0, 90.0, 50.0], Part::Row(1)),
        ([90.0, 100.0, 10.0, 80.0], Part::Bar),
        ([500.0, 0.0, 80.0, 80.0], Part::Offer(0)),
    ];
    list
}

#[test]
fn a_click_picks_a_row() {
    let mut list = list();
    list.point([10.0, 110.0]);
    assert_eq!(list.press(), Some(Reply::Pick((4, 0))));
    assert_eq!(list.selected, Some(1));
}

#[test]
fn only_what_is_offered_can_be_done() {
    let mut list = list();
    list.point([510.0, 10.0]);
    assert!(list.covers());
    assert_eq!(list.press(), None);
    list.offers[0].enabled = true;
    let action = Action::Points { behind: true };
    assert_eq!(list.press(), Some(Reply::Do(action)));
}

#[test]
fn the_drive_keeps_the_rest_of_the_screen() {
    let mut list = list();
    list.point([300.0, 100.0]);
    assert!(!list.covers());
    list.point([10.0, 10.0]);
    assert!(list.covers());
    list.toggle();
    assert!(!list.covers());
}

#[test]
fn the_list_scrolls_by_rows_and_by_its_bar() {
    let mut list = list();
    list.point([10.0, 110.0]);
    list.wheel(-1.0);
    assert_eq!(list.list.at, 50.0);
    // No further than its end.
    list.wheel(-1.0);
    assert_eq!(list.list.at, 70.0);
    list.wheel(1.0);
    assert_eq!(list.list.at, 50.0);
    list.point([95.0, 101.0]);
    assert_eq!(list.press(), None);
    assert_eq!(list.list.at, 0.0);
    // Held, it follows the pointer anywhere.
    list.point([400.0, 900.0]);
    assert_eq!(list.list.at, 70.0);
    list.release();
    list.point([95.0, 101.0]);
    assert_eq!(list.list.at, 70.0);
}
