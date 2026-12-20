// Run the packaged page's worker and compare its static examples to the CLI.
// The VM uses the same realm for the WebAssembly.Module and its consumer.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {execFileSync} from "node:child_process";
import {runInNewContext} from "node:vm";

const [, , html, cli, wasm, examples] = process.argv;
const page = readFileSync(html, "utf8");
const read = id => {
  const matches = Array.from(page.matchAll(new RegExp('id="' + id + '">([\\s\\S]*?)</(?:script|pre|template)>', "g")));
  assert.equal(matches.length, 1, id);
  return matches[0][1].replace(/^<code>|<\/code>$/g, "")
    .replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
};
assert.equal(JSON.parse(read("frontmatter")).schema, 1);
assert(!page.includes("@@"));
assert(!page.match(/\b(?:src|href)="(?!#|data:)/));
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
  self.onmessage({data: {module, text, decode}});
  return result;
}
const source = read("plain"), wire = read("wire");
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
