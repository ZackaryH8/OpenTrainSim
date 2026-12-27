//! `.lan` language tables: a header of four `u32`s (count, 16, start of the keys, start of the
//! values), then a key and value offset for each entry. Keys are ASCII and values UTF-16LE,
//! both ending in a NUL.

use std::collections::HashMap;

/// The strings of a `.lan` file by key, in lower case. Entries that do not fit are left out.
pub fn read_strings(bytes: &[u8]) -> HashMap<String, String> {
    let word = |at: usize| {
        let four = bytes.get(at..at + 4)?;
        Some(u32::from_le_bytes(four.try_into().ok()?) as usize)
    };
    let count = word(0).unwrap_or(0).min(bytes.len() / 8);
    (0..count)
        .filter_map(|index| {
            let key = bytes.get(word(16 + index * 8)?..)?;
            let key = key.split(|&byte| byte == 0).next()?;
            let value: Vec<u16> = bytes
                .get(word(20 + index * 8)?..)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .take_while(|&unit| unit != 0)
                .collect();
            Some((
                String::from_utf8_lossy(key).to_ascii_lowercase(),
                String::from_utf16_lossy(&value),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_keys_and_values() {
        let mut bytes: Vec<u8> = [1u32, 16, 24, 27]
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect();
        bytes.extend([24u32, 27].iter().flat_map(|w| w.to_le_bytes()));
        bytes.extend(b"Ab\0H\0i\0\0\0");
        assert_eq!(read_strings(&bytes)["ab"], "Hi");
        assert!(read_strings(&[9, 0, 0, 0]).is_empty());
    }
}
