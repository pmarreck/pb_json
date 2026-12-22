//! String-value PB JSON codec and explicit PrintableBinary tag handling.

use std::fmt;
use std::sync::OnceLock;

use printable_binary::recovery::{decode_bytewise, decode_textual_payload};
use printable_binary::textual;
use printable_binary::{DecodeOptions, ENCODE, MAP_DATA};

/// Quote marker U+F000 (Private Use Area).
pub const MARKER: char = '\u{f000}';
/// Canonical PrintableBinary bytewise v1 tag prefix (`\u{f000}ρΒ1_`).
pub const BYTEWISE_TAG: &str = "\u{f000}\u{03c1}\u{0392}1_";
/// Canonical PrintableBinary textual v1 tag prefix (`\u{f000}ρΤ1_`).
pub const TEXTUAL_TAG: &str = "\u{f000}\u{03c1}\u{03a4}1_";
const RESERVED_PREFIX: &str = "\u{f000}\u{03c1}";

/// Category of a PB JSON string value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueKind {
    Text,
    Bytewise,
    Textual,
}

/// Tag mode of an explicitly tagged PrintableBinary string value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TagKind {
    Bytewise,
    Textual,
}

/// Result of encoding or decoding a single string value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Converted {
    pub value: String,
    pub kind: ValueKind,
}

/// Result of extracting a string value: either decoded ASCII text or tagged raw bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Extracted {
    AsciiText(String),
    Tagged { bytes: Vec<u8>, kind: TagKind },
}

impl Extracted {
    /// Borrow the extracted bytes regardless of whether they came from ASCII text or a tag.
    ///
    /// `@big_o: pb_json::value::Extracted::as_bytes | n = 1 | time = O(1) | space = O(1)`
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::AsciiText(text) => text.as_bytes(),
            Self::Tagged { bytes, .. } => bytes.as_slice(),
        }
    }

    /// Consume and return the extracted bytes.
    ///
    /// `@big_o: pb_json::value::Extracted::into_bytes | n = 1 | time = O(1) | space = O(1)`
    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Self::AsciiText(text) => text.into_bytes(),
            Self::Tagged { bytes, .. } => bytes,
        }
    }

    /// Return `true` when the bytes originated from an explicit PrintableBinary tag.
    ///
    /// `@big_o: pb_json::value::Extracted::is_tagged | n = 1 | time = O(1) | space = O(1)`
    pub fn is_tagged(&self) -> bool {
        matches!(self, Self::Tagged { .. })
    }

    /// Return the decoded ASCII string when the value was untagged ASCII text.
    ///
    /// `@big_o: pb_json::value::Extracted::as_ascii_str | n = 1 | time = O(1) | space = O(1)`
    pub fn as_ascii_str(&self) -> Option<&str> {
        match self {
            Self::AsciiText(text) => Some(text.as_str()),
            Self::Tagged { .. } => None,
        }
    }

    /// Return the tag mode when the value was explicitly tagged.
    ///
    /// `@big_o: pb_json::value::Extracted::tag_kind | n = 1 | time = O(1) | space = O(1)`
    pub fn tag_kind(&self) -> Option<TagKind> {
        match self {
            Self::AsciiText(_) => None,
            Self::Tagged { kind, .. } => Some(*kind),
        }
    }
}

/// Error produced when converting or extracting a single string value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ValueError {
    pub offset: usize,
    pub reason: &'static str,
}

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at value byte {}", self.reason, self.offset)
    }
}

impl std::error::Error for ValueError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    Encode,
    Literal,
    Decode,
    Extract,
}

#[inline]
fn is_active_byte(b: u8) -> bool {
    b < 32 || b == b'"' || b == b'\\'
}

fn glyph_str(b: u8) -> &'static str {
    let (off, len) = ENCODE[b as usize];
    let slice = &MAP_DATA[off as usize..off as usize + len as usize];
    std::str::from_utf8(slice).expect("pinned PrintableBinary character map is valid UTF-8")
}

fn active_glyph_table() -> &'static [(char, u8); 34] {
    static TABLE: OnceLock<[(char, u8); 34]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut entries = [('\0', 0u8); 34];
        let mut count = 0usize;
        for byte in 0u8..=255 {
            if is_active_byte(byte) {
                let mut chars = glyph_str(byte).chars();
                let ch = chars.next().expect("active PB glyph has one scalar");
                assert!(
                    chars.next().is_none(),
                    "active PB glyph must be a single Unicode scalar"
                );
                entries[count] = (ch, byte);
                count += 1;
            }
        }
        assert_eq!(count, 34, "expected 34 active PB JSON glyphs");
        entries.sort_by_key(|&(ch, _)| ch);
        entries
    })
}

#[inline]
fn active_glyph_byte(ch: char) -> Option<u8> {
    let table = active_glyph_table();
    table
        .binary_search_by_key(&ch, |&(glyph, _)| glyph)
        .ok()
        .map(|idx| table[idx].1)
}

fn decode_tagged_payload(input: &str) -> Result<(Vec<u8>, TagKind), ValueError> {
    let kind = if input.starts_with(TEXTUAL_TAG) {
        TagKind::Textual
    } else if input.starts_with(BYTEWISE_TAG) {
        TagKind::Bytewise
    } else {
        return Err(ValueError {
            offset: 0,
            reason: "invalid PB tag, expected bytewise or textual v1",
        });
    };
    let tag_len = match kind {
        TagKind::Textual => TEXTUAL_TAG.len(),
        TagKind::Bytewise => BYTEWISE_TAG.len(),
    };
    let payload = &input.as_bytes()[tag_len..];
    let decoded = match kind {
        TagKind::Textual => {
            decode_textual_payload(payload, |event| Err(tag_len + event.input_offset))
        }
        TagKind::Bytewise => decode_bytewise(payload, DecodeOptions::default(), |event| {
            Err(tag_len + event.input_offset)
        }),
    }
    .map_err(|offset| ValueError {
        offset,
        reason: "invalid or noncanonical PB payload",
    })?;
    Ok((decoded.bytes, kind))
}

pub(crate) fn convert_value(input: &str, mode: Mode) -> Result<Converted, ValueError> {
    if mode != Mode::Literal && input.starts_with(RESERVED_PREFIX) {
        let (_, tag_kind) = decode_tagged_payload(input)?;
        let kind = match tag_kind {
            TagKind::Bytewise => ValueKind::Bytewise,
            TagKind::Textual => ValueKind::Textual,
        };
        return Ok(Converted {
            value: input.to_string(),
            kind,
        });
    }

    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices();
    while let Some((offset, ch)) = chars.next() {
        let marked = ch == MARKER;
        let glyph = active_glyph_byte(ch);
        match mode {
            Mode::Decode | Mode::Extract => {
                if marked {
                    let Some((_, next)) = chars.next() else {
                        return Err(ValueError {
                            offset,
                            reason: "invalid dangling PB quote",
                        });
                    };
                    if active_glyph_byte(next).is_none() && next != MARKER {
                        return Err(ValueError {
                            offset,
                            reason: "invalid PB quote, expected a replacement glyph or U+F000",
                        });
                    }
                    out.push(next);
                } else if let Some(byte) = glyph {
                    out.push(byte as char);
                } else if ch.is_ascii() && is_active_byte(ch as u8) {
                    return Err(ValueError {
                        offset,
                        reason: "invalid unencoded control, quote or backslash in PB text",
                    });
                } else {
                    out.push(ch);
                }
            }
            Mode::Encode | Mode::Literal => {
                if ch.is_ascii() && is_active_byte(ch as u8) {
                    out.push_str(glyph_str(ch as u8));
                } else {
                    if marked || glyph.is_some() {
                        out.push(MARKER);
                    }
                    out.push(ch);
                }
            }
        }
    }

    Ok(Converted {
        value: out,
        kind: ValueKind::Text,
    })
}

/// Encode a single decoded JSON string value into PB JSON form.
///
/// Validated tagged values pass through unchanged. Malformed tags fail.
///
/// `@big_o: pb_json::value::encode_value | n = input.len() | time = O(n) | space = O(n)`
pub fn encode_value(input: &str) -> Result<Converted, ValueError> {
    convert_value(input, Mode::Encode)
}

/// Encode a single decoded JSON string value treating any tag-shaped prefix as literal text.
///
/// `@big_o: pb_json::value::encode_value_literal | n = input.len() | time = O(n) | space = O(n)`
pub fn encode_value_literal(input: &str) -> Result<Converted, ValueError> {
    convert_value(input, Mode::Literal)
}

/// Decode a single PB JSON string value back to ordinary text, keeping validated tags intact.
///
/// `@big_o: pb_json::value::decode_value | n = input.len() | time = O(n) | space = O(n)`
pub fn decode_value(input: &str) -> Result<Converted, ValueError> {
    convert_value(input, Mode::Decode)
}

/// Extract a single PB JSON string value into decoded ASCII text or tagged raw bytes.
///
/// `@big_o: pb_json::value::extract_value | n = input.len() | time = O(n) | space = O(n)`
pub fn extract_value(input: &str) -> Result<Extracted, ValueError> {
    extract_value_with_mode(input, false)
}

/// Extract a single PB JSON string value, requiring an explicit PrintableBinary tag.
///
/// `@big_o: pb_json::value::extract_value_tagged | n = input.len() | time = O(n) | space = O(n)`
pub fn extract_value_tagged(input: &str) -> Result<Extracted, ValueError> {
    extract_value_with_mode(input, true)
}

pub(crate) fn extract_value_with_mode(
    input: &str,
    tagged_only: bool,
) -> Result<Extracted, ValueError> {
    if input.starts_with(RESERVED_PREFIX) {
        let (bytes, kind) = decode_tagged_payload(input)?;
        return Ok(Extracted::Tagged { bytes, kind });
    }
    if tagged_only {
        return Err(ValueError {
            offset: 0,
            reason: "invalid extraction target, expected a tagged value",
        });
    }
    let decoded = convert_value(input, Mode::Extract)?;
    if !decoded.value.is_ascii() {
        return Err(ValueError {
            offset: 0,
            reason: "invalid extraction target, expected ASCII text or a tagged value",
        });
    }
    Ok(Extracted::AsciiText(decoded.value))
}

/// Encode arbitrary bytes as a canonical bytewise v1 tagged PB string (`\u{f000}ρΒ1_...`).
///
/// `@big_o: pb_json::value::encode_bytewise_tag | n = bytes.len() | time = O(n) | space = O(n)`
pub fn encode_bytewise_tag(bytes: &[u8]) -> String {
    let mut out =
        String::with_capacity(BYTEWISE_TAG.len() + printable_binary::encode_bound(bytes.len()));
    out.push_str(BYTEWISE_TAG);
    let encoded = printable_binary::encode(bytes);
    let text =
        std::str::from_utf8(&encoded).expect("PrintableBinary bytewise output is valid UTF-8");
    out.push_str(text);
    out
}

/// Encode arbitrary bytes as a canonical textual v1 tagged PB string (`\u{f000}ρΤ1_...`).
///
/// `@big_o: pb_json::value::encode_textual_tag | n = bytes.len() | time = O(n) | space = O(n)`
pub fn encode_textual_tag(bytes: &[u8]) -> String {
    let encoded = textual::encode(bytes);
    String::from_utf8(encoded).expect("PrintableBinary textual output is valid UTF-8")
}
