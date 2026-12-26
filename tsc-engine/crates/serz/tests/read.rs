//! Reader tests on hand-made files.

use serz::{Array, Document, Element, ErrorKind, MAX_DEPTH, Node, SizeHint, Value, ValueType};

/// Builds a file by hand, one field at a time.
#[derive(Clone)]
struct File(Vec<u8>);

impl File {
    fn new() -> Self {
        Self(b"SERZ\x00\x00\x01\x00".to_vec())
    }
    fn raw(mut self, bytes: &[u8]) -> Self {
        self.0.extend(bytes);
        self
    }
    fn u32(self, n: u32) -> Self {
        self.raw(&n.to_le_bytes())
    }
    /// A new record of this kind.
    fn new_record(self, kind: u8) -> Self {
        self.raw(&[255, kind])
    }
    /// A new string.
    fn text(self, s: &str) -> Self {
        self.raw(&[255, 255])
            .u32(s.chars().count() as u32)
            .raw(s.as_bytes())
    }
    /// An earlier string.
    fn index(self, i: u16) -> Self {
        self.raw(&i.to_le_bytes())
    }
    /// Opens element "r" (string 0, slot 0) as the root.
    fn root() -> Self {
        Self::new().new_record(b'P').text("r").u32(0).u32(0)
    }
    /// Closes "r" with a new record.
    fn close_root(self) -> Self {
        self.new_record(b'p').index(0)
    }
    fn doc(&self) -> Document {
        serz::read(&self.0).unwrap().unwrap()
    }
    fn children(&self) -> Vec<Node> {
        self.doc().root.children
    }
    fn error(&self) -> ErrorKind {
        serz::read(&self.0).unwrap_err().kind
    }
}

fn value(name: &str, value: Value) -> Node {
    Node::Value {
        name: name.into(),
        value,
    }
}

#[test]
fn empty_file_is_no_data() {
    assert_eq!(serz::read(b""), Ok(None));
}

#[test]
fn bad_headers() {
    let kind = |b: &[u8]| serz::read(b).unwrap_err().kind;
    assert_eq!(kind(b"<?xml"), ErrorKind::BadMagic);
    assert_eq!(kind(b"SER"), ErrorKind::BadMagic);
    assert_eq!(kind(b"SERZ\x00"), ErrorKind::UnexpectedEnd);
    assert_eq!(
        kind(b"SERZ\x00\x00\x02\x00"),
        ErrorKind::UnsupportedVersion(131072)
    );
    assert_eq!(File::new().error(), ErrorKind::NoRoot);
}

#[test]
fn nested_elements_ids_and_advisory_child_count() {
    let file = File::new()
        .new_record(b'P')
        .text("cA::cB")
        .u32(7)
        .u32(99)
        .new_record(b'P')
        .text("")
        .u32(0)
        .u32(0)
        .new_record(b'p')
        .index(1)
        .new_record(b'p')
        .index(0);
    let expected = Element {
        name: "cA::cB".into(),
        id: 7,
        child_count: 99,
        children: vec![Node::Element(Element {
            name: "".into(),
            id: 0,
            child_count: 0,
            children: vec![],
        })],
    };
    assert_eq!(
        file.doc(),
        Document {
            size_hint: None,
            root: expected
        }
    );
}

#[test]
fn an_element_keeps_its_opening_name_whatever_closes_it() {
    // "a" is closed as "b", then the root as "x"; what follows "a" is still in the root.
    let doc = File::root()
        .new_record(b'P')
        .text("a")
        .u32(0)
        .u32(0)
        .new_record(b'p')
        .text("b")
        .new_record(b'N')
        .new_record(b'p')
        .text("x")
        .doc();
    assert_eq!(&*doc.root.name, "r");
    let [Node::Element(inner), Node::Nil] = &doc.root.children[..] else {
        panic!("{:?}", doc.root.children);
    };
    assert_eq!(&*inner.name, "a");
}

#[test]
fn every_value_type() {
    let cases: [(&str, &[u8], Value); 11] = [
        ("bool", &[1], Value::Bool(true)),
        ("sInt8", &[0xFE], Value::I8(-2)),
        ("sUInt8", &[0xFE], Value::U8(254)),
        ("sInt16", &[0xFE, 0xFF], Value::I16(-2)),
        ("sUInt16", &[1, 2], Value::U16(0x0201)),
        ("sInt32", &[0xFE, 0xFF, 0xFF, 0xFF], Value::I32(-2)),
        ("sUInt32", &[1, 2, 3, 4], Value::U32(0x04030201)),
        (
            "sInt64",
            &[0xFE, 255, 255, 255, 255, 255, 255, 255],
            Value::I64(-2),
        ),
        (
            "sUInt64",
            &[1, 2, 3, 4, 5, 6, 7, 8],
            Value::U64(0x0807060504030201),
        ),
        ("sFloat32", &[0, 0, 0xC0, 0x3F], Value::F32(1.5)),
        ("sFloat64", &[0, 0, 0, 0, 0, 0, 0xF8, 0x3F], Value::F64(1.5)),
    ];
    for (ty, bytes, expected) in cases {
        let file = File::root()
            .new_record(b'V')
            .text("v")
            .text(ty)
            .raw(bytes)
            .close_root();
        assert_eq!(file.children(), [value("v", expected)], "{ty}");
    }
}

#[test]
fn strings_share_one_table_and_lengths_count_characters() {
    // Strings: 0 "r", 1 "Señal", 2 "cDeltaString", 3 "x€😀".
    let file = File::root()
        .new_record(b'V')
        .text("Señal")
        .text("cDeltaString")
        .text("x€😀")
        .raw(&[1]) // repeat the value record
        .index(3)
        .raw(&[1])
        .index(1) // a value that reuses a name
        .new_record(b'V')
        .index(3) // a name that reuses a value
        .index(2)
        .index(0)
        .close_root();
    let s = |s: &str| Value::String(s.into());
    assert_eq!(
        file.children(),
        [
            value("Señal", s("x€😀")),
            value("Señal", s("x€😀")),
            value("Señal", s("Señal")),
            value("x€😀", s("r")),
        ]
    );
}

#[test]
fn arrays() {
    let file = File::root()
        .new_record(b'A')
        .text("a")
        .text("sInt16")
        .raw(&[2, 1, 0, 0xFF, 0xFF])
        .raw(&[1, 0]) // repeat, empty
        .new_record(b'A')
        .index(1)
        .text("cDeltaString")
        .raw(&[2])
        .text("s")
        .index(4)
        .close_root();
    let array = |element_type, values| Node::Array {
        name: "a".into(),
        array: Array {
            element_type,
            values,
        },
    };
    let s = Value::String("s".into());
    assert_eq!(
        file.children(),
        [
            array(ValueType::I16, vec![Value::I16(1), Value::I16(-1)]),
            array(ValueType::I16, vec![]),
            array(ValueType::String, vec![s.clone(), s]),
        ]
    );
}

#[test]
fn references_nil_and_blobs_including_repeats() {
    let file = File::root()
        .new_record(b'R') // slot 1
        .text("ref")
        .u32(42)
        .new_record(b'N') // slot 2
        .new_record(b'B') // slot 3
        .u32(3)
        .raw(&[255, 0, 10])
        .raw(&[1])
        .u32(0)
        .raw(&[2])
        .raw(&[3])
        .u32(0)
        .close_root();
    let reference = |id| Node::Reference {
        name: "ref".into(),
        id,
    };
    assert_eq!(
        file.children(),
        [
            reference(42),
            Node::Nil,
            Node::Blob(vec![255, 0, 10]),
            reference(0),
            Node::Nil,
            Node::Blob(vec![]),
        ]
    );
}

#[test]
fn size_hint_comes_first_and_takes_a_slot() {
    let file = File::new()
        .new_record(b'C')
        .raw(&[0])
        .u32(1234)
        .new_record(b'P') // slot 1
        .text("r")
        .u32(0)
        .u32(0)
        .raw(&[1])
        .u32(5)
        .u32(0)
        .new_record(b'p') // slot 2
        .index(0)
        .raw(&[2]);
    let doc = file.doc();
    assert_eq!(
        doc.size_hint,
        Some(SizeHint {
            flag: 0,
            size: 1234
        })
    );
    assert_eq!(doc.root.children.len(), 1);

    let after_root = File::root().close_root().new_record(b'C').raw(&[0]).u32(0);
    assert_eq!(after_root.error(), ErrorKind::OutsideRoot);
}

#[test]
fn size_hint_inside_an_element() {
    let file = File::root().new_record(b'C').raw(&[0]).u32(4).close_root();
    assert_eq!(file.doc().size_hint, None);
    assert_eq!(
        file.children(),
        [Node::SizeHint(SizeHint { flag: 0, size: 4 })]
    );
}

#[test]
fn any_nonzero_bool_is_true() {
    let file = File::root()
        .new_record(b'V')
        .text("v")
        .text("bool")
        .raw(&[128, 1, 0])
        .close_root();
    assert_eq!(
        file.children(),
        [
            value("v", Value::Bool(true)),
            value("v", Value::Bool(false))
        ]
    );
}

#[test]
fn record_table_wraps_after_255_new_records() {
    // Slot 0 is the root's open record; fill slots 1-254 with references a1-a254.
    let mut file = File::root();
    for i in 1..=254 {
        file = file.new_record(b'R').text(&format!("a{i}")).u32(i);
    }
    // Slot 0 still holds the open record: use it, then close with record 255,
    // which overwrites it.
    let file = file
        .raw(&[254])
        .u32(1000)
        .raw(&[0])
        .u32(0)
        .u32(0)
        .new_record(b'p')
        .index(0)
        .raw(&[1]) // slot 1 is untouched
        .u32(1001)
        .new_record(b'N') // record 256 overwrites slot 1
        .raw(&[1])
        .raw(&[0]); // slot 0 now closes the root
    let children = file.children();
    let reference = |name: &str, id| Node::Reference {
        name: name.into(),
        id,
    };
    assert_eq!(children.len(), 259);
    assert_eq!(children[254], reference("a254", 1000));
    assert!(matches!(children[255], Node::Element(_)));
    assert_eq!(
        children[256..],
        [reference("a1", 1001), Node::Nil, Node::Nil]
    );
}

#[test]
fn bad_records() {
    let root = File::root;
    assert_eq!(
        root().new_record(b'Z').error(),
        ErrorKind::UnknownRecordKind(b'Z')
    );
    assert_eq!(root().raw(&[1]).error(), ErrorKind::EmptySlot(1));
    assert_eq!(
        root().new_record(b'p').index(1).error(),
        ErrorKind::UnknownString(1)
    );
    assert_eq!(
        root().new_record(b'V').text("v").text("sInt128").error(),
        ErrorKind::UnknownValueType("sInt128".into())
    );
    assert_eq!(
        root().new_record(b'B').u32(u32::MAX).error(),
        ErrorKind::UnexpectedEnd
    );
}

#[test]
fn bad_strings() {
    let string = |chars, bytes: &[u8]| {
        File::new()
            .new_record(b'P')
            .raw(&[255, 255])
            .u32(chars)
            .raw(bytes)
            .error()
    };
    assert_eq!(string(u32::MAX, b"abc"), ErrorKind::UnexpectedEnd);
    assert_eq!(string(1, &[0xC3]), ErrorKind::UnexpectedEnd);
    assert_eq!(string(1, &[0x80]), ErrorKind::InvalidUtf8);
    assert_eq!(string(1, &[0xC3, b'a']), ErrorKind::InvalidUtf8);
}

#[test]
fn bad_structure() {
    assert_eq!(File::root().error(), ErrorKind::UnclosedElements(1));
    let closed = File::root().close_root();
    assert_eq!(closed.clone().raw(&[1]).error(), ErrorKind::UnexpectedClose);
    assert_eq!(
        closed.clone().raw(&[0]).u32(0).u32(0).error(),
        ErrorKind::MultipleRoots
    );
    assert_eq!(closed.new_record(b'N').error(), ErrorKind::OutsideRoot);
}

#[test]
fn nesting_is_limited() {
    let nested = |depth: usize| {
        let mut file = File::root();
        for _ in 1..depth {
            file = file.raw(&[0]).u32(0).u32(0);
        }
        file = file.close_root();
        for _ in 1..depth {
            file = file.raw(&[1]);
        }
        file
    };
    nested(MAX_DEPTH).doc();
    assert_eq!(nested(MAX_DEPTH + 1).error(), ErrorKind::TooDeep);
}

#[test]
fn errors_say_where() {
    let error = serz::read(&File::root().raw(&[9]).0).unwrap_err();
    assert_eq!(error.offset, 25);
    assert_eq!(
        error.to_string(),
        "repeat of empty record slot 9 at byte 25"
    );
}

#[test]
fn damaged_files_never_panic() {
    let file = File::root()
        .new_record(b'V')
        .text("Señal")
        .text("cDeltaString")
        .text("x")
        .new_record(b'A')
        .text("a")
        .text("sFloat32")
        .raw(&[1, 0, 0, 0, 0])
        .new_record(b'B')
        .u32(2)
        .raw(&[1, 2])
        .close_root()
        .0;
    for len in 1..file.len() {
        assert!(serz::read(&file[..len]).is_err(), "cut to {len} bytes");
    }
    for i in 0..file.len() {
        for byte in 0..=255 {
            let mut damaged = file.clone();
            damaged[i] = byte;
            let _ = serz::read(&damaged);
        }
    }
}
