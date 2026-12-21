//! Loads every route and scenario in a folder and reports what fails or does not fit together.
//!
//! `cargo run -rp world --example check -- <RailWorks>/Content/Routes`

use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use world::{Curve, CurveShape, Error, Guid, Layer, PropertyKind, Route, Scenario};

#[derive(Default)]
struct Report {
    counts: BTreeMap<String, u64>,
    errors: Vec<String>,
}

impl Report {
    fn count(&mut self, what: impl Into<String>, by: usize) {
        *self.counts.entry(what.into()).or_default() += by as u64;
    }

    fn check<T>(&mut self, result: Result<T, Error>) -> Option<T> {
        result.map_err(|error| self.error(error)).ok()
    }

    fn error(&mut self, error: impl Display) {
        self.errors.push(error.to_string());
    }

    fn merge(&mut self, other: Self) {
        for (what, count) in other.counts {
            *self.counts.entry(what).or_default() += count;
        }
        self.errors.extend(other.errors);
    }
}

fn main() {
    let routes = PathBuf::from(std::env::args_os().nth(1).expect("usage: check ROUTES"));
    let mut folders: Vec<_> = std::fs::read_dir(routes)
        .expect("cannot read the folder")
        .map(|entry| entry.expect("cannot read the folder").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    for folder in folders {
        println!("{}", folder.display());
        let report = check_route(&folder);
        for (what, count) in &report.counts {
            println!("  {count:>9} {what}");
        }
        println!("  {:>9} errors", report.errors.len());
        for error in report.errors.iter().take(10) {
            println!("    {error}");
        }
    }
}

/// Runs a job for each item on a few threads.
fn each<T: Sync>(items: &[T], report: &mut Report, job: impl Fn(&T, &mut Report) + Sync) {
    let next = AtomicUsize::new(0);
    let total = Mutex::new(std::mem::take(report));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let mut own = Report::default();
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    job(item, &mut own);
                }
                total.lock().unwrap().merge(own);
            });
        }
    });
    *report = total.into_inner().unwrap();
}

fn check_route(folder: &Path) -> Report {
    let mut report = Report::default();
    let mut lengths = HashMap::new();
    let mut scenarios = Vec::new();
    match Route::open(folder) {
        Ok(route) => {
            println!("  {}", route.properties.name.any());
            lengths = check_tiles(&route, &mut report);
            scenarios = report.check(route.scenarios()).unwrap_or_default();
        }
        // Only its scenarios are loose.
        Err(_) => {
            for entry in std::fs::read_dir(folder.join("Scenarios"))
                .into_iter()
                .flatten()
            {
                scenarios.push(entry.expect("cannot read the folder").path());
            }
        }
    }
    each(&scenarios, &mut report, |path, report| {
        if let Some(scenario) = report.check(Scenario::open(path)) {
            check_scenario(&scenario, &lengths, report);
        }
    });
    report
}

fn check_tiles(route: &Route, report: &mut Report) -> HashMap<Guid, f32> {
    let track = report.check(route.track()).unwrap_or_default();
    report.count("track ribbons", track.ribbons.len());
    report.count("track nodes", track.nodes.len());
    report.count("junctions", track.junctions.len());
    let lengths: HashMap<_, _> = track.ribbons.iter().map(|r| (r.id, r.length)).collect();
    for ribbon in &track.ribbons {
        for property in &ribbon.properties {
            if let PropertyKind::Other(class) = &property.kind {
                report.count(format!("not understood: {class}"), 1);
            }
            if property.to > ribbon.length + 0.1 || property.from < -0.1 {
                report.count("properties outside their ribbon", 1);
            }
        }
    }
    for connection in track.nodes.iter().flat_map(|node| &node.connections) {
        if !lengths.contains_key(&connection.ribbon) {
            report.count("connections to no ribbon", 1);
        }
    }

    for layer in Layer::ALL {
        let tiles = report.check(route.tiles(layer)).unwrap_or_default();
        report.count(format!("{layer:?} tiles"), tiles.len());
        each(&tiles, report, |&tile, report| match layer {
            Layer::Terrain => {
                report.check(route.terrain(tile));
            }
            Layer::GroundMix => {
                report.check(route.ground_mix(tile));
            }
            Layer::Scenery => {
                let objects = report.check(route.scenery(tile)).unwrap_or_default();
                report.count("scenery objects", objects.len());
                for object in &objects {
                    match object.placement {
                        Some(place) if place.position.tile != tile => {
                            report.count("scenery objects in another tile's file", 1);
                        }
                        Some(_) => {}
                        None => report.count("scenery objects without a place", 1),
                    }
                }
            }
            Layer::Track => {
                let ribbons = report.check(route.track_curves(tile)).unwrap_or_default();
                report.count("track ribbons with curves", ribbons.len());
                for (id, curves) in &ribbons {
                    check_curves(curves, lengths.get(id).copied(), report);
                }
            }
            Layer::Roads | Layer::Lofts => {
                let network = if layer == Layer::Roads {
                    route.roads(tile)
                } else {
                    route.lofts(tile)
                };
                let network = report.check(network).unwrap_or_default();
                report.count(format!("{layer:?} ribbons"), network.ribbons.len());
                for ribbon in &network.ribbons {
                    check_curves(&ribbon.curves, Some(ribbon.length), report);
                }
            }
        });
    }
    lengths
}

fn check_curves(curves: &[Curve], length: Option<f32>, report: &mut Report) {
    match length {
        None => report.count("curves of no ribbon", 1),
        Some(length) => {
            let sum: f32 = curves.iter().map(|curve| curve.length).sum();
            if (sum - length).abs() > 0.1 + length * 1e-4 {
                report.count("ribbons whose curves have another length", 1);
            }
        }
    }
    for pair in curves.windows(2) {
        let ([x, z], [next_x, next_z]) =
            (pair[0].at(pair[0].length).position, pair[1].start.metres());
        let kind = match pair[0].shape {
            CurveShape::Straight => "a straight",
            CurveShape::Arc { .. } => "an arc",
            CurveShape::Easement { .. } => "an easement",
            CurveShape::Catenary { .. } => "a wire",
        };
        report.count(format!("joints after {kind}"), 1);
        if (x - next_x).hypot(z - next_z) > 0.05 {
            report.count(format!("joints after {kind} with a gap"), 1);
        }
    }
}

fn check_scenario(scenario: &Scenario, lengths: &HashMap<Guid, f32>, report: &mut Report) {
    report.count("scenarios", 1);
    report.count("consists", scenario.consists.len());
    report.count("junction saves", scenario.junctions.len());
    report.count("added properties", scenario.network.added.len());
    report.count(
        "ribbons with replaced values",
        scenario.network.replaced.len(),
    );
    for consist in &scenario.consists {
        report.count("vehicles", consist.vehicles.len());
        if let Some(driver) = &consist.driver {
            report.count("drivers", 1);
            report.count("instructions", driver.instructions.len());
        }
        if consist
            .driver_vehicle
            .is_some_and(|index| index >= consist.vehicles.len())
        {
            report.count("drivers in no vehicle", 1);
        }
        for follower in consist.vehicles.iter().flat_map(|v| &v.followers) {
            if lengths.is_empty() {
                continue;
            }
            match lengths.get(&follower.ribbon) {
                Some(length) if (-0.1..=length + 0.1).contains(&follower.at) => {
                    report.count("followers on the track", 1);
                }
                Some(_) => report.count("followers past their ribbon's end", 1),
                None if follower.ribbon.is_null() => report.count("followers without a ribbon", 1),
                None => report.count("followers on an unknown ribbon", 1),
            }
        }
    }
    for tile in report.check(scenario.scenery_tiles()).unwrap_or_default() {
        let objects = report.check(scenario.scenery(tile)).unwrap_or_default();
        report.count("scenario objects", objects.len());
    }
}
