//! Run every loose `.lua` script of an install through the host for a few seconds and group
//! the errors. Signals get a signal object with three links, everything else a vehicle.
//! Run: `cargo run -rp script --example run_scripts -- GAME/Assets GAME/Content`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use controls::{ControlSet, Difficulty, Lever, Notches, Setting};
use script::{
    ObjectRef, ScenarioState, ScriptHost, ScriptKind, SignalLink, SignalObject, VehicleObject,
};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("lua") {
            out.push(p);
        }
    }
}

fn main() {
    let mut files = Vec::new();
    for a in std::env::args().skip(1) {
        walk(Path::new(&a), &mut files);
    }
    let verbose = std::env::var("V").is_ok();
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut ran = 0;
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let src = String::from_utf8_lossy(&bytes).into_owned();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let scenario = ScenarioState::new().into_ref();
        let dir = path.parent().unwrap().to_path_buf();
        let mut host = ScriptHost::new(scenario.clone(), move |p| std::fs::read(dir.join(p)).ok());
        let (kind, owner): (ScriptKind, ObjectRef) = if src.contains("SendSignalMessage")
            || src.contains("OnSignalMessage")
            || src.contains("Set2DMapSignalState")
        {
            let mut s = SignalObject::new("sig1");
            s.links = vec![SignalLink::default(); 3];
            (ScriptKind::Scenery, s.into_ref())
        } else {
            let lever = Lever {
                difficulty: Difficulty::StopGo,
                speed: 1.0,
                notches: Notches::None,
                rest_in_notch: false,
                auto_release: false,
            };
            let names = [
                "Regulator",
                "Reverser",
                "TrainBrakeControl",
                "ThrottleAndBrake",
                "VirtualThrottle",
                "VirtualBrake",
                "Headlights",
                "Wipers",
            ];
            let set = ControlSet::new(
                names
                    .iter()
                    .map(|n| Setting::new(n, -1.0, 1.0, 0.0).with_lever(lever.clone()))
                    .collect(),
            );
            let mut v = VehicleObject::new(set);
            v.state.is_engine = true;
            v.state.total_mass = 80.0;
            (ScriptKind::Engine, v.into_ref())
        };
        let kind = if src.contains("function Setup") {
            ScriptKind::EngineSim
        } else {
            kind
        };
        ran += 1;
        if host.load(&name, &bytes, kind, Some(owner.clone())).is_err() {
            groups
                .entry("load failed".into())
                .or_default()
                .push(name.clone());
            continue;
        }
        for i in 0..200 {
            if i == 20 {
                owner.borrow_mut().call(
                    "",
                    "SetControlTargetValue",
                    &[
                        script::Value::str("Regulator"),
                        script::Value::Num(0.0),
                        script::Value::Num(1.0),
                    ],
                );
            }
            host.frame(1.0 / 60.0);
        }
        for line in host.take_log() {
            if line.contains(": Print")
                || !(line.contains("attempt")
                    || line.contains("error")
                    || line.contains("bad argument")
                    || line.contains(':'))
            {
                continue;
            }
            let msg = line.split_once(": ").map(|x| x.1).unwrap_or(&line);
            let key: String = msg
                .chars()
                .filter(|c| !c.is_ascii_digit())
                .take(70)
                .collect();
            groups.entry(key).or_default().push(name.clone());
            if verbose {
                println!("{name}: {line}");
            }
        }
    }
    println!("{ran} scripts run");
    for (k, v) in groups {
        let mut u = v.clone();
        u.dedup();
        println!("{:4}x {k}  e.g. {}", v.len(), u[0]);
    }
}
