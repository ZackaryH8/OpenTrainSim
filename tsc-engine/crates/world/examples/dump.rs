//! Prints a SERZ file as an indented tree: `dump FILE [FILTER]`.
use serz::{Element, Node};

fn show(e: &Element, depth: usize) {
    println!("{}{} #{}", "  ".repeat(depth), e.name, e.id);
    for n in &e.children {
        match n {
            Node::Element(c) => show(c, depth + 1),
            Node::Value { name, value } => println!("{}{name} = {value:?}", "  ".repeat(depth + 1)),
            Node::Array { name, array } => {
                println!("{}{name} = {:?}", "  ".repeat(depth + 1), array.values)
            }
            Node::Reference { name, id } => println!("{}{name} -> #{id}", "  ".repeat(depth + 1)),
            _ => {}
        }
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("file");
    let bytes = std::fs::read(path).expect("read");
    let text;
    let doc = if bytes.starts_with(b"SERZ") {
        serz::read(&bytes).expect("parse")
    } else {
        text = String::from_utf8(bytes).expect("utf8");
        serz::read_xml(&text).expect("parse")
    };
    show(&doc.expect("empty").root, 0);
}
