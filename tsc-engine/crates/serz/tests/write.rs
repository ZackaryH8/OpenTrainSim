//! Writer tests: round trips through bytes and XML.

use std::sync::Arc;

use serz::{Array, Document, Element, Node, SizeHint, Value, ValueType, WriteError};

fn value(name: &str, value: Value) -> Node {
    Node::Value {
        name: name.into(),
        value,
    }
}

fn element(name: &str, id: u32, children: Vec<Node>) -> Element {
    Element {
        name: name.into(),
        id,
        child_count: children.len() as u32,
        children,
    }
}

fn sample() -> Document {
    let list = element(
        "List",
        0,
        (0..300)
            .map(|i| Node::Element(element("", 0, vec![value("N", Value::I32(i))])))
            .collect(),
    );
    Document {
        size_hint: Some(SizeHint { flag: 0, size: 4 }),
        root: element(
            "cA::cB",
            7,
            vec![
                value("Flag", Value::Bool(true)),
                value("Float", Value::F32(1.5)),
                value("Double", Value::F64(-2.25)),
                value("Big", Value::U64(u64::MAX)),
                value("Text", Value::String("Señal & <co>".into())),
                value("Same", Value::String("Señal & <co>".into())),
                Node::Array {
                    name: "M".into(),
                    array: Array {
                        element_type: ValueType::F32,
                        values: vec![Value::F32(1.0), Value::F32(2.5)],
                    },
                },
                Node::Array {
                    name: "Empty".into(),
                    array: Array {
                        element_type: ValueType::U8,
                        values: vec![],
                    },
                },
                Node::Reference {
                    name: "R".into(),
                    id: 7,
                },
                Node::Nil,
                Node::Blob(vec![0, 255, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
                Node::Element(list),
                Node::Element(element("Last", 9, vec![])),
            ],
        ),
    }
}

#[test]
fn bytes_round_trip() {
    let doc = sample();
    let bytes = serz::write(&doc).unwrap();
    assert_eq!(serz::read(&bytes).unwrap().unwrap(), doc);
    // Writing what was read gives the same bytes.
    let again = serz::write(&serz::read(&bytes).unwrap().unwrap()).unwrap();
    assert_eq!(again, bytes);
}

#[test]
fn repeats_are_used() {
    let doc = Document {
        size_hint: None,
        root: element("r", 0, (0..10).map(|i| value("v", Value::I32(i))).collect()),
    };
    let bytes = serz::write(&doc).unwrap();
    // Header, open r (new), one new value record, nine repeats of 1 + 4 bytes, close r (new).
    let one_new = 2 + 2 + 4 + 1 + 2 + 4 + 2 + 4 + 4; // marker,kind,name, "sInt32", ...
    assert!(bytes.len() < one_new * 3 + 9 * 5 + 20, "{}", bytes.len());
}

#[test]
fn record_table_wraps_after_255_shapes() {
    // 600 differently named values, then the first name again: its slot is long gone.
    let mut children: Vec<Node> = (0..600)
        .map(|i| value(&format!("n{i}"), Value::U8(1)))
        .collect();
    children.push(value("n0", Value::U8(2)));
    children.push(value("n599", Value::U8(3)));
    let doc = Document {
        size_hint: None,
        root: element("r", 0, children),
    };
    let bytes = serz::write(&doc).unwrap();
    assert_eq!(serz::read(&bytes).unwrap().unwrap(), doc);
}

#[test]
fn many_strings_past_the_index_limit() {
    let children: Vec<Node> = (0..70_000)
        .map(|i| value("s", Value::String(Arc::from(format!("string {i}")))))
        .chain([value("s", Value::String("string 69999".into()))])
        .collect();
    let doc = Document {
        size_hint: None,
        root: element("r", 0, children),
    };
    let bytes = serz::write(&doc).unwrap();
    assert_eq!(serz::read(&bytes).unwrap().unwrap(), doc);
}

#[test]
fn unwritable_trees_are_errors() {
    let wrap = |node| Document {
        size_hint: None,
        root: element("r", 0, vec![node]),
    };
    let long = Node::Array {
        name: "A".into(),
        array: Array {
            element_type: ValueType::U8,
            values: vec![Value::U8(0); 256],
        },
    };
    assert_eq!(serz::write(&wrap(long)), Err(WriteError::ArrayTooLong(256)));
    let mixed = Node::Array {
        name: "A".into(),
        array: Array {
            element_type: ValueType::U8,
            values: vec![Value::I8(0)],
        },
    };
    assert_eq!(serz::write(&wrap(mixed)), Err(WriteError::MixedArray));
}

#[test]
fn xml_round_trip() {
    let mut doc = sample();
    doc.size_hint = None;
    let xml = serz::write_xml(&doc);
    let back = serz::read_xml(&xml).unwrap().unwrap();
    // Names that are empty come back as such; the 300 list children keep their order.
    assert_eq!(back, doc, "{xml}");
}

#[test]
fn xml_looks_like_the_converters() {
    let doc = Document {
        size_hint: None,
        root: element("a::cRoot", 3, vec![value("F", Value::F32(1.5)), Node::Nil]),
    };
    let xml = serz::write_xml(&doc);
    assert!(xml.contains(
        "<a-cRoot xmlns:d=\"http://www.kuju.com/TnT/2003/Delta\" d:version=\"1.0\" d:id=\"3\">"
    ));
    assert!(
        xml.contains("d:alt_encoding=\"000000000000F83F\" d:precision=\"string\">1.5</F>"),
        "{xml}"
    );
    assert!(xml.contains("<d:nil/>"));
}
