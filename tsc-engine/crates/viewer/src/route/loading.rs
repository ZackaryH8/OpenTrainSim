//! Reads a route's track, rules and a vehicle's views and running gear from the library.

use super::*;

/// Moves the front of a train. Going back, it takes the way it came at points, even ones
/// set against it, as the cars behind do.
pub(super) fn move_front(
    front: &mut TrackFollower,
    graph: &TrackGraph,
    trail: &[Guid],
    distance: f32,
) -> f32 {
    let back = distance < 0.0;
    front.advance_preferring(graph, distance, |id| !back || trail.contains(&id))
}

/// The passenger and head out views of the vehicle whose blueprint is at `path`.
pub(super) fn read_views(library: &Library, path: &Path) -> Views {
    let Some(blueprint) = assets::read_file(path)
        .ok()
        .and_then(|bytes| VehicleBlueprint::read(&bytes).ok())
    else {
        return Views::default();
    };
    let file = |id: &Option<BlueprintId>| {
        let id = id.as_ref()?;
        library
            .read_blueprint(&id.provider, &id.product, &id.path)?
            .inspect_err(|error| eprintln!("{}: {error}", id.path))
            .ok()
    };
    let interior = library
        .find_model(&blueprint.passenger_interior)
        .map(|(path, _)| path);
    Views {
        // Without the inside of the vehicle there is nothing to sit in.
        passenger: file(&blueprint.passenger_camera)
            .filter(|_| interior.is_some())
            .and_then(|bytes| {
                CabCamera::read(&bytes)
                    .inspect_err(|error| eprintln!("the passenger camera: {error}"))
                    .ok()
            })
            .map(|camera| camera.shifted(blueprint.collision_centre_x)),
        interior,
        head_out: file(&blueprint.head_out_camera)
            .and_then(|bytes| HeadOutCamera::read(&bytes).ok()),
    }
}

/// The track rules the ribbons name. A blueprint that cannot be read is left out.
pub(super) fn read_rules(properties: &Properties, library: &Library) -> Rules {
    let mut rules = Rules::new();
    for property in properties.values().flatten() {
        let PropertyKind::TrackRule(Some(id)) = &property.kind else {
            continue;
        };
        if rules.contains_key(id) {
            continue;
        }
        let Some(Ok(bytes)) = library.read_blueprint(&id.provider, &id.product, &id.path) else {
            continue;
        };
        match TrackRules::read(&bytes) {
            Ok(read) => {
                rules.insert(id.clone(), read);
            }
            Err(error) => eprintln!("{}: {error}", id.path),
        }
    }
    rules
}

/// Banks the curves as the track rules the ribbons name say.
pub(super) fn bank(graph: &mut TrackGraph, network: &world::Network, library: &Library) {
    let mut read = HashMap::new();
    graph.bank(network, |id| {
        *read.entry(id.clone()).or_insert_with(|| {
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
            Some(TrackRules::read(&bytes.ok()?).ok()?.cant)
        })
    });
}

/// How a scenario sets the points, and the state of each in a saved game.
pub(super) type PointsSaved<'a> = (&'a [JunctionSave], &'a [u8]);

/// The track as the train needs it.
pub(super) fn read_track(
    route: &Route,
    library: &Arc<Library>,
    (saves, states): PointsSaved<'_>,
) -> Result<(
    TrackGraph,
    Shapes,
    Properties,
    Rules,
    TrackSounds,
    SignalSetups,
    Chart,
)> {
    let network = route.track()?;
    let mut graph = TrackGraph::new(&network);
    bank(&mut graph, &network, library);
    let sounds = TrackSounds::new(library, &network);
    let mut curves = HashMap::new();
    for tile in route.tiles(Layer::Track)? {
        curves.extend(route.track_curves(tile)?);
    }
    graph.apply_saves(&network, &curves, saves);
    for (junction, &state) in states.iter().enumerate() {
        graph.set_state(junction, state);
    }
    let mut signals = signalling::read_setups(&network, library, |_, _| None);
    let motors = network
        .junctions
        .iter()
        .map(|j| (j.manual, j.transition_time))
        .collect();
    let shapes: Shapes = network
        .ribbons
        .iter()
        .filter_map(|ribbon| {
            let curves = curves.remove(&ribbon.id)?;
            Some((ribbon.id, (curves, ribbon.heights.clone())))
        })
        .collect();
    let chart = Chart::new(&network, &shapes, library);
    let properties: Properties = network
        .ribbons
        .into_iter()
        .map(|ribbon| (ribbon.id, ribbon.properties))
        .collect();
    let rules = read_rules(&properties, library);
    let metric = route_metric(route);
    let links = signals.signals.iter_mut().flat_map(|s| &mut s.links);
    for link in links {
        let limit = link
            .place
            .and_then(|place| limit_at(&properties, &rules, &place, false));
        link.track_raw = limit;
        link.track_speed =
            limit.map(|limit| limit as f32 * if metric { 1.0 / 3.6 } else { 0.447_04 });
    }
    Ok((
        graph,
        shapes,
        properties,
        rules,
        sounds,
        (signals, motors),
        chart,
    ))
}

impl RunningGear {
    pub(super) fn read(library: &Library, blueprint: &Path) -> Self {
        let Some(vehicle) = assets::read_file(blueprint)
            .ok()
            .and_then(|bytes| VehicleBlueprint::read(&bytes).ok())
        else {
            return Self::default();
        };
        let mut suspensions = Vec::new();
        let mut bogies: Vec<_> = vehicle
            .bogies
            .iter()
            .filter_map(|bogie| {
                let id = &bogie.blueprint;
                let bytes = library
                    .read_blueprint(&id.provider, &id.product, &id.path)?
                    .ok()?;
                let read = BogieBlueprint::read(&bytes)
                    .inspect_err(|error| eprintln!("{}: {error}", id.path))
                    .ok()?;
                let mut axles: Vec<_> = read.axles.iter().map(|axle| axle.offset).collect();
                axles.sort_by(|a, b| b.total_cmp(a));
                suspensions.push((bogie.forward, read.pivot_height, read.suspension));
                (!axles.is_empty()).then_some(place::Bogie {
                    pivot: bogie.forward,
                    pivot_offset: read.pivot_offset,
                    axles,
                    geometry: read.geometry,
                })
            })
            .collect();
        bogies.sort_by(|a, b| b.pivot.total_cmp(&a.pivot));
        // The front bogie's, for all of them.
        let front = suspensions.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
        let size = [vehicle.collision_width, vehicle.collision_height];
        let body = front.filter(|_| size.iter().all(|&side| side > 0.0)).map(
            |(_, pivot_height, suspension)| {
                let body = physics::sway::Body::new(
                    vehicle.mass,
                    size,
                    vehicle.collision_centre - pivot_height,
                    vehicle.ease_of_derailment,
                    suspension,
                );
                (body, pivot_height)
            },
        );
        Self {
            body,
            ahead: vehicle.collision_centre_x,
            bogies,
            collision: [
                vehicle.collision_centre,
                vehicle.collision_width,
                vehicle.collision_length,
            ],
            ends: [
                [vehicle.front_pivot, vehicle.front_pivot_y],
                [vehicle.back_pivot, vehicle.back_pivot_y],
            ],
        }
    }
}
