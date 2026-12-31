use serz::lookup::{self, Ids};
use serz::{Document, Element};

use crate::Error;

/// Reads either form of a file: binary, or its XML. `None` if it is empty.
pub fn parse(bytes: &[u8]) -> Result<Option<Document>, Error> {
    if bytes.is_empty() || bytes.starts_with(b"SERZ") {
        return Ok(serz::read(bytes)?);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8)?;
    Ok(serz::read_xml(text)?)
}

/// Parses a file and passes its root on. An empty file gives the default.
pub fn read<T: Default>(
    bytes: &[u8],
    from_root: impl FnOnce(View) -> Result<T, Error>,
) -> Result<T, Error> {
    let Some(document) = parse(bytes)? else {
        return Ok(T::default());
    };
    let ids = Ids::new(&document.root);
    from_root(View::new(&document.root, &ids))
}

/// Parses a file whose root is a list of records.
pub fn read_records<T>(
    bytes: &[u8],
    from_record: impl Fn(View) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    read(bytes, |root| {
        root.expect("cRecordSet")?
            .objects("Record")
            .map(from_record)
            .collect()
    })
}

/// An object in a file, with its fields by name.
#[derive(Clone, Copy)]
pub struct View<'a> {
    element: &'a Element,
    ids: &'a Ids<'a>,
}

impl<'a> View<'a> {
    pub fn new(element: &'a Element, ids: &'a Ids<'a>) -> Self {
        Self { element, ids }
    }

    pub fn class(self) -> &'a str {
        &self.element.name
    }

    /// Other objects refer to this one by it. 0 if none do.
    pub fn id(self) -> u32 {
        self.element.id
    }

    pub fn expect(self, class: &str) -> Result<Self, Error> {
        if self.class() == class {
            Ok(self)
        } else {
            Err(Error::WrongRoot(self.class().to_owned()))
        }
    }

    pub fn missing(self, field: &'static str) -> Error {
        Error::Missing {
            object: self.class().to_owned(),
            field,
        }
    }

    /// The object held by a field, following a reference.
    pub fn find(self, field: &str) -> Option<Self> {
        let element = self.ids.object(self.element, field)?;
        Some(Self { element, ..self })
    }

    pub fn object(self, field: &'static str) -> Result<Self, Error> {
        self.find(field).ok_or_else(|| self.missing(field))
    }

    /// Whether there is a field of this name, whatever it holds.
    pub fn has(self, field: &str) -> bool {
        lookup::field(self.element, field).is_some()
    }

    /// The objects in a list. An absent list is empty.
    pub fn objects(self, field: &str) -> impl Iterator<Item = Self> + use<'a> {
        lookup::list(self.element, field)
            .into_iter()
            .flat_map(move |list| self.ids.objects(list))
            .map(move |element| Self { element, ..self })
    }

    /// The objects written directly in this one, not in a field.
    pub fn direct_objects(self) -> impl Iterator<Item = Self> + use<'a> {
        lookup::elements(self.element).map(move |element| Self { element, ..self })
    }

    pub fn find_f32(self, field: &str) -> Option<f32> {
        lookup::value(self.element, field).and_then(lookup::float)
    }

    pub fn f32(self, field: &'static str) -> Result<f32, Error> {
        self.find_f32(field).ok_or_else(|| self.missing(field))
    }

    pub fn f64(self, field: &'static str) -> Result<f64, Error> {
        let value = lookup::value(self.element, field);
        let value = value.and_then(|value| match *value {
            serz::Value::F64(value) => Some(value),
            ref other => lookup::float(other).map(f64::from),
        });
        value.ok_or_else(|| self.missing(field))
    }

    pub fn find_i32(self, field: &str) -> Option<i32> {
        lookup::value(self.element, field)
            .and_then(lookup::integer)
            .and_then(|v| v.try_into().ok())
    }

    pub fn i32(self, field: &'static str) -> Result<i32, Error> {
        self.find_i32(field).ok_or_else(|| self.missing(field))
    }

    /// Newer fields are absent from older files, where they count as false.
    pub fn flag(self, field: &str) -> bool {
        self.find_flag(field).unwrap_or(false)
    }

    pub fn find_flag(self, field: &str) -> Option<bool> {
        lookup::boolean(self.element, field)
    }

    pub fn find_text(self, field: &str) -> Option<&'a str> {
        lookup::text(self.element, field)
    }

    pub fn text(self, field: &'static str) -> Result<&'a str, Error> {
        self.find_text(field).ok_or_else(|| self.missing(field))
    }

    /// An array, or an object that holds the same numbers.
    pub fn find_floats<const N: usize>(self, field: &str) -> Option<[f32; N]> {
        lookup::field(self.element, field).and_then(lookup::floats)
    }

    pub fn floats<const N: usize>(self, field: &'static str) -> Result<[f32; N], Error> {
        self.find_floats(field).ok_or_else(|| self.missing(field))
    }

    /// The numbers in a list of plain values.
    pub fn float_list(self, field: &str) -> Vec<f32> {
        lookup::list(self.element, field)
            .into_iter()
            .flat_map(lookup::values)
            .filter_map(lookup::float)
            .collect()
    }

    /// The arrays of `N` numbers in a list of them.
    pub fn float_arrays<const N: usize>(self, field: &str) -> Vec<[f32; N]> {
        lookup::list(self.element, field)
            .into_iter()
            .flat_map(|list| &list.children)
            .filter_map(lookup::floats)
            .collect()
    }

    pub fn text_list(self, field: &str) -> Vec<String> {
        lookup::list(self.element, field)
            .into_iter()
            .flat_map(lookup::values)
            .filter_map(lookup::string)
            .map(str::to_owned)
            .collect()
    }

    /// The whole numbers from 0 up in a list of plain values.
    pub fn index_list(self, field: &str) -> Vec<usize> {
        lookup::list(self.element, field)
            .into_iter()
            .flat_map(lookup::values)
            .filter_map(lookup::integer)
            .filter_map(|value| value.try_into().ok())
            .collect()
    }

    /// The unsigned numbers in a list of plain values.
    pub fn u64_list(self, field: &str) -> Vec<u64> {
        lookup::list(self.element, field)
            .into_iter()
            .flat_map(lookup::values)
            .filter_map(|value| match value {
                serz::Value::U64(v) => Some(*v),
                _ => None,
            })
            .collect()
    }

    /// Every value field with a string in it, by name.
    pub fn all_text(self) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.element.children.iter().filter_map(|node| match node {
            serz::Node::Value { name, value } => Some((&**name, lookup::string(value)?)),
            _ => None,
        })
    }

    pub fn blob(self, expected: usize) -> Result<&'a [u8], Error> {
        let blob = lookup::blob(self.element).unwrap_or_default();
        if blob.len() == expected {
            Ok(blob)
        } else {
            Err(Error::WrongSize {
                expected,
                found: blob.len(),
            })
        }
    }
}
