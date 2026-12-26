//! The route and scenario lists of the Build screen. The editors behind it do not exist here, so
//! nothing can be made, changed or deleted.

use ruffle_core::external::Value;

use super::data::RouteEntry;
use super::values::{list, number, object, text};
use super::{Game, pictures};

impl Game {
    /// Answers a call of the Build screen; `None` for any other.
    pub(super) fn build(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let first = text(args.first());
        Some(match name {
            "GetRoutes" => routes(self.routes.iter()),
            "SearchRoutesByScenarioNames" => {
                let wanted = first.to_lowercase();
                routes(self.routes.iter().filter(|route| {
                    let mut scenarios = route.scenarios.iter();
                    scenarios.any(|s| s.name.to_lowercase().contains(&wanted))
                }))
            }
            "GetRouteBuildDetails" => self.route(first).map_or(Value::Null, |route| {
                object([
                    ("author", "".into()),
                    ("filepath", route.folder.display().to_string().into()),
                    ("image", pictures::route(&route.folder).into()),
                    ("lat", number(0)),
                    ("long", number(0)),
                ])
            }),
            "GetAllScenariosByRoute" => list(
                self.route(first)
                    .into_iter()
                    .flat_map(|route| &route.scenarios)
                    .map(|scenario| Value::from(scenario.id.clone())),
            ),
            "GetScenarioBuildDetails" => self
                .routes
                .iter()
                .find_map(|route| {
                    let found = route.scenarios.iter().find(|s| s.id == first)?;
                    let folder = route.folder.join("Scenarios").join(&found.folder);
                    Some(object([
                        ("name", found.name.clone().into()),
                        ("id", found.id.clone().into()),
                        ("author", "".into()),
                        ("filepath", folder.display().to_string().into()),
                        ("type", number(usize::from(found.class))),
                    ]))
                })
                .unwrap_or(Value::Null),
            "CanDeleteScenario" | "IsScenarioWorkshopAllowed" => false.into(),
            "GetRouteBlueprintTemplates" | "GetRouteGPSMarkers" => list([]),
            _ => return None,
        })
    }

    fn route(&self, id: &str) -> Option<&RouteEntry> {
        self.routes.iter().find(|route| route.id == id)
    }
}

fn routes<'a>(found: impl Iterator<Item = &'a RouteEntry>) -> Value {
    list(found.map(|route| {
        object([
            ("Name", route.name.clone().into()),
            ("ID", route.id.clone().into()),
        ])
    }))
}
