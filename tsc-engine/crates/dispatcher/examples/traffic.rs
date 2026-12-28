//! Runs the computer's trains of the installed scenarios without the game and says how they get on:
//! `cargo run --release -p dispatcher --example traffic [PART OF A FOLDER]`. The player's train is
//! left out, and every train is as good as the next.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use dispatcher::{
    Dispatcher, LinkSpeed, Performance, Place, Player, Seen, Service, SignalSpeed, State, Stretch,
    Track, calls, starts_in,
};
use world::{Direction, Guid, LineUse, Network, Property, PropertyKind, TrackFollower, TrackGraph};

/// Seconds of a scenario that are run at most.
const LONGEST: f64 = 5400.0;
/// Metres.
const VEHICLE: f32 = 20.0;

type SignalPlaces = HashMap<Guid, Vec<(f32, bool)>>;

struct One {
    name: String,
    front: TrackFollower,
    trail: Vec<Guid>,
    length: f32,
    calls: usize,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    let game = world::install_dir();
    let mut jobs = Vec::new();
    for route in std::fs::read_dir(game.join("Content/Routes"))?.flatten() {
        if let Ok(route) = world::Route::open(route.path())
            && let Ok(network) = route.track()
        {
            let folders = route.scenarios()?.into_iter();
            let folders = folders.filter(|folder| folder.to_string_lossy().contains(&wanted));
            jobs.push((network, folders.collect::<Vec<_>>()));
        }
    }
    let list = jobs
        .iter()
        .flat_map(|(network, folders)| folders.iter().map(move |f| (network, f)));
    let list = Mutex::new(list);
    let totals = Mutex::new([0usize; 6]);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let next = list.lock().unwrap().next();
                    let Some((network, folder)) = next else { break };
                    let Some((text, counts)) = run(network, folder) else {
                        continue;
                    };
                    println!("{text}");
                    let mut totals = totals.lock().unwrap();
                    totals
                        .iter_mut()
                        .zip(counts)
                        .for_each(|(sum, more)| *sum += more);
                }
            });
        }
    });
    let [all, done, late, held, lost, met] = *totals.lock().unwrap();
    println!(
        "{all} trains: {done} got there, {late} still on the way or yet to start, {held} held up over 20 min, {lost} without a way; {met} times two on the same track"
    );
    Ok(())
}

fn places<'a>(
    properties: impl Iterator<Item = (Guid, &'a Property)>,
) -> (HashMap<String, Place>, SignalPlaces) {
    let mut places: HashMap<String, Place> = HashMap::new();
    let mut signals: SignalPlaces = HashMap::new();
    for (ribbon, property) in properties {
        let PropertyKind::Item {
            class,
            link,
            label,
            wait_time,
            forward,
            ..
        } = &property.kind
        else {
            continue;
        };
        if class == "Signal" && link.is_none_or(|link| link == 0) {
            signals
                .entry(ribbon)
                .or_default()
                .push((property.from, *forward));
        }
        if let Some(label) = label {
            let place = places.entry(label.clone()).or_default();
            place.stretches.push((ribbon, property.from, property.to));
            place.wait = *wait_time;
            place.portal = class == "Portal";
        }
    }
    (places, signals)
}

/// The speeds of signals' further links, taken as mph; every signal is taken to stop trains.
fn speeds<'a>(
    properties: impl Iterator<Item = (Guid, &'a Property)>,
) -> HashMap<Guid, Vec<SignalSpeed>> {
    let mut heads = HashMap::new();
    let mut links = Vec::new();
    let mut records = HashMap::new();
    for (ribbon, property) in properties {
        let PropertyKind::Item {
            class,
            entity,
            link: Some(link),
            forward,
            signal,
            ..
        } = &property.kind
        else {
            continue;
        };
        if class != "Signal" {
            continue;
        }
        if let Some(data) = signal {
            records.insert(entity.id, &data.links);
        }
        let place = (ribbon, property.from, *forward);
        if *link == 0 {
            heads.insert(entity.id, place);
        } else {
            links.push((entity.id, *link, place));
        }
    }
    let mut signals: HashMap<Guid, SignalSpeed> = HashMap::new();
    let mut ribbons = HashMap::new();
    for (signal, link, (ribbon, at, forward)) in links {
        let record = usize::try_from(link - 1)
            .ok()
            .and_then(|index| records.get(&signal)?.get(index));
        let speed = record.map_or(0, |record| record.speed_limit);
        if let Some(&(head, from, facing)) = heads.get(&signal) {
            ribbons.insert(signal, head);
            let found = signals.entry(signal).or_insert(SignalSpeed {
                at: from,
                forward: facing,
                links: Vec::new(),
            });
            found.links.push(LinkSpeed {
                ribbon,
                at,
                forward,
                speed: speed.max(0) as f32 * 0.447_04,
            });
        }
    }
    let mut by_ribbon: HashMap<Guid, Vec<SignalSpeed>> = HashMap::new();
    for (signal, speed) in signals {
        by_ribbon.entry(ribbons[&signal]).or_default().push(speed);
    }
    by_ribbon
}

fn run(network: &Network, folder: &std::path::Path) -> Option<(String, [usize; 6])> {
    let scenario = world::Scenario::open(folder).ok()?;
    let mut graph = TrackGraph::new(network);
    let own = network.ribbons.iter();
    let own = own.flat_map(|ribbon| ribbon.properties.iter().map(|p| (ribbon.id, p)));
    let added = scenario
        .network
        .added
        .iter()
        .map(|(ribbon, p)| (*ribbon, p));
    let properties: Vec<_> = own.chain(added).collect();
    let speeds = speeds(properties.iter().copied());
    let (places, signals) = places(properties.iter().copied());
    let lines = network.ribbons.iter();
    let lines = lines.map(|r| (r.id, LineUse::new(r.length, &r.properties, None)));
    let mut dispatcher = Dispatcher::new(Track {
        lines: lines.collect(),
        signals,
        speeds,
    });
    let mut trains = Vec::new();
    for consist in &scenario.consists {
        let (Some(front), driver) = (&consist.front, &consist.driver) else {
            continue;
        };
        if driver.as_ref().is_some_and(|driver| driver.player)
            || graph.length(front.ribbon).is_none()
        {
            continue;
        }
        let length = VEHICLE * consist.vehicles.len() as f32;
        let place = TrackFollower {
            ribbon: front.ribbon,
            at: front.at,
            forward: front.direction != Direction::Backwards,
        };
        let rear = consist
            .rear
            .as_ref()
            .map_or(front.ribbon, |rear| rear.ribbon);
        let mut one = One {
            name: driver
                .as_ref()
                .map_or(String::new(), |d| d.service.any().to_owned()),
            front: place,
            trail: graph.way_behind(place, rear, length + 100.0),
            length,
            calls: 0,
        };
        if let Some(driver) = driver {
            let calls = calls(driver, |name| places.get(name).cloned());
            one.calls = calls.len();
            if !calls.is_empty() {
                let service = Service {
                    calls,
                    start: starts_in(driver.start_time, scenario.properties.start_time),
                    start_speed: driver.start_speed,
                    class: driver.service_class,
                    electric: false,
                    performance: Performance {
                        acceleration: 0.3,
                        deceleration: 0.5,
                        top_speed: 45.0,
                    },
                };
                dispatcher.add(trains.len() + 1, service);
            }
        }
        trains.push(Some(one));
    }
    let mut now = 0.0;
    let mut moved_at = vec![0.0; trains.len()];
    let (mut met, mut slowest) = (0, 0.0f64);
    let mut meetings = std::collections::HashSet::new();
    let mut notes = String::new();
    while now < LONGEST {
        let seen: Vec<_> = trains
            .iter()
            .zip(1..)
            .filter_map(|(one, number)| Some(see(&graph, one.as_ref()?, number)))
            .collect();
        for (index, one) in seen.iter().enumerate() {
            for other in &seen[index + 1..] {
                let running = [one, other]
                    .iter()
                    .any(|s| matches!(dispatcher.state(s.number), Some(State::Running)));
                if running
                    && one.under.iter().any(|a| {
                        other
                            .under
                            .iter()
                            .any(|b| a.0 == b.0 && a.1 < b.2 && a.2 > b.1)
                    })
                    && meetings.insert((one.number, other.number))
                {
                    met += 1;
                    let name = |s: &Seen| {
                        trains[s.number - 1]
                            .as_ref()
                            .map_or(String::new(), |o| o.name.clone())
                    };
                    notes += &format!("\n    {:?} on {:?} at {now:.0}", name(one), name(other));
                }
            }
        }
        let began = Instant::now();
        let points = dispatcher.plan(now, &graph, &seen, &Player::default());
        slowest = slowest.max(began.elapsed().as_secs_f64());
        for (junction, states) in points {
            if graph
                .state(junction)
                .is_some_and(|state| !states.contains(&state))
            {
                graph.set_state(junction, states[0]);
            }
        }
        for _ in 0..2 {
            now += 0.5;
            for (index, slot) in trains.iter_mut().enumerate() {
                let Some(one) = slot else { continue };
                let number = index + 1;
                if !matches!(
                    dispatcher.state(number),
                    Some(State::Running | State::Standing { .. })
                ) {
                    continue;
                }
                let motion = dispatcher.drive(number, now, 0.5, ends(&graph, one));
                if motion.metres != 0.0 {
                    moved_at[index] = now;
                    roll(&graph, one, motion.metres);
                }
                if dispatcher.state(number) == Some(State::Gone) {
                    dispatcher.remove(number);
                    *slot = None;
                }
            }
        }
    }
    let mut counts = [0; 6];
    counts[5] = met;
    for (index, slot) in trains.iter().enumerate() {
        let state = dispatcher.state(index + 1);
        if slot.is_some() && state.is_none() {
            continue;
        }
        counts[0] += 1;
        let which = match (slot, state) {
            (None, _) | (_, Some(State::Finished)) => 1,
            (_, Some(State::Lost { .. })) => 4,
            (_, Some(State::Running)) if now - moved_at[index] > 1200.0 => 3,
            _ => 2,
        };
        counts[which] += 1;
        if let (Some(one), 3 | 4) = (slot, which) {
            let call = dispatcher
                .progress(index + 1)
                .map_or(0, |progress| progress.call);
            let kind = if which == 3 { "held up" } else { "no way" };
            notes += &format!(
                "\n    {kind} {:?} call {call} of {} at {:?} since {:.0}",
                one.name, one.calls, one.front, moved_at[index]
            );
        }
    }
    let text = format!(
        "{}: {} trains, {} there, {} on the way, {} held up, {} lost, {met} met, plan up to {:.1} ms{notes}",
        folder.file_name()?.display(),
        counts[0],
        counts[1],
        counts[2],
        counts[3],
        counts[4],
        slowest * 1000.0
    );
    Some((text, counts))
}

fn ends(graph: &TrackGraph, one: &One) -> [TrackFollower; 2] {
    let mut back = one.front;
    back.advance_preferring(graph, -one.length, |id| one.trail.contains(&id));
    back.turn_round();
    [one.front, back]
}

fn roll(graph: &TrackGraph, one: &mut One, metres: f32) {
    // Going backwards it is the rear that finds the way.
    let trail = std::mem::take(&mut one.trail);
    if metres >= 0.0 {
        one.front.advance(graph, metres);
    } else {
        let mut back = one.front;
        back.advance_preferring(graph, -one.length, |id| trail.contains(&id));
        back.advance(graph, metres);
        one.trail = trail.clone();
        one.trail.insert(0, back.ribbon);
        one.front
            .advance_preferring(graph, metres, |id| trail.contains(&id));
        return;
    }
    one.trail = trail;
    if one.trail.last() != Some(&one.front.ribbon) {
        one.trail.push(one.front.ribbon);
        if one.trail.len() > 64 {
            one.trail.remove(0);
        }
    }
}

fn see(graph: &TrackGraph, one: &One, number: usize) -> Seen {
    // From the front back over the trail.
    let mut under: Vec<Stretch> = Vec::new();
    let mut place = one.front;
    let mut left = one.length;
    while left > 0.0 {
        let behind = if place.forward {
            place.at
        } else {
            graph.length(place.ribbon).unwrap_or(0.0) - place.at
        };
        let part = behind.min(left);
        let other = if place.forward {
            place.at - part
        } else {
            place.at + part
        };
        under.push((place.ribbon, place.at.min(other), place.at.max(other)));
        left -= part + 0.001;
        let short = place.advance_preferring(graph, -(part + 0.001), |id| one.trail.contains(&id));
        if short > 0.0 {
            break;
        }
    }
    Seen {
        number,
        ends: ends(graph, one),
        length: one.length,
        under,
        vehicles: Vec::new(),
    }
}
