//! Reader for SERZ files and their XML form (spec: `tsc-spec/specs/serz.md`).

mod error;
pub mod lookup;
mod read;
mod tree;
mod xml;

pub use error::{Error, ErrorKind};
pub use read::{MAX_DEPTH, read};
pub use tree::{Array, Document, Element, Node, SizeHint, Value, ValueType};
pub use xml::{XmlError, read_xml};
