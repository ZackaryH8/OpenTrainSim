//! The setup screen's steppers, tabs and lists, on hand-made items.

use super::super::catalog::Kind;
use super::*;

#[test]
fn time_steps_through_the_scenarios_own() {
    let mut setup = Setup::new();
    setup.change_time(1);
    assert_eq!(setup.time, Some(0));
    setup.change_time(-1);
    assert_eq!(setup.time, None);
    setup.change_time(-1);
    assert_eq!(setup.time, Some(23 * 60 + 30));
}

#[test]
fn season_steps_through_the_scenarios_own() {
    let mut setup = Setup::new();
    setup.change_season(-1);
    assert_eq!(setup.season, Some(3));
    setup.change_season(1);
    assert_eq!(setup.season, None);
}

#[test]
fn train_filters_step_through_all_and_each_value() {
    let mut setup = Setup::new();
    setup.change_filter(0, 1);
    assert_eq!(setup.filters, [Some(0), None, None]);
    setup.change_filter(0, 1);
    setup.change_filter(0, 1);
    assert_eq!(setup.filters[0], None);
    setup.change_filter(2, -1);
    assert_eq!(setup.filters, [None, None, Some(2)]);
}

#[test]
fn scenario_sort_wraps_round() {
    let mut setup = Setup::new();
    setup.change_sort(-1);
    assert_eq!(setup.sort, SortBy::Time);
    setup.change_sort(1);
    assert_eq!(setup.sort, SortBy::Name);
}

#[test]
fn tabs_take_scenarios_by_class() {
    assert_eq!(Kind::from_class("eCareerScenarioClass"), Kind::Career);
    assert_eq!(Kind::from_class("eFreeRoamScenarioClass"), Kind::FreeRoam);
    assert_eq!(Kind::from_class("eTemplateScenarioClass"), Kind::QuickDrive);
    assert_eq!(Kind::from_class("eStandardScenarioClass"), Kind::Standard);
    assert_eq!(Kind::from_class("eTimetableScenarioClass"), Kind::Standard);
    for class in ["eTutorialScenarioClass", "eRelayScenarioClass", ""] {
        assert_eq!(Kind::from_class(class), Kind::Hidden);
    }
}

#[test]
fn writes_a_clock_and_a_duration() {
    assert_eq!(clock(0), "00:00");
    assert_eq!(clock(86_400 + 3_660), "01:01");
    assert_eq!(duration(0), "");
    assert_eq!(duration(45), "45 min");
    assert_eq!(duration(65), "1 h 05 min");
}
