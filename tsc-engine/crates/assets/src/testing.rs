//! Builds SERZ trees by hand.

use std::sync::Arc;

use serz::{Array, Element, Node, Value, ValueType};

pub fn element(name: &str, children: Vec<Node>) -> Node {
    element_with_id(name, 0, children)
}

pub fn element_with_id(name: &str, id: u32, children: Vec<Node>) -> Node {
    let child_count = children.len() as u32;
    Node::Element(Element {
        name: Arc::from(name),
        id,
        child_count,
        children,
    })
}

fn value(name: &str, value: Value) -> Node {
    Node::Value {
        name: Arc::from(name),
        value,
    }
}

pub fn number(name: &str, number: i32) -> Node {
    value(name, Value::I32(number))
}

pub fn float(name: &str, number: f32) -> Node {
    value(name, Value::F32(number))
}

pub fn flag(name: &str, flag: bool) -> Node {
    value(name, Value::Bool(flag))
}

pub fn text(name: &str, text: &str) -> Node {
    value(name, Value::String(Arc::from(text)))
}

pub fn floats(name: &str, numbers: &[f32]) -> Node {
    let values = numbers.iter().map(|&number| Value::F32(number)).collect();
    Node::Array {
        name: Arc::from(name),
        array: Array {
            element_type: ValueType::F32,
            values,
        },
    }
}

pub fn reference(name: &str, id: u32) -> Node {
    Node::Reference {
        name: Arc::from(name),
        id,
    }
}

pub fn blob(bytes: Vec<u8>) -> Node {
    Node::Blob(bytes)
}

/// Where the game is installed: `RAILWORKS_DIR`, or Steam's usual place.
pub fn game_dir() -> std::path::PathBuf {
    std::env::var_os("RAILWORKS_DIR").map_or_else(
        || {
            let home = std::env::var_os("HOME").unwrap_or_default();
            std::path::Path::new(&home).join(".local/share/Steam/steamapps/common/RailWorks")
        },
        Into::into,
    )
}
