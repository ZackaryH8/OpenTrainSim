//! Reads the binary SERZ format into a document (spec: `serz.md`).

use std::sync::Arc;

use crate::{Array, Document, Element, Error, ErrorKind, Node, SizeHint, Value, ValueType};

/// Deepest element nesting accepted. Dropping or walking a tree recurses, so without
/// a limit a hostile file could overflow the stack.
pub const MAX_DEPTH: usize = 256;

const VERSION: u32 = 65536;
const NEW_RECORD: u8 = 255;
const SLOTS: usize = 255;
const NEW_STRING: u16 = 65535;

type Result<T> = std::result::Result<T, Error>;

/// Reads a whole SERZ file.
///
/// Returns `Ok(None)` for a zero-length file: these ship with the game and mean "no data".
pub fn read(bytes: &[u8]) -> Result<Option<Document>> {
    if bytes.is_empty() {
        return Ok(None);
    }
    let mut reader = Reader {
        bytes,
        pos: 0,
        strings: Vec::new(),
        slots: Vec::new(),
        next_slot: 0,
    };
    reader.header()?;
    reader.document().map(Some)
}

/// The part of a record that is stored once and then repeated by slot number.
#[derive(Clone)]
enum Shape {
    Open(Arc<str>),
    Close(Arc<str>),
    Value(Arc<str>, ValueType),
    Array(Arc<str>, ValueType),
    Reference(Arc<str>),
    Nil,
    Blob,
    SizeHint,
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    strings: Vec<Arc<str>>,
    slots: Vec<Shape>,
    next_slot: usize,
}

fn fail<T>(offset: usize, kind: ErrorKind) -> Result<T> {
    Err(Error { offset, kind })
}

impl<'a> Reader<'a> {
    fn header(&mut self) -> Result<()> {
        if !self.bytes.starts_with(b"SERZ") {
            return fail(0, ErrorKind::BadMagic);
        }
        self.pos = 4;
        match self.u32()? {
            VERSION => Ok(()),
            other => fail(4, ErrorKind::UnsupportedVersion(other)),
        }
    }

    fn document(&mut self) -> Result<Document> {
        let first = self.pos;
        let mut size_hint = None;
        let mut root = None;
        let mut open: Vec<Element> = Vec::new();

        while self.pos < self.bytes.len() {
            let start = self.pos;
            let node = match self.shape()? {
                Shape::Open(name) => {
                    if open.is_empty() && root.is_some() {
                        return fail(start, ErrorKind::MultipleRoots);
                    }
                    if open.len() == MAX_DEPTH {
                        return fail(start, ErrorKind::TooDeep);
                    }
                    open.push(Element {
                        name,
                        id: self.u32()?,
                        child_count: self.u32()?,
                        children: Vec::new(),
                    });
                    continue;
                }
                Shape::Close(name) => {
                    let Some(element) = open.pop() else {
                        return fail(start, ErrorKind::UnexpectedClose);
                    };
                    if element.name != name {
                        return fail(
                            start,
                            ErrorKind::MismatchedClose {
                                open: element.name.to_string(),
                                close: name.to_string(),
                            },
                        );
                    }
                    if open.is_empty() {
                        root = Some(element);
                        continue;
                    }
                    Node::Element(element)
                }
                Shape::SizeHint => {
                    let hint = SizeHint {
                        flag: self.u8()?,
                        size: self.u32()?,
                    };
                    if start == first {
                        size_hint = Some(hint);
                        continue;
                    }
                    // The game discards a hint wherever it is; we keep it so nothing is lost.
                    Node::SizeHint(hint)
                }
                Shape::Value(name, ty) => Node::Value {
                    name,
                    value: self.value(ty)?,
                },
                Shape::Array(name, element_type) => {
                    let count = self.u8()?;
                    let values = (0..count)
                        .map(|_| self.value(element_type))
                        .collect::<Result<_>>()?;
                    Node::Array {
                        name,
                        array: Array {
                            element_type,
                            values,
                        },
                    }
                }
                Shape::Reference(name) => Node::Reference {
                    name,
                    id: self.u32()?,
                },
                Shape::Nil => Node::Nil,
                Shape::Blob => {
                    let len = self.u32()?;
                    Node::Blob(self.take(len as usize)?.to_vec())
                }
            };
            match open.last_mut() {
                Some(parent) => parent.children.push(node),
                None => return fail(start, ErrorKind::OutsideRoot),
            }
        }

        if !open.is_empty() {
            return fail(self.pos, ErrorKind::UnclosedElements(open.len()));
        }
        match root {
            Some(root) => Ok(Document { size_hint, root }),
            None => fail(self.pos, ErrorKind::NoRoot),
        }
    }

    /// Reads the start of a record: a new shape, which takes the next slot, or a repeat.
    fn shape(&mut self) -> Result<Shape> {
        let start = self.pos;
        let slot = self.u8()?;
        if slot != NEW_RECORD {
            return match self.slots.get(usize::from(slot)) {
                Some(shape) => Ok(shape.clone()),
                None => fail(start, ErrorKind::EmptySlot(slot)),
            };
        }
        let kind_pos = self.pos;
        let shape = match self.u8()? {
            b'P' => Shape::Open(self.string()?),
            b'p' => Shape::Close(self.string()?),
            b'V' => Shape::Value(self.string()?, self.value_type()?),
            b'A' => Shape::Array(self.string()?, self.value_type()?),
            b'R' => Shape::Reference(self.string()?),
            b'N' => Shape::Nil,
            b'B' => Shape::Blob,
            b'C' => Shape::SizeHint,
            other => return fail(kind_pos, ErrorKind::UnknownRecordKind(other)),
        };
        if self.slots.len() < SLOTS {
            self.slots.push(shape.clone());
        } else {
            self.slots[self.next_slot] = shape.clone();
        }
        self.next_slot = (self.next_slot + 1) % SLOTS;
        Ok(shape)
    }

    fn value_type(&mut self) -> Result<ValueType> {
        let start = self.pos;
        let name = self.string()?;
        match ValueType::from_name(&name) {
            Some(ty) => Ok(ty),
            None => fail(start, ErrorKind::UnknownValueType(name.to_string())),
        }
    }

    fn value(&mut self, ty: ValueType) -> Result<Value> {
        Ok(match ty {
            // Any byte other than 0 is true, as in the game.
            ValueType::Bool => Value::Bool(self.u8()? != 0),
            ValueType::I8 => Value::I8(i8::from_le_bytes(self.array()?)),
            ValueType::U8 => Value::U8(self.u8()?),
            ValueType::I16 => Value::I16(i16::from_le_bytes(self.array()?)),
            ValueType::U16 => Value::U16(self.u16()?),
            ValueType::I32 => Value::I32(i32::from_le_bytes(self.array()?)),
            ValueType::U32 => Value::U32(self.u32()?),
            ValueType::I64 => Value::I64(i64::from_le_bytes(self.array()?)),
            ValueType::U64 => Value::U64(u64::from_le_bytes(self.array()?)),
            ValueType::F32 => Value::F32(f32::from_le_bytes(self.array()?)),
            ValueType::F64 => Value::F64(f64::from_le_bytes(self.array()?)),
            ValueType::String => Value::String(self.string()?),
        })
    }

    fn string(&mut self) -> Result<Arc<str>> {
        let start = self.pos;
        let index = self.u16()?;
        if index != NEW_STRING {
            return match self.strings.get(usize::from(index)) {
                Some(string) => Ok(Arc::clone(string)),
                None => fail(start, ErrorKind::UnknownString(index)),
            };
        }
        let chars = self.u32()?;
        let text = self.utf8(chars)?;
        // Strings past number 65534 are legal but a u16 can't refer to them.
        let string: Arc<str> = text.into();
        self.strings.push(Arc::clone(&string));
        Ok(string)
    }

    /// Reads `chars` characters (not bytes) of UTF-8.
    fn utf8(&mut self, chars: u32) -> Result<&'a str> {
        let start = self.pos;
        let rest = &self.bytes[start..];
        let mut len = 0;
        for _ in 0..chars {
            len += match rest.get(len) {
                None => return fail(start + len, ErrorKind::UnexpectedEnd),
                Some(0x00..=0x7F) => 1,
                Some(0xC2..=0xDF) => 2,
                Some(0xE0..=0xEF) => 3,
                Some(0xF0..=0xF4) => 4,
                Some(_) => return fail(start + len, ErrorKind::InvalidUtf8),
            };
        }
        let raw = self.take(len)?;
        std::str::from_utf8(raw).or_else(|e| fail(start + e.valid_up_to(), ErrorKind::InvalidUtf8))
    }

    fn u8(&mut self) -> Result<u8> {
        self.array().map(u8::from_le_bytes)
    }

    fn u16(&mut self) -> Result<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let start = self.pos;
        let Some(bytes) = self.bytes[start..].first_chunk::<N>() else {
            return fail(start, ErrorKind::UnexpectedEnd);
        };
        self.pos += N;
        Ok(*bytes)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let start = self.pos;
        let Some(bytes) = self.bytes[start..].get(..len) else {
            return fail(start, ErrorKind::UnexpectedEnd);
        };
        self.pos += len;
        Ok(bytes)
    }
}
