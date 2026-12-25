//! The errors reading a SERZ file.

use std::fmt;

/// Why a file could not be read, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Byte offset in the file of the item that could not be read.
    pub offset: usize,
    pub kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The file does not start with `SERZ`.
    BadMagic,
    UnsupportedVersion(u32),
    /// The file ends in the middle of an item.
    UnexpectedEnd,
    UnknownRecordKind(u8),
    /// A repeat byte names a record slot that has not been filled.
    EmptySlot(u8),
    /// A string reference names a string that has not appeared.
    UnknownString(u16),
    InvalidUtf8,
    UnknownValueType(String),
    /// A close record whose name differs from the open element's.
    MismatchedClose {
        open: String,
        close: String,
    },
    /// A close record with no element open.
    UnexpectedClose,
    /// A record other than an element outside the root element. Only a size hint may
    /// be there, and only as the first record.
    OutsideRoot,
    MultipleRoots,
    NoRoot,
    /// The file ends with this many elements still open.
    UnclosedElements(usize),
    /// Elements are nested deeper than [`MAX_DEPTH`](crate::MAX_DEPTH).
    TooDeep,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl std::error::Error for Error {}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => f.write_str("not a SERZ file"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported version {v:#x}"),
            Self::UnexpectedEnd => f.write_str("unexpected end of file"),
            Self::UnknownRecordKind(k) => write!(f, "unknown record kind {k:#04x}"),
            Self::EmptySlot(slot) => write!(f, "repeat of empty record slot {slot}"),
            Self::UnknownString(index) => write!(f, "unknown string {index}"),
            Self::InvalidUtf8 => f.write_str("invalid UTF-8 in string"),
            Self::UnknownValueType(name) => write!(f, "unknown value type {name:?}"),
            Self::MismatchedClose { open, close } => {
                write!(f, "element {open:?} closed as {close:?}")
            }
            Self::UnexpectedClose => f.write_str("close record with no open element"),
            Self::OutsideRoot => f.write_str("record outside the root element"),
            Self::MultipleRoots => f.write_str("more than one root element"),
            Self::NoRoot => f.write_str("no root element"),
            Self::UnclosedElements(n) => write!(f, "file ends with {n} unclosed element(s)"),
            Self::TooDeep => f.write_str("elements nested too deeply"),
        }
    }
}
