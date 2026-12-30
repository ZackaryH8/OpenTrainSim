//! What the route map is given of the route and the drive, and what it does to them.

use super::*;
use crate::route_map::{self, Live, RouteMap};

/// The map of a route that names none: provider, product and path.
const STOCK: [&str; 3] = ["Kuju", "RailSimulatorCore", "System/Map/map.xml"];

impl RouteView {
    /// The map of this route, closed. `None` if the game's files for it cannot be read.
    pub fn load_map(&self, overlay: &mut Overlay, renderer: &Renderer) -> Option<RouteMap> {
        let own = self.source.route.properties.map.as_ref();
        let own = own.map(|id| [&id.provider, &id.product, &id.path].map(String::as_str));
        let look = own
            .into_iter()
            .chain([STOCK])
            .find_map(|[provider, product, path]| {
                let bytes = self.library.read_blueprint(provider, product, path)?;
                let look = bytes
                    .map_err(Box::<dyn std::error::Error>::from)
                    .and_then(|bytes| Ok(world::MapBlueprint::read(&bytes)?));
                look.inspect_err(|error| eprintln!("{path}: {error}")).ok()
            });
        if look.is_none() {
            eprintln!("there is no blueprint for the route map");
        }
        let game = self.game_folder();
        Some(RouteMap::new(look?, &self.library, game, overlay, renderer))
    }

    /// The route and the drive as the map shows them. `None` without a train.
    pub fn on_map(&self) -> Option<Live<'_>> {
        let train = self.train.as_ref()?;
        let vehicles = |stock: &Stock| -> Vec<_> { stock.cars.iter().map(vehicle).collect() };
        let scenario = self.scenario.as_ref();
        // Only the scenario's own train has its service.
        let driver = scenario
            .filter(|_| self.task.is_some())
            .and_then(|scenario| scenario.player.as_ref()?.driver.as_ref());
        Some(Live {
            chart: &train.chart,
            graph: &train.graph,
            signals: train.signals.as_ref(),
            vehicles: vehicles(&train.stock),
            others: train.others.iter().flat_map(vehicles).collect(),
            driver: train.driver,
            front: train.stock.follower,
            service: driver.map_or_else(String::new, |driver| driver.service.any().to_owned()),
            free_roam: scenario.is_some_and(|scenario| scenario.free_roam),
            timetable: self.task.as_ref().map(|task| &task.timetable),
            // The driven train's own, then those the dispatcher has for the others.
            turns: world::turns(train.guide.ahead())
                .into_iter()
                .chain(train.traffic.dispatcher.turns())
                .filter_map(|leg| {
                    let (ribbon, end) = leg.left();
                    train.chart.end_at(ribbon, end)
                })
                .collect(),
        })
    }

    /// Moves points on to their next state, as a click on the map does.
    pub fn switch_points(&mut self, junction: usize) {
        let Some(train) = &mut self.train else {
            return;
        };
        if let Some(state) = train.graph.throw(junction) {
            if let Some(signals) = &mut train.signals {
                signals.set_points(junction, state);
            }
            train.line = None;
        }
    }
}

fn vehicle(car: &TrainCar) -> route_map::Vehicle {
    let (at, heading) = car.place.map_or(([0.0; 2], Vec3::Z), |place| {
        let at = [place.position.x, place.position.z];
        (at, place.axes.z_axis)
    });
    let heading = glam::Vec2::new(heading.x, heading.z).normalize_or(glam::Vec2::Y);
    route_map::Vehicle {
        at,
        heading: heading.into(),
        length: car.length,
        engine: car.engine,
    }
}
