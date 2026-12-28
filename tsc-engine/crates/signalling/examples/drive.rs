//! Runs a route's signals with one train driven along it, and prints what the signals do: each
//! change of a signal's state near the train, and what the next signal ahead shows.
//!
//! `cargo run -rp signalling --example drive -- <RailWorks> <route folder> [signal number] [km]`
//!
//! `SCRIPT=part` counts the signal number among the signals whose script's path has `part` in
//! it, and prints how their arms and lamps stand as the train goes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use assets::Library;
use script::{ScenarioRef, ScenarioState};
use signalling::{Signalling, Train};
use world::{Guid, Route, TrackFollower, TrackGraph};

const SPEED: f32 = 30.0;
const LENGTH: f32 = 70.0;
const STEP: f64 = 0.05;

/// Prints what a signal is told, then lets it act.
const WRAP: &str = r#"
    local pass, message = OnConsistPass, OnSignalMessage
    function OnConsistPass(a, b, c, d, link)
        local crossing = (c > 0) ~= (d > 0)
        local was = (a > 0) ~= (b > 0)
        if crossing ~= was then
            Print(" @pass " .. link .. ": " .. a .. " " .. b .. " -> " .. c .. " " .. d)
        end
        pass(a, b, c, d, link)
        if crossing ~= was then
            Print(" @after state " .. tostring(gSignalState) .. " occ0 " .. tostring(gOccupationTable[0]) .. " occ" .. link .. " " .. tostring(gOccupationTable[link]) .. " conn " .. tostring(gConnectedLink))
        end
    end
    function OnSignalMessage(m, p, d, link)
        Print(" @msg " .. m .. " '" .. p .. "' dir " .. d .. " link " .. link)
        message(m, p, d, link)
        Print(" @after state " .. tostring(gSignalState) .. " occ0 " .. tostring(gOccupationTable[0]) .. " occ" .. link .. " " .. tostring(gOccupationTable[link]) .. " conn " .. tostring(gConnectedLink))
    end
"#;

fn main() {
    let mut args = std::env::args().skip(1);
    let game = PathBuf::from(
        args.next()
            .expect("usage: drive RAILWORKS ROUTE [SIGNAL] [KM]"),
    );
    let route = Route::open(args.next().expect("route folder")).expect("cannot open the route");
    let start: usize = args.next().map_or(0, |n| n.parse().expect("signal number"));
    let km: f32 = args.next().map_or(20.0, |n| n.parse().expect("km"));
    let library = Rc::new(Library::new(game.join("Assets")));
    let network = route.track().expect("cannot read the track");
    let graph = TrackGraph::new(&network);
    // Track limits as the viewer finds them: one laid on the track, else the track rule's,
    // in mph (this is for UK routes).
    let mut rules: HashMap<world::BlueprintId, Option<world::TrackRules>> = HashMap::new();
    for ribbon in &network.ribbons {
        for property in &ribbon.properties {
            if let world::PropertyKind::TrackRule(Some(id)) = &property.kind {
                rules.entry(id.clone()).or_insert_with(|| {
                    let bytes = library
                        .read_blueprint(&id.provider, &id.product, &id.path)?
                        .ok()?;
                    world::TrackRules::read(&bytes).ok()
                });
            }
        }
    }
    let ribbons: HashMap<Guid, &world::Ribbon> =
        network.ribbons.iter().map(|r| (r.id, r)).collect();
    let missing = std::cell::Cell::new(0);
    let limit = |ribbon: Guid, at: f32| -> Option<f32> {
        let covering = || {
            ribbons[&ribbon]
                .properties
                .iter()
                .filter(move |p| p.from <= at && at <= p.to)
        };
        let laid = covering().find_map(|p| match p.kind {
            world::PropertyKind::SpeedLimit { primary, .. } if primary > 0 => Some(primary),
            _ => None,
        });
        let found = laid.or_else(|| {
            covering().find_map(|p| match &p.kind {
                world::PropertyKind::TrackRule(Some(id)) => rules
                    .get(id)?
                    .as_ref()
                    .map(|r| r.primary)
                    .filter(|&v| v > 0),
                _ => None,
            })
        });
        if found.is_none() {
            missing.set(missing.get() + 1);
        }
        found.map(|mph| mph as f32 * 0.447_04)
    };
    let setups = signalling::read_setups(&network, &library, limit);
    println!("links with no track limit: {}", missing.get());
    let script = std::env::var("SCRIPT").unwrap_or_default();
    let chosen: Vec<bool> = setups
        .signals
        .iter()
        .map(|s| !script.is_empty() && s.script.as_ref().is_some_and(|path| path.contains(&script)))
        .collect();
    let heads: Vec<Option<TrackFollower>> = setups
        .signals
        .iter()
        .filter(|s| s.crossing.is_empty() && s.stopping)
        .filter(|s| script.is_empty() || s.script.as_ref().is_some_and(|p| p.contains(&script)))
        .map(|s| s.links.first().and_then(|l| l.place))
        .collect();
    let mut scripts: HashMap<String, usize> = HashMap::new();
    for setup in &setups.signals {
        *scripts
            .entry(setup.script.clone().unwrap_or_default())
            .or_default() += 1;
    }
    let mut scripts: Vec<_> = scripts.into_iter().collect();
    scripts.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    for (script, count) in scripts.iter().take(12) {
        println!("{count:5} {script}");
    }
    let link_places: Vec<Vec<(usize, TrackFollower)>> = setups
        .signals
        .iter()
        .map(|s| {
            s.links
                .iter()
                .enumerate()
                .filter_map(|(i, l)| Some((i, l.place?)))
                .collect()
        })
        .collect();
    let scenario: ScenarioRef = ScenarioState::new().into_ref();
    let reader = library.clone();
    let mut sim = Signalling::new(graph.clone(), setups.junctions, scenario, move |path| {
        let path = path.replace('\\', "/");
        let path = match path.split_once('/') {
            Some((root, rest)) if root.eq_ignore_ascii_case("Assets") => rest.to_owned(),
            _ => path,
        };
        reader.read(&path)?.ok()
    });
    sim.load(setups.signals);
    for line in sim.take_log() {
        println!("load: {line}");
    }
    // WATCH=prefix,prefix: print what those signals are told.
    let watch = std::env::var("WATCH").unwrap_or_default();
    for (number, id) in sim.ids().iter().enumerate() {
        let id = id.to_string();
        if watch.split(',').any(|w| !w.is_empty() && id.starts_with(w)) {
            sim.run_in(number, WRAP).expect("cannot watch");
        }
    }
    // CHECK=prefix: where that signal's links are and what the walks from them meet.
    if let Ok(check) = std::env::var("CHECK") {
        let ids = sim.ids();
        for (number, id) in ids.iter().enumerate() {
            if !id.to_string().starts_with(&check) {
                continue;
            }
            for (link, place) in &link_places[number] {
                println!("link {link} at {place:?}");
                for ahead in [true, false] {
                    let mut from = *place;
                    if !ahead {
                        from.turn_round();
                    }
                    let met: Vec<String> = sim
                        .links_ahead(from, 3000.0)
                        .iter()
                        .filter(|f| f.id.signal == number)
                        .map(|f| {
                            format!(
                                "{}/{}{} {:.0}",
                                f.id.signal,
                                f.id.link,
                                if f.same_way { "" } else { "'" },
                                f.distance
                            )
                        })
                        .collect();
                    println!(
                        "  {}: {}",
                        if ahead { "ahead" } else { "behind" },
                        met.join(", ")
                    );
                }
            }
        }
        return;
    }
    let head = heads
        .iter()
        .flatten()
        .nth(start)
        .copied()
        .expect("no such signal");
    // 300 m before it, facing it.
    let mut front = head;
    front.turn_round();
    front.advance(&graph, 300.37);
    front.turn_round();
    let mut trail = trail_behind(&graph, front);
    let ids = sim.ids();
    let train = Train {
        front,
        length: LENGTH,
        trail: &trail,
        speed: SPEED,
        class: 0,
    };
    sim.start(std::slice::from_ref(&train));
    for line in sim.take_log() {
        println!("start: {line}");
    }
    let mut states: HashMap<usize, i32> = HashMap::new();
    let mut travelled = 0.0;
    let mut time = 0.0;
    let mut next_report = 0.0;
    let mut logged = 0;
    let mut shows = 0;
    let mut ahead_head: Option<(usize, f32)> = None;
    let mut passed: Vec<(usize, f32)> = Vec::new();
    let mut checks = 0;
    while travelled < km * 1000.0 {
        let left = front.advance(&graph, SPEED * STEP as f32);
        if left > 0.0 {
            println!("{travelled:8.0} m: end of track");
            break;
        }
        travelled += SPEED * STEP as f32;
        time += STEP;
        if trail.last() != Some(&front.ribbon) {
            trail.push(front.ribbon);
        }
        let train = Train {
            front,
            length: LENGTH,
            trail: &trail,
            speed: SPEED,
            class: 0,
        };
        sim.pass_train(0, &train);
        sim.frame(STEP);
        for output in sim.take_outputs() {
            println!("{travelled:8.0} m: to the train: {output:?}");
        }
        for line in sim.take_log() {
            if logged < 200 || line.contains(" @") {
                logged += 1;
                println!("{travelled:8.0} m: {line}");
            }
        }
        for signal in sim.take_changed() {
            if !chosen[signal] || shows >= 200 {
                continue;
            }
            shows += 1;
            let look = sim.look(signal, |look| {
                let mut shown: Vec<String> = look
                    .nodes
                    .iter()
                    .filter(|&(_, &on)| on)
                    .map(|((child, node), _)| format!("{child:?}:{node}"))
                    .collect();
                shown.extend(
                    look.moved
                        .keys()
                        .map(|(child, node)| format!("{child:?}~{node}")),
                );
                shown.sort();
                shown.join(" ")
            });
            println!(
                "{travelled:8.0} m: signal {signal} shows {}",
                look.unwrap_or_default()
            );
        }
        let near = sim.links_ahead(front, 3000.0);
        let mut back = front;
        back.turn_round();
        let behind = sim.links_ahead(back, 3000.0);
        for found in near.iter().chain(&behind) {
            let signal = found.id.signal;
            if found.id.link != 0 {
                continue;
            }
            let Some(state) = sim.script_state(signal) else {
                continue;
            };
            let old = states.insert(signal, state);
            if old.is_some_and(|old| old != state) {
                let side = if near.contains(found) {
                    "ahead"
                } else {
                    "behind"
                };
                println!(
                    "{travelled:8.0} m: signal {signal} ({}) {} -> {state}, {:.0} m {side}",
                    ids[signal],
                    old.unwrap(),
                    found.distance
                );
            }
        }
        // The head of the next signal with something to say, and the checks on those passed.
        let next = near
            .iter()
            .filter(|f| f.same_way && f.id.link == 0 && f.distance > 0.0)
            .find(|f| sim.script_state(f.id.signal).is_some())
            .map(|f| (f.id.signal, f.distance));
        if let (Some((was, distance)), now) = (ahead_head, next)
            && now.map(|(signal, _)| signal) != Some(was)
            && distance < 2.0 * SPEED * STEP as f32
        {
            passed.push((was, travelled));
        }
        ahead_head = next;
        for (index, &(signal, at)) in passed.iter().enumerate() {
            let state = sim.script_state(signal);
            if (travelled - (at + LENGTH + 10.0)).abs() < SPEED * STEP as f32 / 2.0 {
                checks += 1;
                if state != Some(2) {
                    println!(
                        "{travelled:8.0} m: CHECK signal {signal} passed at {at:.0} m is {state:?} behind the train, not 2"
                    );
                }
            }
            if let Some(&(_, after)) = passed.get(index + 1)
                && (travelled - (after + LENGTH + 10.0)).abs() < SPEED * STEP as f32 / 2.0
            {
                checks += 1;
                // Controlled signals go back to danger until the next train comes.
                let auto = sim.global(signal, "gSignalType").to_num() == Some(28.0);
                if state == Some(2) && auto {
                    println!(
                        "{travelled:8.0} m: CHECK signal {signal} passed at {at:.0} m is still 2 with the train past the next"
                    );
                }
            }
        }
        if travelled >= next_report {
            next_report += 1000.0;
            let next = near
                .iter()
                .filter(|f| f.same_way && f.id.link == 0 && f.distance > 1.0)
                .find(|f| sim.script_state(f.id.signal).is_some());
            if let Some(next) = next {
                let signal = next.id.signal;
                println!(
                    "{travelled:8.0} m ({time:.0} s): next signal {signal} at {:.0} m: SetSignalState {:?}, GetSignalState {:?}, map {:?}",
                    next.distance,
                    sim.signal_state(signal),
                    sim.script_state(signal),
                    sim.map_states(signal)
                );
            }
        }
    }
    println!("{} signals passed, {checks} checks", passed.len());
}

/// The ribbons behind a place, oldest first.
fn trail_behind(graph: &TrackGraph, front: TrackFollower) -> Vec<Guid> {
    let mut back = front;
    back.turn_round();
    let mut trail = vec![back.ribbon];
    for _ in 0..40 {
        if back.advance(graph, 50.0) > 0.0 {
            break;
        }
        if trail.last() != Some(&back.ribbon) {
            trail.push(back.ribbon);
        }
    }
    trail.reverse();
    trail
}
