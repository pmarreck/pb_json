// Run the packaged page's worker and compare its static examples to the CLI.
// The VM uses the same realm for the WebAssembly.Module and its consumer.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {execFileSync, spawnSync} from "node:child_process";
import {runInNewContext} from "node:vm";

const [, , html, cli, wasm, examples, markdown] = process.argv;
const page = readFileSync(html, "utf8");
const read = id => {
  const matches = Array.from(page.matchAll(new RegExp('id="' + id + '">([\\s\\S]*?)</(?:script|pre|template)>', "g")));
  assert.equal(matches.length, 1, id);
  return matches[0][1].replace(/^<code>|<\/code>$/g, "")
    .replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
};
assert.equal(JSON.parse(read("frontmatter")).schema, 1);
assert(!page.includes("@@"));
assert(!page.match(/\bsrc=/));
assert(!page.match(/\bhref="(?!#|data:|https:\/\/github\.com\/pmarreck\/(?:pb_json|printable_binary)"|https:\/\/usgraphics\.com\/products\/berkeley-mono")/));
assert(page.includes('href="https://usgraphics.com/products/berkeley-mono">Berkeley Mono</a> by U.S. Graphics Company.'));
assert(page.includes('href="https://github.com/pmarreck/printable_binary">PrintableBinary</a>'));
assert(page.includes(readFileSync(wasm + "/NOTICE.txt", "utf8")
  .replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")));
const bytes = Buffer.from(read("wasm"), "base64");
assert.deepEqual(bytes, readFileSync(wasm + "/pb-json.wasm"));
const module = new WebAssembly.Module(bytes);
assert.deepEqual(WebAssembly.Module.imports(module), []);

const self = {};
runInNewContext(read("worker"), {self, WebAssembly, TextDecoder, TextEncoder});
function convert(text, decode = false) {
  let result;
  self.postMessage = data => { result = data; };
  self.onmessage({data: {tag:"convert", module, text, decode}});
  return result;
}
const source = read("plain-example"), wire = read("wire-example");
assert.deepEqual(Array.from(page.matchAll(/class="size">(\d+) bytes/g), m => Number(m[1])),
                 [Buffer.byteLength(source), Buffer.byteLength(wire)]);
assert(source.includes("\\\\\\\\") && source.includes("\\u0000"));
assert(Buffer.byteLength(wire) > Buffer.byteLength(source));
const controls = JSON.stringify(Array.from({length: 32}, (_, i) => String.fromCharCode(i)));
const compact = convert(controls).value;
assert(Buffer.byteLength(compact) < Buffer.byteLength(controls));
assert.deepEqual(JSON.parse(convert(compact, true).value), JSON.parse(controls));
// Keep the two size comparisons on GitHub in sync with actual UTF-8 output.
const claims = readFileSync(markdown, "utf8").matchAll(/from (\d+) to (\d+) bytes/g);
assert.deepEqual(Array.from(claims, m => [+m[1], +m[2]]), [
  [Buffer.byteLength(source), Buffer.byteLength(wire)],
  [Buffer.byteLength(controls), Buffer.byteLength(compact)]
]);
for (const [input, output, decode] of [[source, wire, false], [wire, source, true]]) {
  assert.equal(execFileSync(cli, [decode ? "decode" : "encode"], {input, encoding: "utf8"}), output);
  const actual = convert(input, decode);
  assert.equal(actual.value, output);
  assert.equal(actual.exact, true);
}
assert.equal(read("fixture"), readFileSync(examples + "/config.json", "utf8"));
assert.equal(convert(read("fixture")).value, readFileSync(examples + "/config.pb.json", "utf8"));
assert.equal(convert('"\\u000a"').exact, false);
assert.equal(convert('"\\uf000"').value, '"\uf000\uf000"');
const bad = convert('{\n"雪":"a\\n"}', true);
assert.match(bad.error, /unencoded/);
assert.deepEqual([bad.line, bad.column, bad.offset], [2, 7, 10]);
assert.match(convert('{"a":1,"\\u0061":2}').error, /duplicate/);
assert.match(convert('[1,]').error, /invalid/);

// Exercise cancellation without timing assumptions or a browser dependency.
const timers = new Set(), workers = [], messages = [];
const context = {
  Blob, URL: {createObjectURL: () => "blob:test"},
  setTimeout(fn) { timers.add(fn); return fn; },
  clearTimeout(fn) { timers.delete(fn); },
  Worker: class {
    postMessage() { workers.push(this); }
    terminate() { this.stopped = true; }
  }
};
function tick() {
  assert.equal(timers.size, 1);
  const [callback] = timers;
  timers.delete(callback);
  callback();
}
runInNewContext(read("controls"), context);
const task = context.singleJob("", data => messages.push(data), error => messages.push(error));
task.start("typing", 120);
task.start("first", 0);
tick();
task.start("reset", 0);
assert.equal(workers[0].stopped, true);
tick();
workers[0].onmessage({data: "obsolete"});
workers[1].onmessage({data: "restored"});
assert.equal(workers[1].stopped, true);
assert.equal(timers.size, 0);
task.start("slow", 0);
tick();
tick();
assert.equal(workers[2].stopped, true);
workers[2].onmessage({data: "late"});
assert.deepEqual(messages, ["restored", "Time limit reached"]);
console.log("Interactive README, worker cancellation and CLI parity passed");

// Load the optimized entry point, not an unoptimized test bundle.
const bundle = {};
runInNewContext(read("elm"), bundle);
assert.deepEqual(Object.keys(bundle.Elm), ["Main"]);
assert.equal(typeof bundle.Elm.Main.init, "function");
assert(page.includes("Elm package elm/core/"));
const commandBytes = Buffer.from(read("wasi"), "base64");
assert.deepEqual(commandBytes, readFileSync(wasm + "/pb-json-wasi.wasm"));
const command = new WebAssembly.Module(commandBytes);
function execute(args, text = "") {
  let response;
  self.postMessage = data => { response = data; };
  self.onmessage({data:{tag:"command", args, text, module:command}});
  assert.equal(response.tag, "finished", response.error);
  return response;
}

for (const [args, input] of [
  [["encode"], '{"new key":["雪\\t¶","a\\\\b"]}'],
  [["validate"], '{"雪":"hey\\n"}'],
  [["inspect"], wire],
  [["decode"], wire],
  [["encode","--literal-tags"], '"\\uf000ρΒ1_·Ż"'],
  [["encode","--lines"], '"a\\t"\n123\n'],
  [["extract","--pointer","/b"], '{"b":"\\uf000ρΒ1_·Ż"}'],
  [["extract","--pointer","/path"], wire],
  [["extract","--pointer","/path"], '{"path":"unchanged ASCII 123"}'],
  [["extract","--pointer","/path"], '{"path":"雪"}'],
  [["extract","--pointer","/path","--tagged-only"], wire],
  [["extract","--pointer","/path"], '{"path":"broken",}'],
  [["encode","--document","--lines"], "true"],
  [["unknown"], "null"]
]) {
  const native = spawnSync(cli, args, {input});
  const result = execute(args, input);
  assert.equal(result.status, native.status, args.join(" "));
  assert.equal(result.stdout, result.binary
    ? Array.from(native.stdout, b => b.toString(16).padStart(2, "0")).join(" ")
    : native.stdout.toString());
  assert.equal(result.stderr,native.stderr.toString());
}
assert.equal(execute(["encode","config.json"], read("fixture")).stdout, read("pb-sample"));
assert.equal(execute(["extract","--pointer","/binary","config.pb.json"],read("pb-sample")).stdout, "00 ff");
assert.equal(execute(["extract","--pointer","/binary","config.pb.json"],"{}").status,1);
assert.equal(execute(["extract","--pointer","/path","config.pb.json"],wire).stdout,"\\\\srv\\logs\\a");
assert.equal(execute(["extract","--pointer","/path","my-file.json"],'{"path":"AB"}').stdout,"AB");
assert.equal(execute(["extract","--pointer","/path"],wire).binary,false);
assert.equal(execute(["extract"],'"\\uf000ρΒ1_ABC"').binary,true);
assert.equal(execute(["encode","input.jsonl"], '"\\n"\n1\n').stdout, '"¶"\n1\n');
assert.equal(execute(["decode","input.ndjson"], '"¶"\n').stdout, '"\\n"\n');
assert.equal(execute(["encode","../private"]).status, 1);
assert.match(execute(["--help"]).stdout, /Usage: pb-json/);
assert.match(execute(["--about"]).stdout, /wasi-wasm32/);
const invalidLine = execute(["validate","--lines"], '"雪"\r\n{"s":"ok\\n"}\n');
assert.match(invalidLine.stderr, /record 2.*stream byte 15/);
assert.equal(invalidLine.status, 1);
console.log("Browser WASI arguments, files, binary output and native parity passed");
