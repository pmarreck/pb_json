# ASCII extraction and visible demo input

Resumed on 2026-12-21 after the temporary pause. The full local Nix test
suite (`./test -j1 --cores 2`, including `--rebuild`), Elm formatting and
review, WAT parity, Wasmtime WASI CLI checks, and Chromium browser parity
checks across 320, 390, 1024, 1360 and 3440 px viewports (with storage
disabled) all passed.

## Reproduction and findings

Run `extract --pointer /path` in the demo with the opening PB JSON document.
Its path is `"⧷⧷srv⧷logs⧷a"`. The reported stray backtick was a transcription
error. Both the previous native CLI and the released WASI worker rejected
this valid input because extraction required a tagged string. The worker
reported `file: null`, confirming stdin. The byte-zero location came from
a value-relative error. The browser inferred hex output from the word
`extract` even on failure. Separately, naming a bundled file could bypass
the editor, and native and WASI used different command parsers.

## Local changes and evidence

- Untagged strings whose PB decoding yields ASCII now return their decoded
  bytes. The path above yields `\\srv\logs\a` without quotes or a newline.
  Tagged payloads retain their exact bytes. Untagged non-ASCII remains
  rejected. The new `--tagged-only` option preserves strict extraction.
- The Lua APIs, Zig codec, C interface, tests and generated WAT are updated.
  Both commands embed the same Lua CLI, C stream reader and Zig codec.
  Native uses LuaJIT. WASI builds Lua 5.4.7 from the existing Nix pin with
  adaptations for signal types and nonlocal jumps. Review the runtime
  adaptation and notices before shipping.
- The worker receives only the editor snapshot. Relative filenames name
  those bytes. Samples must be explicitly loaded into Standard input.
  The codec reports whether the result came from a tag. The browser
  shows hex only for successful tagged extraction.
- The local native build and reassembled WASI worker both produced the
  expected path. Node parity checks and local Chromium checks at 320, 390,
  1024, 1360 and 3440 pixels passed, including changed input, errors,
  recovery and blocking the command module. Phone widths were emulated.
- The full `./test -j1 --cores 2` suite (including `--rebuild`), Elm
  checks, WAT parity, native and WASI CLI tests, and Chromium checks at
  320, 390, 1024, 1360 and 3440 px passed with storage disabled. Phone
  widths were emulated. Mobile `Standard input` sizing displays the full
  opening document without clipping or scrolling (`clientHeight === scrollHeight`).

## Release checks

1. Push to `yolo` with immutable push evidence and verify Mechatron Prime CI
   for the exact pushed commit.
2. Build the clean revision's standalone README and preview, publish to
   `gh-pages` preserving history and prior artifacts, verify cold gzip
   transfer size and live Pages artifacts against the built files, and run
   `tests/browser.mjs` against the deployed URL.
