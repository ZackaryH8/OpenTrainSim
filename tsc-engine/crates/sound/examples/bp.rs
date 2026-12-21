//! Prints the leaf values of a SERZ file as `path = value`.
use serz::{Element, Node};

fn walk(e: &Element, path: &str, out: &mut Vec<String>) {
    let here = format!("{path}/{}", e.name);
    for c in &e.children {
        match c {
            Node::Element(x) => walk(x, &here, out),
            Node::Value { name, value } => out.push(format!("{here}/{name} = {value:?}")),
            _ => {}
        }
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("file");
    let doc = serz::read(&std::fs::read(path).unwrap()).unwrap().unwrap();
    let mut out = Vec::new();
    walk(&doc.root, "", &mut out);
    for l in out {
        println!("{l}");
    }
}
