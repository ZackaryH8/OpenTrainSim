//! The tree a SERZ file is read into: documents, elements, arrays and values.

use std::sync::Arc;

/// A whole SERZ file.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// The size hint before the root element, if any.
    pub size_hint: Option<SizeHint>,
    pub root: Element,
}

/// An optional size record. Its meaning is only known for textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeHint {
    /// 0 in every file seen.
    pub flag: u8,
    pub size: u32,
}

/// Names and string values are shared, because the format stores each one once.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// May be empty, which is usual for list elements.
    pub name: Arc<str>,
    /// Target for [`Node::Reference`]; 0 means the element has no id.
    pub id: u32,
    /// The count stored in the file. Advisory: it can differ from `children.len()`.
    pub child_count: u32,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Value {
        name: Arc<str>,
        value: Value,
    },
    Array {
        name: Arc<str>,
        array: Array,
    },
    /// Points at the element with this id in the same file; 0 is null.
    Reference {
        name: Arc<str>,
        id: u32,
    },
    Nil,
    Blob(Vec<u8>),
    /// Most files that have a size hint put it before the root element instead.
    SizeHint(SizeHint),
}

/// Every value has type `element_type`, which is kept so empty arrays have a type.
#[derive(Debug, Clone, PartialEq)]
pub struct Array {
    pub element_type: ValueType,
    pub values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F32(f32),
    F64(f64),
    String(Arc<str>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueType {
    Bool,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    String,
}

impl ValueType {
    pub(crate) const ALL: [Self; 12] = [
        Self::Bool,
        Self::I8,
        Self::U8,
        Self::I16,
        Self::U16,
        Self::I32,
        Self::U32,
        Self::I64,
        Self::U64,
        Self::F32,
        Self::F64,
        Self::String,
    ];

    /// The type name used in files, such as `sFloat32`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::I8 => "sInt8",
            Self::U8 => "sUInt8",
            Self::I16 => "sInt16",
            Self::U16 => "sUInt16",
            Self::I32 => "sInt32",
            Self::U32 => "sUInt32",
            Self::I64 => "sInt64",
            Self::U64 => "sUInt64",
            Self::F32 => "sFloat32",
            Self::F64 => "sFloat64",
            Self::String => "cDeltaString",
        }
    }

    /// Looks up the type name used in files, such as `sFloat32`.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "bool" => Self::Bool,
            "sInt8" => Self::I8,
            "sUInt8" => Self::U8,
            "sInt16" => Self::I16,
            "sUInt16" => Self::U16,
            "sInt32" => Self::I32,
            "sUInt32" => Self::U32,
            "sInt64" => Self::I64,
            "sUInt64" => Self::U64,
            "sFloat32" => Self::F32,
            "sFloat64" => Self::F64,
            "cDeltaString" => Self::String,
            _ => return None,
        })
    }
}
