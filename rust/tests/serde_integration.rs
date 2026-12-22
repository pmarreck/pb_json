//! Serde and `serde_json` integration tests.

#![cfg(feature = "serde")]

use std::io::Cursor;

use pb_json::{
    decode_json_value, encode_json_value, encode_json_value_literal, from_lines, from_lines_slice,
    from_lines_str, from_reader, from_slice, from_str, to_lines, to_lines_literal, to_lines_string,
    to_string, to_string_literal, to_string_pretty, to_writer, write_line, write_line_literal,
    Extracted, LineSerdeError, SerdeError, Stats, TagKind, TaggedBytes,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Event {
    path: String,
    nested_json: String,
    #[serde(rename = "鍵\"")]
    unicode_key: Vec<String>,
    blob: TaggedBytes,
    #[serde(with = "pb_json::bytewise")]
    raw_bytes: Vec<u8>,
    #[serde(with = "pb_json::textual")]
    mixed_text: Vec<u8>,
    note: Extracted,
}

#[test]
fn serde_round_trip_decodes_pb_text_and_extracts_tagged_fields() {
    let event = Event {
        path: r"\\srv\logs\a".to_string(),
        nested_json: r#"{"p":"C:\\tmp\\a"}"#.to_string(),
        unicode_key: vec![
            "line 1\nline 2".to_string(),
            "literal ¶ and \u{f000}".to_string(),
            "雪 ☕".to_string(),
        ],
        blob: TaggedBytes::bytewise(vec![0x00, 0xff, 0x7f, 0x80]),
        raw_bytes: vec![0x00, 0x01, 0xfe, 0xff],
        mixed_text: "雪\n\0".as_bytes().to_vec(),
        note: Extracted::AsciiText("C:\\bin\\tool\t--ok".to_string()),
    };

    let pb_text = to_string_pretty(&event).expect("serialize to PB JSON");
    assert!(pb_text.contains("⧷⧷srv⧷logs⧷a"));
    assert!(pb_text.contains("{ˮpˮ:ˮC:⧷⧷tmp⧷⧷aˮ}"));
    assert!(pb_text.contains("line 1¶line 2"));
    assert!(pb_text.contains(r#""鍵\"""#));
    assert!(pb_text.contains("ρΒ1_"));
    assert!(pb_text.contains("ρΤ1_"));

    let restored: Event = from_str(&pb_text).expect("deserialize PB JSON");
    assert_eq!(restored, event);

    let from_bytes: Event = from_slice(pb_text.as_bytes()).expect("from_slice");
    assert_eq!(from_bytes, event);

    let mut written = Vec::new();
    to_writer(&mut written, &event).expect("to_writer");
    let from_rdr: Event = from_reader(Cursor::new(written)).expect("from_reader");
    assert_eq!(from_rdr, event);
}

#[test]
fn serde_extracted_accepts_both_ascii_and_tagged_bytes() {
    #[derive(Debug, Eq, PartialEq, Deserialize)]
    struct Holder {
        a: Extracted,
        b: Extracted,
        c: Extracted,
    }

    let doc = r#"{
        "a": "⧷⧷srv⧷logs⧷a",
        "b": "\uf000ρΒ1_·Ż",
        "c": "\uf000ρΤ1_雪¶"
    }"#;
    let parsed: Holder = from_str(doc).unwrap();
    assert_eq!(parsed.a, Extracted::AsciiText(r"\\srv\logs\a".to_string()));
    assert_eq!(
        parsed.b,
        Extracted::Tagged {
            bytes: vec![0x00, 0xff],
            kind: TagKind::Bytewise
        }
    );
    assert_eq!(
        parsed.c,
        Extracted::Tagged {
            bytes: "雪\n".as_bytes().to_vec(),
            kind: TagKind::Textual
        }
    );

    // Untagged non-ASCII fails when deserializing into Extracted.
    let err: Result<Extracted, _> = from_str(r#""雪""#);
    assert!(err.is_err());

    // Untagged ASCII fails when deserializing into TaggedBytes.
    let err: Result<TaggedBytes, _> = from_str(r#""plain ASCII""#);
    assert!(err.is_err());
}

#[test]
fn serde_rejects_duplicate_keys_and_invalid_pb_before_deserializing() {
    #[derive(Debug, Deserialize)]
    struct Pair {
        #[allow(dead_code)]
        a: i32,
    }

    let dup = from_str::<Pair>(r#"{"a":1,"a":2}"#).unwrap_err();
    assert!(matches!(dup, SerdeError::Pb(_)));

    let unencoded = from_str::<serde_json::Value>(r#"{"s":"raw\nnewline"}"#).unwrap_err();
    assert!(matches!(unencoded, SerdeError::Pb(_)));
}

#[test]
fn serde_literal_mode_and_stats_round_trip() {
    let literal_tag = "\u{f000}ρΒ1_·Ż".to_string();
    let encoded = to_string_literal(&literal_tag).unwrap();
    assert_eq!(encoded, "\"\u{f000}\u{f000}ρΒ1_\u{f000}·Ż\"");
    let decoded: String = from_str(&encoded).unwrap();
    assert_eq!(decoded, literal_tag);

    let stats = Stats {
        text: 4,
        bytewise: 1,
        textual: 2,
    };
    let stats_json = to_string(&stats).unwrap();
    assert_eq!(stats_json, stats.to_json());
    assert_eq!(from_str::<Stats>(&stats_json).unwrap(), stats);
}

#[test]
fn serde_json_value_tree_walkers_preserve_keys_and_tags() {
    let plain = json!({
        "key\"\\with\\escapes": "C:\\temp\\a\n",
        "nested": [{"x": "¶"}, "\u{f000}ρΒ1_·Ż", 42, true, null]
    });
    let pb = encode_json_value(plain.clone()).unwrap();
    assert_eq!(pb["key\"\\with\\escapes"], "C:⧷temp⧷a¶");
    assert_eq!(pb["nested"][0]["x"], "\u{f000}¶");
    assert_eq!(pb["nested"][1], "\u{f000}ρΒ1_·Ż");
    assert_eq!(decode_json_value(pb).unwrap(), plain);

    let literal = encode_json_value_literal(json!("\u{f000}ρΒ1_·Ż")).unwrap();
    assert_eq!(literal, json!("\u{f000}\u{f000}ρΒ1_\u{f000}·Ż"));
    assert_eq!(decode_json_value(literal).unwrap(), json!("\u{f000}ρΒ1_·Ż"));
}

#[test]
fn serde_ndjson_round_trip_and_streaming_errors() {
    #[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
    struct LogEntry {
        seq: u64,
        msg: String,
        #[serde(with = "pb_json::bytewise")]
        payload: Vec<u8>,
    }

    let entries = vec![
        LogEntry {
            seq: 1,
            msg: "line 1\nline 2\\end".to_string(),
            payload: vec![0x00, 0xff],
        },
        LogEntry {
            seq: 2,
            msg: "quote \"here\" and literal ¶".to_string(),
            payload: vec![0x01, 0x02, 0x03],
        },
    ];

    let ndjson = to_lines_string(&entries).unwrap();
    let physical_lines: Vec<&str> = ndjson.lines().collect();
    assert_eq!(physical_lines.len(), 2);
    assert!(physical_lines[0].contains("line 1¶line 2⧷end"));
    assert!(physical_lines[1].contains("quote ˮhereˮ and literal \u{f000}¶"));

    let restored: Vec<LogEntry> = from_lines_str(&ndjson)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(restored, entries);

    let mut written = Vec::new();
    to_lines(&mut written, &entries).unwrap();
    assert_eq!(
        from_lines_slice::<LogEntry>(&written)
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        entries
    );

    let mut one_by_one = Vec::new();
    for entry in &entries {
        write_line(&mut one_by_one, entry).unwrap();
    }
    assert_eq!(
        from_lines::<_, LogEntry>(Cursor::new(one_by_one))
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        entries
    );

    // Literal mode NDJSON preserves tag-shaped literal strings.
    let tag_strings = vec!["\u{f000}ρΒ1_·Ż".to_string()];
    let mut lit_buf = Vec::new();
    to_lines_literal(&mut lit_buf, &tag_strings).unwrap();
    write_line_literal(&mut lit_buf, &tag_strings[0]).unwrap();
    let decoded_lit: Vec<String> = from_lines_slice(&lit_buf)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        decoded_lit,
        vec![tag_strings[0].clone(), tag_strings[0].clone()]
    );

    // Streaming iterator reports exact CRLF PB offset and schema errors and can continue.
    #[derive(Debug, Eq, PartialEq, Deserialize)]
    struct Item {
        s: String,
    }
    let mixed = "{\"s\":\"ok\"}\r\n{\"s\":\"bad\\n\"}\n{\"s\":123}\n{\"s\":\"after¶\"}\n";
    let results: Vec<Result<Item, LineSerdeError>> = from_lines_str(mixed).collect();
    assert_eq!(results.len(), 4);
    assert_eq!(
        results[0].as_ref().unwrap(),
        &Item {
            s: "ok".to_string()
        }
    );
    match results[1].as_ref().unwrap_err() {
        LineSerdeError::Record {
            record,
            stream_offset,
            source: SerdeError::Pb(_),
        } => {
            assert_eq!(*record, 2);
            // `{"s":"ok"}\r\n` = 12 bytes; `{"s":"bad\n"}` has `\n` at byte 9 -> stream byte 21.
            assert_eq!(*stream_offset, 21);
        }
        other => panic!("expected PB error on record 2, got {other:?}"),
    }
    match results[2].as_ref().unwrap_err() {
        LineSerdeError::Record {
            record,
            stream_offset,
            source: SerdeError::Json(_),
        } => {
            assert_eq!(*record, 3);
            // Record 1 (12) + Record 2 (`{"s":"bad\n"}\n` = 14) = 26.
            assert_eq!(*stream_offset, mixed.find("{\"s\":123}").unwrap() as u64);
            assert_eq!(*stream_offset, 26);
        }
        other => panic!("expected Serde Json error on record 3, got {other:?}"),
    }
    assert_eq!(
        results[3].as_ref().unwrap(),
        &Item {
            s: "after\n".to_string()
        }
    );
}
