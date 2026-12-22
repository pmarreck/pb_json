//! Serde and `serde_json` integration for PB JSON documents and typed binary fields.

use std::fmt;
use std::io::{self, Read, Write};

use serde::de::{self, DeserializeOwned, MapAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::document::{decode, encode, encode_literal, Stats};
use crate::error::Error;
use crate::value::{
    decode_value, encode_bytewise_tag, encode_textual_tag, encode_value, encode_value_literal,
    extract_value_tagged, Extracted, TagKind,
};

/// Error returned by Serde serialization or deserialization of PB JSON.
#[derive(Debug)]
pub enum SerdeError {
    Pb(Error),
    Json(serde_json::Error),
    Io(io::Error),
}

impl fmt::Display for SerdeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pb(err) => write!(f, "{}", err),
            Self::Json(err) => write!(f, "{}", err),
            Self::Io(err) => write!(f, "{}", err),
        }
    }
}

impl std::error::Error for SerdeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Pb(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::Io(err) => Some(err),
        }
    }
}

impl From<Error> for SerdeError {
    fn from(err: Error) -> Self {
        Self::Pb(err)
    }
}

impl From<serde_json::Error> for SerdeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<io::Error> for SerdeError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Explicitly tagged PrintableBinary bytes that round-trip through PB JSON with Serde.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaggedBytes {
    bytes: Vec<u8>,
    kind: TagKind,
}

impl TaggedBytes {
    /// Wrap raw bytes for bytewise v1 encoding (`\u{f000}ρΒ1_...`).
    ///
    /// `@big_o: pb_json::serde_support::TaggedBytes::bytewise | n = 1 | time = O(1) | space = O(1)`
    pub fn bytewise(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            kind: TagKind::Bytewise,
        }
    }

    /// Wrap raw bytes for textual v1 encoding (`\u{f000}ρΤ1_...`).
    ///
    /// `@big_o: pb_json::serde_support::TaggedBytes::textual | n = 1 | time = O(1) | space = O(1)`
    pub fn textual(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            kind: TagKind::Textual,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn kind(&self) -> TagKind {
        self.kind
    }

    /// Encode into its canonical tagged PB string.
    ///
    /// `@big_o: pb_json::serde_support::TaggedBytes::to_pb_string | n = self.bytes.len() | time = O(n) | space = O(n)`
    pub fn to_pb_string(&self) -> String {
        match self.kind {
            TagKind::Bytewise => encode_bytewise_tag(&self.bytes),
            TagKind::Textual => encode_textual_tag(&self.bytes),
        }
    }
}

impl Serialize for TaggedBytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_pb_string())
    }
}

impl<'de> Deserialize<'de> for TaggedBytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        match extract_value_tagged(&raw).map_err(de::Error::custom)? {
            Extracted::Tagged { bytes, kind } => Ok(Self { bytes, kind }),
            Extracted::AsciiText(_) => unreachable!("extract_value_tagged only returns Tagged"),
        }
    }
}

impl Serialize for Extracted {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::AsciiText(text) => serializer.serialize_str(text),
            Self::Tagged { bytes, kind } => {
                let encoded = match kind {
                    TagKind::Bytewise => encode_bytewise_tag(bytes),
                    TagKind::Textual => encode_textual_tag(bytes),
                };
                serializer.serialize_str(&encoded)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Extracted {
    /// Deserialize an extracted value from a string inside `pb_json::from_str` / `from_slice`.
    ///
    /// Tagged payloads decode to `Extracted::Tagged`; plain ASCII strings decode to
    /// `Extracted::AsciiText`; untagged non-ASCII strings are rejected.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        if raw.starts_with("\u{f000}\u{03c1}") {
            return extract_value_tagged(&raw).map_err(de::Error::custom);
        }
        if raw.is_ascii() {
            Ok(Self::AsciiText(raw))
        } else {
            Err(de::Error::custom(
                "invalid extraction target, expected ASCII text or a tagged value",
            ))
        }
    }
}

impl Serialize for Stats {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut st = serializer.serialize_struct("Stats", 3)?;
        st.serialize_field("text", &self.text)?;
        st.serialize_field("bytewise", &self.bytewise)?;
        st.serialize_field("textual", &self.textual)?;
        st.end()
    }
}

impl<'de> Deserialize<'de> for Stats {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StatsVisitor;
        impl<'de> Visitor<'de> for StatsVisitor {
            type Value = Stats;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a PB JSON inspect stats object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Stats, M::Error> {
                let mut text = None;
                let mut bytewise = None;
                let mut textual = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "text" => {
                            if text.is_some() {
                                return Err(de::Error::duplicate_field("text"));
                            }
                            text = Some(map.next_value()?);
                        }
                        "bytewise" => {
                            if bytewise.is_some() {
                                return Err(de::Error::duplicate_field("bytewise"));
                            }
                            bytewise = Some(map.next_value()?);
                        }
                        "textual" => {
                            if textual.is_some() {
                                return Err(de::Error::duplicate_field("textual"));
                            }
                            textual = Some(map.next_value()?);
                        }
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["text", "bytewise", "textual"],
                            ));
                        }
                    }
                }
                Ok(Stats {
                    text: text.ok_or_else(|| de::Error::missing_field("text"))?,
                    bytewise: bytewise.ok_or_else(|| de::Error::missing_field("bytewise"))?,
                    textual: textual.ok_or_else(|| de::Error::missing_field("textual"))?,
                })
            }
        }
        deserializer.deserialize_struct("Stats", &["text", "bytewise", "textual"], StatsVisitor)
    }
}

/// Serde `#[serde(with = "pb_json::bytewise")]` helper for `Vec<u8>` fields.
pub mod bytewise {
    use serde::de;
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::value::{encode_bytewise_tag, extract_value_tagged};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&encode_bytewise_tag(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let raw = String::deserialize(deserializer)?;
        extract_value_tagged(&raw)
            .map(|extracted| extracted.into_bytes())
            .map_err(de::Error::custom)
    }
}

/// Serde `#[serde(with = "pb_json::textual")]` helper for `Vec<u8>` fields.
pub mod textual {
    use serde::de;
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::value::{encode_textual_tag, extract_value_tagged};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&encode_textual_tag(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let raw = String::deserialize(deserializer)?;
        extract_value_tagged(&raw)
            .map(|extracted| extracted.into_bytes())
            .map_err(de::Error::custom)
    }
}

/// Strictly validate and decode PB JSON from a string slice, then deserialize `T` via `serde_json`.
///
/// Untagged PB text values are decoded automatically into ordinary strings; object keys are
/// left untouched; validated tagged payloads stay intact for `TaggedBytes` / `bytewise` / `textual`
/// or string inspection.
///
/// `@big_o: pb_json::serde_support::from_str | n = input.len() | time = O(n) | space = O(n)`
pub fn from_str<T: DeserializeOwned>(input: &str) -> Result<T, SerdeError> {
    from_slice(input.as_bytes())
}

/// Strictly validate and decode PB JSON from bytes, then deserialize `T` via `serde_json`.
///
/// `@big_o: pb_json::serde_support::from_slice | n = input.len() | time = O(n) | space = O(n)`
pub fn from_slice<T: DeserializeOwned>(input: &[u8]) -> Result<T, SerdeError> {
    let decoded = decode(input)?;
    Ok(serde_json::from_str(&decoded)?)
}

/// Read, strictly validate, and decode PB JSON from a reader, then deserialize `T`.
///
/// `@big_o: pb_json::serde_support::from_reader | n = stream_bytes | time = O(n) | space = O(n)`
pub fn from_reader<R: Read, T: DeserializeOwned>(mut reader: R) -> Result<T, SerdeError> {
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    from_slice(&buf)
}

/// Serialize `value` as compact PB JSON.
///
/// `@big_o: pb_json::serde_support::to_string | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String, SerdeError> {
    let ordinary = serde_json::to_string(value)?;
    Ok(encode(ordinary)?)
}

/// Serialize `value` as pretty-printed PB JSON.
///
/// `@big_o: pb_json::serde_support::to_string_pretty | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn to_string_pretty<T: Serialize + ?Sized>(value: &T) -> Result<String, SerdeError> {
    let ordinary = serde_json::to_string_pretty(value)?;
    Ok(encode(ordinary)?)
}

/// Serialize `value` as compact PB JSON in literal mode (quoting any tag-shaped strings as text).
///
/// `@big_o: pb_json::serde_support::to_string_literal | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn to_string_literal<T: Serialize + ?Sized>(value: &T) -> Result<String, SerdeError> {
    let ordinary = serde_json::to_string(value)?;
    Ok(encode_literal(ordinary)?)
}

/// Serialize `value` as pretty-printed PB JSON in literal mode.
///
/// `@big_o: pb_json::serde_support::to_string_pretty_literal | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn to_string_pretty_literal<T: Serialize + ?Sized>(value: &T) -> Result<String, SerdeError> {
    let ordinary = serde_json::to_string_pretty(value)?;
    Ok(encode_literal(ordinary)?)
}

/// Serialize `value` as compact PB JSON into `writer`.
///
/// `@big_o: pb_json::serde_support::to_writer | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn to_writer<W: Write, T: Serialize + ?Sized>(
    mut writer: W,
    value: &T,
) -> Result<(), SerdeError> {
    let pb = to_string(value)?;
    writer.write_all(pb.as_bytes())?;
    Ok(())
}

/// Serialize `value` as pretty-printed PB JSON into `writer`.
///
/// `@big_o: pb_json::serde_support::to_writer_pretty | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn to_writer_pretty<W: Write, T: Serialize + ?Sized>(
    mut writer: W,
    value: &T,
) -> Result<(), SerdeError> {
    let pb = to_string_pretty(value)?;
    writer.write_all(pb.as_bytes())?;
    Ok(())
}

#[derive(Clone, Copy)]
enum WalkMode {
    Encode,
    EncodeLiteral,
    Decode,
}

fn transform_json_value(mut root: Value, mode: WalkMode) -> Result<Value, Error> {
    let mut stack = vec![&mut root];
    while let Some(node) = stack.pop() {
        match node {
            Value::String(text) => {
                let converted = match mode {
                    WalkMode::Encode => encode_value(text),
                    WalkMode::EncodeLiteral => encode_value_literal(text),
                    WalkMode::Decode => decode_value(text),
                }
                .map_err(|err| Error::invalid_pb(text.as_bytes(), err.offset, err.reason))?;
                *text = converted.value;
            }
            Value::Array(items) => {
                for item in items.iter_mut().rev() {
                    stack.push(item);
                }
            }
            Value::Object(map) => {
                // Leave object keys untouched; transform only values.
                for val in map.values_mut() {
                    stack.push(val);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    Ok(root)
}

/// Iteratively decode all PB string values inside a `serde_json::Value`, leaving keys untouched.
///
/// `@big_o: pb_json::serde_support::decode_json_value | n = total_nodes_and_string_bytes | time = O(n) | space = O(n)`
pub fn decode_json_value(value: Value) -> Result<Value, Error> {
    transform_json_value(value, WalkMode::Decode)
}

/// Iteratively encode all string values inside a `serde_json::Value` to PB JSON form.
///
/// `@big_o: pb_json::serde_support::encode_json_value | n = total_nodes_and_string_bytes | time = O(n) | space = O(n)`
pub fn encode_json_value(value: Value) -> Result<Value, Error> {
    transform_json_value(value, WalkMode::Encode)
}

/// Iteratively encode all string values inside a `serde_json::Value` in literal mode.
///
/// `@big_o: pb_json::serde_support::encode_json_value_literal | n = total_nodes_and_string_bytes | time = O(n) | space = O(n)`
pub fn encode_json_value_literal(value: Value) -> Result<Value, Error> {
    transform_json_value(value, WalkMode::EncodeLiteral)
}
