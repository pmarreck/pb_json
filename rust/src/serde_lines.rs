//! Typed Serde streaming helpers for PB JSON Lines / NDJSON (`.pb.jsonl`, `.pb.ndjson`).

use std::fmt;
use std::io::{self, BufRead, Cursor, Write};
use std::marker::PhantomData;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::serde_support::{from_slice, to_string, to_string_literal, SerdeError};

/// Error produced while reading typed records from PB JSON Lines / NDJSON.
#[derive(Debug)]
pub enum LineSerdeError {
    Io(io::Error),
    Record {
        record: u64,
        stream_offset: u64,
        source: SerdeError,
    },
}

impl fmt::Display for LineSerdeError {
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

impl std::error::Error for LineSerdeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Record { source, .. } => Some(source),
        }
    }
}

impl From<io::Error> for LineSerdeError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Streaming iterator deserializing one PB JSON record per line into `T`.
///
/// Reads raw bytes up to LF so embedded NUL bytes are preserved and CRLF byte
/// offsets match `pb-json --lines`. Stops on EOF or I/O failure; on a malformed
/// record, yields `Err(LineSerdeError::Record { .. })` and allows continuing to
/// subsequent records with accurate stream offsets.
pub struct LineReader<R, T> {
    reader: R,
    buf: Vec<u8>,
    record: u64,
    base: u64,
    done: bool,
    _marker: PhantomData<T>,
}

impl<R: BufRead, T: DeserializeOwned> Iterator for LineReader<R, T> {
    type Item = Result<T, LineSerdeError>;

    /// `@big_o: pb_json::serde_lines::LineReader::next | n = line_bytes | time = O(n) | space = O(n)`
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
                return Some(Err(LineSerdeError::Io(err)));
            }
        };
        let consumed = read as u64;
        if self.buf.last() == Some(&b'\n') {
            self.buf.pop();
        }
        self.record += 1;
        let current_base = self.base;
        self.base += consumed;
        match from_slice::<T>(&self.buf) {
            Ok(value) => Some(Ok(value)),
            Err(source) => {
                let offset = match &source {
                    SerdeError::Pb(err) => err.location().map(|loc| loc.offset as u64).unwrap_or(0),
                    SerdeError::Json(_) | SerdeError::Io(_) => 0,
                };
                Some(Err(LineSerdeError::Record {
                    record: self.record,
                    stream_offset: current_base + offset,
                    source,
                }))
            }
        }
    }
}

/// Deserialize a PB JSON Lines / NDJSON stream one record at a time.
///
/// `@big_o: pb_json::serde_lines::from_lines | n = 1 | time = O(1) | space = O(1)`
pub fn from_lines<R: BufRead, T: DeserializeOwned>(reader: R) -> LineReader<R, T> {
    LineReader {
        reader,
        buf: Vec::new(),
        record: 0,
        base: 0,
        done: false,
        _marker: PhantomData,
    }
}

/// Deserialize a PB JSON Lines / NDJSON string slice one record at a time.
///
/// `@big_o: pb_json::serde_lines::from_lines_str | n = 1 | time = O(1) | space = O(1)`
pub fn from_lines_str<T: DeserializeOwned>(input: &str) -> LineReader<Cursor<&[u8]>, T> {
    from_lines(Cursor::new(input.as_bytes()))
}

/// Deserialize a PB JSON Lines / NDJSON byte slice one record at a time.
///
/// `@big_o: pb_json::serde_lines::from_lines_slice | n = 1 | time = O(1) | space = O(1)`
pub fn from_lines_slice<T: DeserializeOwned>(input: &[u8]) -> LineReader<Cursor<&[u8]>, T> {
    from_lines(Cursor::new(input))
}

/// Write a single value as one compact PB JSON line followed by `\n` and flush.
///
/// `@big_o: pb_json::serde_lines::write_line | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn write_line<W: Write, T: Serialize + ?Sized>(
    mut writer: W,
    value: &T,
) -> Result<(), SerdeError> {
    let line = to_string(value)?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

/// Write a single value as one compact literal-mode PB JSON line followed by `\n` and flush.
///
/// `@big_o: pb_json::serde_lines::write_line_literal | n = serialized_bytes | time = O(n) | space = O(n)`
pub fn write_line_literal<W: Write, T: Serialize + ?Sized>(
    mut writer: W,
    value: &T,
) -> Result<(), SerdeError> {
    let line = to_string_literal(value)?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

/// Serialize an iterator of values as PB JSON Lines / NDJSON, flushing after each record.
///
/// `@big_o: pb_json::serde_lines::to_lines | n = total_serialized_bytes | time = O(n) | space = O(max_record_bytes)`
pub fn to_lines<W, I, T>(mut writer: W, values: I) -> Result<(), SerdeError>
where
    W: Write,
    I: IntoIterator<Item = T>,
    T: Serialize,
{
    for value in values {
        write_line(&mut writer, &value)?;
    }
    Ok(())
}

/// Serialize an iterator of values as literal-mode PB JSON Lines / NDJSON.
///
/// `@big_o: pb_json::serde_lines::to_lines_literal | n = total_serialized_bytes | time = O(n) | space = O(max_record_bytes)`
pub fn to_lines_literal<W, I, T>(mut writer: W, values: I) -> Result<(), SerdeError>
where
    W: Write,
    I: IntoIterator<Item = T>,
    T: Serialize,
{
    for value in values {
        write_line_literal(&mut writer, &value)?;
    }
    Ok(())
}

/// Serialize an iterator of values into an in-memory PB JSON Lines / NDJSON `String`.
///
/// `@big_o: pb_json::serde_lines::to_lines_string | n = total_serialized_bytes | time = O(n) | space = O(n)`
pub fn to_lines_string<I, T>(values: I) -> Result<String, SerdeError>
where
    I: IntoIterator<Item = T>,
    T: Serialize,
{
    let mut buf = Vec::new();
    to_lines(&mut buf, values)?;
    Ok(String::from_utf8(buf).expect("PB JSON Lines output is valid UTF-8"))
}
