//! Differential parity suite comparing pure Rust `pb_json` against the native
//! Zig/C `pb-json` executable when `PB_JSON_NATIVE` is provided (e.g. in Nix CI).

use std::env;
use std::io::{Cursor, Write};
use std::process::{Command, Stdio};

use pb_json::{
    decode, decode_lines, encode, encode_lines, encode_literal, extract, extract_tagged, inspect,
    inspect_lines, validate, validate_lines,
};

fn run_native(bin: &str, args: &[&str], stdin: &[u8]) -> (i32, Vec<u8>, String) {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn native pb-json");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin)
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait native pb-json");
    (
        out.status.code().unwrap_or(-1),
        out.stdout,
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn differential_parity_with_native_cli() {
    let Ok(native) = env::var("PB_JSON_NATIVE") else {
        // Still verify core fixtures standalone when running plain `cargo test`.
        let opening = "{\n  \"json\": \"{ˮpˮ:ˮC:⧷⧷tmp⧷⧷aˮ}\",\n  \"path\": \"⧷⧷srv⧷logs⧷a\",\n  \"雪\": [\"⏎¶⇥·\", \"¶\"],\n  \"id\": 9007199254740993\n}";
        assert_eq!(
            extract(opening, "/path").unwrap().as_bytes(),
            br"\\srv\logs\a"
        );
        return;
    };

    let fixtures_dir = env::var("PB_JSON_EXAMPLES").expect("PB_JSON_EXAMPLES with PB_JSON_NATIVE");
    let config_plain = std::fs::read(format!("{fixtures_dir}/config.json")).expect("config.json");
    let config_wire =
        std::fs::read(format!("{fixtures_dir}/config.pb.json")).expect("config.pb.json");

    let opening = "{\n  \"json\": \"{ˮpˮ:ˮC:⧷⧷tmp⧷⧷aˮ}\",\n  \"path\": \"⧷⧷srv⧷logs⧷a\",\n  \"雪\": [\"⏎¶⇥·\", \"¶\"],\n  \"id\": 9007199254740993\n}";

    // Encode parity.
    for input in [
        config_plain.as_slice(),
        br#""\u0000\n\r\t\"\\""#,
        "\"¶\u{f000}雪\"".as_bytes(),
        br#"{"numbers":[-0,1.2300,1e+9999,9007199254740993]}"#,
        br#"{"\u0061":1,"a":2}"#,
        br#"{"bad":}"#,
    ] {
        let (code, stdout, stderr) = run_native(&native, &["encode"], input);
        match encode(input) {
            Ok(rust_out) => {
                assert_eq!(code, 0, "native failed on encode: {stderr}");
                assert_eq!(rust_out.as_bytes(), stdout.as_slice());
            }
            Err(err) => {
                assert_ne!(code, 0, "native unexpectedly accepted encode input");
                if let Some(loc) = err.location() {
                    let needle = format!(
                        "at byte {} (line {}, column {})",
                        loc.offset, loc.line, loc.column
                    );
                    if err.kind() == pb_json::ErrorKind::InvalidPb {
                        assert!(
                            stderr.contains(&needle),
                            "location mismatch: rust={err} native={stderr}"
                        );
                    }
                }
            }
        }
    }

    // Encode literal parity.
    for input in [
        "\"\u{f000}ρΒ1_·Ż\"".as_bytes(),
        "\"\u{f000}ρΤ1_雪¶\"".as_bytes(),
    ] {
        let (code, stdout, _) = run_native(&native, &["encode", "--literal-tags"], input);
        assert_eq!(code, 0);
        assert_eq!(encode_literal(input).unwrap().as_bytes(), stdout.as_slice());
    }

    // Decode, validate, and inspect parity.
    for input in [
        config_wire.as_slice(),
        opening.as_bytes(),
        "{\n  \"é\": \"\\ud83d\\ude80\\n\"}".as_bytes(),
        br#"{"a":"raw\n"}"#,
        "\"\u{f000}ρΒ1_!\"".as_bytes(),
    ] {
        let (d_code, d_out, d_err) = run_native(&native, &["decode"], input);
        match decode(input) {
            Ok(rust_out) => {
                assert_eq!(d_code, 0, "native decode failed: {d_err}");
                assert_eq!(rust_out.as_bytes(), d_out.as_slice());
            }
            Err(err) => {
                assert_ne!(d_code, 0, "native decode unexpectedly succeeded");
                assert_eq!(
                    d_err.trim(),
                    format!("pb-json: {err}"),
                    "exact diagnostic mismatch on decode"
                );
            }
        }

        let (v_code, _, v_err) = run_native(&native, &["validate"], input);
        match validate(input) {
            Ok(()) => assert_eq!(v_code, 0, "native validate failed: {v_err}"),
            Err(err) => {
                assert_ne!(v_code, 0);
                assert_eq!(v_err.trim(), format!("pb-json: {err}"));
            }
        }

        let (i_code, i_out, _) = run_native(&native, &["inspect"], input);
        match inspect(input) {
            Ok(stats) => {
                assert_eq!(i_code, 0);
                assert_eq!(
                    format!("{}\n", stats.to_json()).as_bytes(),
                    i_out.as_slice()
                );
            }
            Err(_) => assert_ne!(i_code, 0),
        }
    }

    // Extract & extract --tagged-only parity.
    for (input, pointer, tagged_only) in [
        (config_wire.as_slice(), "/binary", false),
        (config_wire.as_slice(), "/binary", true),
        (config_wire.as_slice(), "/url", false),
        (config_wire.as_slice(), "/url", true),
        (opening.as_bytes(), "/path", false),
        (opening.as_bytes(), "/path", true),
        ("\"A·B\"".as_bytes(), "", false),
        ("{\"x\":\"雪\"}".as_bytes(), "/x", false),
        (
            "{\"x\":\"ABC\",\"bad\":\"\u{f000}ρΒ1_!\"}".as_bytes(),
            "/x",
            false,
        ),
        (br#"{"n":1}"#, "/n", false),
    ] {
        let mut args = vec!["extract"];
        if !pointer.is_empty() {
            args.push("--pointer");
            args.push(pointer);
        }
        if tagged_only {
            args.push("--tagged-only");
        }
        let (code, stdout, stderr) = run_native(&native, &args, input);
        let res = if tagged_only {
            extract_tagged(input, pointer)
        } else {
            extract(input, pointer)
        };
        match res {
            Ok(extracted) => {
                assert_eq!(code, 0, "native extract failed: {stderr}");
                assert_eq!(extracted.as_bytes(), stdout.as_slice());
            }
            Err(err) => {
                assert_ne!(code, 0, "native extract unexpectedly succeeded");
                assert_eq!(
                    stderr.trim(),
                    format!("pb-json: {err}"),
                    "exact diagnostic mismatch on extract {pointer:?} tagged_only={tagged_only}"
                );
            }
        }
    }

    // JSON Lines (--lines) parity: encode, decode, inspect, and CRLF validate offset.
    let plain_lines =
        b"\"\\n\"\n{\"key\":\"\\u0000\",\"bin\":\"\\uf000\xcf\x81\xce\x921_\xc2\xb7\xc5\xbb\"}\n";
    let (code, native_pb_lines, stderr) = run_native(&native, &["encode", "--lines"], plain_lines);
    assert_eq!(code, 0, "native encode --lines failed: {stderr}");
    let mut rust_pb_lines = Vec::new();
    encode_lines(Cursor::new(plain_lines), &mut rust_pb_lines).unwrap();
    assert_eq!(rust_pb_lines, native_pb_lines);

    let (code, native_decoded_lines, stderr) =
        run_native(&native, &["decode", "--lines"], &rust_pb_lines);
    assert_eq!(code, 0, "native decode --lines failed: {stderr}");
    let mut rust_decoded_lines = Vec::new();
    decode_lines(Cursor::new(&rust_pb_lines), &mut rust_decoded_lines).unwrap();
    assert_eq!(rust_decoded_lines, native_decoded_lines);

    let (code, native_inspected, stderr) =
        run_native(&native, &["inspect", "--lines"], &rust_pb_lines);
    assert_eq!(code, 0, "native inspect --lines failed: {stderr}");
    let mut rust_inspected = Vec::new();
    inspect_lines(Cursor::new(&rust_pb_lines), &mut rust_inspected).unwrap();
    assert_eq!(rust_inspected, native_inspected);

    let bad_crlf = "\"雪\"\r\n{\"s\":\"ok\\n\"}\n".as_bytes();
    let (code, _, stderr) = run_native(&native, &["validate", "--lines"], bad_crlf);
    assert_ne!(code, 0);
    let err = validate_lines(Cursor::new(bad_crlf)).unwrap_err();
    assert_eq!(stderr.trim(), format!("pb-json: {err}"));
}
