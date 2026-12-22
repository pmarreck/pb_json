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

## Release verification

- Source commit on `yolo`: `ffd6556be852e0cbeb66525bcf23d696e42d0651` (`r19-ffd655`).
- Exact-commit Mechatron Prime CI: PASS (`pmarreck/pb_json@ffd6556be852`, 1m 3s).
- Pages publication commit on `gh-pages`: `958ff0888946860e9ac74cc7d30d7438fd620a3a`
  (GitHub Actions run `50954250801`, status `built`).
- Live URLs (`https://pmarreck.github.io/pb_json/`, `README.html`, `index.html`,
  and `preview.png`) matched the built `r19-ffd655` artifacts byte-for-byte.
- Cold gzip transfer for `README.html`: 299,099 bytes (`content-encoding: gzip`,
  883,534 bytes uncompressed).
- Live Chromium checks (`tests/browser.mjs` against `https://pmarreck.github.io/pb_json/README.html`)
  passed across 3440, 1360, 1024, 390 and 320 px viewports with storage disabled,
  reporting `r19-ffd655` on all five viewports and matching the `r19-ffd655` native CLI.
