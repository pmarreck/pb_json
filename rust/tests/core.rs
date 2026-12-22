//! Core value, document, JSON Pointer, location, and JSON Lines tests.
//! Compiles and passes both with default features and with `--no-default-features`.

use std::io::Cursor;

use pb_json::{
    decode, decode_lines, decode_value, encode, encode_bytewise_tag, encode_lines,
    encode_lines_literal, encode_literal, encode_textual_tag, encode_value, encode_value_literal,
    extract, extract_tagged, extract_value, extract_value_tagged, inspect, inspect_lines,
    inspect_lines_iter, locate, validate, validate_lines, ErrorKind, Extracted, LineError,
    Location, Stats, TagKind, ValueKind, BYTEWISE_TAG, MARKER, TEXTUAL_TAG,
};

#[test]
fn round_trip_all_34_active_bytes_and_literal_glyphs() {
    let mut all_controls = String::new();
    for b in 0u8..32 {
        all_controls.push(b as char);
    }
    all_controls.push('"');
    all_controls.push('\\');

    let encoded = encode_value(&all_controls).expect("encode active bytes");
    assert_eq!(encoded.kind, ValueKind::Text);
    assert_ne!(encoded.value, all_controls);

    let decoded = decode_value(&encoded.value).expect("decode active bytes");
    assert_eq!(decoded.kind, ValueKind::Text);
    assert_eq!(decoded.value, all_controls);

    // Every replacement glyph and MARKER itself must round-trip when encoded as literal text.
    let literal_glyphs = format!("{}{}", encoded.value, MARKER);
    let quoted = encode_value(&literal_glyphs).expect("encode literal glyphs");
    let unquoted = decode_value(&quoted.value).expect("decode literal glyphs");
    assert_eq!(unquoted.value, literal_glyphs);

    // Raw active bytes inside PB text must be rejected on decode.
    for ch in all_controls.chars() {
        let s = ch.to_string();
        assert!(
            decode_value(&s).is_err(),
            "expected active byte {:?} to be rejected in PB text",
            ch
        );
    }
}

#[test]
fn value_quoting_and_tag_validation() {
    assert_eq!(encode_value("\n").unwrap().value, "¶");
    assert_eq!(encode_value("¶").unwrap().value, format!("{MARKER}¶"));
    assert_eq!(
        encode_value(&MARKER.to_string()).unwrap().value,
        format!("{MARKER}{MARKER}")
    );
    assert_eq!(
        encode_value("C:\\temp\\\"x\"").unwrap().value,
        "C:⧷temp⧷ˮxˮ"
    );

    // Dangling marker and invalid quoted scalar fail.
    assert!(decode_value(&MARKER.to_string()).is_err());
    assert!(decode_value(&format!("{MARKER}a")).is_err());
    assert!(decode_value(&format!("{MARKER}雪")).is_err());

    // Valid bytewise and textual v1 tags pass through encode and decode unchanged.
    let byte_tagged = format!("{BYTEWISE_TAG}·Ż");
    let text_tagged = format!("{TEXTUAL_TAG}雪¶");
    assert_eq!(
        encode_value(&byte_tagged).unwrap().kind,
        ValueKind::Bytewise
    );
    assert_eq!(decode_value(&byte_tagged).unwrap().value, byte_tagged);
    assert_eq!(encode_value(&text_tagged).unwrap().kind, ValueKind::Textual);
    assert_eq!(decode_value(&text_tagged).unwrap().value, text_tagged);

    // Empty payloads are valid.
    assert_eq!(
        extract_value_tagged(BYTEWISE_TAG).unwrap(),
        Extracted::Tagged {
            bytes: vec![],
            kind: TagKind::Bytewise
        }
    );
    assert_eq!(
        extract_value_tagged(TEXTUAL_TAG).unwrap(),
        Extracted::Tagged {
            bytes: vec![],
            kind: TagKind::Textual
        }
    );

    // Literal mode quotes tags and replacement glyphs so decode restores literal text.
    let lit = encode_value_literal(&format!("{BYTEWISE_TAG}¶")).unwrap();
    assert_eq!(lit.kind, ValueKind::Text);
    assert_eq!(lit.value, format!("{MARKER}{BYTEWISE_TAG}{MARKER}¶"));
    assert_eq!(
        decode_value(&lit.value).unwrap().value,
        format!("{BYTEWISE_TAG}¶")
    );

    // All 256 bytes round-trip through both bytewise and textual tag helpers.
    let all_bytes: Vec<u8> = (0u8..=255).collect();
    let bw = encode_bytewise_tag(&all_bytes);
    assert_eq!(
        extract_value_tagged(&bw).unwrap(),
        Extracted::Tagged {
            bytes: all_bytes.clone(),
            kind: TagKind::Bytewise
        }
    );
    let tx = encode_textual_tag(&all_bytes);
    assert_eq!(
        extract_value_tagged(&tx).unwrap(),
        Extracted::Tagged {
            bytes: all_bytes,
            kind: TagKind::Textual
        }
    );

    // Malformed tags and noncanonical payloads fail in encode, decode, and extract.
    for bad in [
        format!("{BYTEWISE_TAG} "),
        format!("{BYTEWISE_TAG}🙂"),
        format!("{TEXTUAL_TAG}{MARKER}"),
        format!("{BYTEWISE_TAG}{MARKER}/ρΒ"),
        format!("{MARKER}ρΒ_"),
        format!("{MARKER}ρΒ2_"),
        format!("{MARKER}ρΤ1"),
        format!("{MARKER}ρX"),
    ] {
        assert!(
            encode_value(&bad).is_err(),
            "encode accepted bad tag {bad:?}"
        );
        assert!(
            decode_value(&bad).is_err(),
            "decode accepted bad tag {bad:?}"
        );
        assert!(
            extract_value(&bad).is_err(),
            "extract accepted bad tag {bad:?}"
        );
    }
}

#[test]
fn value_and_document_extraction_rules() {
    let opening = "{\n  \"json\": \"{ˮpˮ:ˮC:⧷⧷tmp⧷⧷aˮ}\",\n  \"path\": \"⧷⧷srv⧷logs⧷a\",\n  \"雪\": [\"⏎¶⇥·\", \"¶\"],\n  \"id\": 9007199254740993\n}";
    let extracted = extract(opening, "/path").unwrap();
    assert!(!extracted.is_tagged());
    assert_eq!(extracted.as_ascii_str(), Some(r"\\srv\logs\a"));
    assert_eq!(extracted.as_bytes(), br"\\srv\logs\a");
    assert_eq!(extracted.tag_kind(), None);

    // ASCII with NUL after PB decoding succeeds as untagged ASCII text.
    let nul = extract(r#""A·B""#, "").unwrap();
    assert!(!nul.is_tagged());
    assert_eq!(nul.as_bytes(), b"A\0B");
    assert_eq!(extract_value("A·B").unwrap().as_bytes(), b"A\0B");

    // Tagged extraction distinguishes bytewise and textual tags.
    let tagged = extract(r#"{"blob":"\uf000ρΒ1_·Ż"}"#, "/blob").unwrap();
    assert!(tagged.is_tagged());
    assert_eq!(tagged.tag_kind(), Some(TagKind::Bytewise));
    assert_eq!(tagged.as_ascii_str(), None);
    assert_eq!(tagged.as_bytes(), &[0x00, 0xff]);

    let textual = extract(r#"{"a/b":[1,"\uf000ρΤ1_雪¶"]}"#, "/a~1b/1").unwrap();
    assert!(textual.is_tagged());
    assert_eq!(textual.tag_kind(), Some(TagKind::Textual));
    assert_eq!(textual.as_bytes(), "雪\n".as_bytes());

    // Strict tagged-only extraction rejects untagged ASCII with exact token location.
    let path_doc = r#"{"path":"⧷⧷srv⧷logs⧷a"}"#;
    let err = extract_tagged(path_doc, "/path").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidPb);
    assert_eq!(
        err.location(),
        Some(Location {
            offset: 8,
            line: 1,
            column: 9
        })
    );
    assert!(err.reason().contains("tagged"));

    // Untagged non-ASCII is rejected at the selected token's opening quote.
    let err = extract(r#"{"x":"雪"}"#, "/x").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidPb);
    assert_eq!(err.location().unwrap().offset, 5);
    assert!(err.reason().contains("ASCII"));

    // Whole document is validated before extraction succeeds.
    let err = extract(r#"{"x":"ABC","bad":"\uf000ρΒ1_!"}"#, "/x").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidPb);

    // Non-string targets and missing/malformed pointers return InvalidPointer.
    for (doc, ptr) in [
        (r#"{"n":1}"#, "/n"),
        (r#"{"a":[1,"x"]}"#, "/a/0"),
        (r#"{"a":[1,"x"]}"#, "/a/01"),
        (r#"{"a":"x"}"#, "/missing"),
        (r#"{"a":"x"}"#, "a"),
        (r#"{"a":"x"}"#, "/~2"),
    ] {
        let err = extract(doc, ptr).unwrap_err();
        assert_eq!(
            err.kind(),
            ErrorKind::InvalidPointer,
            "expected InvalidPointer for {doc} {ptr}"
        );
    }
}

#[test]
fn strict_json_layout_precision_keys_and_deep_nesting() {
    let original = "{\n  \"鍵\\\"\": [\"C:\\\\temp\\\\\\\"notes\\\"\", \"line 1\\nline 2\", \"literal ¶\", \"雪 ☕\"],\n  \"url\": \"https://example.org/a?q=x&z=1\",\n  \"escaped\": \"\\u0000\\t\\r\",\n  \"binary\": \"\\uf000ρΒ1_·Ż\",\n  \"numbers\": [9007199254740993, -0, 1.2300, 1e+9999]\n}";
    let wire = encode(original).unwrap();
    assert!(wire.contains("9007199254740993, -0, 1.2300, 1e+9999"));
    assert!(wire.contains(r#""鍵\"""#));
    assert!(wire.contains(r#""binary": "\uf000ρΒ1_·Ż""#));
    assert_eq!(decode(&wire).unwrap(), original);
    validate(&wire).unwrap();
    assert_eq!(
        inspect(&wire).unwrap(),
        Stats {
            text: 6,
            bytewise: 1,
            textual: 0
        }
    );

    // Literal tag document encoding.
    let tag_doc = "\"\u{f000}ρΒ1_·Ż\"";
    let literal_doc = encode_literal(tag_doc).unwrap();
    assert_eq!(literal_doc, "\"\u{f000}\u{f000}ρΒ1_\u{f000}·Ż\"");
    assert_eq!(decode(&literal_doc).unwrap(), tag_doc);

    // Duplicate decoded keys (including escaped-key collisions) are rejected.
    let dup = encode(r#"{"\u0061":1,"a":2}"#).unwrap_err();
    assert_eq!(dup.kind(), ErrorKind::InvalidPb);
    assert!(dup.reason().contains("duplicate key"));
    assert_eq!(dup.location().unwrap().offset, 12);

    // Surrogate pair error offset matches src/ffi.zig / tests/ffi.c exactly.
    let invalid = "{\n  \"é\": \"\\ud83d\\ude80\\n\"}";
    let err = validate(invalid).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidPb);
    assert_eq!(
        err.location(),
        Some(Location {
            offset: 23,
            line: 2,
            column: 21
        })
    );

    // Strict RFC 8259 rejections.
    for bad in [
        "",
        " ",
        "null true",
        "0\0",
        "01",
        "+1",
        ".5",
        "1.",
        "1e",
        "1e+",
        "NaN",
        "Infinity",
        "[,]",
        "[1,]",
        "{\"a\":1,}",
        "/*x*/0",
        "\"\\ud800\"",
        "\"\\udc00\"",
        "\"\\ud800\\u0041\"",
        "\"raw\nnewline\"",
    ] {
        let err = encode(bad).unwrap_err();
        assert_eq!(
            err.kind(),
            ErrorKind::InvalidJson,
            "expected InvalidJson for {bad:?}"
        );
    }

    // Invalid UTF-8 bytes are rejected cleanly.
    let utf8_err = encode(b"\"\xff\"").unwrap_err();
    assert_eq!(utf8_err.kind(), ErrorKind::InvalidJson);
    assert_eq!(utf8_err.location().unwrap().offset, 1);

    // Deep iterative nesting (5000 levels) must not overflow the call stack.
    let deep = format!("{}\"¶\"{}", "[".repeat(5000), "]".repeat(5000));
    let decoded_deep = decode(&deep).unwrap();
    assert_eq!(
        decoded_deep,
        format!("{}\"\\n\"{}", "[".repeat(5000), "]".repeat(5000))
    );
    assert_eq!(encode(&decoded_deep).unwrap(), deep);
}

#[test]
fn locate_handles_crlf_cr_lf_and_utf8() {
    let text = "a\r\n雪\rb";
    assert_eq!(
        locate(text.as_bytes(), 3),
        Location {
            offset: 3,
            line: 2,
            column: 1
        }
    );
    assert_eq!(
        locate(text.as_bytes(), 6),
        Location {
            offset: 6,
            line: 2,
            column: 2
        }
    );
    assert_eq!(
        locate(text.as_bytes(), 7),
        Location {
            offset: 7,
            line: 3,
            column: 1
        }
    );
}

#[test]
fn streaming_json_lines_and_stream_byte_offsets() {
    let input = "\"\\n\"\n{\"key\":\"\\u0000\"}\n";
    let mut out = Vec::new();
    encode_lines(Cursor::new(input), &mut out).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "\"¶\"\n{\"key\":\"·\"}\n");

    let mut back = Vec::new();
    decode_lines(Cursor::new("\"¶\"\n{\"key\":\"·\"}\n"), &mut back).unwrap();
    assert_eq!(String::from_utf8(back).unwrap(), input);

    let mut lit_out = Vec::new();
    encode_lines_literal(Cursor::new("\"\u{f000}ρΒ1_·Ż\"\n"), &mut lit_out).unwrap();
    assert_eq!(
        String::from_utf8(lit_out).unwrap(),
        "\"\u{f000}\u{f000}ρΒ1_\u{f000}·Ż\"\n"
    );

    // CRLF record offset check matching browser.mjs / wasm/command.c:
    // `"雪"\r\n{"s":"ok\n"}\n` -> `"雪"\r\n` is 7 bytes; `\n` in record 2 is at record byte 8 -> stream byte 15.
    let err = validate_lines(Cursor::new("\"雪\"\r\n{\"s\":\"ok\\n\"}\n")).unwrap_err();
    match err {
        LineError::Record {
            record,
            stream_offset,
            source,
        } => {
            assert_eq!(record, 2);
            assert_eq!(stream_offset, 15);
            assert_eq!(source.kind(), ErrorKind::InvalidPb);
        }
        other => panic!("expected LineError::Record, got {other:?}"),
    }

    // Empty stream yields 0 records.
    assert!(inspect_lines_iter(Cursor::new("")).next().is_none());

    // Multi-record inspect_lines and inspect_lines_iter (including EOF without trailing LF).
    let stream = "\"¶\"\n{\"a\":\"\u{f000}ρΒ1_·Ż\",\"b\":\"\u{f000}ρΤ1_雪¶\"}";
    let mut inspected = Vec::new();
    inspect_lines(Cursor::new(stream), &mut inspected).unwrap();
    assert_eq!(
        String::from_utf8(inspected).unwrap(),
        "{\"text\":1,\"bytewise\":0,\"textual\":0}\n{\"text\":0,\"bytewise\":1,\"textual\":1}\n"
    );

    let stats: Vec<Stats> = inspect_lines_iter(Cursor::new(stream))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        stats,
        vec![
            Stats {
                text: 1,
                bytewise: 0,
                textual: 0
            },
            Stats {
                text: 0,
                bytewise: 1,
                textual: 1
            },
        ]
    );
}
