//! Reader and writer for SERZ files and their XML form (spec: `tsc-spec/specs/serz.md`).

mod error;
pub mod lookup;
mod read;
mod tree;
mod write;
mod xml;
mod xml_write;

pub use error::{Error, ErrorKind};
pub use read::{MAX_DEPTH, read};
pub use tree::{Array, Document, Element, Node, SizeHint, Value, ValueType};
pub use write::{WriteError, write};
pub use xml::{XmlError, read_xml};
pub use xml_write::write_xml;
