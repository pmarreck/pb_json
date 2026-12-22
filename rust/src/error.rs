//! Error types and UTF-8 scalar location tracking.

use std::fmt;

/// Byte offset and 1-based line and column (counted in UTF-8 scalars).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Location {
    pub offset: usize,
    pub line: usize,
    pub column: usize,
}

/// Classification of a PB JSON processing failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    InvalidJson,
    InvalidPb,
    InvalidPointer,
}

/// Structured error returned by document operations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    kind: ErrorKind,
    location: Option<Location>,
    reason: String,
}

impl Error {
    pub(crate) fn invalid_json(input: &[u8], offset: usize, reason: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::InvalidJson,
            location: Some(locate(input, offset)),
            reason: reason.into(),
        }
    }

    pub(crate) fn invalid_pb(input: &[u8], offset: usize, reason: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::InvalidPb,
            location: Some(locate(input, offset)),
            reason: reason.into(),
        }
    }

    pub(crate) fn invalid_pointer() -> Self {
        Self {
            kind: ErrorKind::InvalidPointer,
            location: None,
            reason: "invalid extraction target, JSON Pointer must select a string".to_string(),
        }
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn location(&self) -> Option<Location> {
        self.location
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.kind, self.location) {
            (ErrorKind::InvalidPointer, _) => f.write_str(&self.reason),
            (ErrorKind::InvalidJson, Some(loc)) => write!(
                f,
                "invalid JSON at byte {} (line {}, column {}): {}",
                loc.offset, loc.line, loc.column, self.reason
            ),
            (ErrorKind::InvalidPb, Some(loc)) => write!(
                f,
                "invalid PB at byte {} (line {}, column {}): {}",
                loc.offset, loc.line, loc.column, self.reason
            ),
            (ErrorKind::InvalidJson, None) => write!(f, "invalid JSON: {}", self.reason),
            (ErrorKind::InvalidPb, None) => write!(f, "invalid PB: {}", self.reason),
        }
    }
}

impl std::error::Error for Error {}

/// Compute 0-based byte offset and 1-based line and scalar column in `input`.
///
/// Matches `src/ffi.zig`: CR, LF, and CRLF each advance one line, and columns
/// count UTF-8 scalar leading bytes (`b & 0xc0 != 0x80`).
///
/// `@big_o: pb_json::error::locate | n = min(input.len(), offset) | time = O(n) | space = O(1)`
pub fn locate(input: &[u8], offset: usize) -> Location {
    let clamped = offset.min(input.len());
    let mut line = 1usize;
    let mut column = 1usize;
    for (i, &b) in input[..clamped].iter().enumerate() {
        if b == b'\n' || b == b'\r' {
            if b != b'\n' || i == 0 || input[i - 1] != b'\r' {
                line += 1;
            }
            column = 1;
        } else if b & 0xc0 != 0x80 {
            column += 1;
        }
    }
    Location {
        offset: clamped,
        line,
        column,
    }
}
