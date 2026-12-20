import {readFileSync, writeFileSync} from "node:fs";

const [, , markdown, wasm, fixture, revision, target] = process.argv;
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
              sources: ["README.md", "examples/config.json", "wat/pb-json.wat"]}),
  LEAD: escape(lead), ORDINARY: escape(ordinary), PB: escape(pb),
  FIRST: Buffer.byteLength(ordinary), SECOND: Buffer.byteLength(pb), GUIDE: guide,
  COMMANDS: escape(commands), REVISION: escape(revision),
  NOTICE: escape(read(wasm + "/NOTICE.txt")),
  FIXTURE: escape(read(fixture)),
  WASM: readFileSync(wasm + "/pb-json.wasm").toString("base64"),
  STYLE: local("style.css"), WORKER: local("codec.js"),
  CONTROLS: local("controls.js"), APP: local("demo.js")
};
const page = local("page.html").replace(/@@(\w+)@@/g, (_, key) => {
  if (!Object.hasOwn(parts, key)) throw Error("Unknown template key " + key);
  return parts[key];
});
writeFileSync(target, page);
