//! What lies ahead of a train on the line: speed limits, and the signs and signals it will pass.

use super::*;

/// Metres between the places looked at along the line.
pub(super) const SAMPLE: f32 = 10.0;

/// The primary or the secondary value of a limit; the primary one where there is no secondary.
pub(crate) fn pick(primary: i32, secondary: i32, slow: bool) -> i32 {
    if slow && secondary > 0 {
        secondary
    } else {
        primary
    }
}

/// The speed limit at `place` in the route's unit: one laid on the track, or else the default
/// of its track rules. `secondary` picks the value for freight (`ServiceClass` 4 to 7), falling
/// back to the primary one where there is no secondary.
pub(super) fn limit_at(
    properties: &Properties,
    rules: &Rules,
    place: &TrackFollower,
    secondary: bool,
) -> Option<i32> {
    let covering = || {
        let properties = properties.get(&place.ribbon).into_iter().flatten();
        properties.filter(|p| p.from <= place.at && place.at <= p.to)
    };
    let laid = covering().find_map(|property| match property.kind {
        PropertyKind::SpeedLimit {
            primary,
            secondary: slow,
        } => Some(pick(primary, slow, secondary)).filter(|&v| v > 0),
        _ => None,
    });
    laid.or_else(|| {
        covering().find_map(|property| match &property.kind {
            PropertyKind::TrackRule(Some(id)) => rules
                .get(id)
                .map(|rules| pick(rules.primary, rules.secondary, secondary))
                .filter(|&v| v > 0),
            _ => None,
        })
    })
}

/// Whether the speeds at `place` are in km/h: what its track rules say (`SpeedUnitValue`).
/// `None` without any.
pub(super) fn metric_at(
    properties: &Properties,
    rules: &Rules,
    place: &TrackFollower,
) -> Option<bool> {
    let properties = properties.get(&place.ribbon).into_iter().flatten();
    let mut covering = properties.filter(|p| p.from <= place.at && place.at <= p.to);
    covering.find_map(|property| match &property.kind {
        PropertyKind::TrackRule(Some(id)) => rules.get(id).map(|rules| rules.metric),
        _ => None,
    })
}

/// How the track rules at `place` have gradients told.
pub(super) fn gradient_unit_at(
    properties: &Properties,
    rules: &Rules,
    place: &TrackFollower,
) -> world::GradientUnit {
    let properties = properties.get(&place.ribbon).into_iter().flatten();
    let mut covering = properties.filter(|p| p.from <= place.at && place.at <= p.to);
    let unit = covering.find_map(|property| match &property.kind {
        PropertyKind::TrackRule(Some(id)) => rules.get(id).map(|rules| rules.gradient),
        _ => None,
    });
    unit.unwrap_or_default()
}

/// What a speed at `place` is times, to be in metres per second. Miles per hour without rules.
pub(super) fn unit_at(properties: &Properties, rules: &Rules, place: &TrackFollower) -> f32 {
    match metric_at(properties, rules, place) {
        Some(true) => 1.0 / 3.6,
        _ => 0.447_04,
    }
}

/// Goes `reach` metres from `from` the way it faces, handing each stretch of ribbon gone
/// over to `visit`: the ribbon, where on it from and to, and the metres gone before it.
/// Ribbons `wanted` accepts are taken where the track branches, else the points are followed.
pub(super) fn walk(
    graph: &TrackGraph,
    from: TrackFollower,
    reach: f32,
    wanted: impl Fn(Guid) -> bool,
    mut visit: impl FnMut(Guid, f32, f32, f32),
) {
    let mut place = from;
    let mut travelled = 0.0;
    while travelled < reach {
        let step = SAMPLE.min(reach - travelled);
        let before = place;
        let left = place.advance_preferring(graph, step, &wanted);
        let end = |forward, ribbon| {
            if forward {
                graph.length(ribbon).unwrap_or(0.0)
            } else {
                0.0
            }
        };
        if before.ribbon == place.ribbon {
            visit(place.ribbon, before.at, place.at, travelled);
        } else {
            let first = end(before.forward, before.ribbon);
            visit(before.ribbon, before.at, first, travelled);
            let entry = if place.forward {
                0.0
            } else {
                graph.length(place.ribbon).unwrap_or(0.0)
            };
            let covered = travelled + (first - before.at).abs();
            visit(place.ribbon, entry, place.at, covered);
        }
        if left > 0.0 {
            break;
        }
        travelled += step;
    }
}

/// How many metres of line the track profile shows: one of the game's four zoom steps by speed
/// (m/s), a further one when the train and a margin would not fit (0x180F073C0). `zoom` is the
/// step it has: it takes 1 m/s beyond the next one to change it, so that it does not flicker.
pub(super) fn profile_reach(zoom: &Cell<usize>, speed: f32, length: f32) -> f32 {
    const REACH: [f32; 4] = [800.0, 1200.0, 1800.0, 3000.0];
    const SPEEDS: [f32; 4] = [0.0, 5.0, 10.0, 20.0];
    const MARGIN: [f32; 4] = [200.0, 400.0, 600.0, 1000.0];
    let mut step = zoom.get();
    while step > 0 && speed < SPEEDS[step] - 1.0 {
        step -= 1;
    }
    while step < 3 && speed > SPEEDS[step + 1] + 1.0 {
        step += 1;
    }
    while step < 3 && length + MARGIN[step] > REACH[step] {
        step += 1;
    }
    zoom.set(step);
    REACH[step]
}

/// Where the limit changes on a stretch of ribbon gone over from `a` to `b`, `covered` metres on.
/// `limit` is the one before it, and then the one at its end. As in the game, a change is where the
/// properties that set the limit begin and end, however short they are (0x180F11FC0).
fn limit_changes(
    properties: &Properties,
    rules: &Rules,
    (ribbon, a, b, covered): (Guid, f32, f32, f32),
    secondary: bool,
    limit: &mut Option<i32>,
) -> Vec<(f32, hud::Mark)> {
    let (low, high) = (a.min(b), a.max(b));
    let mut edges: Vec<f32> = properties
        .get(&ribbon)
        .into_iter()
        .flatten()
        .filter(|p| {
            matches!(
                p.kind,
                PropertyKind::SpeedLimit { .. } | PropertyKind::TrackRule(_)
            )
        })
        .flat_map(|p| [p.from, p.to])
        .filter(|&at| low < at && at < high)
        .chain([a, b])
        .collect();
    edges.sort_by(f32::total_cmp);
    edges.dedup();
    if a > b {
        edges.reverse();
    }
    let mut changes = Vec::new();
    for piece in edges.windows(2) {
        // Edges belong to both sides, so each piece is looked at from its middle.
        let middle = TrackFollower {
            ribbon,
            at: (piece[0] + piece[1]) / 2.0,
            forward: b >= a,
        };
        let here = limit_at(properties, rules, &middle, secondary);
        if let Some(here) = here
            && *limit != Some(here)
        {
            changes.push((covered + (piece[0] - a).abs(), hud::Mark::Limit(here)));
            *limit = Some(here);
        }
    }
    changes
}

/// The changes of speed limit beside a train of `length` metres, from its rear on: metres from
/// `lead`, negative. It came over the ribbons that are `under` it.
pub(super) fn limits_beside(
    graph: &TrackGraph,
    properties: &Properties,
    rules: &Rules,
    lead: TrackFollower,
    length: f32,
    secondary: bool,
    under: impl Fn(Guid) -> bool,
) -> Vec<(f32, hud::Mark)> {
    let mut rear = lead;
    let length = length - rear.advance_preferring(graph, -length, &under).abs();
    let mut limit = limit_at(properties, rules, &rear, secondary);
    let mut marks = Vec::new();
    walk(graph, rear, length, &under, |ribbon, a, b, covered| {
        let piece = (ribbon, a, b, covered - length);
        marks.extend(limit_changes(
            properties, rules, piece, secondary, &mut limit,
        ));
    });
    marks
}

/// The signals and changes of speed limit within `reach` metres ahead of `from`, taking the
/// points as they are set. `signal` gives the mark of a signal that faces the train, `None` for
/// one not to be shown.
#[allow(clippy::too_many_arguments)]
pub(super) fn marks_ahead(
    graph: &TrackGraph,
    properties: &Properties,
    rules: &Rules,
    from: TrackFollower,
    mut limit: Option<i32>,
    secondary: bool,
    reach: f32,
    signal: impl Fn(Guid) -> Option<hud::Mark>,
    height: impl Fn(&TrackFollower) -> Option<f32>,
) -> Ahead {
    let mut marks = Vec::new();
    let mut profile = vec![(0.0, height(&from))]
        .into_iter()
        .filter_map(|(at, h)| h.map(|h| (at, h)))
        .collect::<Vec<_>>();
    let mut place = from;
    let mut travelled = 0.0;
    while travelled < reach {
        let before = place;
        if place.advance(graph, SAMPLE) > 0.0 {
            break;
        }
        // The stretches of ribbon the step went over: (ribbon, from, to, facing forward).
        let end = |forward, ribbon| {
            if forward {
                graph.length(ribbon).unwrap_or(0.0)
            } else {
                0.0
            }
        };
        let stretches = if before.ribbon == place.ribbon {
            vec![(place.ribbon, before.at, place.at, place.forward)]
        } else {
            let entry = if place.forward {
                0.0
            } else {
                graph.length(place.ribbon).unwrap_or(0.0)
            };
            vec![
                (
                    before.ribbon,
                    before.at,
                    end(before.forward, before.ribbon),
                    before.forward,
                ),
                (place.ribbon, entry, place.at, place.forward),
            ]
        };
        let mut covered = travelled;
        for (ribbon, a, b, forward) in stretches {
            // Each signal that applies this way, where its head (link 0) is.
            for property in properties.get(&ribbon).into_iter().flatten() {
                let PropertyKind::Item {
                    class,
                    entity,
                    link,
                    forward: applies,
                    ..
                } = &property.kind
                else {
                    continue;
                };
                let passed = if forward {
                    a < property.from && property.from <= b
                } else {
                    b <= property.from && property.from < a
                };
                if class == "Signal" && *link == Some(0) && *applies == forward && passed {
                    let at = covered + (property.from - a).abs();
                    marks.extend(signal(entity.id).map(|mark| (at, mark)));
                }
            }
            let piece = (ribbon, a, b, covered);
            marks.extend(limit_changes(
                properties, rules, piece, secondary, &mut limit,
            ));
            covered += (b - a).abs();
        }
        travelled += SAMPLE;
        if let Some(h) = height(&place) {
            profile.push((travelled, h));
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ahead { marks, profile }
}

/// The markers from the rear of the train to `reach` metres ahead of it: where each stretch
/// starts from the leading end, negative under the train, and how long it is. The game measures
/// its profile from the rear too, so a train standing at a platform is inside its stretch
/// (`kWin::cTrackProfile::AddTrackMarker` 0x180F0B840).
pub(super) fn markers_along(
    graph: &TrackGraph,
    properties: &Properties,
    lead: TrackFollower,
    length: f32,
    reach: f32,
    under: impl Fn(Guid) -> bool,
) -> Vec<Stretch> {
    let mut found: HashMap<(Guid, u32), Stretch> = HashMap::new();
    let mut look = |ribbon: Guid, a: f32, b: f32, covered: f32| {
        for property in properties.get(&ribbon).into_iter().flatten() {
            let PropertyKind::Item {
                entity,
                label: Some(name),
                ..
            } = &property.kind
            else {
                continue;
            };
            let Some(kind) = marker_kind(entity) else {
                continue;
            };
            let low = property.from.min(property.to);
            let high = property.from.max(property.to);
            let (over_low, over_high) = (low.max(a.min(b)), high.min(a.max(b)));
            if over_low > over_high {
                continue;
            }
            let (one, other) = ((over_low - a).abs(), (over_high - a).abs());
            let (start, end) = (covered + one.min(other), covered + one.max(other));
            let way = if b < a { -1.0 } else { 1.0 };
            let middle = covered + ((low + high) / 2.0 - a) * way;
            let stretch = found
                .entry((entity.id, low.to_bits()))
                .or_insert_with(|| Stretch {
                    start,
                    end,
                    middle,
                    name: name.clone(),
                    kind,
                });
            stretch.start = stretch.start.min(start);
            stretch.end = stretch.end.max(end);
        }
    };
    // Under the train the way it came, past its front as the points are set.
    let mut rear = lead;
    let missing = rear.advance_preferring(graph, -length, &under).abs();
    let length = length - missing;
    walk(graph, rear, length, &under, |ribbon, a, b, covered| {
        look(ribbon, a, b, covered - length);
    });
    walk(graph, lead, reach, |_| false, &mut look);
    let mut found: Vec<Stretch> = found.into_values().collect();
    found.sort_by(|a, b| a.start.total_cmp(&b.start));
    found
}

/// What a marker is for the track profile; `None` for the others (spawn points, portals).
pub(crate) fn marker_kind(entity: &world::Entity) -> Option<hud::MarkerKind> {
    let path = entity.blueprint.as_ref()?.path.to_ascii_lowercase();
    match path.rsplit('\\').next()? {
        "platform marker.xml" => Some(hud::MarkerKind::Platform),
        "siding marker.xml" => Some(hud::MarkerKind::Siding),
        "destination marker.xml" => Some(hud::MarkerKind::Destination),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_changes_a_little_beyond_each_step() {
        let zoom = Cell::new(0);
        let mut reach = |speed| profile_reach(&zoom, speed, 60.0);
        assert_eq!(
            [5.9, 6.1, 4.1, 3.9].map(&mut reach),
            [800.0, 1200.0, 1200.0, 800.0]
        );
        assert_eq!(
            [30.0, 19.5, 18.5, 0.0].map(&mut reach),
            [3000.0, 3000.0, 1800.0, 800.0]
        );
        // A long train needs more room at any speed.
        assert_eq!(profile_reach(&zoom, 0.0, 700.0), 1200.0);
    }

    #[test]
    fn the_track_rules_say_the_unit() {
        let ribbon = Guid([1, 0]);
        let id = BlueprintId::default();
        let rule = Property {
            from: 0.0,
            to: 100.0,
            kind: PropertyKind::TrackRule(Some(id.clone())),
        };
        let properties = Properties::from([(ribbon, vec![rule])]);
        let rules = |metric| {
            let rules = world::TrackRules {
                metric,
                ..Default::default()
            };
            Rules::from([(id.clone(), rules)])
        };
        let at = |at| TrackFollower {
            ribbon,
            at,
            forward: true,
        };
        for metric in [true, false] {
            assert_eq!(
                metric_at(&properties, &rules(metric), &at(50.0)),
                Some(metric)
            );
        }
        // Past the rules, or with their blueprint missing.
        assert_eq!(metric_at(&properties, &rules(true), &at(150.0)), None);
        assert_eq!(metric_at(&properties, &Rules::new(), &at(50.0)), None);
        assert_eq!(unit_at(&properties, &Rules::new(), &at(50.0)), 0.447_04);
    }

    #[test]
    fn a_train_moves_through_a_platform_stretch() {
        let ribbon = Guid([1, 0]);
        let graph = TrackGraph::new(&world::Network {
            ribbons: vec![world::Ribbon {
                id: ribbon,
                length: 1000.0,
                heights: vec![],
                properties: vec![],
                curves: vec![],
                superelevated: false,
                one_way: None,
                edits: 0,
            }],
            ..Default::default()
        });
        let entity = world::Entity {
            id: Guid([2, 0]),
            name: String::new(),
            blueprint: Some(BlueprintId {
                path: "System\\Platform Marker.xml".into(),
                ..Default::default()
            }),
            reskin: None,
            placement: None,
            child_matrices: vec![],
            saved_light: None,
            planting: None,
            volume: None,
            darkness: None,
            tunnel: None,
            palettes: None,
            water: None,
        };
        let platform = Property {
            from: 400.0,
            to: 600.0,
            kind: PropertyKind::Item {
                class: "TrackMarker".into(),
                entity: Box::new(entity),
                link: None,
                label: Some("Platform 1".into()),
                title: Default::default(),
                distance: None,
                wait_time: 0,
                forward: true,
                signal: None,
            },
        };
        let properties = Properties::from([(ribbon, vec![platform])]);
        // A train 100 m long, by where its leading end is.
        let seen = |at: f32, forward: bool| {
            let lead = TrackFollower {
                ribbon,
                at,
                forward,
            };
            markers_along(&graph, &properties, lead, 100.0, 300.0, |_| true)
                .iter()
                .map(|s| (s.start.round(), s.end.round()))
                .collect::<Vec<_>>()
        };
        assert_eq!(seen(350.0, true), [(50.0, 250.0)]);
        // Part of the way in, then wholly inside, where only the rear of the train cuts it off.
        assert_eq!(seen(450.0, true), [(-50.0, 150.0)]);
        assert_eq!(seen(550.0, true), [(-100.0, 50.0)]);
        // The front is past the end, then the rear is too.
        assert_eq!(seen(650.0, true), [(-100.0, -50.0)]);
        assert_eq!(seen(750.0, true), []);
        // The same going the other way.
        assert_eq!(seen(550.0, false), [(-50.0, 150.0)]);
    }

    #[test]
    fn shows_heads_facing_the_train_that_it_stops_at() {
        let ribbon = Guid([1, 0]);
        let graph = TrackGraph::new(&world::Network {
            ribbons: vec![world::Ribbon {
                id: ribbon,
                length: 1000.0,
                heights: vec![],
                properties: vec![],
                curves: vec![],
                superelevated: false,
                one_way: None,
                edits: 0,
            }],
            ..Default::default()
        });
        let signal = |id, at, link, forward| Property {
            from: at,
            to: at,
            kind: PropertyKind::Item {
                class: "Signal".into(),
                entity: Box::new(world::Entity {
                    id: Guid([id, 0]),
                    name: String::new(),
                    blueprint: None,
                    reskin: None,
                    placement: None,
                    child_matrices: vec![],
                    saved_light: None,
                    planting: None,
                    volume: None,
                    darkness: None,
                    tunnel: None,
                    palettes: None,
                    water: None,
                }),
                link: Some(link),
                label: None,
                title: Default::default(),
                distance: None,
                wait_time: 0,
                forward,
                signal: None,
            },
        };
        // The third is a distant, the fourth faces the other way.
        let placed = vec![
            signal(2, 105.0, 0, true),
            signal(2, 125.0, 1, true),
            signal(3, 205.0, 0, true),
            signal(4, 305.0, 0, false),
        ];
        let properties = Properties::from([(ribbon, placed)]);
        let seen = |at, forward| {
            let from = TrackFollower {
                ribbon,
                at,
                forward,
            };
            let shown = |id| (id != Guid([3, 0])).then_some(hud::Mark::Signal);
            let rules = Rules::new();
            let ahead = marks_ahead(
                &graph,
                &properties,
                &rules,
                from,
                None,
                false,
                400.0,
                shown,
                |_| None,
            );
            let places = ahead.marks.iter().map(|mark| mark.0.round());
            places.collect::<Vec<_>>()
        };
        assert_eq!(seen(0.0, true), [105.0]);
        assert_eq!(seen(400.0, false), [95.0]);
    }

    #[test]
    fn a_short_stretch_of_limit_is_seen_from_any_start() {
        let ribbon = Guid([1, 0]);
        let graph = TrackGraph::new(&world::Network {
            ribbons: vec![world::Ribbon {
                id: ribbon,
                length: 1000.0,
                heights: vec![],
                properties: vec![],
                curves: vec![],
                superelevated: false,
                one_way: None,
                edits: 0,
            }],
            ..Default::default()
        });
        let limit = |from, to, primary| Property {
            from,
            to,
            kind: PropertyKind::SpeedLimit {
                primary,
                secondary: 0,
            },
        };
        // 130 along the ribbon, with a stretch of 135 only 0.57 m long in it.
        let list = vec![
            limit(0.0, 70.72, 130),
            limit(70.72, 71.29, 135),
            limit(71.29, 1000.0, 130),
        ];
        let properties = Properties::from([(ribbon, list)]);
        // Wherever the train starts, the changes are where the stretch begins and ends: 10 m
        // sampling used to find that stretch only on some of the starts.
        for step in 0..=20 {
            let start = step as f32 * 0.5;
            let from = TrackFollower {
                ribbon,
                at: start,
                forward: true,
            };
            let ahead = marks_ahead(
                &graph,
                &properties,
                &Rules::new(),
                from,
                Some(130),
                false,
                200.0,
                |_| None,
                |_| None,
            );
            let seen: Vec<(f32, i32)> = ahead
                .marks
                .iter()
                .filter_map(|(distance, mark)| match mark {
                    hud::Mark::Limit(limit) => Some((start + distance, *limit)),
                    _ => None,
                })
                .collect();
            assert_eq!(seen.len(), 2, "start {start}: {seen:?}");
            assert!(
                (seen[0].0 - 70.72).abs() < 1e-3 && seen[0].1 == 135,
                "start {start}"
            );
            assert!(
                (seen[1].0 - 71.29).abs() < 1e-3 && seen[1].1 == 130,
                "start {start}"
            );
        }
    }

    #[test]
    fn limits_stay_beside_the_train_until_its_rear_is_past_them() {
        let ribbon = Guid([1, 0]);
        let graph = TrackGraph::new(&world::Network {
            ribbons: vec![world::Ribbon {
                id: ribbon,
                length: 1000.0,
                heights: vec![],
                properties: vec![],
                curves: vec![],
                superelevated: false,
                one_way: None,
                edits: 0,
            }],
            ..Default::default()
        });
        let limit = |from, to, primary| Property {
            from,
            to,
            kind: PropertyKind::SpeedLimit {
                primary,
                secondary: 0,
            },
        };
        let list = vec![limit(0.0, 405.0, 60), limit(405.0, 1000.0, 90)];
        let properties = Properties::from([(ribbon, list)]);
        // A train 100 m long, by where its leading end is.
        let seen = |at: f32, forward: bool| {
            let lead = TrackFollower {
                ribbon,
                at,
                forward,
            };
            let rules = Rules::new();
            limits_beside(&graph, &properties, &rules, lead, 100.0, false, |_| true)
                .iter()
                .map(|&(at, mark)| (at.round(), mark))
                .collect::<Vec<_>>()
        };
        assert_eq!(seen(400.0, true), []);
        assert_eq!(seen(450.0, true), [(-45.0, hud::Mark::Limit(90))]);
        assert_eq!(seen(510.0, true), []);
        // The other way the lower one begins there.
        assert_eq!(seen(380.0, false), [(-25.0, hud::Mark::Limit(60))]);
    }
}
