//! Loads every signal and level crossing of a route, as the viewer does, then drives a train past
//! one crossing of every blueprint and prints what each does: its states, how its lamps flash, how far
//! its barriers move, what its sounds are told, and errors.
//!
//! `cargo run -rp signalling --example crossings -- <RailWorks> <route folder> [blueprint or script part]`

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use assets::Library;
use script::{ScenarioRef, ScenarioState};
use signalling::{PartId, Signalling, Train};
use world::{Route, TrackGraph};

const SPEED: f32 = 30.0;
const LENGTH: f32 = 160.0;
const STEP: f64 = 1.0 / 30.0;
/// Where the train starts and stops, metres before and after the crossing.
const RUN: [f32; 2] = [1500.0, 1000.0];

fn main() {
    let mut args = std::env::args().skip(1);
    let usage = "usage: crossings RAILWORKS ROUTE [PART]";
    let game = PathBuf::from(args.next().expect(usage));
    let route = Route::open(args.next().expect(usage)).expect("cannot open the route");
    let wanted = args.next().unwrap_or_default().to_lowercase();
    let library = Rc::new(Library::new(game.join("Assets")));
    let network = route.track().expect("cannot read the track");
    let graph = TrackGraph::new(&network);
    let setups = signalling::read_setups(&network, &library, |_, _| None);
    let crossings: Vec<_> = setups
        .signals
        .iter()
        .enumerate()
        .filter(|(_, setup)| !setup.crossing.is_empty())
        .map(|(number, setup)| {
            let script = setup.script.clone().unwrap_or_default();
            (number, setup.id.clone(), script, setup.crossing[0])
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
    sim.frame(STEP);
    let failed: BTreeSet<String> = errors(&mut sim).collect();
    println!(
        "{} level crossings, {} errors at load",
        crossings.len(),
        failed.len()
    );
    for line in failed.iter().take(10) {
        println!("  {line}");
    }

    let mut seen = HashSet::new();
    for (number, id, script, place) in crossings {
        if !script.to_lowercase().contains(&wanted) || !seen.insert(script.to_lowercase()) {
            continue;
        }
        println!("\n== {script} ({id})");
        let mut front = place;
        front.turn_round();
        let mut left = RUN[0] - front.advance(&graph, RUN[0]);
        front.turn_round();
        let mut trail = vec![front.ribbon];
        let mut time = 0.0;
        let mut state = 0;
        let mut lit: BTreeMap<(PartId, String), Vec<f64>> = BTreeMap::new();
        let mut poses: BTreeMap<(PartId, String), Vec<animation::NodePose>> = BTreeMap::new();
        let mut sounds = BTreeMap::new();
        let mut failed = BTreeSet::new();
        while left > -RUN[1] {
            if front.advance(&graph, SPEED * STEP as f32) > 0.0 {
                println!("  end of the track");
                break;
            }
            left -= SPEED * STEP as f32;
            time += STEP;
            if trail.last() != Some(&front.ribbon) {
                trail.push(front.ribbon);
            }
            sim.pass_train(
                0,
                &Train {
                    front,
                    length: LENGTH,
                    trail: &trail,
                    speed: SPEED,
                    class: 0,
                },
            );
            sim.frame(STEP);
            failed.extend(errors(&mut sim));
            let now = sim.map_states(number).unwrap().2;
            if now != state {
                println!("  {time:5.1} s, {left:5.0} m: state {now}");
                state = now;
            }
            sim.look(number, |look| {
                for (key, _) in look.nodes.iter().filter(|(_, shown)| **shown) {
                    lit.entry(key.clone()).or_default().push(time);
                }
                for (key, pose) in &look.moved {
                    let poses = poses.entry(key.clone()).or_default();
                    if poses.last() != Some(pose) {
                        poses.push(pose.clone());
                    }
                }
                for (key, &value) in &look.sounds {
                    if sounds.insert(key.clone(), value) != Some(value) {
                        println!(
                            "  {time:5.1} s, {left:5.0} m: {:?}:{} = {value}",
                            key.0, key.1
                        );
                    }
                }
            });
        }
        // Only one of each pair of lamps should be lit once they alternate.
        for ((child, node), times) in &lit {
            let flashes = times
                .windows(2)
                .filter(|t| t[1] - t[0] > 1.5 * STEP)
                .count()
                + 1;
            let seconds = times.len() as f64 * STEP;
            let other = node.replace("left", "right");
            let together = lit
                .get(&(child.clone(), other.clone()))
                .filter(|_| other != *node)
                .map(|others| {
                    let both = times.iter().filter(|time| others.contains(time)).count();
                    format!(", {:.1} s of it with the right one", both as f64 * STEP)
                })
                .unwrap_or_default();
            println!("  {child:?}:{node}: lit {flashes} times, {seconds:.1} s{together}");
        }
        let moving = poses.iter().filter(|(_, poses)| poses.len() > 2);
        for ((child, node), poses) in moving.take(4) {
            println!("  {child:?}:{node}: {} poses", poses.len());
        }
        for line in failed.iter().take(5) {
            println!("  error: {line}");
        }
    }
}

/// What went wrong since the last call, without what the scripts print.
fn errors(sim: &mut Signalling) -> impl Iterator<Item = String> + use<> {
    let bad = ["attempt to", "not found", "could not", "expected"];
    let lines = sim.take_log().into_iter();
    lines.filter(move |line| bad.iter().any(|text| line.contains(text)))
}
