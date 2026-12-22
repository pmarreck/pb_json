//! Iterative strict RFC 8259 JSON document walker and splicer.

use std::collections::HashSet;

use crate::document::Stats;
use crate::error::Error;
use crate::json_lex::{
    parse_array_index, parse_json_string, parse_pointer, quote_json_string, scan_number, skip_ws,
    source_offset,
};
use crate::value::{convert_value, extract_value_with_mode, Extracted, Mode, ValueKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DocOp {
    Encode,
    EncodeLiteral,
    Decode,
    Validate,
    Inspect,
    Extract,
    ExtractTagged,
}

pub(crate) enum DocOutput {
    Text(String),
    Empty,
    Stats(Stats),
    Extracted(Extracted),
}

enum Frame {
    Array {
        index: usize,
        wanted_index: Option<usize>,
    },
    Object {
        names: HashSet<String>,
        wanted_segment: Option<usize>,
        next_value_matches: bool,
    },
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum State {
    Value,
    ObjectKey,
    AfterValue,
}

/// Validate, transform, inspect, or extract one strict JSON document in a single iterative pass.
///
/// `@big_o: pb_json::json::process_document | n = input.len() | time = O(n) | space = O(n)`
pub(crate) fn process_document(input: &[u8], op: DocOp, pointer: &str) -> Result<DocOutput, Error> {
    let source = std::str::from_utf8(input)
        .map_err(|err| Error::invalid_json(input, err.valid_up_to(), "invalid UTF-8"))?;
    let bytes = source.as_bytes();
    let mut pos = 0usize;
    skip_ws(bytes, &mut pos);
    if pos == bytes.len() {
        return Err(Error::invalid_json(input, pos, "empty input"));
    }

    let value_mode = match op {
        DocOp::Encode => Mode::Encode,
        DocOp::EncodeLiteral => Mode::Literal,
        DocOp::Decode
        | DocOp::Validate
        | DocOp::Inspect
        | DocOp::Extract
        | DocOp::ExtractTagged => Mode::Decode,
    };
    let writing = matches!(op, DocOp::Encode | DocOp::EncodeLiteral | DocOp::Decode);
    let extracting = matches!(op, DocOp::Extract | DocOp::ExtractTagged);
    let pointer_segs = if extracting {
        parse_pointer(pointer)
    } else {
        None
    };

    let mut stack: Vec<Frame> = Vec::new();
    let mut state = State::Value;
    let mut stats = Stats::default();
    let mut out = String::new();
    let mut first = 0usize;
    let mut target: Option<(String, usize)> = None;

    loop {
        match state {
            State::Value => {
                skip_ws(bytes, &mut pos);
                if pos >= bytes.len() {
                    return Err(Error::invalid_json(input, pos, "unexpected end of input"));
                }
                let depth = stack.len();
                let matches_prefix = match stack.last() {
                    None => pointer_segs.is_some(),
                    Some(Frame::Array {
                        index,
                        wanted_index,
                    }) => *wanted_index == Some(*index),
                    Some(Frame::Object {
                        next_value_matches, ..
                    }) => *next_value_matches,
                };
                match bytes[pos] {
                    b'{' => {
                        pos += 1;
                        skip_ws(bytes, &mut pos);
                        if pos < bytes.len() && bytes[pos] == b'}' {
                            pos += 1;
                            state = State::AfterValue;
                        } else {
                            let wanted_segment = if matches_prefix {
                                pointer_segs
                                    .as_ref()
                                    .filter(|segs| depth < segs.len())
                                    .map(|_| depth)
                            } else {
                                None
                            };
                            stack.push(Frame::Object {
                                names: HashSet::new(),
                                wanted_segment,
                                next_value_matches: false,
                            });
                            state = State::ObjectKey;
                        }
                    }
                    b'[' => {
                        pos += 1;
                        skip_ws(bytes, &mut pos);
                        if pos < bytes.len() && bytes[pos] == b']' {
                            pos += 1;
                            state = State::AfterValue;
                        } else {
                            let wanted_index = if matches_prefix {
                                pointer_segs
                                    .as_ref()
                                    .and_then(|segs| segs.get(depth))
                                    .and_then(|seg| parse_array_index(seg))
                            } else {
                                None
                            };
                            stack.push(Frame::Array {
                                index: 0,
                                wanted_index,
                            });
                            state = State::Value;
                        }
                    }
                    b'"' => {
                        let start = pos;
                        let (decoded, end) = parse_json_string(input, source, start)?;
                        if matches_prefix
                            && pointer_segs
                                .as_ref()
                                .is_some_and(|segs| segs.len() == depth)
                        {
                            target = Some((decoded.to_string(), start));
                        }
                        let converted = convert_value(&decoded, value_mode).map_err(|err| {
                            let mapped = source_offset(source, start, &decoded, err.offset);
                            Error::invalid_pb(input, mapped, err.reason)
                        })?;
                        match converted.kind {
                            ValueKind::Text => stats.text += 1,
                            ValueKind::Bytewise => stats.bytewise += 1,
                            ValueKind::Textual => stats.textual += 1,
                        }
                        if writing && converted.value.as_str() != decoded.as_ref() {
                            if out.is_empty() {
                                out.reserve(source.len());
                            }
                            out.push_str(&source[first..start]);
                            quote_json_string(&converted.value, &mut out);
                            first = end;
                        }
                        pos = end;
                        state = State::AfterValue;
                    }
                    b't' => {
                        if !bytes[pos..].starts_with(b"true") {
                            return Err(Error::invalid_json(input, pos, "invalid literal"));
                        }
                        pos += 4;
                        state = State::AfterValue;
                    }
                    b'f' => {
                        if !bytes[pos..].starts_with(b"false") {
                            return Err(Error::invalid_json(input, pos, "invalid literal"));
                        }
                        pos += 5;
                        state = State::AfterValue;
                    }
                    b'n' => {
                        if !bytes[pos..].starts_with(b"null") {
                            return Err(Error::invalid_json(input, pos, "invalid literal"));
                        }
                        pos += 4;
                        state = State::AfterValue;
                    }
                    b'-' | b'0'..=b'9' => {
                        scan_number(bytes, &mut pos)?;
                        state = State::AfterValue;
                    }
                    _ => {
                        return Err(Error::invalid_json(input, pos, "unexpected token"));
                    }
                }
            }
            State::ObjectKey => {
                skip_ws(bytes, &mut pos);
                if pos >= bytes.len() || bytes[pos] != b'"' {
                    return Err(Error::invalid_json(input, pos, "expected string key"));
                }
                let start = pos;
                let (key, end) = parse_json_string(input, source, start)?;
                pos = end;
                let Some(Frame::Object {
                    names,
                    wanted_segment,
                    next_value_matches,
                }) = stack.last_mut()
                else {
                    unreachable!("ObjectKey state requires Frame::Object");
                };
                if !names.insert(key.to_string()) {
                    return Err(Error::invalid_pb(input, start, "duplicate key in object"));
                }
                *next_value_matches = wanted_segment
                    .is_some_and(|idx| pointer_segs.as_ref().unwrap()[idx] == key.as_ref());
                skip_ws(bytes, &mut pos);
                if pos >= bytes.len() || bytes[pos] != b':' {
                    return Err(Error::invalid_json(
                        input,
                        pos,
                        "expected ':' after object key",
                    ));
                }
                pos += 1;
                state = State::Value;
            }
            State::AfterValue => {
                while let Some(frame) = stack.last_mut() {
                    skip_ws(bytes, &mut pos);
                    if pos >= bytes.len() {
                        return Err(Error::invalid_json(input, pos, "unexpected end of input"));
                    }
                    match (frame, bytes[pos]) {
                        (Frame::Array { index, .. }, b',') => {
                            pos += 1;
                            *index += 1;
                            state = State::Value;
                            break;
                        }
                        (Frame::Array { .. }, b']') => {
                            pos += 1;
                            stack.pop();
                        }
                        (Frame::Object { .. }, b',') => {
                            pos += 1;
                            state = State::ObjectKey;
                            break;
                        }
                        (Frame::Object { .. }, b'}') => {
                            pos += 1;
                            stack.pop();
                        }
                        (Frame::Array { .. }, _) => {
                            return Err(Error::invalid_json(input, pos, "expected ',' or ']'"));
                        }
                        (Frame::Object { .. }, _) => {
                            return Err(Error::invalid_json(input, pos, "expected ',' or '}'"));
                        }
                    }
                }
                if stack.is_empty() && state == State::AfterValue {
                    skip_ws(bytes, &mut pos);
                    if pos != bytes.len() {
                        return Err(Error::invalid_json(
                            input,
                            pos,
                            "unexpected trailing content",
                        ));
                    }
                    break;
                }
            }
        }
    }

    match op {
        DocOp::Validate => Ok(DocOutput::Empty),
        DocOp::Inspect => Ok(DocOutput::Stats(stats)),
        DocOp::Extract | DocOp::ExtractTagged => {
            let Some((selected, target_start)) = target else {
                return Err(Error::invalid_pointer());
            };
            let tagged_only = op == DocOp::ExtractTagged;
            let extracted = extract_value_with_mode(&selected, tagged_only)
                .map_err(|err| Error::invalid_pb(input, target_start, err.reason))?;
            Ok(DocOutput::Extracted(extracted))
        }
        DocOp::Encode | DocOp::EncodeLiteral | DocOp::Decode => {
            if first == 0 {
                Ok(DocOutput::Text(source.to_string()))
            } else {
                out.push_str(&source[first..]);
                Ok(DocOutput::Text(out))
            }
        }
    }
}
