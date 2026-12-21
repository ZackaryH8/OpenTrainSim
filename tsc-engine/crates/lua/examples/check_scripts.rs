//! Load every `.lua`, `.out` and `.luac` under the given folders and report the ones that fail.
//! Run: `cargo run -rp lua --example check_scripts -- GAME/Assets GAME/Content`

use std::path::Path;

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("lua" | "out" | "luac")
        ) {
            out.push(p);
        }
    }
}

/// A state where every unknown global is a function returning 0, so scripts run without the game.
fn stubbed() -> lua::Lua {
    let mut l = lua::Lua::new();
    l.out = Box::new(|_| {});
    let zero = l.native("stub", |_, _| Ok(vec![lua::Value::Num(0.0)]));
    for n in ["Call", "SysCall", "GetControlValue"] {
        l.set_global(n, zero.clone());
    }
    let meta = lua::new_table();
    let z2 = zero.clone();
    let index = l.native("stub_index", move |_, _| Ok(vec![z2.clone()]));
    meta.borrow_mut().set_str("__index", index);
    l.globals.borrow_mut().meta = Some(meta);
    l
}

fn main() {
    let mut files = Vec::new();
    let mut run = false;
    for a in std::env::args().skip(1) {
        if a == "--run" {
            run = true;
        } else {
            walk(Path::new(&a), &mut files);
        }
    }
    let mut run_errors = std::collections::BTreeMap::<String, usize>::new();
    let (mut ok, mut bad, mut compiled) = (0, 0, 0);
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut l = if run { stubbed() } else { lua::Lua::new() };
        match l.load(&bytes, &format!("@{}", path.display())) {
            Ok(func) => {
                ok += 1;
                if run {
                    let mut calls: Vec<(String, Vec<lua::Value>)> =
                        vec![("<chunk>".into(), vec![])];
                    calls.push(("Initialise".into(), vec![]));
                    calls.push(("Update".into(), vec![lua::Value::Num(0.016)]));
                    calls.push(("Setup".into(), vec![]));
                    for (name, args) in calls {
                        let fv = if name == "<chunk>" {
                            func.clone()
                        } else {
                            l.globals.borrow().get_str(&name)
                        };
                        if matches!(fv, lua::Value::Func(_))
                            && let Err(e) = l.call(fv, args)
                        {
                            let msg = e.text();
                            let key = msg.split_once(": ").map(|x| x.1.to_string()).unwrap_or(msg);
                            *run_errors.entry(format!("{name}: {key}")).or_default() += 1;
                            if std::env::var("V").is_ok() {
                                println!("{} {name}: {}", path.display(), e.text());
                            }
                        }
                    }
                }
                if bytes.starts_with(b"\x1bLua") {
                    compiled += 1;
                }
            }
            Err(e) => {
                bad += 1;
                println!("FAIL {}: {e}", path.display());
            }
        }
    }
    for (k, n) in &run_errors {
        println!("{n:5} {k}");
    }
    println!(
        "{} files: {ok} loaded ({compiled} compiled), {bad} failed",
        files.len()
    );
}
