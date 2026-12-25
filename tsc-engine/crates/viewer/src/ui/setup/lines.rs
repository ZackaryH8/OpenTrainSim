//! The lines of each column, from what the catalog has read and what is searched for.

use super::super::catalog::{Catalog, ScenarioItem};
use super::{ROUTES, STARTS, Setup, SortBy, clock, duration, own_train};

/// A line of a column.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Heading(String),
    /// A loco group; clicking opens or closes it. `id` is its first train.
    Group {
        id: usize,
        name: String,
        count: usize,
        open: bool,
    },
    /// Something to pick by its number.
    Item {
        id: usize,
        name: String,
        note: String,
        /// A second, dimmer line under the name; empty for none.
        detail: String,
        dim: bool,
        /// Shown inside a group.
        indent: bool,
    },
}

impl Setup {
    /// The lines of a column that match its search; `None` while being read.
    pub(super) fn lines(&self, column: usize, catalog: &Catalog) -> Option<Vec<Line>> {
        let wanted = self.columns[column].search.to_lowercase();
        let matches = |text: &str| text.to_lowercase().contains(&wanted);
        let mut lines = Vec::new();
        match column {
            ROUTES => {
                for (id, route) in catalog.routes.as_ref()?.iter().enumerate() {
                    if matches(&route.name) {
                        let none = self
                            .on_tab(catalog, &route.folder)
                            .is_some_and(|found| found.is_empty());
                        lines.push(Line::Item {
                            id,
                            name: route.name.clone(),
                            note: String::new(),
                            detail: String::new(),
                            dim: !route.scenarios || none,
                            indent: false,
                        });
                    }
                }
            }
            STARTS => {
                let routes = catalog.routes.as_ref()?;
                let route = routes.get(self.columns[ROUTES].picked?)?;
                let scenarios = self.on_tab(catalog, &route.folder)?;
                // Ids count the starts in the catalog's order, whatever the order shown.
                let mut base = 0;
                let mut numbered: Vec<(usize, &ScenarioItem)> = scenarios
                    .into_iter()
                    .map(|scenario| {
                        let first = base;
                        base += scenario.starts();
                        (first, scenario)
                    })
                    .collect();
                self.sort_scenarios(&mut numbered);
                for (first, scenario) in numbered {
                    self.scenario_lines(&mut lines, first, scenario, &matches);
                }
            }
            _ => {
                let trains = catalog.trains.as_ref()?;
                let order = self.train_order(catalog)?;
                let mut at = 0;
                while at < order.len() {
                    let group = trains[order[at]].group.to_lowercase();
                    let end = order[at..]
                        .iter()
                        .position(|&id| trains[id].group.to_lowercase() != group)
                        .map_or(order.len(), |n| at + n);
                    let whole = matches(&trains[order[at]].group);
                    let members: Vec<usize> = order[at..end]
                        .iter()
                        .copied()
                        .filter(|&id| whole || matches(&trains[id].name))
                        .collect();
                    at = end;
                    let Some(&first) = members.first() else {
                        continue;
                    };
                    let open =
                        !wanted.is_empty() || self.open_group.as_deref() == Some(group.as_str());
                    lines.push(Line::Group {
                        id: first,
                        name: trains[first].group.clone(),
                        count: members.len(),
                        open,
                    });
                    if open {
                        for id in members {
                            lines.push(Line::Item {
                                id,
                                name: trains[id].name.clone(),
                                note: trains[id].engine_type.clone(),
                                detail: String::new(),
                                dim: false,
                                indent: true,
                            });
                        }
                    }
                }
            }
        }
        Some(lines)
    }

    fn sort_scenarios(&self, scenarios: &mut [(usize, &ScenarioItem)]) {
        let name = |s: &ScenarioItem| s.name.to_lowercase();
        match self.sort {
            SortBy::Name => scenarios.sort_by_key(|(_, s)| name(s)),
            SortBy::Train => {
                scenarios.sort_by_key(|(_, s)| (s.engine_name.to_lowercase(), name(s)))
            }
            SortBy::Duration => scenarios.sort_by_key(|(_, s)| (s.minutes, name(s))),
            SortBy::Time => scenarios.sort_by_key(|(_, s)| (s.start_time as u32, name(s))),
        }
        if self.scenarios_descending {
            scenarios.reverse();
        }
    }

    /// One line for a scenario that only has its own train; otherwise a heading and a line
    /// for each way to start it.
    fn scenario_lines(
        &self,
        lines: &mut Vec<Line>,
        first: usize,
        scenario: &ScenarioItem,
        matches: &impl Fn(&str) -> bool,
    ) {
        let whole = matches(&scenario.name) || matches(&scenario.engine_name);
        let time = clock(scenario.start_time as u32);
        let about = [scenario.engine_name.clone(), duration(scenario.minutes)]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        if scenario.spawns.is_empty() {
            if whole {
                lines.push(Line::Item {
                    id: first,
                    name: scenario.name.clone(),
                    note: time,
                    detail: about,
                    dim: false,
                    indent: false,
                });
            }
            return;
        }
        let own = scenario.player.is_some().then(|| own_train(scenario));
        let names = own
            .into_iter()
            .chain(scenario.spawns.iter().map(|spawn| spawn.name.clone()));
        let mut headed = false;
        for (offset, name) in names.enumerate() {
            if whole || matches(&name) {
                if !headed {
                    lines.push(Line::Heading(scenario.name.clone()));
                    headed = true;
                }
                lines.push(Line::Item {
                    id: first + offset,
                    name,
                    note: time.clone(),
                    detail: String::new(),
                    dim: false,
                    indent: true,
                });
            }
        }
    }
}
