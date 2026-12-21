//! Finding things in a SERZ tree by name.

use std::collections::HashMap;

use crate::{Element, Node, Value};

/// Finds elements by id, so that references can be followed.
pub struct Ids<'a>(HashMap<u32, &'a Element>);

impl<'a> Ids<'a> {
    pub fn new(root: &'a Element) -> Self {
        let mut ids = HashMap::new();
        // The reader limits nesting, but an explicit stack costs nothing.
        let mut pending = vec![root];
        while let Some(element) = pending.pop() {
            if element.id != 0 {
                ids.entry(element.id).or_insert(element);
            }
            pending.extend(elements(element));
        }
        Self(ids)
    }

    /// The object held by field `name`, whether written in place or referred to.
    pub fn object(&self, element: &'a Element, name: &str) -> Option<&'a Element> {
        match field(element, name)? {
            Node::Reference { id, .. } => self.0.get(id).copied(),
            Node::Element(holder) => self.objects(holder).next(),
            _ => None,
        }
    }

    /// The objects in a list, following references.
    pub fn objects(&self, list: &'a Element) -> impl Iterator<Item = &'a Element> {
        list.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Reference { id, .. } => self.0.get(id).copied(),
            _ => None,
        })
    }
}

fn name(node: &Node) -> Option<&str> {
    match node {
        Node::Element(element) => Some(&element.name),
        Node::Value { name, .. } | Node::Array { name, .. } | Node::Reference { name, .. } => {
            Some(name)
        }
        Node::Nil | Node::Blob(_) | Node::SizeHint(_) => None,
    }
}

pub fn field<'a>(element: &'a Element, wanted: &str) -> Option<&'a Node> {
    element.children.iter().find(|n| name(n) == Some(wanted))
}

pub fn elements(element: &Element) -> impl DoubleEndedIterator<Item = &Element> {
    element.children.iter().filter_map(|node| match node {
        Node::Element(child) => Some(child),
        _ => None,
    })
}

/// The child element called `name`, which is how lists are stored.
pub fn list<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    match field(element, name)? {
        Node::Element(child) => Some(child),
        _ => None,
    }
}

pub fn blob(element: &Element) -> Option<&[u8]> {
    element.children.iter().find_map(|node| match node {
        Node::Blob(bytes) => Some(bytes.as_slice()),
        _ => None,
    })
}

pub fn value<'a>(element: &'a Element, name: &str) -> Option<&'a Value> {
    match field(element, name)? {
        Node::Value { value, .. } => Some(value),
        _ => None,
    }
}

/// The plain values of a list. Their own names carry no meaning.
pub fn values(list: &Element) -> impl Iterator<Item = &Value> {
    list.children.iter().filter_map(|node| match node {
        Node::Value { value, .. } => Some(value),
        _ => None,
    })
}

pub fn integer(value: &Value) -> Option<i64> {
    Some(match *value {
        Value::I8(v) => v.into(),
        Value::U8(v) => v.into(),
        Value::I16(v) => v.into(),
        Value::U16(v) => v.into(),
        Value::I32(v) => v.into(),
        Value::U32(v) => v.into(),
        Value::I64(v) => v,
        Value::U64(v) => v.try_into().ok()?,
        _ => return None,
    })
}

pub fn float(value: &Value) -> Option<f32> {
    match *value {
        Value::F32(v) => Some(v),
        Value::F64(v) => Some(v as f32),
        _ => None,
    }
}

pub fn string(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

pub fn text<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    value(element, name).and_then(string)
}

pub fn boolean(element: &Element, name: &str) -> Option<bool> {
    match value(element, name)? {
        Value::Bool(v) => Some(*v),
        _ => None,
    }
}

/// `N` floats, stored either as an array or as a nested object with an `Element` list.
pub fn floats<const N: usize>(node: &Node) -> Option<[f32; N]> {
    let collected: Vec<f32> = match node {
        Node::Array { array, .. } => array.values.iter().map(float).collect::<Option<_>>()?,
        Node::Element(element) => {
            if let Some(inner) = list(element, "Element") {
                values(inner).map(float).collect::<Option<_>>()?
            } else {
                // A field holding one object, such as `Point` > `cHcRVector4`.
                return elements(element)
                    .next()
                    .and_then(|inner| list(inner, "Element"))
                    .and_then(|inner| values(inner).map(float).collect::<Option<Vec<_>>>())
                    .and_then(|v| v.try_into().ok());
            }
        }
        _ => return None,
    };
    collected.try_into().ok()
}
