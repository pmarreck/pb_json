// Release check for the standalone file or a deployed Pages URL.
import {spawn,spawnSync} from "node:child_process";
import {mkdtempSync,writeFileSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import assert from "node:assert/strict";

const file = process.argv[2] || pathToFileURL(resolve(".nix-out/readme/README.html")).href;
const native = process.env.PB_JSON_NATIVE || "bin/linux-amd64/pb-json";
const profile = mkdtempSync(resolve(".nix-out/chrome-"));
const sandboxedBuild = process.env.NIX_BUILD_TOP && file.startsWith("file:");
const chrome = spawn("chromium", [...(sandboxedBuild ? ["--no-sandbox"] : []), "--headless", "--disable-gpu", "--no-first-run", "--disable-background-networking",
  "--remote-debugging-pipe", "--user-data-dir=" + profile, "about:blank"],
  {stdio: ["ignore","ignore","ignore","pipe","pipe"]});
let serial = 0, buffer = "";
const pending = new Map();
const exceptions = [];
const loads = new Map();
let onLoad;
chrome.stdio[4].setEncoding("utf8").on("data", data => {
  buffer += data;
  while (buffer.includes("\0")) {
    const end = buffer.indexOf("\0");
    const msg = JSON.parse(buffer.slice(0,end));
    buffer = buffer.slice(end+1);
    if (msg.method === "Page.lifecycleEvent" && msg.params.name === "load") {
      onLoad?.();
      loads.get(msg.params.loaderId)?.();
      loads.set(msg.params.loaderId, true);
    }
    if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") exceptions.push(msg.params.args[0].value);
    if (msg.method === "Runtime.exceptionThrown") exceptions.push(msg.params.exceptionDetails.text);
    pending.get(msg.id)?.(msg);
    pending.delete(msg.id);
  }
});
function send(method, params={}, sessionId) {
  return new Promise((resolve,reject) => {
    const id = ++serial;
    pending.set(id, msg => msg.error ? reject(Error(msg.error.message)) : resolve(msg.result));
    chrome.stdio[3].write(JSON.stringify({id,method,params,sessionId}) + "\0");
  });
}
try {
  const {targetId} = await send("Target.createTarget",{url:"about:blank"});
  const {sessionId} = await send("Target.attachToTarget",{targetId,flatten:true});
  const dom = (method, params) => send(method,params,sessionId);
  const key = async (key, code) => {
    const desc = {key,code:key,windowsVirtualKeyCode:code,nativeVirtualKeyCode:code};
    await dom("Input.dispatchKeyEvent",{type:"keyDown",...desc,...(key==="Enter"?{text:"\r"}:{})});
    await dom("Input.dispatchKeyEvent",{type:"keyUp",...desc});
  };
  const js = async expression => {
    const response = await dom("Runtime.evaluate",{expression,returnByValue:true,awaitPromise:true});
    if (response.exceptionDetails) throw Error(response.exceptionDetails.exception?.description);
    return response.result.value;
  };
  const until = async expression => {
    const ok = await js('(async()=>{const end = Date.now()+10000; while(Date.now()<end){if('+expression+')return true; await new Promise(requestAnimationFrame)} })()');
    if (!ok) throw Error(expression+" "+await js('[document.querySelector("output")?.textContent,document.querySelector("#result")?.textContent]')+exceptions);
  };
  const shot = async label => writeFileSync(".nix-out/"+label+".png",Buffer.from((await dom("Page.captureScreenshot")).data,"base64"));
  await dom("Page.enable");
  await dom("Page.setLifecycleEventsEnabled", {enabled:true});
  async function navigate(url) {
    const {loaderId,errorText} = await dom("Page.navigate",{url});
    assert.equal(errorText,undefined);
    assert(loaderId);
    if (!loads.has(loaderId)) await new Promise(done=>loads.set(loaderId,done));
    loads.delete(loaderId);
  }
  await dom("Runtime.enable");
  await dom("Network.enable");
  await dom("Network.setCacheDisabled",{cacheDisabled:true});
  await dom("Page.addScriptToEvaluateOnNewDocument",{source:
    'for(const key of ["localStorage","sessionStorage","indexedDB","caches"]) Object.defineProperty(window,key,{get(){throw Error("Storage disabled")}})'});
  await dom("Page.addScriptToEvaluateOnNewDocument",{source:'window.addEventListener("unhandledrejection",event=>console.error(String(event.reason)))'});
  const failures = [];
  async function checkLayout(width,height) {
    await dom("Emulation.setDeviceMetricsOverride",{width,height,mobile:width<500,deviceScaleFactor:1});
    const url = file+"?width="+width;
    await navigate(url);
    await until('location.href==='+JSON.stringify(url)+' && document.readyState==="complete"');
    await until('document.querySelector("output")?.dataset.state==="exact"');
    const details = await js('[plain.value, wire.value, document.activeElement.tagName, document.documentElement.scrollWidth, [plain, wire].map(el=>[el.clientHeight,el.scrollHeight]), document.querySelectorAll("#frontmatter").length, JSON.parse(frontmatter.textContent).revision]');
    console.log(width,details.slice(2));
    const [original,output] = details;
    if (width===3440) assert(await js("document.querySelector('.roundtrip').clientWidth>1400 && command.getBoundingClientRect().top===document.querySelector('.roundtrip').getBoundingClientRect().top"));
    assert.equal(details[2],"BODY");
    assert.equal(details[3],await js("document.documentElement.clientWidth"));
    assert.equal(details[5],1);
    for (const [visible,required] of details[4]) assert.equal(visible, required);
    await shot("screen-"+width);
    await dom("Network.emulateNetworkConditions",{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
    assert.equal(await js("document.querySelector('#delta').textContent"), "PB +9 bytes (6.9% larger)");
    assert.deepEqual(await js("Array.from(document.querySelectorAll('.roundtrip:not(.fallback) .size'),e=>e.textContent)"),["131 bytes","140 bytes"]);
    await js('document.getElementById("all-controls").click()');
    await until('document.querySelector("#delta").textContent.includes("smaller")');
    const [a,b,stats] = await js("[plain.value,wire.value,document.querySelector('#delta').textContent]");
    console.log("All controls", Buffer.byteLength(a),Buffer.byteLength(b),stats);
    assert.equal(JSON.parse(a).length,32);
    assert.deepEqual(await js("Array.from(document.querySelectorAll('.roundtrip:not(.fallback) .size'),e=>e.textContent)"),[a,b].map(v=>Buffer.byteLength(v)+" bytes"));
    await js("reset.click()");
    await until('wire.value.includes("9007199254740993") && document.getElementById(`status`).dataset.state==="exact"');
    await js('document.querySelector("#inspect").click()');
    await until('document.querySelectorAll("#bytes pre").length===2');
    assert((await js('document.querySelectorAll("#bytes pre")[1].textContent')).includes("EF 80 80 C2 B6"));
    await js("sample.click()");
    await until('wire.value.includes("1e+9999")');
    assert((await js('wire.value')).includes("·Ż"));
    const edit = async (id, value, expected) => {
      await js(id+'.value='+JSON.stringify(value)+';'+id+'.dispatchEvent(new Event("input")); new Promise(requestAnimationFrame)');
      await until('document.getElementById(`status`).dataset.state==="'+expected+'"');
    };
    await edit("wire",'"hi¶雪"',"exact");
    assert.equal(await js("plain.value"),'"hi\\n雪"');
    await edit("wire",'{\n"雪":"a\\n"}',"error");
    assert.match(await js("document.getElementById(`status`).textContent"),/Line 2, column 7 \(byte 10\)/);
    assert.equal(await js("plain.value"),"");
    await edit("plain",'"\\u000a"',"changed");
    assert.equal(await js("wire.value"),'"¶"');
    await edit("plain",'"雪"'.repeat(5000),"error");
    assert.match(await js("document.getElementById(`status`).textContent"),/16 KiB/);
    await edit("plain",'"</textarea><b>\\t¶"',"exact");
    assert.equal(await js("wire.value"),'"</textarea><b>⇥\uf000¶"');
    await js('plain.value = "invalid"; plain.dispatchEvent(new Event("input"));reset.click()');
    await until('wire.value==='+JSON.stringify(output)+' && document.getElementById(`status`).dataset.state==="exact"');
    assert.deepEqual(await js("[plain.value,wire.value,document.querySelector('#bytes').hidden]"),[original,output,true]);
    await js('Object.defineProperty(navigator,"clipboard",{value:{async writeText(s){window.copied=s}}});document.querySelectorAll(".bar button")[1].click()');
    await until("window.copied!==undefined");
    assert.equal(await js("window.copied"),output);
    // Native editing must submit the entire line even with the caret in the middle.
    await js("args.focus();args.select()");
    await dom("Input.insertText",{text:"ispect"});
    await key("Home",36);
    await key("ArrowRight",39);
    await dom("Input.insertText",{text:"nx"});
    await key("Backspace",8);
    await dom("Input.insertText",{text:"!"});
    await key("ArrowLeft",37);
    await key("Delete",46);
    assert.deepEqual(await js("[args.value,args.selectionStart]"),["inspect",2]);
    await key("Enter",13);
    await until('document.querySelector("#stdout")?.textContent.includes("bytewise")');
    assert.equal(await js("result.querySelector('span').textContent"),"Exit 0");
    assert.equal(await js("JSON.parse(stdout.textContent).text"),4);
    const submit = async (args, source) => {
      await js("[['args',"+JSON.stringify(args)+"],['stdin',"+JSON.stringify(source)+"]].forEach(([name,value])=>{const el=document.getElementById(name);el.value=value;el.dispatchEvent(new Event('input'))});document.getElementById('run').click()");
    };
    // Exercise the preset itself. A hardcoded filename can produce the right
    // initial bytes while ignoring everything typed into the visible box.
    const previous = await js("[args.value,stdin.value]");
    await js('document.getElementById("extract").click()');
    await until('document.querySelector("#stdout")?.textContent==="00 ff"');
    assert.equal(await js("args.value"),"extract --pointer /binary");
    assert(await js("args.clientWidth===args.scrollWidth && stdin.clientHeight===stdin.scrollHeight"));
    assert.deepEqual(JSON.parse(await js("stdin.value")),{binary:"\uf000ρΒ1_·Ż"});
    await js('args.scrollIntoView({block:"start"});new Promise(requestAnimationFrame)');
    await shot("extract-"+width);
    await js('stdin.focus(); const start=stdin.value.indexOf("·Ż"); stdin.setSelectionRange(start,start+2)');
    await dom("Input.insertText",{text:"Ż·"});
    await until('result.textContent.includes("Ready") && !document.querySelector("#stdout")');
    await js('document.getElementById("run").click()');
    await until('document.querySelector("#stdout")?.textContent==="ff 00"');
    await js('stdin.select()');
    await dom("Input.insertText",{text:"{}"});
    await js('document.getElementById("extract").click()');
    await until('document.querySelector("#stderr")?.textContent.includes("invalid extraction target")');
    assert.equal(await js("stdin.value"),"{}");
    await js('document.getElementById("restore").click()');
    await until('result.textContent.includes("Ready")');
    assert.deepEqual(await js("[args.value,stdin.value]"),previous);
    const pathArgs = ["extract","--pointer","/path"];
    const compare = async (argv,input) => {
      const actual = spawnSync(native,argv,{input,encoding:"utf8"});
      assert.equal(actual.error,undefined);
      await js('stdin.value='+JSON.stringify(input)+';stdin.dispatchEvent(new Event("input"))');
      await until('result.textContent.includes("Ready")');
      await submit(argv.join(" "),input);
      await until('document.querySelector("#stdout")!==null');
      assert.deepEqual(await js('[result.querySelector("span").textContent,stdout.textContent,stderr.textContent]'),
                       ["Exit "+actual.status,actual.stdout,actual.stderr]);
    };
    await js('Array.from(document.querySelectorAll("#command button")).find(el=>el.textContent==="Extract /path").click()');
    await until('document.querySelector("#stdout")!==null');
    assert.deepEqual(await js("[args.value,stdin.value,stdout.textContent]"),[pathArgs.join(" "),output,"\\\\srv\\logs\\a"]);
    await compare(pathArgs,output);
    assert(await js("stdin.clientHeight===stdin.scrollHeight"));
    assert.equal(await js("stdout.textContent"),"\\\\srv\\logs\\a");
    await js('command.scrollIntoView({block:"start"});new Promise(requestAnimationFrame)');
    await shot("path-"+width);
    await compare(pathArgs,'{"path":"plain ASCII"}');
    await compare(pathArgs,'{"path":"雪"}');
    await compare(pathArgs,'{"path":"broken",}');
    await compare(["extract","--pointer","/a~1b/1"],'{"a/b":[0,"D:⧷fresh"]}');
    await compare(["extract","--pointer","/a~1b/1"],'{"a/b":[0,"E:⧷changed"]}');
    const preview = 'document.querySelector(".files summary")';
    await js(preview+'.focus()');
    assert.equal(await js('getComputedStyle('+preview+').cursor'),"pointer");
    await key("Enter",13);
    await until('document.querySelector(".files details").open');
    assert.equal(await js('document.querySelector(".files pre").textContent'),await js('document.getElementById("pb-sample").content.textContent'));
    await key("Enter",13);
    await until('!document.querySelector(".files details").open');
    for (const [name,template] of [["config.pb.json","pb-sample"],["config.json","fixture"]]) {
      const cmd = name==="config.pb.json" ? "extract --pointer /binary" : "encode";
      const alias=cmd+" './"+name+"'";
      const sample=await js('document.getElementById("'+template+'").content.textContent');
      await js('Array.from(document.querySelectorAll(".files summary")).find(el=>el.textContent==='+JSON.stringify(name)+').click()');
      await js('document.querySelector(".files details[open] button").click()');
      await until("stdin.value==="+JSON.stringify(sample));
      assert.equal(await js('document.querySelector(".files details[open] pre").textContent'),sample);
      await js('args.value='+JSON.stringify(alias)+';args.dispatchEvent(new Event("input"));document.getElementById("run").click()');
      await until('document.querySelector("#stdout")!==null');
      assert((await js("result.querySelector('span').textContent")).includes(name));
      assert.equal(await js("stdout.textContent"),name==="config.pb.json" ? "00 ff" : await js('document.getElementById("pb-sample").content.textContent'));
      if (name==="config.pb.json") {
        await js('document.querySelector(".files details").scrollIntoView({block:"center"});new Promise(requestAnimationFrame)');
        await shot("fixture-"+width);
      }
      await js('document.querySelector(".files details[open] summary").click()');
      await submit(alias, name==="config.pb.json" ? '{"binary":"visible"}' : '"edited"');
      await until('document.querySelector("#stdout")?.textContent==='+JSON.stringify(name==="config.pb.json" ? "visible" : '"edited"'));
    }
    await submit("validate --lines", '"雪"\r\n{"s":"ok\\n"}\n');
    assert.equal(await js("stdin.value"),'"雪"\n{"s":"ok\\n"}\n');
    await until('document.querySelector("#stderr")?.textContent.includes("stream byte 14")');
    assert.equal(await js("result.querySelector('span').textContent"),"Exit 1");
    // The browser normalizes the textarea to LF. A file retains its original
    // CRLF in the Elm model until the user edits the text.
    await js('(()=>{const t=new DataTransfer();t.items.add(new File(['+JSON.stringify('"雪"\r\n{"s":"ok\\n"}\n')+'],"example.jsonl"));upload.files=t.files;upload.dispatchEvent(new Event("change"))})()');
    await until('result.textContent.includes("Ready")');
    await js('document.querySelector("#run").click()');
    await until('document.querySelector("#stderr")?.textContent.includes("stream byte 15")');
    assert.equal(await js("result.querySelector('span').textContent"),"Exit 1");
    await submit("extract --pointer '/a b'", '{"a b":"\\uf000ρΒ1_·Ż"}');
    await until('document.querySelector("#stdout")?.textContent==="00 ff"');
    await submit("encode input.jsonl", '"new\\tvalue"\n"雪\\n"');
    await until('document.querySelector("#stdout")?.textContent === \'"new⇥value"\\n"雪¶"\\n\'');
    await submit("encode --badflag", "true");
    await until('document.querySelector("#stderr")?.textContent.includes("Usage:")');
    assert.equal(await js("result.querySelector('span').textContent"),"Exit 2");
    await js('document.querySelector("#command .buttons button").click()');
    await until('document.querySelector("#stdout")?.textContent.includes("Usage:")');
    assert.equal(await js("result.querySelector('span').textContent"),"Exit 0");
    assert(await js('document.querySelector("footer > p a[href=\'https://usgraphics.com/products/berkeley-mono\']").getClientRects().length > 0'));
    await js('document.querySelector("footer summary").scrollIntoView({block:"center"});document.querySelector("footer summary").focus()');
    const summary = await js('(()=>{const r=document.querySelector("footer summary").getBoundingClientRect();return {x:r.right-20,y:r.top+15}})()');
    await dom("Input.dispatchMouseEvent",{type:"mouseMoved",...summary});
    assert.equal(await js("getComputedStyle(document.elementFromPoint("+summary.x+","+summary.y+")).cursor"),"pointer");
    await key("Enter",13);
    await until('document.querySelector("footer details").open');
    await key("Enter",13);
    await until('!document.querySelector("footer details").open');
    if (width < 500) {
      await dom("Emulation.setTouchEmulationEnabled",{enabled:true});
      await dom("Input.dispatchTouchEvent",{type:"touchStart",touchPoints:[summary]});
      await dom("Input.dispatchTouchEvent",{type:"touchEnd",touchPoints:[]});
      await until('document.querySelector("footer details").open');
      await dom("Emulation.setTouchEmulationEnabled",{enabled:false});
    } else {
      await js('stdin.scrollIntoView({block:"start"}); new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done())))');
      const drag = await js(`(()=>{
        const box=stdin.getBoundingClientRect(), style=getComputedStyle(stdin);
        const x=box.left+parseFloat(style.paddingLeft)+1;
        const y=box.top+parseFloat(style.paddingTop)+parseFloat(style.lineHeight)/2;
        return {x,y,top:scrollY,target:document.elementFromPoint(x,y).id,value:stdin.value};
      })()`);
      assert(drag.top > 0);
      assert.equal(drag.target,"stdin");
      assert.equal(drag.value,"true");
      const mouse = (type, dx, button, buttons) => dom("Input.dispatchMouseEvent",{
        type, button, buttons, clickCount:type==="mouseMoved"?0:1, x:drag.x+dx, y:drag.y
      });
      await mouse("mouseMoved",0,"none",0);
      await mouse("mousePressed",0,"left",1);
      assert.deepEqual(await js("[document.activeElement.id,stdin.selectionStart,stdin.selectionEnd]"),["stdin",0,0]);
      for (const dx of [10,20,30,60]) await mouse("mouseMoved",dx,"left",1);
      await mouse("mouseReleased",60,"left",0);
      assert.equal(await js("scrollY"),drag.top);
      assert.deepEqual(await js("[document.activeElement.id,stdin.selectionStart,stdin.selectionEnd]"),["stdin",0,4]);
      assert.equal(await js("stdin.value.slice(stdin.selectionStart,stdin.selectionEnd)"),"true");
    }

    await js('(()=>{const t=new DataTransfer();t.items.add(new File(["[45]"],"sample.json"));upload.files=t.files;upload.dispatchEvent(new Event("change"))})()');
    await until('stdin.value==="[45]" && result.textContent.includes("Ready")');
    await submit("inspect", "[45]");
    await until('document.querySelector("#stdout")?.textContent.includes("bytewise")');
    assert.equal(await js("JSON.parse(stdout.textContent).text"),0);
    await dom("Network.emulateNetworkConditions",{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
    await js('document.querySelector("a[href=\'#guide\']").click()');
    await until('location.hash==="#guide"');
    await js('history.back()');
    await until('!location.hash');
  }
  for (const [width,height] of [[3440,1440],[1360,910],[1024,768],[390,844],[320,720]]) {
    try {
      await checkLayout(width,height);
    } catch (error) {
      console.error(width, error);
      failures.push(error);
      await shot("failure-"+width);
      await dom("Emulation.setTouchEmulationEnabled",{enabled:false});
      await dom("Network.emulateNetworkConditions",{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
    }
  }
  if (failures.length) throw new AggregateError(failures,"Layout checks failed");
  await navigate(file+"?deep#command");
  await until('document.querySelector("#command")?.getBoundingClientRect().top < innerHeight');
  await dom("Emulation.setPageScaleFactor",{pageScaleFactor:2});
  assert.equal(await js("visualViewport.scale"),2);
  await dom("Emulation.setPageScaleFactor",{pageScaleFactor:1});
  const loaded = new Promise(done => { onLoad=done; });
  await dom("Page.reload");
  await loaded;
  onLoad = undefined;
  await until('document.querySelector("#command")?.getBoundingClientRect().top < innerHeight');
  await dom("Emulation.setScriptExecutionDisabled",{value:true});
  await navigate(file+"?noscript");
  await dom("DOM.enable");
  const {root} = await dom("DOM.getDocument");
  const {nodeIds} = await dom("DOM.querySelectorAll",{nodeId:root.nodeId,selector:".bar + pre code"});
  assert.equal(nodeIds.length,2);
  await shot("static");
  await dom("Emulation.setScriptExecutionDisabled",{value:false});
  const blocked = await dom("Page.addScriptToEvaluateOnNewDocument",{source:'window.Worker=class { constructor(){throw Error("blocked")} }'});
  await navigate(file+"?blocked");
  await until('document.querySelector("output")?.dataset.state==="error"');
  assert.equal(await js('document.querySelector(".fallback").getBoundingClientRect().height > 0'),true);
  await dom("Page.removeScriptToEvaluateOnNewDocument",{identifier:blocked.identifier});
  // Keep the converter available and block only the embedded command module.
  const noCommand = await dom("Page.addScriptToEvaluateOnNewDocument",{source:
    'const compile=WebAssembly.compile; WebAssembly.compile=async bytes=>{const m=await compile(bytes);if(WebAssembly.Module.exports(m).some(e=>e.name==="_start"))throw Error("Command blocked");return m}'});
  for (const blocked of [true,false]) {
    if (!blocked) await dom("Page.removeScriptToEvaluateOnNewDocument",{identifier:noCommand.identifier});
    await navigate(file+"?block-command="+blocked);
    await until('document.querySelector("output")?.dataset.state==="exact"');
    await js('document.getElementById("extract").click()');
    await until(blocked?'result.textContent.includes("Command blocked")':'document.querySelector("#stdout")?.textContent==="00 ff"');
    if (blocked) assert.equal(await js('document.querySelector("#stdout")'),null);
    await js('args.value="inspect";args.dispatchEvent(new Event("input"))');
    await until('result.textContent.includes("Ready")');
    await js('document.getElementById("run").click()');
    await until(blocked?'result.textContent.includes("Command blocked")':'document.querySelector("#stdout")?.textContent.includes("bytewise")');
    if (blocked) assert.equal(await js('document.querySelector("#stdout")'),null);
  }
  await dom("Page.addScriptToEvaluateOnNewDocument",{source:'window.WebAssembly=undefined'});
  await navigate(file+"?nowasm");
  await until('document.querySelector("output")?.dataset.state==="error"');
  assert.equal(await js('document.querySelectorAll(".bar + pre code").length'),2);
  assert.equal(await js("document.documentElement.scrollWidth"),await js("document.documentElement.clientWidth"));
  assert.deepEqual(exceptions,[]);
  console.log("Browser checks passed");
} finally {
  await send("Browser.close");
}
