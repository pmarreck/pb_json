//! Strict RFC 8259 token lexing, string unescaping/quoting, and RFC 6901 pointer parsing.

use std::borrow::Cow;

use crate::error::Error;

pub(crate) fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && matches!(bytes[*pos], b' ' | b'\t' | b'\n' | b'\r') {
        *pos += 1;
    }
}

pub(crate) fn parse_pointer(pointer: &str) -> Option<Vec<String>> {
    if pointer.is_empty() {
        return Some(Vec::new());
    }
    let rest = pointer.strip_prefix('/')?;
    let mut segments = Vec::new();
    for raw in rest.split('/') {
        let mut decoded = String::with_capacity(raw.len());
        let mut chars = raw.chars();
        while let Some(ch) = chars.next() {
            if ch == '~' {
                match chars.next() {
                    Some('0') => decoded.push('~'),
                    Some('1') => decoded.push('/'),
                    _ => return None,
                }
            } else {
                decoded.push(ch);
            }
        }
        segments.push(decoded);
    }
    Some(segments)
}

pub(crate) fn parse_array_index(seg: &str) -> Option<usize> {
    if seg == "0" {
        return Some(0);
    }
    let first = *seg.as_bytes().first()?;
    if !(b'1'..=b'9').contains(&first) || !seg.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    seg.parse::<usize>().ok()
}

fn hex_nibble(b: u8) -> Option<u16> {
    match b {
        b'0'..=b'9' => Some((b - b'0') as u16),
        b'a'..=b'f' => Some((b - b'a' + 10) as u16),
        b'A'..=b'F' => Some((b - b'A' + 10) as u16),
        _ => None,
    }
}

fn parse_hex4(bytes: &[u8], pos: usize) -> Option<u16> {
    if pos + 4 > bytes.len() {
        return None;
    }
    let a = hex_nibble(bytes[pos])?;
    let b = hex_nibble(bytes[pos + 1])?;
    let c = hex_nibble(bytes[pos + 2])?;
    let d = hex_nibble(bytes[pos + 3])?;
    Some((a << 12) | (b << 8) | (c << 4) | d)
}

/// Parse and unescape one RFC 8259 JSON string starting at `start` (pointing at `"`).
///
/// `@big_o: pb_json::json_lex::parse_json_string | n = string_bytes | time = O(n) | space = O(n)`
pub(crate) fn parse_json_string<'a>(
    input: &'a [u8],
    source: &'a str,
    start: usize,
) -> Result<(Cow<'a, str>, usize), Error> {
    let bytes = source.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Ok((Cow::Borrowed(&source[start + 1..i]), i + 1));
        }
        if b < 0x20 {
            return Err(Error::invalid_json(
                input,
                i,
                "unescaped control character in string",
            ));
        }
        if b == b'\\' {
            break;
        }
        i += 1;
    }
    if i >= bytes.len() {
        return Err(Error::invalid_json(input, i, "unterminated string"));
    }

    let mut out = String::with_capacity(i - start);
    out.push_str(&source[start + 1..i]);
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Ok((Cow::Owned(out), i + 1));
        }
        if b < 0x20 {
            return Err(Error::invalid_json(
                input,
                i,
                "unescaped control character in string",
            ));
        }
        if b == b'\\' {
            let esc_pos = i;
            i += 1;
            if i >= bytes.len() {
                return Err(Error::invalid_json(input, esc_pos, "unterminated escape"));
            }
            match bytes[i] {
                b'"' => {
                    out.push('"');
                    i += 1;
                }
                b'\\' => {
                    out.push('\\');
                    i += 1;
                }
                b'/' => {
                    out.push('/');
                    i += 1;
                }
                b'b' => {
                    out.push('\x08');
                    i += 1;
                }
                b'f' => {
                    out.push('\x0c');
                    i += 1;
                }
                b'n' => {
                    out.push('\n');
                    i += 1;
                }
                b'r' => {
                    out.push('\r');
                    i += 1;
                }
                b't' => {
                    out.push('\t');
                    i += 1;
                }
                b'u' => {
                    i += 1;
                    let code = parse_hex4(bytes, i).ok_or_else(|| {
                        Error::invalid_json(input, esc_pos, "invalid Unicode escape")
                    })?;
                    i += 4;
                    if (0xD800..=0xDBFF).contains(&code) {
                        if i + 2 > bytes.len() || bytes[i] != b'\\' || bytes[i + 1] != b'u' {
                            return Err(Error::invalid_json(
                                input,
                                esc_pos,
                                "unpaired high surrogate",
                            ));
                        }
                        let low = parse_hex4(bytes, i + 2).ok_or_else(|| {
                            Error::invalid_json(input, i, "invalid low surrogate escape")
                        })?;
                        if !(0xDC00..=0xDFFF).contains(&low) {
                            return Err(Error::invalid_json(
                                input,
                                i,
                                "expected low surrogate after high surrogate",
                            ));
                        }
                        i += 6;
                        let scalar =
                            0x10000 + ((((code as u32) - 0xD800) << 10) | ((low as u32) - 0xDC00));
                        let ch = char::from_u32(scalar).ok_or_else(|| {
                            Error::invalid_json(input, esc_pos, "invalid Unicode scalar")
                        })?;
                        out.push(ch);
                    } else if (0xDC00..=0xDFFF).contains(&code) {
                        return Err(Error::invalid_json(
                            input,
                            esc_pos,
                            "unpaired low surrogate",
                        ));
                    } else {
                        let ch = char::from_u32(code as u32).ok_or_else(|| {
                            Error::invalid_json(input, esc_pos, "invalid Unicode scalar")
                        })?;
                        out.push(ch);
                    }
                }
                _ => {
                    return Err(Error::invalid_json(
                        input,
                        esc_pos,
                        "invalid escape character",
                    ));
                }
            }
        } else {
            let chunk_start = i;
            while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\\' && bytes[i] >= 0x20 {
                i += 1;
            }
            out.push_str(&source[chunk_start..i]);
        }
    }
    Err(Error::invalid_json(
        input,
        bytes.len(),
        "unterminated string",
    ))
}

/// Validate one RFC 8259 number token syntactically without floating-point conversion.
///
/// `@big_o: pb_json::json_lex::scan_number | n = token_bytes | time = O(n) | space = O(1)`
pub(crate) fn scan_number(input: &[u8], pos: &mut usize) -> Result<(), Error> {
    let mut i = *pos;
    if i < input.len() && input[i] == b'-' {
        i += 1;
    }
    if i >= input.len() {
        return Err(Error::invalid_json(input, i, "invalid number"));
    }
    match input[i] {
        b'0' => {
            i += 1;
        }
        b'1'..=b'9' => {
            i += 1;
            while i < input.len() && input[i].is_ascii_digit() {
                i += 1;
            }
        }
        _ => return Err(Error::invalid_json(input, i, "invalid number")),
    }
    if i < input.len() && input[i] == b'.' {
        i += 1;
        if i >= input.len() || !input[i].is_ascii_digit() {
            return Err(Error::invalid_json(
                input,
                i,
                "expected digit after decimal point",
            ));
        }
        while i < input.len() && input[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < input.len() && matches!(input[i], b'e' | b'E') {
        i += 1;
        if i < input.len() && matches!(input[i], b'+' | b'-') {
            i += 1;
        }
        if i >= input.len() || !input[i].is_ascii_digit() {
            return Err(Error::invalid_json(input, i, "expected digit in exponent"));
        }
        while i < input.len() && input[i].is_ascii_digit() {
            i += 1;
        }
    }
    *pos = i;
    Ok(())
}

/// Align a byte offset inside decoded string `text` back to its spelling in `source`.
///
/// `@big_o: pb_json::json_lex::source_offset | n = min(offset, text.len()) | time = O(n) | space = O(1)`
pub(crate) fn source_offset(source: &str, start: usize, text: &str, offset: usize) -> usize {
    let src = source.as_bytes();
    let mut i = start + 1;
    let mut j = 0usize;
    let target = offset.min(text.len());
    while j < target {
        let ch = text[j..].chars().next().expect("valid UTF-8 boundary");
        let n = ch.len_utf8();
        if src[i] != b'\\' {
            i += n;
        } else if src[i + 1] != b'u' {
            i += 2;
        } else {
            i += if n == 4 { 12 } else { 6 };
        }
        j += n;
    }
    i
}

/// Write `text` as a JSON string literal with minimal RFC 8259 escaping.
///
/// `@big_o: pb_json::json_lex::quote_json_string | n = text.len() | time = O(n) | space = O(n)`
pub(crate) fn quote_json_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let b = c as u8;
                const HEX: &[u8; 16] = b"0123456789abcdef";
                out.push_str("\\u00");
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0f) as usize] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
