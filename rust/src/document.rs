//! Document-level and JSON Lines PB JSON operations mirroring `pb_json.h`.

use std::fmt;
use std::io::{self, BufRead, Write};

use crate::error::Error;
use crate::json::{process_document, DocOp, DocOutput};
use crate::value::Extracted;

/// Counts of PB JSON string values (excluding object keys) in one document.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Stats {
    pub text: usize,
    pub bytewise: usize,
    pub textual: usize,
}

impl Stats {
    /// Format counts as compact JSON matching `pb-json inspect`.
    ///
    /// `@big_o: pb_json::document::Stats::to_json | n = 1 | time = O(1) | space = O(1)`
    pub fn to_json(&self) -> String {
        format!(
            r#"{{"text":{},"bytewise":{},"textual":{}}}"#,
            self.text, self.bytewise, self.textual
        )
    }
}

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            r#"{{"text":{},"bytewise":{},"textual":{}}}"#,
            self.text, self.bytewise, self.textual
        )
    }
}

/// Error produced while streaming JSON Lines / NDJSON records.
#[derive(Debug)]
pub enum LineError {
    Io(io::Error),
    Record {
        record: u64,
        stream_offset: u64,
        source: Error,
    },
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {}", err),
            Self::Record {
                record,
                stream_offset,
                source,
            } => write!(
                f,
                "record {}: {} (stream byte {})",
                record, source, stream_offset
            ),
        }
    }
}

impl std::error::Error for LineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Record { source, .. } => Some(source),
        }
    }
}

impl From<io::Error> for LineError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Convert ordinary strict JSON into PB JSON, preserving layout, keys, numbers, and valid tags.
///
/// `@big_o: pb_json::document::encode | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn encode(input: impl AsRef<[u8]>) -> Result<String, Error> {
    match process_document(input.as_ref(), DocOp::Encode, "")? {
        DocOutput::Text(text) => Ok(text),
        _ => unreachable!("Encode always produces Text"),
    }
}

/// Convert ordinary strict JSON into PB JSON, encoding tag-shaped strings as literal text.
///
/// `@big_o: pb_json::document::encode_literal | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn encode_literal(input: impl AsRef<[u8]>) -> Result<String, Error> {
    match process_document(input.as_ref(), DocOp::EncodeLiteral, "")? {
        DocOutput::Text(text) => Ok(text),
        _ => unreachable!("EncodeLiteral always produces Text"),
    }
}

/// Decode PB JSON string values back to ordinary JSON while preserving validated tags intact.
///
/// `@big_o: pb_json::document::decode | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn decode(input: impl AsRef<[u8]>) -> Result<String, Error> {
    match process_document(input.as_ref(), DocOp::Decode, "")? {
        DocOutput::Text(text) => Ok(text),
        _ => unreachable!("Decode always produces Text"),
    }
}

/// Strictly validate a PB JSON document (JSON syntax, duplicate keys, PB values, and tags).
///
/// `@big_o: pb_json::document::validate | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn validate(input: impl AsRef<[u8]>) -> Result<(), Error> {
    match process_document(input.as_ref(), DocOp::Validate, "")? {
        DocOutput::Empty => Ok(()),
        _ => unreachable!("Validate always produces Empty"),
    }
}

/// Validate a PB JSON document and count text, bytewise-tagged, and textual-tagged string values.
///
/// `@big_o: pb_json::document::inspect | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn inspect(input: impl AsRef<[u8]>) -> Result<Stats, Error> {
    match process_document(input.as_ref(), DocOp::Inspect, "")? {
        DocOutput::Stats(stats) => Ok(stats),
        _ => unreachable!("Inspect always produces Stats"),
    }
}

/// Validate the whole PB JSON document and extract the string selected by RFC 6901 `pointer`.
///
/// Accepts tagged binary payloads and untagged strings whose PB decoding yields pure ASCII.
/// Pass `""` for the root string.
///
/// `@big_o: pb_json::document::extract | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn extract(input: impl AsRef<[u8]>, pointer: &str) -> Result<Extracted, Error> {
    match process_document(input.as_ref(), DocOp::Extract, pointer)? {
        DocOutput::Extracted(extracted) => Ok(extracted),
        _ => unreachable!("Extract always produces Extracted"),
    }
}

/// Validate the whole PB JSON document and extract a tagged binary payload at `pointer`.
///
/// Rejects untagged strings even when they decode to pure ASCII (matches `--tagged-only`).
///
/// `@big_o: pb_json::document::extract_tagged | n = input.as_ref().len() | time = O(n) | space = O(n)`
pub fn extract_tagged(input: impl AsRef<[u8]>, pointer: &str) -> Result<Extracted, Error> {
    match process_document(input.as_ref(), DocOp::ExtractTagged, pointer)? {
        DocOutput::Extracted(extracted) => Ok(extracted),
        _ => unreachable!("ExtractTagged always produces Extracted"),
    }
}

fn stream_lines<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: Option<&mut W>,
    op: DocOp,
) -> Result<(), LineError> {
    let mut line = Vec::new();
    let mut record = 0u64;
    let mut base = 0u64;
    loop {
        line.clear();
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        let consumed = read as u64;
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        record += 1;
        match process_document(&line, op, "") {
            Ok(DocOutput::Text(text)) => {
                if let Some(out) = writer.as_deref_mut() {
                    out.write_all(text.as_bytes())?;
                    out.write_all(b"\n")?;
                    out.flush()?;
                }
            }
            Ok(DocOutput::Stats(stats)) => {
                if let Some(out) = writer.as_deref_mut() {
                    let json = stats.to_json();
                    out.write_all(json.as_bytes())?;
                    out.write_all(b"\n")?;
                    out.flush()?;
                }
            }
            Ok(DocOutput::Empty) => {}
            Ok(_) => unreachable!("unexpected line operation output"),
            Err(source) => {
                let offset = source.location().map(|loc| loc.offset as u64).unwrap_or(0);
                return Err(LineError::Record {
                    record,
                    stream_offset: base + offset,
                    source,
                });
            }
        }
        base += consumed;
    }
    Ok(())
}

/// Iterator over per-record [`Stats`] from a PB JSON Lines / NDJSON reader.
pub struct InspectLines<R> {
    reader: R,
    buf: Vec<u8>,
    record: u64,
    base: u64,
    done: bool,
}

impl<R: BufRead> Iterator for InspectLines<R> {
    type Item = Result<Stats, LineError>;

    /// `@big_o: pb_json::document::InspectLines::next | n = line_bytes | time = O(n) | space = O(n)`
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        self.buf.clear();
        let read = match self.reader.read_until(b'\n', &mut self.buf) {
            Ok(0) => {
                self.done = true;
                return None;
            }
            Ok(n) => n,
            Err(err) => {
                self.done = true;
                return Some(Err(LineError::Io(err)));
            }
        };
        let consumed = read as u64;
        if self.buf.last() == Some(&b'\n') {
            self.buf.pop();
        }
        self.record += 1;
        let current_base = self.base;
        self.base += consumed;
        match inspect(&self.buf) {
            Ok(stats) => Some(Ok(stats)),
            Err(source) => {
                let offset = source.location().map(|loc| loc.offset as u64).unwrap_or(0);
                Some(Err(LineError::Record {
                    record: self.record,
                    stream_offset: current_base + offset,
                    source,
                }))
            }
        }
    }
}

/// Stream ordinary JSON Lines / NDJSON records into PB JSON Lines one record at a time.
///
/// `@big_o: pb_json::document::encode_lines | n = total_bytes | time = O(n) | space = O(max_line_bytes)`
pub fn encode_lines<R: BufRead, W: Write>(reader: R, mut writer: W) -> Result<(), LineError> {
    stream_lines(reader, Some(&mut writer), DocOp::Encode)
}

/// Stream ordinary JSON Lines / NDJSON records into literal-mode PB JSON Lines.
///
/// `@big_o: pb_json::document::encode_lines_literal | n = total_bytes | time = O(n) | space = O(max_line_bytes)`
pub fn encode_lines_literal<R: BufRead, W: Write>(
    reader: R,
    mut writer: W,
) -> Result<(), LineError> {
    stream_lines(reader, Some(&mut writer), DocOp::EncodeLiteral)
}

/// Stream PB JSON Lines records back into ordinary JSON Lines one record at a time.
///
/// `@big_o: pb_json::document::decode_lines | n = total_bytes | time = O(n) | space = O(max_line_bytes)`
pub fn decode_lines<R: BufRead, W: Write>(reader: R, mut writer: W) -> Result<(), LineError> {
    stream_lines(reader, Some(&mut writer), DocOp::Decode)
}

/// Strictly validate PB JSON Lines one record at a time, reporting record and stream byte offsets.
///
/// `@big_o: pb_json::document::validate_lines | n = total_bytes | time = O(n) | space = O(max_line_bytes)`
pub fn validate_lines<R: BufRead>(reader: R) -> Result<(), LineError> {
    stream_lines::<R, io::Sink>(reader, None, DocOp::Validate)
}

/// Validate and inspect PB JSON Lines, writing one compact JSON stats object per line.
///
/// `@big_o: pb_json::document::inspect_lines | n = total_bytes | time = O(n) | space = O(max_line_bytes)`
pub fn inspect_lines<R: BufRead, W: Write>(reader: R, mut writer: W) -> Result<(), LineError> {
    stream_lines(reader, Some(&mut writer), DocOp::Inspect)
}

/// Stream per-record [`Stats`] from a PB JSON Lines / NDJSON reader as an iterator.
///
/// `@big_o: pb_json::document::inspect_lines_iter | n = 1 | time = O(1) | space = O(1)`
pub fn inspect_lines_iter<R: BufRead>(reader: R) -> InspectLines<R> {
    InspectLines {
        reader,
        buf: Vec::new(),
        record: 0,
        base: 0,
        done: false,
    }
}
