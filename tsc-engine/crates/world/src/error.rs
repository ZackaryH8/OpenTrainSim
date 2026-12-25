//! Why part of a route or scenario could not be loaded.

use std::fmt;
use std::path::{Path, PathBuf};

/// Why part of a route or scenario could not be loaded.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    File {
        path: PathBuf,
        error: Box<Error>,
    },
    Io(std::io::Error),
    Serz(serz::Error),
    Xml(serz::XmlError),
    NotUtf8,
    /// The folder has no file of this kind.
    NoFile(&'static str),
    /// The root element is of another kind.
    WrongRoot(String),
    /// A field that is always needed is absent or has the wrong type.
    Missing {
        /// The class the field belongs to.
        object: String,
        field: &'static str,
    },
    /// A field has a value that is not understood.
    Unknown {
        field: &'static str,
        value: String,
    },
    /// A blob does not have the size it should.
    WrongSize {
        expected: usize,
        found: usize,
    },
}

impl Error {
    pub(crate) fn in_file(self, path: &Path) -> Self {
        Self::File {
            path: path.to_owned(),
            error: Box::new(self),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Io(error) => write!(f, "{error}"),
            Self::Serz(error) => write!(f, "{error}"),
            Self::Xml(error) => write!(f, "{error}"),
            Self::NotUtf8 => f.write_str("not UTF-8 text"),
            Self::NoFile(name) => write!(f, "there is no {name}"),
            Self::WrongRoot(name) => write!(f, "unexpected root element {name:?}"),
            Self::Missing { object, field } => {
                write!(f, "{field} of {object} is missing or has the wrong type")
            }
            Self::Unknown { field, value } => write!(f, "unknown {field} {value:?}"),
            Self::WrongSize { expected, found } => {
                write!(f, "expected {expected} bytes of data, found {found}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { error, .. } => Some(error),
            Self::Io(error) => Some(error),
            Self::Serz(error) => Some(error),
            Self::Xml(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serz::Error> for Error {
    fn from(error: serz::Error) -> Self {
        Self::Serz(error)
    }
}

impl From<serz::XmlError> for Error {
    fn from(error: serz::XmlError) -> Self {
        Self::Xml(error)
    }
}
