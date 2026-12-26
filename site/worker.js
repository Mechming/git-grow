// Works beside the page, so that the page never stands still.

import { download, load, readFolder } from "./engine.js";

const waiting = new Map();
let questions = 0;
/** Only the page can read the folders that the user opened. */
const ask = (what, path) => new Promise(answer => {
  waiting.set(++questions, answer);
  postMessage({ ask: what, path, question: questions });
});

onmessage = async ({ data }) => {
  if (data.question) {
    waiting.get(data.question)(data.answer);
    waiting.delete(data.question);
    return;
  }
  // Messages in between would only slow down the work.
  let told = 0;
  const tell = (step, done, all, now = false) => {
    if (!now && performance.now() - told < 80) return;
    told = performance.now();
    postMessage({ step, done, all });
  };
  let step = "read";
  const on = {
    progress: (done, all) => tell(step, done, all),
    show: (json, done, all) => postMessage({ json, done, all }, [json.buffer]),
    downloaded: size => tell("download", size, 0),
    unpacking: () => { step = "unpack"; tell(step, 0, 0, true); },
  };
  try {
    tell("connect", 0, 0, true);
    const module = await fetch(new URL("engine.wasm", import.meta.url));
    const engine = await load(await module.arrayBuffer(), on);
    let { name, web = "" } = data;
    if (data.url) {
      await download(engine, data.url, data.depth, on);
    } else {
      const files = async path => {
        const file = await ask("file", path);
        return file && new Uint8Array(await file.arrayBuffer());
      };
      const found = await readFolder(engine, { files, list: path => ask("list", path) }, on);
      web = found.web;
    }
    step = "read";
    tell(step, 0, 0, true);
    const json = engine.read(name, web);
    postMessage({ json, card: engine.card(), finished: true }, [json.buffer]);
  } catch (error) {
    // Browsers say nothing useful when a connection fails.
    const offline = error instanceof TypeError && data.url;
    const message = "The connection failed. The proxy for GitHub may be busy: try again later, or clone the repository and drop its folder here.";
    postMessage({ failed: offline ? message : error.message });
  }
};
