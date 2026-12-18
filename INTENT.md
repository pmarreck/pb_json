# PB JSON

Make JSON configuration, state and event records easier to read and edit when
values contain quotes, Windows paths, controls or binary data. Keep files
valid UTF-8 JSON that existing tools can inspect. Ship a reusable library
and a fast LuaJIT command called `pb-json`.

## Contract

- Use an established strict JSON parser for document syntax and PrintableBinary
  for byte mappings, tags and validation. Keep these independent. Existing
  applications should be able to reuse the value codec with their own parser.
- Transform every string value, including nested array elements and a root
  string. Leave keys as ordinary UTF-8 JSON strings in every language. Preserve
  other JSON types, order, number spellings and precision. Reject duplicate
  decoded keys before information can be lost.
- Preserve ordinary readable text including slashes, punctuation, accents,
  emoji, timestamps and URLs. Use PB glyphs for the 32 ASCII controls, quote
  and backslash. Make the literal glyphs and escape introducer reversible.
- Keep explicitly tagged binary data in printable form across JSON conversions.
  Validate tags and payloads. Provide explicit binary extraction. Never infer
  binary intent from alphabet membership or silently double-encode a tagged
  payload. Support a way to import literal tag-shaped text without ambiguity.
- Support `.pb.json`, `.pb.jsonl` and `.pb.ndjson`. Process JSON Lines one
  record at a time. Separate machine-readable output from diagnostics.

## Delivery and evidence

Pin all build, runtime and test dependencies in the Nix flake, including
LuaJIT, PrintableBinary, Zig and the Zig-packaged yyjson source. Use a small
native adapter where needed. Keep JSON grammar out of the PB implementation.

Demonstrate both conversion directions with independent fixtures, literal
glyph collisions, arbitrary tagged bytes, empty containers, multilingual
keys, nested values, malformed records, escaped keys and exact large numbers.
Exercise the packaged CLI and reusable API with a single complete test entry
point. Include difficult before-and-after examples. Avoid silent repair,
lossy normalization, and numeric conversion through floating point.
