// One worker per edit. The browser sends a compiled, import-free wasm32 module.
// Never parse the document in JS, which would round large numeric tokens.
function convert({module, text, decode}) {
  const api = new WebAssembly.Instance(module, {}).exports;
  api._initialize();
  const utf8 = new TextEncoder();
  const reader = new TextDecoder("utf-8", {fatal: true, ignoreBOM: true});

  function process(op, source) {
    const input = utf8.encode(source);
    const result = api.pb_json_alloc(20 + input.length) >>> 0;
    if (!result) throw Error("Allocation failed");
    new Uint8Array(api.memory.buffer).set(input, result + 20);
    const status = api.pb_json_process(op, result + 20, input.length, 0, 0, result);
    try {
      // pb_json_process can grow memory, invalidating earlier views.
      const fields = new DataView(api.memory.buffer, result, 20);
      const [ptr, length, offset, line, column] = [0, 4, 8, 12, 16].map(i => fields.getUint32(i, true));
      const value = reader.decode(new Uint8Array(api.memory.buffer, ptr, length));
      if (status === 1) return {error: value, line, column, offset};
      if (status) throw Error(value || "Codec failure");
      return {value};
    } finally {
      api.pb_json_release(result);
      api.pb_json_free(result);
    }
  }

  const encoded = process(decode ? 1 : 0, text);
  if (encoded.error) return {tag:"invalid", ...encoded};
  const roundTrip = process(decode ? 0 : 1, encoded.value);
  if (roundTrip.error) return {tag:"failed", error:"Reverse conversion failed · " + roundTrip.error};
  return {tag:"converted", value:encoded.value, exact:roundTrip.value === text};
}

self.onmessage = ({data}) => {
  try {
    if (data.tag === "command") {
      const files = new Map([["config.json", data.sample], ["config.pb.json", data.wire]]);
      for (const suffix of ["json", "jsonl", "ndjson"]) files.set("input." + suffix, data.text);
      self.postMessage({tag:"finished", ...runCommand(data.module, data.args, data.text, files)});
    } else if (data.tag === "convert") {
      self.postMessage(convert(data));
    } else {
      throw Error("Unknown operation");
    }
  } catch (err) {
    self.postMessage({tag:"failed", error:err.message || "WebAssembly failed"});
  }
};
