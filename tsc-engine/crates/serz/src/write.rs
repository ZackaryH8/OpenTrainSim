//! Writes a document as the binary SERZ format.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::{Array, Document, Element, MAX_DEPTH, Node, SizeHint, Value, ValueType};

const SLOTS: usize = 255;
const NEW_STRING: u16 = 65535;

/// Why a tree cannot be written as a SERZ file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteError {
    /// A count in the file is one byte, so an array holds at most 255 values.
    ArrayTooLong(usize),
    /// An array holds a value that is not of its element type.
    MixedArray,
    /// A blob is longer than a u32 can count.
    BlobTooLong,
    /// Elements are nested deeper than [`MAX_DEPTH`].
    TooDeep,
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArrayTooLong(n) => write!(f, "array of {n} values (at most 255)"),
            Self::MixedArray => f.write_str("array value does not match its element type"),
            Self::BlobTooLong => f.write_str("blob too long"),
            Self::TooDeep => f.write_str("elements nested too deeply"),
        }
    }
}

impl std::error::Error for WriteError {}

/// What a record repeats: its kind and the names or types stored with it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Shape {
    kind: u8,
    name: Option<Arc<str>>,
    ty: Option<ValueType>,
}

struct Writer {
    out: Vec<u8>,
    /// First index of each string, as the reader will number them.
    strings: HashMap<Arc<str>, usize>,
    string_count: usize,
    slot_of: HashMap<Shape, u8>,
    slots: Vec<Shape>,
    next_slot: usize,
}

/// Writes a document as a SERZ file.
///
/// Reading the result gives back the same document. A file written by the game comes back
/// byte for byte when it filled its tables the same way, which is checked by `serz check`.
pub fn write(document: &Document) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer {
        out: b"SERZ\x00\x00\x01\x00".to_vec(),
        strings: HashMap::new(),
        string_count: 0,
        slot_of: HashMap::new(),
        slots: Vec::new(),
        next_slot: 0,
    };
    if let Some(hint) = document.size_hint {
        w.size_hint(hint);
    }
    w.element(&document.root, 1)?;
    Ok(w.out)
}

impl Writer {
    fn element(&mut self, element: &Element, depth: usize) -> Result<(), WriteError> {
        if depth > MAX_DEPTH {
            return Err(WriteError::TooDeep);
        }
        let name = Some(Arc::clone(&element.name));
        self.record(b'P', name.clone(), None);
        self.u32(element.id);
        self.u32(element.child_count);
        for child in &element.children {
            self.node(child, depth)?;
        }
        self.record(b'p', name, None);
        Ok(())
    }

    fn node(&mut self, node: &Node, depth: usize) -> Result<(), WriteError> {
        match node {
            Node::Element(element) => self.element(element, depth + 1)?,
            Node::Value { name, value } => {
                self.record(b'V', Some(Arc::clone(name)), Some(type_of(value)));
                self.value(value);
            }
            Node::Array { name, array } => self.array(name, array)?,
            Node::Reference { name, id } => {
                self.record(b'R', Some(Arc::clone(name)), None);
                self.u32(*id);
            }
            Node::Nil => self.record(b'N', None, None),
            Node::Blob(bytes) => {
                let len = u32::try_from(bytes.len()).map_err(|_| WriteError::BlobTooLong)?;
                self.record(b'B', None, None);
                self.u32(len);
                self.out.extend_from_slice(bytes);
            }
            Node::SizeHint(hint) => self.size_hint(*hint),
        }
        Ok(())
    }

    fn array(&mut self, name: &Arc<str>, array: &Array) -> Result<(), WriteError> {
        let count = u8::try_from(array.values.len())
            .map_err(|_| WriteError::ArrayTooLong(array.values.len()))?;
        if array
            .values
            .iter()
            .any(|v| type_of(v) != array.element_type)
        {
            return Err(WriteError::MixedArray);
        }
        self.record(b'A', Some(Arc::clone(name)), Some(array.element_type));
        self.out.push(count);
        for value in &array.values {
            self.value(value);
        }
        Ok(())
    }

    fn size_hint(&mut self, hint: SizeHint) {
        self.record(b'C', None, None);
        self.out.push(hint.flag);
        self.u32(hint.size);
    }

    /// Starts a record: a repeat byte if the shape is still in the table, else the shape.
    fn record(&mut self, kind: u8, name: Option<Arc<str>>, ty: Option<ValueType>) {
        let shape = Shape { kind, name, ty };
        if let Some(&slot) = self.slot_of.get(&shape) {
            self.out.push(slot);
            return;
        }
        self.out.extend([255, kind]);
        if let Some(name) = &shape.name {
            self.string(name);
        }
        if let Some(ty) = shape.ty {
            self.string(type_name(ty));
        }
        let slot = self.next_slot;
        if self.slots.len() < SLOTS {
            self.slots.push(shape.clone());
        } else {
            let old = std::mem::replace(&mut self.slots[slot], shape.clone());
            // A shape can be in the table twice only if it was evicted and re-added.
            if self.slot_of.get(&old) == Some(&(slot as u8)) {
                self.slot_of.remove(&old);
            }
        }
        self.slot_of.insert(shape, slot as u8);
        self.next_slot = (slot + 1) % SLOTS;
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Bool(v) => self.out.push(u8::from(*v)),
            Value::I8(v) => self.out.extend(v.to_le_bytes()),
            Value::U8(v) => self.out.push(*v),
            Value::I16(v) => self.out.extend(v.to_le_bytes()),
            Value::U16(v) => self.out.extend(v.to_le_bytes()),
            Value::I32(v) => self.out.extend(v.to_le_bytes()),
            Value::U32(v) => self.u32(*v),
            Value::I64(v) => self.out.extend(v.to_le_bytes()),
            Value::U64(v) => self.out.extend(v.to_le_bytes()),
            Value::F32(v) => self.out.extend(v.to_le_bytes()),
            Value::F64(v) => self.out.extend(v.to_le_bytes()),
            Value::String(s) => self.string(s),
        }
    }

    fn string(&mut self, s: &Arc<str>) {
        if let Some(&index) = self.strings.get(s)
            && index < usize::from(NEW_STRING)
        {
            self.out.extend((index as u16).to_le_bytes());
            return;
        }
        // Strings past 65534 cannot be referred to, so they are written in full each time.
        self.out.extend(NEW_STRING.to_le_bytes());
        self.u32(s.chars().count() as u32);
        self.out.extend_from_slice(s.as_bytes());
        self.strings
            .entry(Arc::clone(s))
            .or_insert(self.string_count);
        self.string_count += 1;
    }

    fn u32(&mut self, n: u32) {
        self.out.extend(n.to_le_bytes());
    }
}

fn type_of(value: &Value) -> ValueType {
    match value {
        Value::Bool(_) => ValueType::Bool,
        Value::I8(_) => ValueType::I8,
        Value::U8(_) => ValueType::U8,
        Value::I16(_) => ValueType::I16,
        Value::U16(_) => ValueType::U16,
        Value::I32(_) => ValueType::I32,
        Value::U32(_) => ValueType::U32,
        Value::I64(_) => ValueType::I64,
        Value::U64(_) => ValueType::U64,
        Value::F32(_) => ValueType::F32,
        Value::F64(_) => ValueType::F64,
        Value::String(_) => ValueType::String,
    }
}

fn type_name(ty: ValueType) -> &'static Arc<str> {
    use std::sync::LazyLock;
    static NAMES: LazyLock<Vec<Arc<str>>> =
        LazyLock::new(|| ValueType::ALL.iter().map(|t| Arc::from(t.name())).collect());
    &NAMES[ValueType::ALL.iter().position(|t| *t == ty).unwrap_or(0)]
}
