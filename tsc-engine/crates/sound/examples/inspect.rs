//! Prints what a sound control file contains.
use sound::ProxyControl;
fn main() {
    let path = std::env::args().nth(1).expect("control file");
    let c = ProxyControl::read(&std::fs::read(path).unwrap()).unwrap();
    println!(
        "{} {:?} act={} sounds={} curves={} chains={} groups={} loops={} oneshots={}",
        c.class,
        c.revision,
        c.activation_distance,
        c.sounds.len(),
        c.curves.len(),
        c.chains.len(),
        c.groups.len(),
        c.loops.len(),
        c.oneshots.len()
    );
    println!(
        "ambient loops {:?}\nambient oneshots {:?}",
        c.ambient_loops, c.ambient_oneshots
    );
    for l in c.loops.iter().take(8) {
        println!("loop {:?}", l);
    }
    for s in c.sounds.iter().take(3) {
        println!("sound {:?}", s);
    }
}
