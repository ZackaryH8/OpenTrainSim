//! Reads the XML form of a SERZ document.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use roxmltree::Node as Xml;

use crate::{Array, Document, Element, MAX_DEPTH, Node, Value, ValueType};

const NAMESPACE: &str = "http://www.kuju.com/TnT/2003/Delta";

/// Why an XML file could not be read.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum XmlError {
    Syntax(roxmltree::Error),
    UnknownValueType(String),
    /// A blob that is not pairs of hexadecimal digits.
    BadBlob,
    /// Elements are nested deeper than [`MAX_DEPTH`].
    TooDeep,
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "{error}"),
            Self::UnknownValueType(name) => write!(f, "unknown value type {name:?}"),
            Self::BadBlob => f.write_str("a blob is not hexadecimal"),
            Self::TooDeep => f.write_str("elements nested too deeply"),
        }
    }
}

impl std::error::Error for XmlError {}

/// Reads the XML form of a SERZ file. Returns `None` for an empty one.
///
/// As in the original converter, floats come from the decimal text, and text that is not
/// a number counts as 0 where a number is expected.
pub fn read_xml(text: &str) -> Result<Option<Document>, XmlError> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(None);
    }
    let xml = roxmltree::Document::parse(text).map_err(XmlError::Syntax)?;
    let root = xml.root_element();
    let mut element = read_element(root, 1)?;
    // This name holds a GUID, whose dashes do not stand for `::`.
    let name = root.tag_name().name();
    if name.starts_with("Scenario_") {
        element.name = Arc::from(name);
    }
    Ok(Some(Document {
        size_hint: None,
        root: element,
    }))
}

fn read_element(xml: Xml, depth: usize) -> Result<Element, XmlError> {
    if depth > MAX_DEPTH {
        return Err(XmlError::TooDeep);
    }
    let children: Vec<Node> = xml
        .children()
        .filter(Xml::is_element)
        .map(|child| read_node(child, depth + 1))
        .collect::<Result<_, _>>()?;
    Ok(Element {
        name: name(xml),
        id: attribute(xml, "id").map_or(0, number),
        child_count: children.len() as u32,
        children,
    })
}

fn read_node(xml: Xml, depth: usize) -> Result<Node, XmlError> {
    if xml.tag_name().namespace() == Some(NAMESPACE) {
        match xml.tag_name().name() {
            "nil" => return Ok(Node::Nil),
            "blob" => return read_blob(xml.text().unwrap_or_default()).map(Node::Blob),
            _ => {}
        }
    }
    let text = xml.text().unwrap_or_default();
    let name = name(xml);
    if let Some(element_type) = attribute(xml, "elementType") {
        let element_type = value_type(element_type)?;
        let values = text
            .split_whitespace()
            .map(|item| read_value(element_type, item))
            .collect();
        return Ok(Node::Array {
            name,
            array: Array {
                element_type,
                values,
            },
        });
    }
    Ok(match attribute(xml, "type") {
        Some("ref") => Node::Reference {
            name,
            id: number(text),
        },
        Some(kind) => Node::Value {
            name,
            value: read_value(value_type(kind)?, text),
        },
        // Without a type, text is a string.
        None if !xml.has_children() || xml.children().any(|child| child.is_element()) => {
            Node::Element(read_element(xml, depth)?)
        }
        None if text.trim().is_empty() => Node::Element(read_element(xml, depth)?),
        None => Node::Value {
            name,
            value: Value::String(Arc::from(text)),
        },
    })
}

fn name(xml: Xml) -> Arc<str> {
    match xml.tag_name().name() {
        "e" => Arc::from(""),
        name => Arc::from(name.replace('-', "::")),
    }
}

fn attribute<'a>(xml: Xml<'a, '_>, name: &str) -> Option<&'a str> {
    xml.attribute((NAMESPACE, name))
}

fn value_type(name: &str) -> Result<ValueType, XmlError> {
    ValueType::from_name(name).ok_or_else(|| XmlError::UnknownValueType(name.to_owned()))
}

fn number<T: FromStr + Default>(text: &str) -> T {
    text.trim().parse().unwrap_or_default()
}

fn read_value(kind: ValueType, text: &str) -> Value {
    match kind {
        ValueType::Bool => Value::Bool(matches!(text.trim(), "1" | "true")),
        ValueType::I8 => Value::I8(number(text)),
        ValueType::U8 => Value::U8(number(text)),
        ValueType::I16 => Value::I16(number(text)),
        ValueType::U16 => Value::U16(number(text)),
        ValueType::I32 => Value::I32(number(text)),
        ValueType::U32 => Value::U32(number(text)),
        ValueType::I64 => Value::I64(number(text)),
        ValueType::U64 => Value::U64(number(text)),
        ValueType::F32 => Value::F32(number(text)),
        ValueType::F64 => Value::F64(number(text)),
        ValueType::String => Value::String(Arc::from(text)),
    }
}

fn read_blob(text: &str) -> Result<Vec<u8>, XmlError> {
    let digits: Vec<u8> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_digit(16).map(|digit| digit as u8))
        .collect::<Option<_>>()
        .ok_or(XmlError::BadBlob)?;
    let (pairs, rest) = digits.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(XmlError::BadBlob);
    }
    Ok(pairs.iter().map(|[high, low]| high << 4 | low).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup::{Ids, blob, elements, floats, list, text, value, values};

    fn root(content: &str) -> Result<Element, XmlError> {
        let xml = format!(
            "\u{feff}<?xml version=\"1.0\"?>\r\n\
             <a-cRoot xmlns:d=\"{NAMESPACE}\" d:version=\"1.0\" d:id=\"7\">{content}</a-cRoot>"
        );
        Ok(read_xml(&xml)?.expect("not empty").root)
    }

    #[test]
    fn reads_every_kind_of_node() {
        let root = root(
            r#"
            <Number d:type="sInt32">-5</Number>
            <Flag d:type="bool">1</Flag>
            <Float d:type="sFloat32" d:alt_encoding="0000000000F4EA40">1.5</Float>
            <Text d:type="cDeltaString">Let&apos;s go</Text>
            <Untyped>plain</Untyped>
            <Matrix d:numElements="2" d:elementType="sFloat32">1.5 2.5</Matrix>
            <List><e d:type="sUInt64">18446744073709551615</e></List>
            <Object><cThing d:id="9"/></Object>
            <Again d:type="ref">9</Again>
            <Nothing><d:nil/></Nothing>
            <Data><d:blob d:size="3">00ff
                1A</d:blob></Data>"#,
        )
        .unwrap();
        assert_eq!((&*root.name, root.id), ("a::cRoot", 7));
        assert_eq!(value(&root, "Number"), Some(&Value::I32(-5)));
        assert_eq!(value(&root, "Flag"), Some(&Value::Bool(true)));
        assert_eq!(value(&root, "Float"), Some(&Value::F32(1.5)));
        assert_eq!(text(&root, "Text"), Some("Let's go"));
        assert_eq!(text(&root, "Untyped"), Some("plain"));
        let matrix = crate::lookup::field(&root, "Matrix").unwrap();
        assert_eq!(floats(matrix), Some([1.5, 2.5]));
        let numbers: Vec<_> = values(list(&root, "List").unwrap()).collect();
        assert_eq!(numbers, [&Value::U64(u64::MAX)]);
        assert_eq!(&*elements(&root).nth(1).unwrap().name, "Object");
        assert_eq!(Ids::new(&root).object(&root, "Again").unwrap().id, 9);
        assert_eq!(list(&root, "Nothing").unwrap().children, [Node::Nil]);
        assert_eq!(
            blob(list(&root, "Data").unwrap()),
            Some(&[0, 255, 0x1a][..])
        );
    }

    #[test]
    fn empty_text_is_still_a_value() {
        let root = root(r#"<Text d:type="cDeltaString"></Text><Other/>"#).unwrap();
        assert_eq!(text(&root, "Text"), Some(""));
        assert_eq!(list(&root, "Other").unwrap().children, []);
    }

    #[test]
    fn mistakes_in_numbers_count_as_zero() {
        let root = root(r#"<A d:type="sInt32">many</A>"#).unwrap();
        assert_eq!(value(&root, "A"), Some(&Value::I32(0)));
    }

    #[test]
    fn scenario_roots_keep_their_dashes() {
        let document = read_xml("<Scenario_26d43d13-2f19/>").unwrap().unwrap();
        assert_eq!(&*document.root.name, "Scenario_26d43d13-2f19");
    }

    #[test]
    fn bad_files_are_errors() {
        assert!(matches!(read_xml("<a>"), Err(XmlError::Syntax(_))));
        assert_eq!(read_xml(" \r\n"), Ok(None));
        assert!(matches!(
            root(r#"<A d:type="sInt7">1</A>"#),
            Err(XmlError::UnknownValueType(_))
        ));
        assert_eq!(root("<d:blob>abc</d:blob>"), Err(XmlError::BadBlob));
        let deep = "<a>".repeat(MAX_DEPTH) + &"</a>".repeat(MAX_DEPTH);
        assert!(root(&deep).is_err());
    }
}
