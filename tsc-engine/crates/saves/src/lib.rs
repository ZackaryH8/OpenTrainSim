//! The file a saved game is kept in: named values in named sections, written as lines of text.
//!
//! Everything that is saved has one function that goes over its values with an [`Archive`]. The
//! same function writes them down and puts them back, so the two cannot differ:
//!
//! ```
//! # use saves::Archive;
//! #[derive(Default)]
//! struct Clock { seconds: f64, running: bool }
//!
//! impl Clock {
//!     fn keep(&mut self, archive: &mut Archive) {
//!         archive.value("seconds", &mut self.seconds);
//!         archive.value("running", &mut self.running);
//!     }
//! }
//!
//! let mut archive = Archive::writer();
//! Clock { seconds: 1.5, running: true }.keep(&mut archive);
//! let text = archive.into_text();
//!
//! let mut clock = Clock::default();
//! clock.keep(&mut Archive::read(&text).unwrap());
//! assert_eq!((clock.seconds, clock.running), (1.5, true));
//! ```
//!
//! What a file lacks, or has something senseless for, keeps the value it had.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::hash::Hash;

/// The first line of every file, with the number of its layout.
const HEADING: &str = "OpenTrainSim save 1";

/// Sections inside each other beyond this are not of ours.
const DEEPEST: usize = 32;

/// For tests: saves `from` and puts it back into `to`. Returns what each of them is saved as then,
/// which has to be the same.
pub fn transfer<T>(
    from: &mut T,
    to: &mut T,
    keep: impl Fn(&mut T, &mut Archive),
) -> (String, String) {
    let saved = |own: &mut T| {
        let mut archive = Archive::writer();
        keep(own, &mut archive);
        archive.into_text()
    };
    let text = saved(from);
    if let Ok(mut archive) = Archive::read(&text) {
        keep(to, &mut archive);
    }
    (text, saved(to))
}

/// A value that fits on one line.
pub trait Stored: Sized {
    fn to_text(&self) -> String;
    /// `None` if the text does not stand for such a value.
    fn from_text(text: &str) -> Option<Self>;
}

macro_rules! stored {
    ($($kind:ty)*) => {$(
        impl Stored for $kind {
            fn to_text(&self) -> String {
                self.to_string()
            }

            fn from_text(text: &str) -> Option<Self> {
                text.parse().ok()
            }
        }
    )*};
}

stored!(bool i32 i64 u8 u32 u64 usize f32 f64 String);

/// `-` for none, and `+` before what there is.
impl<T: Stored> Stored for Option<T> {
    fn to_text(&self) -> String {
        match self {
            Some(value) => format!("+{}", value.to_text()),
            None => "-".to_owned(),
        }
    }

    fn from_text(text: &str) -> Option<Self> {
        match text.strip_prefix('+') {
            Some(value) => T::from_text(value).map(Some),
            None => (text == "-").then_some(None),
        }
    }
}

/// Numbers and the like, with spaces between them.
impl<T: Stored + Copy, const N: usize> Stored for [T; N] {
    fn to_text(&self) -> String {
        let parts: Vec<_> = self.iter().map(T::to_text).collect();
        parts.join(" ")
    }

    fn from_text(text: &str) -> Option<Self> {
        let parts = text.split(' ').map(T::from_text);
        let parts: Option<Vec<T>> = parts.collect();
        parts?.try_into().ok()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Value(String),
    Section(Entries),
}

type Entries = VecDeque<(String, Node)>;

/// Writes down what it is shown, or puts back what a file says.
#[derive(Debug)]
pub struct Archive {
    /// What has been written, or what is left to read.
    entries: Entries,
    reading: bool,
}

/// A file that is not a saved game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The heading is missing, or of a layout this version does not know.
    Heading,
    /// This line, counted from 1, is no part of a saved game.
    Line(usize),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Heading => write!(f, "not a saved game of this version"),
            Self::Line(line) => write!(f, "line {line} of the saved game makes no sense"),
        }
    }
}

impl std::error::Error for Error {}

impl Archive {
    /// One to write with.
    pub fn writer() -> Self {
        Self {
            entries: Entries::new(),
            reading: false,
        }
    }

    /// One to read with, from the text of a file.
    pub fn read(text: &str) -> Result<Self, Error> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADING) {
            return Err(Error::Heading);
        }
        // The sections that are open, the outermost first.
        let mut open = vec![(String::new(), Entries::new())];
        for (number, line) in (2..).zip(lines) {
            let content = line.trim_start_matches('\t');
            if content.is_empty() {
                continue;
            }
            let depth = line.len() - content.len();
            if depth >= open.len() || depth > DEEPEST {
                return Err(Error::Line(number));
            }
            close(&mut open, depth + 1);
            match content.split_once('=') {
                Some((name, value)) => {
                    let value = unescape(value).ok_or(Error::Line(number))?;
                    if let Some((_, entries)) = open.last_mut() {
                        entries.push_back((name.to_owned(), Node::Value(value)));
                    }
                }
                None => open.push((content.to_owned(), Entries::new())),
            }
        }
        close(&mut open, 1);
        let entries = open.pop().map(|(_, entries)| entries);
        Ok(Self {
            entries: entries.unwrap_or_default(),
            reading: true,
        })
    }

    /// The file's text.
    pub fn into_text(self) -> String {
        let mut text = format!("{HEADING}\n");
        write(&self.entries, 0, &mut text);
        text
    }

    /// Whether values are put back, not written down.
    pub fn is_reading(&self) -> bool {
        self.reading
    }

    /// The first entry of this name that has not been read yet.
    fn take(&mut self, name: &str) -> Option<Node> {
        let at = self.entries.iter().position(|(own, _)| own == name)?;
        self.entries.remove(at).map(|(_, node)| node)
    }

    /// One value.
    pub fn value<T: Stored>(&mut self, name: &str, value: &mut T) {
        if !self.reading {
            let text = value.to_text();
            self.entries.push_back((name.to_owned(), Node::Value(text)));
        } else if let Some(Node::Value(text)) = self.take(name)
            && let Some(read) = T::from_text(&text)
        {
            *value = read;
        }
    }

    /// Values in a section of their own. What a file does not have is left as it is: `keep` is not
    /// called then, and the answer is false.
    pub fn section(&mut self, name: &str, keep: impl FnOnce(&mut Self)) -> bool {
        let entries = if self.reading {
            match self.take(name) {
                Some(Node::Section(entries)) => entries,
                _ => return false,
            }
        } else {
            Entries::new()
        };
        let mut inner = Self {
            entries,
            reading: self.reading,
        };
        keep(&mut inner);
        if !self.reading {
            let section = Node::Section(inner.entries);
            self.entries.push_back((name.to_owned(), section));
        }
        true
    }

    /// Things that are there already, such as the vehicles of a train: each has a section, in
    /// their order.
    pub fn each<'a, T: 'a>(
        &mut self,
        name: &str,
        things: impl IntoIterator<Item = &'a mut T>,
        mut keep: impl FnMut(&mut Self, &mut T),
    ) {
        for thing in things {
            self.section(name, |archive| keep(archive, thing));
        }
    }

    /// A list, which is made anew from a file that has one. `new` makes a thing for `keep` to
    /// fill in.
    pub fn list<T>(
        &mut self,
        name: &str,
        list: &mut Vec<T>,
        new: impl Fn() -> T,
        mut keep: impl FnMut(&mut Self, &mut T),
    ) {
        self.section(name, |archive| {
            if archive.reading {
                list.clear();
                let mut thing = new();
                while archive.section("item", |archive| keep(archive, &mut thing)) {
                    list.push(std::mem::replace(&mut thing, new()));
                }
            } else {
                archive.each("item", list, keep);
            }
        });
    }

    /// A list of values.
    pub fn values<T: Stored + Default>(&mut self, name: &str, list: &mut Vec<T>) {
        self.list(name, list, T::default, |archive, value| {
            archive.value("is", value);
        });
    }

    /// A table of values. Written in the order of its keys' text, so that the same table always
    /// gives the same file.
    pub fn table<K, T>(&mut self, name: &str, table: &mut HashMap<K, T>)
    where
        K: Stored + Eq + Hash + Default,
        T: Stored + Default,
    {
        let mut pairs: Vec<(K, T)> = table.drain().collect();
        pairs.sort_by_key(|(key, _)| key.to_text());
        self.list(
            name,
            &mut pairs,
            Default::default,
            |archive, (key, value)| {
                archive.value("of", key);
                archive.value("is", value);
            },
        );
        table.extend(pairs);
    }
}

/// Puts the innermost sections into those around them until only `depth` are open.
fn close(open: &mut Vec<(String, Entries)>, depth: usize) {
    while open.len() > depth {
        let Some((name, entries)) = open.pop() else {
            return;
        };
        if let Some((_, around)) = open.last_mut() {
            around.push_back((name, Node::Section(entries)));
        }
    }
}

fn write(entries: &Entries, depth: usize, text: &mut String) {
    for (name, node) in entries {
        text.extend(std::iter::repeat_n('\t', depth));
        text.push_str(name);
        match node {
            Node::Value(value) => {
                text.push('=');
                for c in value.chars() {
                    match c {
                        '\\' => text.push_str("\\\\"),
                        '\n' => text.push_str("\\n"),
                        '\r' => text.push_str("\\r"),
                        c => text.push(c),
                    }
                }
                text.push('\n');
            }
            Node::Section(entries) => {
                text.push('\n');
                write(entries, depth + 1, text);
            }
        }
    }
}

/// `None` for a backslash before anything it cannot stand before.
fn unescape(value: &str) -> Option<String> {
    let mut chars = value.chars();
    let mut text = String::with_capacity(value.len());
    while let Some(c) = chars.next() {
        text.push(match c {
            '\\' => match chars.next()? {
                '\\' => '\\',
                'n' => '\n',
                'r' => '\r',
                _ => return None,
            },
            c => c,
        });
    }
    Some(text)
}

#[cfg(test)]
mod tests;
