// The worker gets no access to the document. Terminating the previous worker
// also discards its linear memory and any unfinished conversions.
function singleJob(source, receive, failed) {
  const url = URL.createObjectURL(new Blob([source], {type: "text/javascript"}));
  let current, timer;
  function cancel() {
    clearTimeout(timer);
    current?.terminate();
    current = null;
  }
  function start(data, delay) {
    cancel();
    timer = setTimeout(() => {
      try {
        const worker = current = new Worker(url);
        const finish = callback => {
          if (worker !== current) return;
          cancel();
          callback();
        };
        worker.onmessage = event => finish(() => receive(event.data));
        worker.onerror = () => finish(() => failed("Worker unavailable"));
        timer = setTimeout(() => finish(() => failed("Time limit reached")), 5000);
        worker.postMessage(data);
      } catch {
        cancel();
        failed("Cannot start worker");
      }
    }, delay);
  }
  return {start, cancel};
}

function bindCopy(button, editor) {
  let timer;
  button.onclick = async () => {
    try {
      await navigator.clipboard.writeText(editor.value);
      button.textContent = "Copied";
    } catch {
      editor.focus();
      editor.select();
      button.textContent = "Selected";
    }
    clearTimeout(timer);
    timer = setTimeout(() => button.textContent = "Copy", 1600);
  };
}
