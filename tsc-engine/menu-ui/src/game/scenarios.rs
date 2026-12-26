//! The Career, Standard and Free Roam lists of the drive screen.

use ruffle_core::external::Value;

use super::data::{Listed, RouteEntry};
use super::memory::SCENARIO;
use super::profile::Outcome;
use super::values::{integer, list, number, object, text};
use super::{Action, Game, pictures};

impl Game {
    /// Answers a call about scenarios; `None` for any other.
    pub(super) fn scenarios(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let first = text(args.first());
        Some(match name {
            // Route, loco blueprint, provider, product, class and add-on.
            "QueryScenarios" => {
                let class = integer(args.get(4), -1);
                let loco = [1, 2, 3].map(|i| text(args.get(i)));
                self.ids(|route, scenario| {
                    (first.is_empty() || route.id == first)
                        && (class < 0 || i64::from(scenario.class) == class)
                        && (loco[0].is_empty() || drives(scenario, loco))
                })
            }
            // Text, which fields to search, and class.
            "SearchScenarios" => {
                let wanted = first.to_lowercase();
                let class = integer(args.get(2), -1);
                self.ids(|route, scenario| {
                    (class < 0 || i64::from(scenario.class) == class)
                        && (scenario.name.to_lowercase().contains(&wanted)
                            || route.name.to_lowercase().contains(&wanted))
                })
            }
            "SearchTutorialScenarios" => {
                let wanted = first.to_lowercase();
                self.ids(|_, scenario| {
                    !scenario.lesson.is_empty() && scenario.name.to_lowercase().contains(&wanted)
                })
            }
            // The engine's blueprint, product and provider, and the part of the Academy.
            "QueryTSAScenarios" => {
                let engine = [first, text(args.get(2)), text(args.get(1))];
                let lesson = text(args.get(3));
                self.ids(|_, scenario| {
                    !scenario.lesson.is_empty()
                        && (first.is_empty() || drives(scenario, engine))
                        && (lesson.is_empty() || scenario.lesson.eq_ignore_ascii_case(lesson))
                })
            }
            "GetTrainType" => {
                let found = self.scenario(first);
                number(found.map_or(0, |(_, scenario)| scenario.engine_class.into()))
            }
            "QueryScenarioClassEmpty" => {
                let class = integer(args.first(), -1);
                let mut all = self.routes.iter().flat_map(|route| &route.scenarios);
                (!all.any(|scenario| i64::from(scenario.class) == class)).into()
            }
            "GetScenarioDetails" => {
                self.scenario(first)
                    .map_or(Value::Null, |(route, scenario)| {
                        let outcome = self.profile.record.outcome(&scenario.folder);
                        details(route, scenario, outcome, self.favourite_place(first))
                    })
            }
            "GetAttachedScenarioAssets" => self.scenario_assets(first),
            "PlayScenario" | "PlayScenario2" => {
                let arguments = self.scenario(first).map(|(route, scenario)| {
                    vec![
                        route.folder.display().to_string(),
                        "--scenario".to_owned(),
                        scenario.folder.clone(),
                    ]
                });
                if let Some(arguments) = arguments {
                    self.action = Some(Action::Play(arguments));
                }
                Value::Undefined
            }
            "HasRanking" | "RankingReady" | "IsLeaderBoardPanelShown" | "CanResumeScenario" => {
                false.into()
            }
            "CanDriveScenario" => {
                let mut all = self.routes.iter().flat_map(|route| &route.scenarios);
                all.any(|s| s.id == first || s.folder.eq_ignore_ascii_case(first))
                    .into()
            }
            _ => return None,
        })
    }

    fn scenario(&self, id: &str) -> Option<(&RouteEntry, &Listed)> {
        self.routes.iter().find_map(|route| {
            let found = route.scenarios.iter().find(|scenario| scenario.id == id)?;
            Some((route, found))
        })
    }

    fn ids(&mut self, wanted: impl Fn(&RouteEntry, &Listed) -> bool) -> Value {
        let mut ids = Vec::new();
        for route in &self.routes {
            let found = route.scenarios.iter().filter(|s| wanted(route, s));
            ids.extend(found.map(|scenario| scenario.id.clone()));
        }
        let favourite = |id: &&String| self.memory.is_favourite(SCENARIO, id);
        self.listed = ids.iter().filter(favourite).cloned().collect();
        list(ids.into_iter().map(Value::from))
    }

    fn scenario_assets(&mut self, id: &str) -> Value {
        let Some((route, scenario)) = self.scenario(id) else {
            return Value::Null;
        };
        let locos = scenario.train.iter().map(|train| {
            let id = train.engine.clone().unwrap_or_default();
            let picture = pictures::vehicle(&self.library, &id).unwrap_or_default();
            object([
                ("locoThumb", picture.clone().into()),
                ("locoName", train.name.clone().into()),
                ("locoBPID", id.path.into()),
                ("locoProviderID", id.provider.into()),
                ("locoProductID", id.product.into()),
                ("locoGroupName", train.name.clone().into()),
                ("locoGroupThumb", picture.into()),
                ("locoFilterFlags", number(0)),
                ("locoXML", "".into()),
            ])
        });
        object([
            ("locos", list(locos)),
            (
                "route",
                object([
                    ("routeGUID", route.id.clone().into()),
                    ("routeName", route.name.clone().into()),
                    ("routeThumb", pictures::route(&route.folder).into()),
                    ("routeFilterFlags", number(0)),
                ]),
            ),
        ])
    }
}

/// Whether the player's engine is the one with blueprint `[path, provider, product]`.
fn drives(scenario: &Listed, [path, provider, product]: [&str; 3]) -> bool {
    let engine = scenario.train.as_ref().and_then(|t| t.engine.as_ref());
    engine.is_some_and(|id| {
        id.path.eq_ignore_ascii_case(path)
            && id.provider.eq_ignore_ascii_case(provider)
            && id.product.eq_ignore_ascii_case(product)
    })
}

fn details(route: &RouteEntry, scenario: &Listed, outcome: Outcome, favourite: usize) -> Value {
    object([
        ("routeName", route.name.clone().into()),
        ("routeID", route.id.clone().into()),
        ("routeGUID", route.id.clone().into()),
        ("scenarioName", scenario.name.clone().into()),
        ("scenarioID", scenario.id.clone().into()),
        ("description", scenario.description.clone().into()),
        ("duration", number(scenario.minutes.max(0) as usize)),
        ("difficulty", number(scenario.rating.max(0) as usize + 1)),
        ("workshopTag", scenario.lesson.clone().into()),
        ("flags", number(0)),
        ("dlcID", number(0)),
        ("hours", number(scenario.start_time as usize / 3600 % 24)),
        ("mins", number(scenario.start_time as usize / 60 % 60)),
        ("weather", number(usize::from(scenario.weather))),
        ("season", number(usize::from(scenario.season))),
        ("completion", number(outcome.code())),
        ("score", number(outcome.score as usize)),
        ("favouriteIndex", number(favourite)),
    ])
}
