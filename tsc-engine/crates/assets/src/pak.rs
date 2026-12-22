//! `Blueprints.pak`: a product's compiled blueprints in one file, which the game keeps as a cache
//! of the loose and archived `.bin` files.
//! Spec: ../tsc-spec/specs/formats/blueprints-pak.md

use std::collections::HashMap;
use std::ops::Range;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::Error;

const MAGIC: &[u8; 4] = b"2ULB";
const HEADER: usize = 20;
const RECORD: usize = 24;

/// A whole cache file.
#[derive(Debug)]
pub struct Pak {
    data: Vec<u8>,
    /// Entries by lowercase name with `\` between folders.
    entries: HashMap<String, (Range<usize>, u64)>,
}

/// One blueprint of a cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PakEntry<'a> {
    /// The content of the file it was made from.
    pub data: &'a [u8],
    /// That file's time of writing, as [`file_time`] gives it.
    pub time: u64,
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// The `length` bytes at `start`, if they are inside a file of `end` bytes.
fn range(start: u32, length: u32, end: usize) -> Result<Range<usize>, Error> {
    let start = start as usize;
    start
        .checked_add(length as usize)
        .filter(|&to| to <= end)
        .map(|to| start..to)
        .ok_or(Error::Inconsistent("a cache entry is outside the file"))
}

/// The key of a name: lowercase, with `\` between folders.
fn key(name: &str) -> String {
    name.replace('/', "\\").to_lowercase()
}

impl Pak {
    /// Reads the table of a cache. Fails where the game would discard the file: another kind or
    /// version of file, or a length that is not the one in the header.
    pub fn parse(data: Vec<u8>) -> Result<Self, Error> {
        let header = |at| u32_at(&data, at).ok_or(Error::Inconsistent("a cache is cut short"));
        if data.get(..4) != Some(MAGIC.as_slice()) || header(4)? != 1 {
            return Err(Error::Inconsistent("not a blueprint cache of version 1"));
        }
        if header(12)? as usize != data.len() {
            return Err(Error::Inconsistent("a cache has the wrong length"));
        }
        let count = header(8)? as usize;
        if count > (data.len() - HEADER) / RECORD {
            return Err(Error::Inconsistent("a cache is cut short"));
        }
        let mut entries = HashMap::with_capacity(count);
        for index in 0..count {
            let at = HEADER + index * RECORD;
            let field = |offset| header(at + offset);
            let name = range(field(4)?, field(0)?, data.len())?;
            let content = range(field(12)?, field(8)?, data.len())?;
            let time = u64::from(field(16)?) | u64::from(field(20)?) << 32;
            let name = key(&String::from_utf8_lossy(&data[name]));
            entries.insert(name, (content, time));
        }
        Ok(Self { data, entries })
    }

    /// A blueprint by its path below the product folder, such as `Scenery\hut.bin`. Case and the
    /// kind of slash do not matter.
    pub fn get(&self, name: &str) -> Option<PakEntry<'_>> {
        let (content, time) = self.entries.get(&key(name))?;
        Some(PakEntry {
            data: &self.data[content.clone()],
            time: *time,
        })
    }

    /// The names of the blueprints, in lowercase.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }
}

/// A time as Windows counts it: steps of 100 ns since 1601.
pub fn file_time(time: SystemTime) -> Option<u64> {
    const UNIX: u64 = 116_444_736_000_000_000;
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_nanos() / 100)
        .ok()?
        .checked_add(UNIX)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A cache of the given names, contents and times.
    pub(crate) fn make_pak(files: &[(&str, &[u8], u64)]) -> Vec<u8> {
        let names: usize = files.iter().map(|file| file.0.len()).sum();
        let contents: usize = files.iter().map(|file| file.1.len()).sum();
        let largest = files
            .iter()
            .map(|file| file.0.len().max(file.1.len()))
            .max();
        let total = HEADER + RECORD * files.len() + names + contents;
        let mut out = MAGIC.to_vec();
        for value in [1, files.len(), total, largest.unwrap_or(0)] {
            out.extend_from_slice(&(value as u32).to_le_bytes());
        }
        let mut name_at = HEADER + RECORD * files.len();
        let mut content_at = name_at + names;
        for (name, content, time) in files {
            for value in [name.len(), name_at, content.len(), content_at] {
                out.extend_from_slice(&(value as u32).to_le_bytes());
            }
            out.extend_from_slice(&time.to_le_bytes());
            name_at += name.len();
            content_at += content.len();
        }
        for file in files {
            out.extend_from_slice(file.0.as_bytes());
        }
        for file in files {
            out.extend_from_slice(file.1);
        }
        out
    }

    #[test]
    fn reads_entries() {
        let bytes = make_pak(&[(r"Scenery\Hut.bin", b"hut", 7), ("a.bin", b"", 1 << 40)]);
        let pak = Pak::parse(bytes).unwrap();
        let hut = pak.get("scenery/HUT.bin").unwrap();
        assert_eq!((hut.data, hut.time), (b"hut".as_slice(), 7));
        assert_eq!(pak.get("A.bin").unwrap().time, 1 << 40);
        assert_eq!(pak.get("b.bin"), None);
        assert_eq!(pak.names().count(), 2);
    }

    #[test]
    fn rejects_damaged_files() {
        let good = make_pak(&[("a.bin", b"data", 0)]);
        assert!(Pak::parse(good.clone()).is_ok());
        for length in 0..good.len() {
            assert!(Pak::parse(good[..length].to_vec()).is_err());
        }
        // Magic, version, total length, count, name offset and data length.
        for at in [0, 4, 12, 8, 24, 28] {
            let mut bad = good.clone();
            bad[at + 3] = 0xff;
            assert!(Pak::parse(bad).is_err(), "byte {at}");
        }
    }

    #[test]
    fn counts_time_from_1601() {
        let time = UNIX_EPOCH + std::time::Duration::from_nanos(1_000_000_300);
        assert_eq!(file_time(time), Some(116_444_736_010_000_003));
    }
}
