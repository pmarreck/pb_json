import {readFileSync, writeFileSync} from "node:fs";

const [, , markdown, wasm, examples, revision, target, elm] = process.argv;
const read = path => readFileSync(path, "utf8");
const local = name => read(new URL(name, import.meta.url));
const escape = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const json = value => JSON.stringify(value).replaceAll("<", "\\u003c");

const md = read(markdown);
const lead = md.split("\n\n")[1];
const block = language => Array.from(md.matchAll(/^```(\w+)\n([\s\S]*?)\n```$/gm))
  .filter(match => match[1] === language).map(match => match[2]);
const [ordinary, pb] = block("json");
const [commands] = block("sh");
const glyphs = md.split("\n\n").find(p => p.startsWith("[PrintableBinary]("));
if (!lead || !ordinary || !pb || !commands || !glyphs) throw Error("Missing README content");
const guide = escape(glyphs)
  .replace(/^\[PrintableBinary\]\((https:\/\/github\.com\/[\w/-]+)\)/, '<a href="$1">PrintableBinary</a>')
  .replace(/`([^`]+)`/g, "<code>$1</code>");

const parts = {
  META: json({schema: 1, kind: "guide", title: "PB JSON", language: "en", revision,
              sources: ["README.md", "examples/config.json", "examples/config.pb.json",
                        "wat/pb-json.wat", "wat/pb-json-wasi.wat", "web/elm/src/Main.elm"]}),
  LEAD: escape(lead), ORDINARY: escape(ordinary), PB: escape(pb),
  FIRST: Buffer.byteLength(ordinary), SECOND: Buffer.byteLength(pb), GUIDE: guide,
  COMMANDS: escape(commands), REVISION: escape(revision),
  NOTICE: escape(read(wasm + "/NOTICE.txt") + "\n" + read(elm + "/NOTICE.txt")),
  FIXTURE: escape(read(examples + "/config.json")),
  WIRE_FIXTURE: escape(read(examples + "/config.pb.json")),
  ELM: read(elm + "/elm.min.js").replace(/<\/script/gi, "<\\/script"),
  WASM: readFileSync(wasm + "/pb-json.wasm").toString("base64"),
  WASI: readFileSync(wasm + "/pb-json-wasi.wasm").toString("base64"),
  STYLE: local("style.css"), WORKER: local("wasi.js") + "\n" + local("codec.js"),
  CONTROLS: local("controls.js"), APP: local("demo.js")
};
const page = local("page.html").replace(/@@(\w+)@@/g, (_, key) => {
  if (!Object.hasOwn(parts, key)) throw Error("Unknown template key " + key);
  return parts[key];
});
writeFileSync(target, page);
