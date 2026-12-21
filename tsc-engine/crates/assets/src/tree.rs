//! Lookups on a SERZ tree.

use serz::Element;
pub use serz::lookup::*;

use crate::Error;

/// An integer field that must be present.
pub fn count(element: &Element, name: &'static str) -> Result<usize, Error> {
    value(element, name)
        .and_then(integer)
        .and_then(|v| v.try_into().ok())
        .ok_or(Error::Missing(name))
}
