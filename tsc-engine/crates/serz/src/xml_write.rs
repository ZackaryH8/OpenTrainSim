//! Writes a document as XML.

use std::fmt::Write;

use crate::{Array, Document, Element, Node, Value};

const NAMESPACE: &str = "http://www.kuju.com/TnT/2003/Delta";

/// Writes a document in the XML form the game's converter uses, so that [`read_xml`](crate::read_xml)
/// reads it back. Size hints are left out, as the converter does.
pub fn write_xml(document: &Document) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    element(&mut out, &document.root, 0, true);
    out
}

fn element(out: &mut String, e: &Element, depth: usize, root: bool) {
    let name = xml_name(&e.name);
    indent(out, depth);
    let _ = write!(out, "<{name}");
    if root {
        let _ = write!(out, " xmlns:d=\"{NAMESPACE}\" d:version=\"1.0\"");
    }
    if e.id != 0 {
        let _ = write!(out, " d:id=\"{}\"", e.id);
    }
    let children: Vec<&Node> = e
        .children
        .iter()
        .filter(|n| !matches!(n, Node::SizeHint(_)))
        .collect();
    if children.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for child in children {
        node(out, child, depth + 1);
    }
    indent(out, depth);
    let _ = writeln!(out, "</{name}>");
}

fn node(out: &mut String, n: &Node, depth: usize) {
    match n {
        Node::Element(e) => element(out, e, depth, false),
        Node::Value { name, value } => {
            indent(out, depth);
            let name = xml_name(name);
            let _ = write!(out, "<{name} d:type=\"{}\"", value_type(value));
            if let Value::F32(v) = value {
                alt(out, f64::from(*v));
            } else if let Value::F64(v) = value {
                alt(out, *v);
            }
            out.push('>');
            text(out, value);
            let _ = writeln!(out, "</{name}>");
        }
        Node::Array { name, array } => array_node(out, name, array, depth),
        Node::Reference { name, id } => {
            indent(out, depth);
            let name = xml_name(name);
            let _ = writeln!(out, "<{name} d:type=\"ref\">{id}</{name}>");
        }
        Node::Nil => {
            indent(out, depth);
            out.push_str("<d:nil/>\n");
        }
        Node::Blob(bytes) => {
            indent(out, depth);
            let _ = write!(out, "<d:blob d:size=\"{}\">", bytes.len());
            for (i, chunk) in bytes.chunks(8).enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                for b in chunk {
                    let _ = write!(out, "{b:02x}");
                }
            }
            out.push_str("</d:blob>\n");
        }
        Node::SizeHint(_) => {}
    }
}

fn array_node(out: &mut String, name: &str, array: &Array, depth: usize) {
    indent(out, depth);
    let name = xml_name(name);
    let _ = write!(
        out,
        "<{name} d:numElements=\"{}\" d:elementType=\"{}\">",
        array.values.len(),
        array.element_type.name()
    );
    for (i, v) in array.values.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        text(out, v);
    }
    let _ = writeln!(out, "</{name}>");
}

fn alt(out: &mut String, v: f64) {
    out.push_str(" d:alt_encoding=\"");
    for b in v.to_le_bytes() {
        let _ = write!(out, "{b:02X}");
    }
    out.push_str("\" d:precision=\"string\"");
}

fn value_type(v: &Value) -> &'static str {
    use crate::ValueType as T;
    match v {
        Value::Bool(_) => T::Bool,
        Value::I8(_) => T::I8,
        Value::U8(_) => T::U8,
        Value::I16(_) => T::I16,
        Value::U16(_) => T::U16,
        Value::I32(_) => T::I32,
        Value::U32(_) => T::U32,
        Value::I64(_) => T::I64,
        Value::U64(_) => T::U64,
        Value::F32(_) => T::F32,
        Value::F64(_) => T::F64,
        Value::String(_) => T::String,
    }
    .name()
}

fn text(out: &mut String, v: &Value) {
    let _ = match v {
        Value::Bool(v) => write!(out, "{}", u8::from(*v)),
        Value::I8(v) => write!(out, "{v}"),
        Value::U8(v) => write!(out, "{v}"),
        Value::I16(v) => write!(out, "{v}"),
        Value::U16(v) => write!(out, "{v}"),
        Value::I32(v) => write!(out, "{v}"),
        Value::U32(v) => write!(out, "{v}"),
        Value::I64(v) => write!(out, "{v}"),
        Value::U64(v) => write!(out, "{v}"),
        Value::F32(v) => write!(out, "{v}"),
        Value::F64(v) => write!(out, "{v}"),
        Value::String(s) => {
            for c in s.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    '\r' => out.push_str("&#13;"),
                    c => out.push(c),
                }
            }
            Ok(())
        }
    };
}

fn xml_name(name: &str) -> String {
    if name.is_empty() {
        "e".into()
    } else {
        name.replace("::", "-")
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push('\t');
    }
}
