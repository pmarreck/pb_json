# PB JSON

## First release

- [x] Package yyjson for Zig in the fork and pin the dependency chain in Nix with an offline consumer check (impact: 10, exposure: 10, upfront: 4, carrying: 2, id: 01a28a17c58670dbb59554723bf19848, commit: f16fecc, done: 2026-12-18T12:06:16.316976063-05:00)
- [x] Specify and test the reversible PB string profile and explicit binary tags against the existing mapping (impact: 10, exposure: 10, upfront: 4, carrying: 2, id: 01a28a17c5be78949e47e7219ada306c, commit: 0625adc, done: 2026-12-18T12:07:54.402315080-05:00)
- [x] Ship the LuaJIT library and pb-json CLI with yyjson validation, JSON Lines streaming, precision checks and examples (impact: 10, exposure: 10, upfront: 6, carrying: 3, id: 01a28a17c60a7088865465692a40a2ab, commit: ed9c4a5, done: 2026-12-18T12:15:23.069405487-05:00)
- [x] Generate and commit standalone library and WASI command WAT, assemble both and check native parity (impact: 10, exposure: 5, upfront: 6, carrying: 4, id: 01a28a335446731b8e5d6b0250750d5d, commit: deff4f8, done: 2026-12-18T12:40:53.187324029-05:00)
- [x] Expose the Zig codec as a native C ABI and provide precise validation diagnostics including stream positions (impact: 10, exposure: 5, upfront: 4, carrying: 2, id: 01a28a341f637b10aed454af507ce27f, commit: deff4f8, done: 2026-12-18T12:40:53.259522687-05:00)
- [x] Build an offline interactive README with the Zig Wasm library, verify both directions, byte inspection, reset and static fallback in a browser (impact: 10, exposure: 5, upfront: 4, carrying: 2, id: 01a293c660e5757d9398e9f0ecde95c3, commit: 3c49559, done: 2026-12-20T09:18:28.929384242-05:00)
- [x] Publish the public repository and interactive README, demonstrate extreme escaping and UTF-8 sizes, and verify Pages before linking it (impact: 5, exposure: 5, upfront: 2, carrying: 1, id: 01a293c6611f7953bf1546f15fbd3597, commit: f36f36b, done: 2026-12-20T09:40:07.600236702-05:00)
- [x] Move the interactive README and both public URLs to optimized Elm, run real WASI commands and verify the published browser experience (impact: 10, exposure: 10, upfront: 5, carrying: 3, id: 01a294e9a8fa7345aa01e08615cedb21, commit: d7ae9b5, done: 2026-12-20T17:37:42.946961321-05:00)

## Extraction and browser demo

- [x] Finish verifying and publishing ASCII extraction and the visible-input-only demo. Both old targets required tags and the local builds now decode /path (context: docs/plan_context/ascii-extraction.md, id: 01a29a1a9d047ab1b7430ac0ec1b5aac, impact: 10, exposure: 10, upfront: 5, carrying: 3, done: 2026-12-21T21:29:58.827871928-05:00, commit: ffd6556)

## Rust library

- [x] Ship pure Rust pb_json crate with document, value, typed extraction, and serde/serde_json APIs plus native parity checks (impact: 10, exposure: 5, upfront: 6, carrying: 3, id: 01a29bb387467389854eef651a98c6cd, done: 2026-12-21T23:17:49.477861342-05:00, commit: 1a1e98d)
