//! Content archives (`.ap`): ZIP files whose entries are stored, or deflated (the game reads both).
//! Spec: ../tsc-spec/specs/formats/ap.md

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The table of contents of one archive. File data is read from disk when asked for.
#[derive(Debug)]
pub struct Archive {
    path: PathBuf,
    /// Entries by lowercase name with `/` between folders.
    entries: HashMap<String, Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    /// The name as the archive writes it, with `/` between folders.
    name: String,
    /// Where the entry's local header starts.
    header: u64,
    /// The size of the file.
    size: u64,
    /// The size in the archive, which is the same unless the entry is deflated.
    stored: u64,
    deflated: bool,
}

const END_SIGNATURE: u32 = 0x0605_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_owned())
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// The key under which a name is stored: lowercase, with `/` between folders.
fn key(name: &str) -> String {
    name.replace('\\', "/").trim_matches('/').to_lowercase()
}

impl Archive {
    /// Reads the table of contents. Fails if the file is not a ZIP file.
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let mut file = File::open(&path)?;
        let length = file.metadata()?.len();

        // The end record is in the last 64 KiB plus its own size, after an optional comment.
        let tail_length = length.min(22 + 0xffff);
        file.seek(SeekFrom::Start(length - tail_length))?;
        let mut tail = vec![0; tail_length as usize];
        file.read_exact(&mut tail)?;
        let end = (0..=tail.len().saturating_sub(22))
            .rev()
            .find(|&at| u32_at(&tail, at) == Some(END_SIGNATURE))
            .ok_or_else(|| bad("no ZIP end record"))?;
        let count = u16_at(&tail, end + 10).ok_or_else(|| bad("short end record"))?;
        let size = u32_at(&tail, end + 12).ok_or_else(|| bad("short end record"))?;
        let start = u32_at(&tail, end + 16).ok_or_else(|| bad("short end record"))?;
        if count == 0xffff || size == u32::MAX || start == u32::MAX {
            return Err(bad("ZIP64 archives are not supported"));
        }
        if u64::from(start) + u64::from(size) > length {
            return Err(bad("central directory is outside the file"));
        }

        file.seek(SeekFrom::Start(start.into()))?;
        let mut directory = vec![0; size as usize];
        file.read_exact(&mut directory)?;

        let mut entries = HashMap::with_capacity(count.into());
        let mut at = 0;
        for _ in 0..count {
            if u32_at(&directory, at) != Some(CENTRAL_SIGNATURE) {
                return Err(bad("bad central directory entry"));
            }
            let field = |offset, wide: bool| {
                if wide {
                    u32_at(&directory, at + offset)
                } else {
                    u16_at(&directory, at + offset).map(u32::from)
                }
            };
            let short = || bad("short central directory entry");
            let method = field(10, false).ok_or_else(short)?;
            let compressed = field(20, true).ok_or_else(short)?;
            let plain = field(24, true).ok_or_else(short)?;
            let name_length = field(28, false).ok_or_else(short)? as usize;
            let extra_length = field(30, false).ok_or_else(short)? as usize;
            let comment_length = field(32, false).ok_or_else(short)? as usize;
            let header = field(42, true).ok_or_else(short)?;
            let name = directory
                .get(at + 46..at + 46 + name_length)
                .ok_or_else(short)?;
            at += 46 + name_length + extra_length + comment_length;

            let name = String::from_utf8_lossy(name);
            if name.ends_with('/') {
                continue;
            }
            // Stored and deflated entries are read, as the game's minizip does; other methods
            // are skipped.
            let deflated = method == 8;
            if !deflated && (method != 0 || compressed != plain) {
                continue;
            }
            entries.insert(
                key(&name),
                Entry {
                    name: name.replace('\\', "/").trim_matches('/').to_owned(),
                    header: header.into(),
                    size: plain.into(),
                    stored: compressed.into(),
                    deflated,
                },
            );
        }
        Ok(Self { path, entries })
    }

    /// The archive file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The number of files that can be read.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether a file is in the archive. Case and the kind of slash do not matter.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(&key(name))
    }

    /// The names of the files, in lowercase.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// What is directly in a folder of the archive (`""` for the top), as the archive writes
    /// the names. A folder is listed once for every file below it.
    pub fn children<'a>(&'a self, folder: &str) -> impl Iterator<Item = &'a str> {
        let mut prefix = key(folder);
        if !prefix.is_empty() {
            prefix.push('/');
        }
        self.entries.iter().filter_map(move |(lower, entry)| {
            let rest = lower.strip_prefix(&prefix)?;
            let skip = lower[..prefix.len()].matches('/').count();
            let name = entry.name.split('/').nth(skip)?;
            (!rest.is_empty()).then_some(name)
        })
    }

    /// The content of a file, or `None` if it is not in the archive.
    pub fn read(&self, name: &str) -> Option<io::Result<Vec<u8>>> {
        let entry = self.entries.get(&key(name))?;
        Some(self.read_entry(entry))
    }

    fn read_entry(&self, entry: &Entry) -> io::Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(entry.header))?;
        let mut header = [0; 30];
        file.read_exact(&mut header)?;
        if u32_at(&header, 0) != Some(LOCAL_SIGNATURE) {
            return Err(bad("bad local header"));
        }
        let skip = u64::from(u16_at(&header, 26).unwrap_or(0))
            + u64::from(u16_at(&header, 28).unwrap_or(0));
        file.seek_relative(skip as i64)?;
        let mut data = Vec::new();
        file.take(entry.stored).read_to_end(&mut data)?;
        if data.len() as u64 != entry.stored {
            return Err(bad("entry is cut short"));
        }
        if entry.deflated {
            let limit = usize::try_from(entry.size).map_err(|_| bad("entry is too large"))?;
            data = miniz_oxide::inflate::decompress_to_vec_with_limit(&data, limit)
                .map_err(|_| bad("entry does not inflate"))?;
            if data.len() as u64 != entry.size {
                return Err(bad("entry inflates to the wrong size"));
            }
        }
        Ok(data)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A ZIP file with stored entries, written by hand.
    pub(crate) fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        make_zip_with(files, false)
    }

    /// The same, with the entries deflated if `deflate`.
    pub(crate) fn make_zip_with(files: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (name, plain) in files {
            let packed = if deflate {
                miniz_oxide::deflate::compress_to_vec(plain, 6)
            } else {
                plain.to_vec()
            };
            let (data, method) = (&packed[..], if deflate { 8 } else { 0 });
            let header = out.len() as u32;
            let mut local = vec![
                0x50, 0x4b, 3, 4, 10, 0, 0, 0, method, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            local.extend_from_slice(&(data.len() as u32).to_le_bytes());
            local.extend_from_slice(&(plain.len() as u32).to_le_bytes());
            local.extend_from_slice(&(name.len() as u16).to_le_bytes());
            local.extend_from_slice(&[0, 0]);
            out.extend_from_slice(&local);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            let mut central = vec![
                0x50, 0x4b, 1, 2, 20, 0, 10, 0, 0, 0, method, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(plain.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&header.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
            directory.extend_from_slice(&central);
        }
        let start = out.len() as u32;
        out.extend_from_slice(&directory);
        out.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn reads_stored_entries_in_any_case() {
        let path = std::env::temp_dir().join(format!("assets-archive-{}.ap", std::process::id()));
        std::fs::write(
            &path,
            make_zip(&[("Audio/", b""), ("Audio/A.dav", b"hello"), ("b.bin", b"")]),
        )
        .unwrap();
        let archive = Archive::open(&path);
        let archive = archive.unwrap();
        let hello = archive.read(r"audio\a.DAV").unwrap().unwrap();
        let empty = archive.read("B.bin").unwrap().unwrap();
        let none = archive.read("c.bin");
        let folder = archive.contains("audio");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(hello, b"hello");
        assert!(empty.is_empty());
        assert!(none.is_none());
        assert!(!folder);
    }

    #[test]
    fn inflates_compressed_entries() {
        let path = std::env::temp_dir().join(format!("assets-deflated-{}.ap", std::process::id()));
        let text = b"hello hello hello hello hello hello hello hello".repeat(20);
        std::fs::write(
            &path,
            make_zip_with(&[("a.txt", &text), ("empty.bin", b"")], true),
        )
        .unwrap();
        let archive = Archive::open(&path).unwrap();
        let read = archive.read("A.TXT").unwrap().unwrap();
        let empty = archive.read("empty.bin").unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(read, text);
        assert!(empty.is_empty());
    }

    #[test]
    fn rejects_other_files() {
        let path = std::env::temp_dir().join(format!("assets-notzip-{}.ap", std::process::id()));
        std::fs::write(&path, b"not a zip file at all, not even close").unwrap();
        let result = Archive::open(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(result.is_err());
    }
}
