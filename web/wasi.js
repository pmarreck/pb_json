// The command's complete WASI Preview 1 import set. A fresh instance has
// exactly one read-only preopen (.) and no host filesystem or shell.
function runCommand(module, args, stdin) {
  const encode = value => new TextEncoder().encode(value);
  const decode = bytes => new TextDecoder("utf-8", {fatal:true, ignoreBOM:true}).decode(bytes);
  const argv = ["pb-json", ...args].map(s => encode(s + "\0"));
  // Both stdin and any relative filename read the same editor snapshot.
  // Keep separate file positions so opening an alias starts at byte zero.
  const data = encode(stdin);
  const input = new Map([[0, {data, pos:0}]]);
  const output = [null, [], []];
  const exit = {};
  let status = 0, written = 0, api, file = null;
  const memory = () => new Uint8Array(api.memory.buffer);
  const u32 = ptr => new DataView(api.memory.buffer).getUint32(ptr, true);
  const put = (ptr, n) => new DataView(api.memory.buffer).setUint32(ptr, n, true);
  function transfer(iovec, count, size, copy) {
    let total = 0;
    for (let i = 0; i < count; i++, iovec += 8) {
      const n = u32(iovec + 4);
      const done = copy(u32(iovec), n);
      total += done;
      if (done < n) break;
    }
    put(size, total);
    return 0;
  }
  const wasi = {
    // The embedded Lua runtime seeds its string table from time(NULL).
    clock_time_get(clock, precision, result) {
      if (clock !== 0) return 28;
      new DataView(api.memory.buffer).setBigUint64(result, BigInt(Date.now()) * 1000000n, true);
      return 0;
    },
    args_sizes_get(argc, length) {
      put(argc, argv.length);
      put(length, argv.reduce((sum, arg) => sum + arg.length, 0));
      return 0;
    },
    args_get(ptr, start) {
      for (const arg of argv) {
        put(ptr, start);
        memory().set(arg, start);
        ptr += 4;
        start += arg.length;
      }
      return 0;
    },
    fd_prestat_get(fd, ptr) {
      if (fd !== 3) return 8;
      put(ptr, 0);
      put(ptr + 4, 1);
      return 0;
    },
    fd_prestat_dir_name(fd, ptr) {
      if (fd !== 3) return 8;
      memory()[ptr] = 46;
      return 0;
    },
    path_open(fd, flags, ptr, len, oflags, rights, inherit, fdflags, result) {
      if (fd !== 3 || oflags !== 0) return 76;
      const name = decode(memory().subarray(ptr, ptr + len)).replace(/^\.\//, "");
      if (!name || name.startsWith("/") || name.split("/").some(p => !p || p === ".." || p === ".")) return 44;
      file = name;
      input.set(4, {data, pos:0});
      put(result, 4);
      return 0;
    },
    fd_fdstat_get(fd, ptr) {
      if (fd > 3 && !input.has(fd)) return 8;
      memory().fill(0, ptr, ptr + 24);
      memory()[ptr] = fd === 3 ? 3 : fd === 4 ? 4 : 2;
      put(ptr + 8, fd === 3 ? 8192 : output[fd] ? 64 : 2);
      if (fd === 3) put(ptr + 16, 2);
      return 0;
    },
    fd_fdstat_set_flags: () => 0,
    fd_close(fd) { input.delete(fd); return 0; },
    fd_seek: () => 70,
    fd_read(fd, vec, count, size) {
      const file = input.get(fd);
      if (!file) return 8;
      return transfer(vec, count, size, (ptr, n) => {
        const chunk = file.data.subarray(file.pos, file.pos + n);
        memory().set(chunk, ptr);
        file.pos += chunk.length;
        return chunk.length;
      });
    },
    fd_write(fd, vec, count, size) {
      if (!output[fd]) return 8;
      return transfer(vec, count, size, (ptr, n) => {
        written += n;
        if (written > 262144) throw Error("Output exceeds 256 KiB. Run the command locally.");
        output[fd].push(memory().slice(ptr, ptr + n));
        return n;
      });
    },
    proc_exit(code) { status = code; throw exit; }
  };
  api = new WebAssembly.Instance(module, {wasi_snapshot_preview1:wasi}).exports;
  try { api._start(); } catch (err) { if (err !== exit) throw err; }
  function join(chunks) {
    const bytes = new Uint8Array(chunks.reduce((n, chunk) => n + chunk.length, 0));
    let pos = 0;
    for (const chunk of chunks) { bytes.set(chunk, pos); pos += chunk.length; }
    return bytes;
  }
  const stdout = join(output[1]);
  const binary = status === 0 && api.pb_json_binary_output() === 1;
  return {status, stderr:decode(join(output[2])), binary, file,
          stdout:binary ? Array.from(stdout, b => b.toString(16).padStart(2, "0")).join(" ") : decode(stdout)};
}
