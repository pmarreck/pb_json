// A host with no WASI or imports. Exercise only the public wasm32 C ABI.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {spawnSync} from "node:child_process";

const [, , binary, fixtures, native, command, map] = process.argv;
const cli = new WebAssembly.Module(readFileSync(command));
const imports = WebAssembly.Module.imports(cli);
assert(imports.some(i => i.name === "args_get"));
assert(imports.every(i => i.module === "wasi_snapshot_preview1"));
assert(WebAssembly.Module.exports(cli).some(e => e.name === "_start"));
const mod = new WebAssembly.Module(readFileSync(binary));
assert.deepEqual(WebAssembly.Module.imports(mod), []);
const api = new WebAssembly.Instance(mod, {}).exports;
assert.deepEqual(Object.keys(api).sort(), [
  "_initialize", "memory", "pb_json_alloc", "pb_json_free", "pb_json_process", "pb_json_release"
]);
api._initialize();
const bytes = () => new Uint8Array(api.memory.buffer);

function run(op, value, path = "", status = 0) {
  const src = Buffer.from(value), ptr = Buffer.from(path);
  const result = api.pb_json_alloc(20 + src.length + ptr.length) >>> 0;
  assert(result);
  const input = result + 20, pointer = input + src.length;
  bytes().set(src, input);
  bytes().set(ptr, pointer);
  const code = api.pb_json_process(op, input, src.length, pointer, ptr.length, result);
  // Allocation can grow memory. Never retain a view across guest calls.
  const view = new DataView(api.memory.buffer, result, 20);
  const [p, n, offset, line, column] = [0, 4, 8, 12, 16].map(i => view.getUint32(i, true));
  const data = Buffer.from(bytes().slice(p, p + n));
  api.pb_json_release(result);
  assert(bytes().subarray(result, result + 20).every(b => b === 0));
  api.pb_json_free(result);
  assert.equal(code, status, data.toString());
  if (status) return {offset, line, column, message:data.toString()};
  return data;
}

const plain = readFileSync(fixtures + "/config.json");
const wire = readFileSync(fixtures + "/config.pb.json");
assert.deepEqual(run(0, plain), wire);
assert.deepEqual(run(1, wire), plain);
assert.equal(run(2, wire).length, 0);
assert.deepEqual(JSON.parse(run(3, wire)), {text:6, bytewise:1, textual:0});
assert.deepEqual(run(4, wire, "/binary"), Buffer.from([0,255]));
assert.equal(run(4, '{"path":"⧷⧷srv⧷logs⧷a"}', "/path").toString(), "\\\\srv\\logs\\a");
assert.equal(run(8, "abc").toString(), "abc");
assert.equal(run(10, wire, "/url", 1).line, 3);
assert.equal(run(4, '{"x":"雪"}', "/x", 1).offset, 5);
assert.equal(run(4, '{"a/b":[1,"\\uf000ρΤ1_雪¶"]}', "/a~1b/1").toString(), "雪\n");
const tag = "\uf000ρΒ1_·Ż", quoted = "\uf000\uf000ρΒ1_\uf000·Ż";
assert.equal(run(5, JSON.stringify(tag)).toString(), JSON.stringify(quoted));
assert.equal(run(9, tag).toString(), quoted);
assert.deepEqual(run(8, tag), Buffer.from([0,255]));
const table = readFileSync(map, "utf8").split(/\r?\n/).filter(s => s && !s.startsWith("##"))
  .map(s => s.split(/\s/)[0]);
assert.equal(table.length, 256);
const all = "\uf000ρΒ1_" + table.join("");
assert.deepEqual(run(8, all), Buffer.from(table.map((_, i) => i)));
assert.equal(run(6, all).toString(), all);
for (const i of [...Array(32).keys(), 34, 92]) {
  const raw = String.fromCharCode(i);
  assert.equal(run(6, raw).toString(), table[i]);
  assert.equal(run(7, table[i]).toString(), raw);
  assert.equal(run(6, table[i]).toString(), "\uf000" + table[i]);
}
assert.equal(run(6, "\n¶\0").toString(), "¶\uf000¶·");
assert.equal(run(7, "¶\uf000¶·").toString(), "\n¶\0");
assert.equal(run(7, "").length, 0);
run(100, "", "", 2);
run(6, Buffer.from([255]), "", 1);
const sample = run(2, '{\r\n  "é": "\\ud83d\\ude80\\n"}', "", 1);
assert.deepEqual([sample.offset, sample.line, sample.column], [24, 2, 21]);
assert.match(sample.message, /unencoded/);
for (const bad of ['{"x":1,"\\u0078":2}', '[1,]', '"\\ud800"', '"\\uf000"', '"\\uf000ρΒ1_!"',
                   '"\\uf000ρΤ1_\\uf000!"', '"\\uf000ρΤ2_A"', '"\\uf000ρΒ1_ "', '"\\uf000ρΤ1_\\n"']) {
  assert(run(2, bad, "", 1).message.includes("invalid"));
}
// Compare against LuaJIT, including every C0 control, nesting and large tokens.
const controls = Array.from({length:32}, (_, i) => String.fromCharCode(i)).join("");
const deep = "[".repeat(5000) + '"¶"' + "]".repeat(5000);
for (const doc of [JSON.stringify([controls, "¶", "⧷", 'a"b\\c', "雪", tag]),
                   '[1e+9999,-0,1.2300,9007199254740993,{},[],null,false]', deep]) {
  const expected = spawnSync(native, ["encode"], {input:doc});
  assert.equal(expected.status, 0);
  assert.deepEqual(run(0, doc), expected.stdout);
  const restored = spawnSync(native, ["decode"], {input:expected.stdout});
  assert.equal(restored.status, 0);
  assert.deepEqual(run(1, expected.stdout), restored.stdout);
}
const large = "a\n".repeat(100000);
assert.equal(run(7, run(6, large)).toString(), large);
console.log("import-free WebAssembly API passed");
