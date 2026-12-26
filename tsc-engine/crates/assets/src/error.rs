//! The errors reading game files.

use std::fmt;

/// Why a model or texture could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The file is not valid SERZ.
    Serz(serz::Error),
    /// The file has no content.
    Empty,
    /// The root element is of another kind.
    WrongRoot(String),
    /// A field that is always needed is absent or has the wrong type.
    Missing(&'static str),
    /// A field has a value that is not understood.
    Unknown { field: &'static str, value: String },
    /// Data does not have the size its header promises, or points outside its target.
    Inconsistent(&'static str),
    /// A text file is not XML that can be read, even allowing for what the game allows.
    Xml(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serz(error) => write!(f, "{error}"),
            Self::Empty => f.write_str("the file is empty"),
            Self::WrongRoot(name) => write!(f, "unexpected root element {name:?}"),
            Self::Missing(what) => write!(f, "{what} is missing or has the wrong type"),
            Self::Unknown { field, value } => write!(f, "unknown {field} {value:?}"),
            Self::Inconsistent(what) => write!(f, "{what}"),
            Self::Xml(why) => write!(f, "not valid XML: {why}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Serz(error) => Some(error),
            _ => None,
        }
    }
}

impl From<serz::Error> for Error {
    fn from(error: serz::Error) -> Self {
        Self::Serz(error)
    }
}
