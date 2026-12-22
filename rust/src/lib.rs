//! Pure Rust implementation of PrintableBinary JSON values (PB JSON).
//!
//! PB JSON keeps files valid strict UTF-8 JSON while rendering ASCII controls,
//! quotes, and backslashes inside string values as readable PrintableBinary
//! glyphs. Object keys, numbers, and layout stay intact, and explicitly tagged
//! PrintableBinary payloads carry arbitrary binary bytes safely through JSON.

#![forbid(unsafe_code)]

pub mod document;
pub mod error;
mod json;
mod json_lex;
#[cfg(feature = "serde")]
pub mod serde_lines;
#[cfg(feature = "serde")]
pub mod serde_support;
pub mod value;

pub use document::{
    decode, decode_lines, encode, encode_lines, encode_lines_literal, encode_literal, extract,
    extract_tagged, inspect, inspect_lines, inspect_lines_iter, validate, validate_lines,
    InspectLines, LineError, Stats,
};
pub use error::{locate, Error, ErrorKind, Location};
#[cfg(feature = "serde")]
pub use serde_lines::{
    from_lines, from_lines_slice, from_lines_str, to_lines, to_lines_literal, to_lines_string,
    write_line, write_line_literal, LineReader, LineSerdeError,
};
#[cfg(feature = "serde")]
pub use serde_support::{
    bytewise, decode_json_value, encode_json_value, encode_json_value_literal, from_reader,
    from_slice, from_str, textual, to_string, to_string_literal, to_string_pretty,
    to_string_pretty_literal, to_writer, to_writer_pretty, SerdeError, TaggedBytes,
};
pub use value::{
    decode_value, encode_bytewise_tag, encode_textual_tag, encode_value, encode_value_literal,
    extract_value, extract_value_tagged, Converted, Extracted, TagKind, ValueError, ValueKind,
    BYTEWISE_TAG, MARKER, TEXTUAL_TAG,
};
