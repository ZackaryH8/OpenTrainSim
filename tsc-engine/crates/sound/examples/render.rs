//! Renders a sound control file to a WAV file with a scripted controller sweep.
//!
//! `render <Assets dir> <file.proxyxml|.bin> <out.wav> [controller=start:end ...]`
//! Each controller moves linearly from start to end over 10 seconds. `ControllerName` values the
//! file's loops and oneshots read (for a diesel: `AudioRPM`, ...) are the ones worth sweeping.

use std::path::PathBuf;
use std::sync::Arc;

use sound::{Config, ProxyControl, Sample, SampleSource, SoundSystem, SourceState, write_wav};

struct Disk(PathBuf);

impl SampleSource for Disk {
    fn load(&self, path: &str) -> Option<Arc<Sample>> {
        let mut full = self.0.clone();
        for part in path.split(['\\', '/']) {
            full.push(part);
        }
        let bytes = std::fs::read(&full).ok()?;
        sound::decode(&bytes).ok().map(Arc::new)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: render <Assets dir> <control file> <out.wav> [name=start:end ...]");
        std::process::exit(2);
    }
    let control = ProxyControl::read(&std::fs::read(&args[1]).expect("read control file"))
        .expect("parse control file");
    let mut sweeps = Vec::new();
    for a in &args[3..] {
        let (name, range) = a.split_once('=').expect("name=start:end");
        let (s, e) = range.split_once(':').expect("start:end");
        sweeps.push((
            name.to_owned(),
            s.parse::<f32>().unwrap(),
            e.parse::<f32>().unwrap(),
        ));
    }
    let config = Config::default();
    let mut system = SoundSystem::new(config, Box::new(Disk(PathBuf::from(&args[0]))));
    let id = system.add_proxy(Arc::new(control), SourceState::default());
    for (n, s, _) in &sweeps {
        system.set_controller_both(id, n, *s);
    }
    let mut out = Vec::new();
    let block = 480; // 10 ms
    let blocks = 1000;
    for b in 0..blocks {
        let t = b as f32 / blocks as f32;
        for (n, s, e) in &sweeps {
            system.set_controller(id, n, s + (e - s) * t);
        }
        system.update(0.01);
        let mut buf = vec![0.0; block * 2];
        system.render(&mut buf);
        out.extend(buf);
        if b % 100 == 0 {
            eprintln!(
                "t={:>4.1}s playing: {:?}",
                b as f32 / 100.0,
                system.playing()
            );
        }
    }
    let file = std::fs::File::create(&args[2]).expect("create output");
    write_wav(std::io::BufWriter::new(file), config.sample_rate, &out).expect("write wav");
}
