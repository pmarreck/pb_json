# PB JSON value profile, draft 1

A PB document is ordinary strict UTF-8 JSON with a convention for string
**values**. Apply this after JSON unescaping, never to object keys. Key
equality compares decoded bytes, without Unicode normalization. Duplicate
names in the same object are invalid. No tag, extension or alphabet test
automatically selects document conversion direction.

## Untagged text

Use the pinned PrintableBinary table only for bytes 0 through 31, double
quote (34) and backslash (92). Leave all other Unicode scalars alone,
including punctuation, ordinary spaces and unrelated PB glyphs. This subset
keeps paths and URLs readable. It differs from a tagged textual v1 payload.

U+F000 is the quote marker M. Prefix a literal replacement glyph or M with
one M. On decode, consume quotes as pairs without rescanning their output.
An unquoted replacement restores its original byte. Reject a dangling M,
any other quoted scalar and any of the 34 original characters occurring
directly in decoded PB text. JSON spelling does not bypass these rules.

| Original JSON | PB JSON (marker shown as a JSON escape) |
| --- | --- |
| "\n" | "¶" |
| "¶" | "\uf000¶" |
| "\uf000" | "\uf000\uf000" |
| "C:\\temp\\\"x\"" | "C:⧷temp⧷ˮxˮ" |

## Tagged values

Reserve the initial pair M + Greek rho (U+03C1) for explicit whole-value
tags. Accept only the canonical v1 openers below, with no closing delimiter.
Use the upstream strict decoder on the complete payload and require exact
re-encoding with the same mode and canonical map. Empty payloads are valid.

* "\uf000ρΒ1_·Ż" carries bytes 00 FF in bytewise mode (Greek beta U+0392).
* "\uf000ρΤ1_雪¶" carries the UTF-8 bytes of 雪 followed by LF in textual
  mode (Greek tau U+03A4).

Both conversions preserve a validated tagged string. Explicit extraction
returns its payload bytes. An untagged string can also be extracted when
its normal PB text decoding yields only ASCII (bytes 0 through 127).
For example, "ABC" yields ASCII text, even though all three characters
belong to the bytewise alphabet. "⧷⧷srv⧷logs⧷a" yields `\\srv\logs\a`.
Use `--tagged-only` when a tag is required. Reject malformed tags and noncanonical
payloads. To import examples or arbitrary text beginning with the reserved
pair, use literal mode when encoding. It quotes the marker and all literal
replacement glyphs throughout every string, including any payload. Decode
restores the original text in one pass. Reimport such text in literal mode
again if its external type information has been lost.

## Compatibility and versioning

The v1 untagged string profile (the 34 replacement glyphs and U+F000 quoting)
is frozen and carries no in-band version header or magic object key. Tagged
values carry their own version token (`ρΒ1_`, `ρΤ1_`) so newer tag versions
can coexist in the same document. Any future incompatible change to the
untagged profile must use a distinct out-of-band identifier such as
`.pb2.json` / `.pb2.jsonl` and an explicit codec profile. Applications that
want self-documenting metadata keys such as `$schema` manage those keys in
their own schema rather than inside the `pb_json` codec.
