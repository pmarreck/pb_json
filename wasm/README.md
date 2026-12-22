# WebAssembly and C

The two tracked WAT files each contain a complete core WebAssembly module.
Both link the same Zig codec and yyjson. The command statically links the
codec through [the public C interface](../src/pb_json.h), so it runs with
only WASI Preview 1. The library has no imports.

| Source | Run it with | Entry point |
| --- | --- | --- |
| [pb-json.wat](../wat/pb-json.wat) | Any compatible wasm32 host, including a browser | `_initialize` once, then the C ABI |
| [pb-json-wasi.wat](../wat/pb-json-wasi.wat) | A WASI Preview 1 runtime | `_start` with command arguments |

## Assemble and run

From the repository root, `./build --wasm` assembles both committed files
with pinned WABT and puts the result under `.nix-out/wasm/`. For a consumer
with just the source files and WABT, each conversion takes one command.

```sh
wat2wasm wat/pb-json.wat -o pb-json.wasm
wat2wasm wat/pb-json-wasi.wat -o pb-json-wasi.wasm
```

The WASI command runs the same embedded Lua command source, C stream driver
and Zig codec as [the native CLI](../README.md). Native embeds LuaJIT.
For wasm32 the build compiles the reference Lua interpreter and string
library from the same Nix pin. Only the embedded CLI chunk is evaluated.
Arguments and document bytes are data. WASI Preview 1 lacks nonlocal
jumps, so an internal Lua VM failure terminates the instance. Command,
input and codec errors use ordinary status returns on both targets.
Use stdin without filesystem access, or preopen a directory for named files.

```sh
wasmtime run pb-json-wasi.wasm encode < examples/config.json
printf '%s\n' '"line¶two"' '{"x":"·"}' | wasmtime run pb-json-wasi.wasm validate --lines
wasmtime run --dir examples::/data pb-json-wasi.wasm inspect /data/config.pb.json
```

Keep [the third-party notices](../wat/NOTICE.txt) with distributed modules.

## C interface

`nix build .#native -o result-native` supplies `include/pb_json.h` and
`lib/libpb_json.so` on Linux or `lib/libpb_json.dylib` on macOS.
Link with `-lpb_json`. The [C acceptance test](../tests/ffi.c) compiles
against the installed header and shared library alone.

```c
#include <pb_json.h>
#include <stdio.h>

int main(void) {
    const char source[] = "[1,]";
    pb_json_result result;
    int status = pb_json_process(PB_VALIDATE, source, sizeof source - 1,
                                 NULL, 0, &result);
    if (status && result.len) fwrite(result.data, 1, result.len, stderr);
    pb_json_release(&result);
    return status;
}
```

A call consumes one complete document or one decoded UTF-8 value. The caller
owns input storage. The result owns a separate buffer for output or a
diagnostic. Use the explicit length even for text. Tagged extraction can
return arbitrary bytes including zero. Release the result before reuse.
Calls have independent state. JSON Lines framing belongs to the caller.

| Operation | Code | Result |
| --- | ---: | --- |
| PB_ENCODE | 0 | PB document |
| PB_DECODE | 1 | Ordinary document with tags intact |
| PB_VALIDATE | 2 | Empty on success |
| PB_INSPECT | 3 | JSON counts without a trailing newline |
| PB_EXTRACT | 4 | Decoded ASCII text or tagged bytes at the supplied JSON Pointer |
| PB_ENCODE_LITERAL | 5 | PB document treating tags as text |
| PB_VALUE_ENCODE | 6 | Encoded value without JSON quotes |
| PB_VALUE_DECODE | 7 | Decoded value without JSON quotes |
| PB_VALUE_EXTRACT | 8 | Decoded ASCII text or tagged bytes from a value |
| PB_VALUE_ENCODE_LITERAL | 9 | Encoded literal value without JSON quotes |
| PB_EXTRACT_TAGGED | 10 | Require a tag at the supplied JSON Pointer |

Operations 4 and 10 take a pointer string. An empty pointer selects the root.
Native callers can use `pb_json_process_info` with a final `int *` argument
to distinguish tagged output (1) from plain text (0). The WASI command
exports `pb_json_binary_output()` for the same purpose after execution.
Status 0 means success, 1 means invalid input, 2 means invalid arguments,
and 3 means allocation failure. Check status even when the buffer is empty.

## Import-free host calls

Instantiate with an empty import object and call `_initialize()` once.
Zig uses its wasm32 libc for memory allocation. No WASI functions survive
linking into the library. All arguments and return codes below are i32.

1. Call `pb_json_alloc(size)` for guest storage. Check for a nonzero
   address. Reserve 20 bytes aligned to four for the result, followed by
   input and optional pointer bytes. Write UTF-8 into exported `memory`.
2. Call `pb_json_process(op, input, len, pointer, pointer_len, result)`.
   Use addresses in guest memory. Null input or pointer is valid only at
   zero length. Provide valid, disjoint ranges.
3. Refresh memory views after any allocation or processing call. The result
   contains five little-endian u32 fields at offsets 0, 4, 8, 12 and 16.
   These are the data address, byte length, error byte offset, line and
   Unicode scalar column. Copy the output or diagnostic before release.
4. Call `pb_json_release(result)` to release the returned data. Then call
   `pb_json_free(address)` on each host allocation from step 1.

The [Node host](../tests/wasm.mjs) shows the complete calling sequence.
It checks the export list, memory growth, all byte mappings and native parity.

## Regenerate

Edit the Zig sources, C adapter or WASI frontend. Run `./generate-wat`,
then `./test` and commit the updated text with the implementation.
`./build --wat` regenerates into a Nix output for comparison without
updating tracked sources. The generator compiles the codec once for
wasm32, links each target separately, disassembles with WABT and caps
indentation in deeply nested switch tables. The test suite compares the
generated text with the committed files, then runs the assembled library
under Node and the assembled command under Wasmtime.
