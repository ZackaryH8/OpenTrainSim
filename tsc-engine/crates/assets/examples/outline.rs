//! Research tool: prints the field names of a SERZ file down to a depth, blobs by length.
//! `cargo run --release -p assets --example outline -- <file> [depth]`
use serz::{Element, Node};

fn show(e: &Element, depth: usize, max: usize) {
    for n in &e.children {
        let pad = "  ".repeat(depth);
        match n {
            Node::Element(c) => {
                println!("{pad}<{}> id={} n={}", c.name, c.id, c.child_count);
                if depth < max {
                    show(c, depth + 1, max);
                }
            }
            Node::Value { name, value } => println!("{pad}{name} = {value:?}"),
            Node::Array { name, array } => {
                println!(
                    "{pad}{name}[{:?}; {}]",
                    array.element_type,
                    array.values.len()
                )
            }
            Node::Reference { name, id } => println!("{pad}{name} -> #{id}"),
            Node::Nil => println!("{pad}nil"),
            Node::Blob(b) => println!("{pad}blob {} bytes", b.len()),
            Node::SizeHint(h) => println!("{pad}sizehint {h:?}"),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let doc = serz::read(&std::fs::read(&a[1]).unwrap()).unwrap().unwrap();
    println!("hint {:?} root {}", doc.size_hint, doc.root.name);
    show(&doc.root, 0, a.get(2).map_or(3, |d| d.parse().unwrap()));
}
