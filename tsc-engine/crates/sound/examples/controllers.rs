//! Prints, for each sound control file, the controllers its loops, oneshots and modifiers read.
use std::collections::BTreeSet;

use sound::ProxyControl;

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(c) = ProxyControl::read(&bytes) else {
            println!("{path}: unreadable");
            continue;
        };
        let names: BTreeSet<_> = c
            .loops
            .iter()
            .map(|l| l.controller.as_str())
            .chain(c.oneshots.iter().map(|o| o.controller.as_str()))
            .chain(
                c.chains
                    .iter()
                    .flat_map(|x| x.modifiers.iter().map(|m| m.controller.as_str())),
            )
            .collect();
        println!(
            "{path}\n  {}",
            names.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
}
