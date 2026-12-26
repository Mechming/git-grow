// Runs the Rust engine. Everything here also works outside of a browser.

/** Loads the module. `on` gets `progress(done, all)` and `show(json, done, all)`, where
    `json` are the bytes of the statistics so far. */
export async function load(source, on) {
  let memory;
  let crash;
  const text = (start, size) => new TextDecoder().decode(new Uint8Array(memory.buffer, start, size));
  const host = {
    progress: on.progress,
    show: (start, size, done, all) => on.show(new Uint8Array(memory.buffer, start, size).slice(), done, all),
    now: () => performance.now(),
    clock_offset: seconds => -60 * new Date(seconds * 1000).getTimezoneOffset(),
    crashed: (start, size) => { crash = text(start, size); },
  };
  const { instance } = await WebAssembly.instantiate(source, { host });
  const engine = instance.exports;
  memory = engine.memory;

  /** Copies bytes into the memory of the module, which then owns them. */
  function give(bytes) {
    const start = engine.reserve(bytes.length);
    new Uint8Array(memory.buffer, start, bytes.length).set(bytes);
    return [start, bytes.length];
  }
  /** Runs a step and returns its answer. */
  function step(name, ...values) {
    let worked;
    try {
      worked = engine[name](...values);
    } catch (error) {
      const memoryIsFull = /memory|allocat/i.test(crash ?? error.message);
      throw new Error(memoryIsFull ? "This repository needs more memory than a browser tab has." : `The engine stopped: ${crash ?? error.message}`);
    }
    const answer = new Uint8Array(memory.buffer, engine.answer_start(), engine.answer_size()).slice();
    if (!worked) throw new Error(new TextDecoder().decode(answer));
    return answer;
  }
  const bytes = value => new TextEncoder().encode(value);
  engine.reset();
  return {
    refsRequest: () => step("refs_request"),
    fetchRequest: (refs, depth) => step("fetch_request", ...give(refs), depth),
    receive: data => step("receive", ...give(data)),
    unpack: () => step("unpack"),
    addPack: (index, pack) => step("add_pack", ...give(index), ...give(pack)),
    addObject: (id, file) => {
      const data = new Uint8Array(40 + file.length);
      data.set(bytes(id));
      data.set(file, 40);
      step("add_object", ...give(data));
    },
    setBranch: (id, branch, ends = []) => step("set_branch", ...give(bytes([id, branch, ...ends].join("\n")))),
    /** A picture of what was read last, as SVG. */
    card: () => new TextDecoder().decode(step("card")),
    /** Returns the statistics as the bytes of their JSON. */
    read: (name, web) => step("read_history", ...give(bytes(`${name}\n${web}`))),
  };
}

/** Downloads a repository like Git does. `url` ends before `/git-upload-pack`. */
export async function download(engine, url, depth, on, signal) {
  const post = async body => {
    const answer = await fetch(`${url}/git-upload-pack`, {
      method: "POST",
      body,
      signal,
      headers: {
        "Content-Type": "application/x-git-upload-pack-request",
        "Git-Protocol": "version=2",
      },
    });
    if ([401, 403, 404].includes(answer.status)) throw new Error("There is no public repository with this name.");
    if (!answer.ok) throw new Error(`The server answered with error ${answer.status}.`);
    return answer;
  };
  const refs = new Uint8Array(await (await post(engine.refsRequest())).arrayBuffer());
  const answer = await post(engine.fetchRequest(refs, depth));
  const reader = answer.body.getReader();
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    engine.receive(value);
    size += value.length;
    on.downloaded(size);
  }
  on.unpacking();
  engine.unpack();
}

/** Reads the `.git` folder of a repository. `files(path)` returns the bytes of a
    file or null, `list(path)` returns the names in a folder. */
export async function readFolder(engine, { files, list }, on) {
  const text = async path => {
    const bytes = await files(path);
    return bytes && new TextDecoder().decode(bytes).trim();
  };
  const packed = new Map();
  for (const line of (await text("packed-refs") ?? "").split("\n")) {
    const [id, name] = line.split(" ");
    if (/^[0-9a-f]{40}$/.test(id) && name) packed.set(name, id);
  }
  // A reference can point to another one.
  const resolve = async (name, depth = 0) => {
    const value = await text(name) ?? packed.get(name);
    if (value?.startsWith("ref: ") && depth < 5) return resolve(value.slice(5), depth + 1);
    return value && { id: value, name };
  };
  const head = await resolve("HEAD");
  if (!await text("HEAD")) throw new Error("This is not the folder of a Git repository.");
  if (!head) throw new Error("This repository has no commits yet.");
  if (!/^[0-9a-f]{40}$/.test(head.id)) throw new Error("Only repositories with SHA-1 work in the browser.");
  const ends = (await text("shallow") ?? "").split("\n").filter(Boolean);
  engine.setBranch(head.id, head.name.replace("refs/heads/", ""), ends);

  const names = await list("objects/pack");
  const packs = names.filter(name => name.endsWith(".pack")).map(name => name.slice(0, -5));
  let size = 0;
  for (const name of packs) {
    if (!names.includes(`${name}.idx`)) continue;
    const pack = await files(`objects/pack/${name}.pack`);
    engine.addPack(await files(`objects/pack/${name}.idx`), pack);
    on.downloaded(size += pack.length);
  }
  for (const folder of await list("objects")) {
    if (!/^[0-9a-f]{2}$/.test(folder)) continue;
    for (const name of await list(`objects/${folder}`)) {
      if (!/^[0-9a-f]{38}$/.test(name)) continue;
      const file = await files(`objects/${folder}/${name}`);
      engine.addObject(folder + name, file);
      size += file.length;
    }
    on.downloaded(size);
  }
  const url = (await text("config") ?? "").match(/\[remote "origin"\][^[]*?\burl\s*=\s*(\S+)/)?.[1] ?? "";
  // Without the user name and password that an address can contain.
  const found = url.match(/(github\.com|gitlab\.com|codeberg\.org)[:/]+(?:\d+\/)?(.+?)(?:\.git)?\/*$/);
  return { web: found ? `https://${found[1]}/${found[2]}${found[1] === "gitlab.com" ? "/-/commit/" : "/commit/"}` : "", name: found?.[2] };
}
