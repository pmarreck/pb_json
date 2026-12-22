# PB JSON

Read JSON without counting backslashes. Convert and validate string values
with the CLI, LuaJIT, Zig, C or WebAssembly while preserving every digit.
Try a Windows path in a JSON object stored as a string.

```json
{
  "json": "{\"p\":\"C:\\\\tmp\\\\a\"}",
  "path": "\\\\srv\\logs\\a",
  "雪": ["\r\n\t\u0000", "¶"],
  "id": 9007199254740993
}
```

`pb-json encode` writes the following PB JSON. A newline becomes ¶.
The literal ¶ gets a U+F000 prefix that some fonts hide.

```json
{
  "json": "{ˮpˮ:ˮC:⧷⧷tmp⧷⧷aˮ}",
  "path": "⧷⧷srv⧷logs⧷a",
  "雪": ["⏎¶⇥·", "¶"],
  "id": 9007199254740993
}
```

**[Edit both documents and compare their UTF-8 sizes](https://pmarreck.github.io/pb_json/README.html)**

The nested example grows from 131 to 140 bytes. Select **All 32 controls**
to see a document shrink from 269 to 167 bytes. Both totals include JSON
syntax and whitespace, with no trailing newline.

**Try it offline.** Run `./build --readme` with Nix and open
`.nix-out/readme/README.html` in a browser. The single file includes the
[Elm interface](web/elm/), the WebAssembly library and the WASI command.
Edit either document to convert it, check the round trip and inspect UTF-8
bytes. In **Run pb-json**, click **Extract /path** to run
`extract --pointer /path` on the opening document. The result is
`\\srv\logs\a`. Change the path in **Standard input** and click **Run**.

Click **Extract bytes** to load a small document
into **Standard input** and run `extract --pointer /binary`. The pointer
selects the `binary` field. Swap the last two characters of its value
from `·Ż` to `Ż·` and click **Run** to see `00 ff` become `ff 00`.
**Restore previous input** brings back your earlier arguments and text.
Expand either sample below the editor to preview it. Click **Load into
Standard input** to use it.

The command accepts quoted arguments and runs in a disposable browser
workspace. The editor is the only data source. A relative filename, even
`config.pb.json`, gives the visible text a name for that one run.
A `.jsonl` or `.ndjson` suffix selects JSON Lines. You can paste text
or load a UTF-8 file up to 16 KiB.
The browser limits output to 256 KiB and stops a worker after five seconds.
Use the local CLI for larger inputs, pipelines or arbitrary file paths.

[PrintableBinary](https://github.com/pmarreck/printable_binary) chooses
glyphs that suggest the original character, fit one cell in common
monospaced terminals and use as few UTF-8 bytes as practical. Width can
vary by font. A backslash costs two bytes as `\\` in JSON and three as ⧷
in PB JSON. A NUL shrinks from six bytes as `\u0000` to two as ·.

See the [larger fixture](examples/config.json), its [PB equivalent](examples/config.pb.json)
and the [draft wire format](FORMAT.md). Keys keep their original JSON
spelling. Duplicate decoded keys, malformed Unicode and invalid PB values
are errors. JSON whitespace, member order and number tokens survive unchanged.
Strings that change may acquire different JSON escape spellings.

The [WebAssembly and C guide](wasm/README.md) covers the import-free
library, the standalone WASI command and the native C ABI. Use
`./build --wasm` to assemble both tracked WAT modules.

## Run it

Use Nix with flakes enabled. Run these commands from the project root.

```sh
./build
./run encode examples/config.json
./run validate examples/config.pb.json
./run inspect examples/config.pb.json
./run decode examples/config.pb.json
./run extract --pointer /binary examples/config.pb.json | od -An -tx1
./test
```

`./build` links the Nix command under `bin/<PF>/pb-json`. For repeated use,
call that command directly. `./run` resolves the current build through Nix.
The CLI is a Nix package for Linux and macOS on amd64 and arm64. It needs
its Nix closure. Use `--about` to see the build identity and platform.

* `encode` reads ordinary JSON. `decode` reads PB JSON. Choose a direction
  explicitly, even for a root string. Both preserve valid whole-value
  PrintableBinary v1 tags. Use `encode --literal-tags` to import a document
  where all tag-shaped strings are literal text.
* `validate` checks a PB document and produces no output on success.
  `inspect` performs the same checks and writes a JSON object with counts of
  `text`, `bytewise` and `textual` string values. Keys are excluded.
* `extract` validates the whole PB document before writing raw bytes, with
  no newline added. An untagged string yields its decoded ASCII text.
  A tagged string yields its exact payload bytes, shown in hex in the
  browser. Use `--tagged-only` to reject untagged text. Omit `--pointer`
  for the root or supply a JSON Pointer such as `/items/0/blob`. Escape
  a slash as `~1` and a tilde as `~0`. The example above prints `00 ff`.
* Input defaults to stdin. Use a filename or `-` and redirect stdout as
  needed. A `.jsonl` or `.ndjson` suffix selects line mode, including
  `.pb.jsonl` and `.pb.ndjson`. Otherwise the default is one document.
  Override with `--lines` or `--document`. Line mode buffers one record
  at a time, rejects blank lines and finishes each output record with LF.
  It accepts an empty stream. Extraction requires one document.

Exit status is 0 for success, 1 for input or I/O errors and 2 for usage
errors. Diagnostics go to stderr. Record numbers start at 1 and byte
offsets start at 0 within each record. A failed record stops the stream.
Earlier output remains available. Single documents and individual lines
must fit in memory.

### Locate validation errors

`validate` reports the first syntax error, duplicate decoded key or invalid
PB spelling. Line and column start at 1. Columns count Unicode scalars in
the original JSON, including any escape syntax. In line mode the location
is relative to that record and the stream byte counts from the beginning
of the input, including LF or CRLF.

```sh
printf '"雪"\r\n{"s":"ok\\n"}\n' | ./run validate --lines
```

```text
pb-json: record 2 (--lines): invalid PB at byte 8 (line 1, column 9): invalid unencoded control, quote or backslash in PB text (stream byte 15)
```

Here the newline was written as the JSON escape `\n`. In a PB value its
spelling is `¶`. Use `encode` to import ordinary JSON.

## Reuse from LuaJIT

```sh
nix build .#library --out-link result-library
nix build .#luajit --out-link result-luajit
LUA_PATH="$PWD/result-library/lua/?.lua;;" result-luajit/bin/luajit - <<'LUA'
local doc = require("pb_json")
local value = require("pb_json_value")
assert(value.encode("\n") == "¶")
local source = [=[{"a":["\\","\n"]}]=]
local wire = doc.encode(source)
assert(doc.validate(wire))
assert(doc.inspect(wire).text == 2)
assert(doc.decode(wire) == source)
assert(doc.extract([=[{"b":"\uf000ρΒ1_·Ż"}]=], "/b") == "\0\255")
LUA
```

`pb_json` takes complete documents as strings. Its five functions correspond
to the commands above. `inspect` returns a Lua table. For literal mode pass
`true` as the second argument of `encode`. Errors raise Lua exceptions, so
use `pcall` at an input boundary.

For another JSON parser, build `.#values` and use only `pb_json_value`.
Call `encode(s[, literal])` or `decode(s)` on decoded UTF-8 string values.
The first result is the transformed string and the second is its category.
`extract(s)` returns decoded ASCII text or raw bytes from a validated tag.
Use `extract(s, true)` or `doc.extract(source, pointer, true)` to require a tag.
A custom parser must
preserve number tokens and check duplicate decoded keys before constructing
a dictionary. Pass keys through unchanged.

## Reuse from Rust

[rust/](rust/) provides a pure Rust `pb_json` crate (`#![forbid(unsafe_code)]`)
with no C or Zig dependency:

- **Document and streaming API:** `encode`, `encode_literal`, `decode`,
  `validate`, `inspect`, `extract`, `extract_tagged`, plus `encode_lines`,
  `encode_lines_literal`, `decode_lines`, `validate_lines`, `inspect_lines`,
  and `inspect_lines_iter`.
- **Value and typed extraction API:** `encode_value`, `encode_value_literal`,
  `decode_value`, `extract_value`, `extract_value_tagged`,
  `encode_bytewise_tag`, `encode_textual_tag`, and `Extracted` (`AsciiText` vs
  `Tagged`).
- **Serde and `serde_json` integration (default `serde` feature):**
  `from_str`, `from_slice`, `from_reader`, `to_string`, `to_string_pretty`,
  `to_string_literal`, `to_writer`, `decode_json_value`, `encode_json_value`,
  `TaggedBytes`, `#[serde(with = "pb_json::bytewise")]` / `pb_json::textual`,
  and typed NDJSON/JSONL streaming (`from_lines`, `from_lines_str`,
  `from_lines_slice`, `write_line`, `write_line_literal`, `to_lines`,
  `to_lines_literal`, `to_lines_string`).
  Disable default features (`default-features = false`) for the zero-crates.io
  core depending only on `printable_binary`.

Build and verify the Rust crate offline with `nix build .#rust`. `./test` runs
`rustfmt`, `clippy -D warnings`, unit and Serde tests (with and without default
features), and differential parity against the native `pb-json` CLI.

## Dependencies and verification

[![Mechatron Prime CI](https://img.shields.io/endpoint?url=https%3A%2F%2Fthelio-nixos.tail66c90.ts.net%2Fbadges%2Fpb_json.json&style=for-the-badge)](https://thelio-nixos.tail66c90.ts.net/mechatron-prime/)

The flake locks Nixpkgs (Zig 0.16.0, LuaJIT and test tools),
[PrintableBinary](https://github.com/pmarreck/printable_binary/tree/2a876f2300b9dfe9e08f478835b62c9db3db738f)
and [yyjsonz](https://github.com/pmarreck/yyjsonz/tree/aee173613a1575b23e8a541f09a68b1387ad45f3).
The fork adds Zig packaging to yyjson 0.13.0. Nix stages the locked source
as `deps/yyjson` and PrintableBinary as `deps/printable_binary` for
`build.zig.zon`. Zig package fetching is disabled.
The Lua package uses the pinned character table even if
`PRINTABLE_BINARY_MAP` is set.

A small C adapter reads strict JSON through yyjson with raw number tokens.
Both CLI targets run the same [Lua command](lua/cli.lua), [stream
reader](wasm/command.c) and Zig codec. The native host embeds LuaJIT.
The WASI host embeds Lua 5.4 from the Nix pin because LuaJIT has no wasm32
backend. The standalone Lua library also has its own document walker.
Both walkers visit the immutable tree iteratively and use yyjson to quote
changed strings. When updating yyjson, verify its
contiguous preorder layout against the adapter and run the entire suite.

`./test` builds and reruns the sandbox checks, including the Zig consumer,
both Lua APIs, the packaged command and a pipe that stays open until a
record comes back. It also checks optimized Elm, formatting, unit tests,
elm-review and Wasm behavior. Linux runs the packaged page in headless
Chromium. After fetching inputs, use `./test --offline`.
`./big_o` runs the bounded traversal checks separately. These count token
visits and Lua search distances for growing arrays, escaped quotes and
nested objects. They do not measure work inside the native parser.
