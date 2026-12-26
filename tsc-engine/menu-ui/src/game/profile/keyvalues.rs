//! Steam's two key-value formats: the binary one of the statistics files, and the text one of
//! its configuration.

use std::collections::BTreeMap;

/// Nesting deeper than this is refused.
const MAX_DEPTH: usize = 32;

/// A value and what is under it.
#[derive(Debug, PartialEq)]
pub enum Value {
    Table(BTreeMap<String, Value>),
    Text(String),
    Number(u32),
}

impl Value {
    /// The entry `key` of a table.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Table(table) => table.get(key),
            _ => None,
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &Value)> {
        match self {
            Value::Table(table) => Some(table.iter()),
            _ => None,
        }
        .into_iter()
        .flatten()
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    /// A number, also one written as text.
    pub fn number(&self) -> Option<u32> {
        match self {
            Value::Number(number) => Some(*number),
            Value::Text(text) => text.parse().ok(),
            Value::Table(_) => None,
        }
    }
}

/// Reads the binary format; `None` if it is cut short or holds a type not known.
pub fn binary(bytes: &[u8]) -> Option<Value> {
    let mut rest = bytes;
    table(&mut rest, 0)
}

fn table(rest: &mut &[u8], depth: usize) -> Option<Value> {
    let mut entries = BTreeMap::new();
    // The outermost table may end with the file.
    while let Some((&kind, after)) = rest.split_first() {
        *rest = after;
        if kind == 8 {
            return Some(Value::Table(entries));
        }
        let key = string(rest)?;
        let value = match kind {
            0 if depth < MAX_DEPTH => table(rest, depth + 1)?,
            1 => Value::Text(string(rest)?),
            // Integers, floats and colours, all four bytes.
            2 | 3 | 4 | 6 => Value::Number(u32::from_le_bytes(take(rest)?)),
            // The eight-byte integers are not wanted.
            7 | 10 => {
                take::<8>(rest)?;
                continue;
            }
            _ => return None,
        };
        entries.insert(key, value);
    }
    (depth == 0).then_some(Value::Table(entries))
}

fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (head, after) = rest.split_first_chunk::<N>()?;
    *rest = after;
    Some(*head)
}

fn string(rest: &mut &[u8]) -> Option<String> {
    let end = rest.iter().position(|&byte| byte == 0)?;
    let text = String::from_utf8_lossy(&rest[..end]).into_owned();
    *rest = &rest[end + 1..];
    Some(text)
}

/// The value of the first `"key" "value"` line after `"section"`, in the text format.
pub fn text_field<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let start = text.find(&format!("\"{section}\""))?;
    let block = text[start..].split('}').next()?;
    block.lines().find_map(|line| {
        let mut quoted = line.split('"').skip(1).step_by(2);
        (quoted.next()?.eq_ignore_ascii_case(key)).then(|| quoted.next())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_tables() {
        let bytes =
            b"\x00cache\x00\x0018\x00\x02data\x00\x59\x8d\x00\x00\x08\x01name\x00x\x00\x08\x08";
        let read = binary(bytes).unwrap();
        let cache = read.get("cache").unwrap();
        let data = cache.get("18").and_then(|v| v.get("data"));
        assert_eq!(data.and_then(Value::number), Some(36185));
        assert_eq!(cache.get("name").and_then(Value::text), Some("x"));
    }

    #[test]
    fn refuses_a_file_cut_short() {
        assert_eq!(binary(b"\x00cache\x00\x02data\x00\x01"), None);
        assert_eq!(binary(b"\x00cache\x00"), None);
    }

    #[test]
    fn finds_a_field_of_its_section() {
        let text = "\"users\"\n{\n\t\"1\"\n\t{\n\t\t\"PersonaName\"\t\t\"Ann\"\n\t}\n}\n";
        assert_eq!(text_field(text, "1", "PersonaName"), Some("Ann"));
        assert_eq!(text_field(text, "2", "PersonaName"), None);
    }
}
