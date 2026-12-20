const byId = id => document.getElementById(id);
const statusLine = byId("status");
const sources = [byId("plain"), byId("wire")];
const opening = sources.map(pre => pre.textContent);
const editors = sources.map(pre => {
  const field = document.createElement("textarea");
  field.id = pre.id;
  field.setAttribute("aria-labelledby", pre.id + "-label");
  field.setAttribute("aria-describedby", "hint");
  field.spellcheck = false;
  field.autocapitalize = "off";
  field.autocomplete = "off";
  field.value = pre.textContent;
  return field;
});
const sizes = document.querySelectorAll(".size");
const copies = document.querySelectorAll(".bar button");
const dumps = document.querySelectorAll("#bytes pre");
const utf8 = new TextEncoder();
const inspect = byId("inspect");
let ready = false, from = 0;

function report(state, message) {
  statusLine.dataset.state = state;
  statusLine.textContent = message;
}

function refresh(i) {
  const text = editors[i].value;
  if (text.length > 16384 && i === from) {
    sizes[i].textContent = ">16 KiB";
    dumps[i].textContent = "Input too large to display.";
    return Infinity;
  }
  const bytes = utf8.encode(text);
  sizes[i].textContent = bytes.length + (bytes.length === 1 ? " byte" : " bytes");
  if (!byId("bytes").hidden) {
    dumps[i].textContent = Array.from(bytes, b => b.toString(16).padStart(2, "0")).join(" ").toUpperCase();
  }
  return bytes.length;
}

function showBytes(show) {
  byId("bytes").hidden = !show;
  inspect.setAttribute("aria-expanded", String(show));
  if (show) editors.forEach((_, i) => refresh(i));
}

function fail(message) {
  report("error", ready ? message : message + ". Showing the static example.");
}

async function main() {
  const binary = Uint8Array.from(atob(byId("wasm").textContent), c => c.charCodeAt(0));
  const module = await WebAssembly.compile(binary);
  const job = singleJob(byId("worker").textContent, result => {
    if (result.error) {
      const {line, column, offset, error} = result;
      editors[from].setAttribute("aria-invalid", "true");
      return fail("Line " + line + ", column " + column + " (byte " + offset + ") · " + error);
    }
    if (!ready) {
      if (!result.exact || result.value !== opening[1]) return fail("Example mismatch");
      editors.forEach((field, i) => {
        sources[i].replaceWith(field);
        field.oninput = () => convert(i, 120);
        copies[i].hidden = false;
        bindCopy(copies[i], field);
        refresh(i);
      });
      document.querySelector(".toolbar").hidden = inspect.hidden = false;
      ready = true;
    }
    const to = 1 - from;
    editors[to].value = result.value;
    copies[to].disabled = false;
    const outputBytes = refresh(to);
    const [plain, pb] = from === 0 ? [inputBytes, outputBytes] : [outputBytes, inputBytes];
    byId("delta").textContent = sizeDifference(plain, pb);
    if (result.reverseError) return fail("Reverse conversion failed · " + result.reverseError);
    report(result.exact ? "exact" : "changed", result.exact
      ? "Round trip verified · identical bytes"
      : "Round trip changed bytes · check string escapes or reserved tags");
  }, fail);

  let inputBytes;
  function convert(i, delay) {
    job.cancel();
    from = i;
    byId("delta").textContent = "";
    const to = 1 - i;
    for (const editor of editors) editor.removeAttribute("aria-invalid");
    if (ready) {
      editors[to].value = "";
      copies[to].disabled = true;
      copies[i].disabled = false;
      refresh(to);
    }
    inputBytes = refresh(i);
    if (inputBytes > 16384) return fail("Input exceeds 16 KiB. Shorten the document or use the CLI.");
    if (/[\ud800-\udfff]/u.test(editors[i].value)) return fail("Input contains an unpaired surrogate.");
    report("pending", "Checking round trip…");
    job.start({module, text: editors[i].value, decode: i === 1}, delay);
  }

  inspect.onclick = () => showBytes(byId("bytes").hidden);
  byId("all-controls").onclick = () => {
    // Construct this fixture only. User documents always go straight to Wasm.
    editors[0].value = JSON.stringify(Array.from({length: 32}, (_, i) => String.fromCharCode(i)));
    convert(0, 0);
  };
  byId("sample").onclick = () => {
    editors[0].value = byId("fixture").content.textContent;
    convert(0, 0);
  };
  byId("reset").onclick = () => {
    showBytes(false);
    editors[0].value = opening[0];
    convert(0, 0);
  };
  convert(0, 0);
}
main().catch(() => fail("WebAssembly unavailable"));
