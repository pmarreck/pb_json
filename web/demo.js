// Elm owns the page state. Two independent, bounded worker slots allow a
// command and an editor round trip to run without canceling one another.
(() => {
  const element = id => document.getElementById(id);
  const sample = element("fixture").content.textContent;
  const pbSample = element("pb-sample").content.textContent;
  const flags = {sample, pbSample, fragment:location.hash, plain:element("plain-example").textContent,
                 wire:element("wire-example").textContent};
  if (!globalThis.Elm?.Main?.init) return;
  const app = Elm.Main.init({node:element("mount"), flags});
  const worker = element("worker").textContent;
  const modules = new Map(), slots = new Map();
  let disposed = false;
  const send = (id, payload) => {
    if (!disposed) app.ports.receive.send({id, ...payload});
  };
  function stop(lane) {
    slots.get(lane)?.dispose();
    slots.delete(lane);
  }
  function moduleFor(id) {
    if (!modules.has(id)) {
      const bytes = Uint8Array.from(atob(element(id).textContent), c => c.charCodeAt(0));
      modules.set(id, WebAssembly.compile(bytes));
    }
    return modules.get(id);
  }
  async function request({id, tag, text, args, decode, field}) {
    const failed = error => send(id, {tag:"failed", error});
    if (!Number.isSafeInteger(id) || id < 1) return failed("Invalid request ID");
    if (tag === "copy") {
      if (!["plain", "wire"].includes(field)) return failed("Unknown editor");
      try {
        await navigator.clipboard.writeText(text);
        send(id, {tag:"copied", success:true});
      } catch {
        if (element(field)?.value === text) {
          element(field).focus();
          element(field).select();
        }
        send(id, {tag:"copied", success:false});
      }
      return;
    }
    const lane = tag === "convert" || tag === "cancelEditor" ? "editor" : "cli";
    stop(lane);
    if (tag === "cancel" || tag === "cancelEditor") return;
    try {
      if (tag === "file") {
        const input = element("upload");
        const file = input.files[0];
        input.value = "";
        if (!file || file.size > 16384) return failed("Choose a UTF-8 file up to 16 KiB.");
        const bytes = await file.arrayBuffer();
        return send(id, {tag:"loaded", text:new TextDecoder("utf-8", {fatal:true, ignoreBOM:true}).decode(bytes)});
      }
      if (typeof text !== "string" || /[\ud800-\udfff]/u.test(text) ||
          new TextEncoder().encode(text).length > 16384) return failed("Use valid Unicode up to 16 KiB.");
      if (tag === "convert" ? typeof decode !== "boolean" : tag !== "command" ||
          !Array.isArray(args) || !args.every(s => typeof s === "string" && !s.includes("\0"))) {
        return failed("Invalid request");
      }
      if (!globalThis.WebAssembly) return failed("WebAssembly unavailable");
      const job = singleJob(worker, result => {
        stop(lane);
        send(id, result);
      }, message => {
        stop(lane);
        failed(message);
      });
      slots.set(lane, job);
      const module = await moduleFor(tag === "command" ? "wasi" : "wasm");
      if (job !== slots.get(lane)) return;
      job.start({module, tag, text, args, decode, sample, wire:pbSample},
                tag === "command" ? 0 : 100);
    } catch (error) {
      failed(error.message || "Browser operation failed");
    }
  }
  app.ports.request.subscribe(request);
  function dispose(event) {
    if (event.persisted) return;
    disposed = true;
    for (const lane of slots.keys()) stop(lane);
    app.ports.request.unsubscribe(request);
    window.removeEventListener("pagehide", dispose);
  }
  window.addEventListener("pagehide", dispose);
})();
