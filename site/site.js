// The start page: finds the repository and gives it to the worker.

import { dashboard } from "./dashboard.js";
import { garden } from "./garden.js";
import { stars } from "./stars.js";

const $ = id => document.getElementById(id);
const PROXY = "https://cors.isomorphic-git.org/";
const HOSTS = ["github.com", "gitlab.com", "codeberg.org"];
/** Above this size in KB only a part of the history is loaded. */
const LARGE = 400_000, PART = 2000;

const TITLE = "git-grow: watch the code of any Git repository grow";

let worker = null, view = null;
/** The examples. Without them everything else still works. */
const examples = fetch("examples.json").then(answer => answer.json()).catch(() => null);

// ------------------------------------------------------------- addresses

/** Host and path of anything that people paste, or null. */
function parse(text) {
  text = text.trim().replace(/^(\w+:\/\/|git@)/, "").replace(/^[^@/]*@/, "").replace(":", "/").replace(/[?#].*$/, "");
  let [host, ...path] = text.split("/").filter(Boolean);
  host = host?.replace(/^www\./, "");
  if (!HOSTS.includes(host)) {
    // Otherwise it starts with a user of GitHub, whose names have no dots.
    if (!host || host.includes(".")) return null;
    [host, path] = ["github.com", [host, ...path]];
  }
  // Links into a repository work as well.
  if (host !== "gitlab.com") path = path.slice(0, 2);
  const end = path.indexOf("-");
  if (end > 0) path = path.slice(0, end);
  path = path.map(part => part.replace(/\.git$/, ""));
  return path.length >= 2 && path.every(part => /^[\w.-]+$/.test(part) && !/^\.+$/.test(part)) ? { host, path: path.join("/") } : null;
}
/** The name of a person on GitHub, or null. */
function person(text) {
  const name = text.trim().replace(/^https?:\/\//, "").replace(/^(www\.)?github\.com\//, "").replace(/[/?#].*$/, "").replace(/^@/, "");
  return /^[a-z\d](-?[a-z\d]){0,38}$/i.test(name) ? name : null;
}
const short = ({ host, path }) => (host === "github.com" ? "" : `${host}/`) + path;
/** The address of a repository on this website. */
const address = place => new URL(short(place), document.baseURI).href;
/**
 * The address to give to others. GitHub shows the page for the other one as well,
 * but says 404, so chats have no preview and checks for dead links complain.
 */
const linkTo = place => new URL(`#${short(place)}`, document.baseURI).href;

// ----------------------------------------------------------------- views

function stop() {
  worker?.terminate();
  view?.close();
  [worker, view] = [null, null];
}
function home(problem = "") {
  stop();
  $("home").hidden = false;
  showStars();
  $("result").hidden = true;
  $("problem").textContent = problem;
  document.title = TITLE;
}
function status(text, part) {
  $("status").querySelector("p").textContent = text;
  const bar = $("status").querySelector("progress");
  if (part == null) bar.removeAttribute("value");
  else bar.value = part;
}
function waitFor(name) {
  stop();
  $("home").hidden = true;
  $("result").hidden = false;
  $("status").hidden = false;
  $("status").classList.remove("small");
  $("status").querySelector("h1").textContent = name;
  $("note").replaceChildren();
  $("share").replaceChildren();
  document.title = `${name} | git-grow`;
  status("Connecting");
  scrollTo(0, 0);
}
function show(data, finished) {
  if (view) view.show(data, { animate: false });
  else view = dashboard($("statistics"), data, { animate: finished });
  $("status").classList.add("small");
  $("status").hidden = finished;
}

const million = size => `${(size / 1e6).toFixed(1)} MB`;
const number = n => n.toLocaleString("en-US");
const STEPS = {
  connect: () => ["Connecting"],
  download: size => [`Downloading, ${million(size)} so far`],
  unpack: (done, all) => [`Unpacking ${number(all)} objects`, all && done / all],
  read: (done, all) => [all ? `Reading ${number(all)} commits` : "Counting lines", all ? done / all : null],
};

/** Starts the engine. `folder` answers its questions about files. */
function work(job, folder) {
  worker = new Worker(new URL("worker.js", import.meta.url), { type: "module" });
  const current = worker;
  worker.onmessage = async ({ data }) => {
    if (current !== worker) return;
    if (data.ask) {
      const answer = await (data.ask === "file" ? folder.file(data.path) : folder.list(data.path)).catch(() => data.ask === "file" ? null : []);
      current.postMessage({ question: data.question, answer });
    } else if (data.step) {
      status(...STEPS[data.step](data.done, data.all));
    } else if (data.json) {
      const statistics = JSON.parse(new TextDecoder().decode(data.json));
      show(statistics, Boolean(data.finished));
      if (data.finished) {
        stopWorker();
        share(statistics.name, job.link, async () => data.card);
      }
    } else if (data.failed) {
      fail(data.failed);
    }
  };
  worker.onerror = () => fail("The engine did not start. This page needs a current browser.");
  worker.postMessage(job);
}
function stopWorker() {
  worker?.terminate();
  worker = null;
}
function fail(message) {
  opened++;
  history.replaceState(null, "", document.baseURI);
  home(message);
}

/** The menu to share the statistics. A folder of the user has no link. */
function share(name, link, card, readme = `[![Watch it grow](${new URL("button.svg", document.baseURI).href})](${link})`) {
  const button = (text, act) => {
    const button = Object.assign(document.createElement("button"), { type: "button", textContent: text });
    button.addEventListener("click", async () => {
      button.disabled = true;
      try { button.textContent = await act(); } catch { button.textContent = "That did not work"; }
      setTimeout(() => { button.textContent = text; button.disabled = false; }, 1800);
    });
    return button;
  };
  const buttons = card ? [button("Save picture", async () => {
    const save = document.createElement("a");
    save.href = URL.createObjectURL(await picture(await card()));
    save.download = `${name.replaceAll("/", "-")}.png`;
    save.click();
    setTimeout(() => URL.revokeObjectURL(save.href), 10_000);
    return "Saved";
  })] : [];
  const copy = (label, text) => button(label, async () => { await navigator.clipboard.writeText(text); return "Copied"; });
  // The button in a README always opens the current history.
  if (link) buttons.unshift(copy("Copy link", link), copy("Copy for README", readme));
  $("share").replaceChildren(...buttons);
}

/** An SVG as PNG, which every website accepts. */
async function picture(svg) {
  const image = new Image(1200, 630);
  image.src = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  await image.decode();
  const canvas = Object.assign(document.createElement("canvas"), { width: 1200, height: 630 });
  const context = canvas.getContext("2d");
  // Without this the round corners would be black in some programs.
  context.fillStyle = "#0e0f12";
  context.fillRect(0, 0, 1200, 630);
  context.drawImage(image, 0, 0);
  URL.revokeObjectURL(image.src);
  return new Promise(done => canvas.toBlob(done, "image/png"));
}

// ---------------------------------------------------------- repositories

/** Counts what is opened, because answers can come after the next one. */
let opened = 0;

async function openRemote(place, fresh = false) {
  const { host, path } = place, turn = ++opened, over = () => turn !== opened;
  waitFor(path);
  const known = host === "github.com" && !fresh ? (await examples)?.repositories : null;
  if (over()) return;
  const ready = known?.find(entry => entry.name.toLowerCase() === path.toLowerCase());
  if (ready) {
    try {
      const data = await (await fetch(`${ready.name}/data.json`)).json();
      if (over()) return;
      show(data, true);
      share(ready.name, address({ host, path: ready.name }), async () => (await fetch(`${ready.name}/card.svg`)).text());
      const again = Object.assign(document.createElement("button"), { type: "button", textContent: "Read it again now" });
      again.addEventListener("click", () => openRemote(place, true));
      $("note").replaceChildren(`Calculated on ${ready.date}. `, again);
      return;
    } catch { /* The live way still works. */ }
  }
  let depth = 0, name = path;
  if (host === "github.com") {
    // Only to be helpful: without an answer the download starts anyway.
    try {
      const answer = await fetch(`https://api.github.com/repos/${path}`);
      if (over()) return;
      if (answer.status === 404) return fail(`There is no public repository ${path} on GitHub.`);
      const about = await answer.json();
      name = about.full_name ?? path;
      if (about.size > LARGE) {
        depth = PART;
        $("note").textContent = `This repository is very large, so only its newest ${number(PART)} steps are read. Older code counts as added at the start.`;
      }
    } catch { /* See above. */ }
    if (over()) return;
  }
  const web = `https://${host}/${name}${host === "gitlab.com" ? "/-" : ""}/commit/`;
  work({ url: `${PROXY}${host}/${name}.git`, name, web, depth, link: linkTo({ host, path: name }) });
}

// -------------------------------------------------------------- gardens

/** The workflow of a person writes these files into their profile. */
const gardenFiles = login => `https://raw.githubusercontent.com/${login}/${login}/garden/`;
const gardenLink = login => new URL(`#${login}`, document.baseURI).href;

/** Somebody else wrote this file, so nothing in it is taken for granted. */
function checkGarden(data, login) {
  const fits = (value, most = 1e12) => Number.isFinite(value) && Math.abs(value) <= most;
  const short = (text, most = 40) => typeof text === "string" && text.length <= most;
  const { flowers, languages, times } = data;
  const good = data.name.toLowerCase() === login.toLowerCase() && short(data.period) && short(data.since)
    && [data.per, data.commits, data.added, data.removed].every(value => fits(value))
    && [data.width, data.height, data.ground].every(value => fits(value, 5000) && value > 0)
    && languages.length <= 6 && languages.every(name => short(name))
    && times.length <= 60 && times.every(([x, text]) => fits(x, 5000) && short(text))
    && flowers.length > 0 && flowers.length <= 100 && flowers.every(flower => short(flower.label)
      && [flower.commits, flower.added, flower.removed].every(value => fits(value))
      && [flower.root, flower.x, flower.y, flower.radius].every(value => fits(value, 5000))
      && flower.radius > 0 && fits(flower.time, 1)
      && flower.parts.length <= 6 && flower.parts.every(([commits, lines]) => fits(commits) && fits(lines))
      && flower.dots.length <= 6 && flower.dots.every(many => Number.isInteger(many) && many >= 0 && many <= 2000))
    && flowers.reduce((all, flower) => all + flower.dots.reduce((a, b) => a + b, 0), 0) <= 3000;
  return good ? data : null;
}

async function openGarden(login) {
  const turn = ++opened;
  waitFor(login);
  status("Looking for the garden");
  let data = null, missing = false;
  try {
    const answer = await fetch(`${gardenFiles(login)}garden.json`);
    missing = answer.status === 404;
    if (answer.ok) data = checkGarden(await answer.json(), login);
  } catch { /* The message below says it. */ }
  if (turn !== opened) return;
  if (!data) {
    return fail(missing
      ? `${login} has no garden yet. Is it you? Choose "Your profile" in the form below.`
      : `The garden of ${login} could not be loaded.`);
  }
  $("status").hidden = true;
  view = garden($("statistics"), data);
  share(data.name, gardenLink(data.name), null, gardenPicture(data.name));
}

/** Files of a folder that was dropped, chosen or listed by the browser. */
const promise = run => new Promise((resolve, reject) => run(resolve, reject));
const dropped = root => ({
  file: async path => promise((yes, no) => root.getFile(path, {}, entry => entry.file(yes, no), no)),
  list: async path => {
    const folder = await promise((yes, no) => root.getDirectory(path, {}, yes, no));
    const reader = folder.createReader(), names = [];
    // It gives them in portions.
    for (;;) {
      const entries = await promise((yes, no) => reader.readEntries(yes, no));
      if (!entries.length) return names;
      names.push(...entries.map(entry => entry.name));
    }
  },
});
const chosen = root => {
  const folder = async parts => {
    let at = root;
    for (const part of parts) at = await at.getDirectoryHandle(part);
    return at;
  };
  return {
    file: async path => {
      const parts = path.split("/"), name = parts.pop();
      return (await (await folder(parts)).getFileHandle(name)).getFile();
    },
    list: async path => {
      const names = [];
      for await (const name of (await folder(path.split("/"))).keys()) names.push(name);
      return names;
    },
  };
};
const listed = (files, prefix) => {
  const all = new Map(files.map(file => [file.webkitRelativePath, file]));
  return {
    file: async path => all.get(prefix + path) ?? null,
    list: async path => {
      const start = `${prefix}${path}/`, names = new Set();
      for (const name of all.keys()) if (name.startsWith(start)) names.add(name.slice(start.length).split("/")[0]);
      return [...names];
    },
  };
};

function openFolder(name, folder) {
  opened++;
  history.pushState(null, "", document.baseURI);
  waitFor(name);
  work({ name }, folder);
}
const NO_REPOSITORY = "This folder has no .git folder. Choose the main folder of a repository.";

async function openDropped(entry) {
  if (!entry?.isDirectory) return home("Drop a folder, not a file.");
  const inner = await promise(yes => entry.getDirectory(".git", {}, yes, () => yes(null)));
  if (inner) return openFolder(entry.name, dropped(inner));
  const bare = await promise(yes => entry.getFile("HEAD", {}, yes, () => yes(null)));
  if (bare) return openFolder(entry.name, dropped(entry));
  home(NO_REPOSITORY);
}

$("choose").addEventListener("click", async () => {
  if (!window.showDirectoryPicker) return $("files").click();
  let root;
  try { root = await showDirectoryPicker(); } catch { return; }
  try {
    const inner = root.name === ".git" ? root : await root.getDirectoryHandle(".git");
    openFolder(root.name, chosen(inner));
  } catch { home(NO_REPOSITORY); }
});
$("files").addEventListener("change", event => {
  const files = [...event.target.files];
  const head = files.find(file => /^[^/]+\/(\.git\/)?HEAD$/.test(file.webkitRelativePath));
  if (!head) return home(NO_REPOSITORY);
  openFolder(head.webkitRelativePath.split("/")[0], listed(files, head.webkitRelativePath.slice(0, -4)));
  event.target.value = "";
});

let inside = 0;
addEventListener("dragenter", event => { event.preventDefault(); inside++; document.body.classList.add("dragging"); });
addEventListener("dragleave", () => { if (--inside <= 0) document.body.classList.remove("dragging"); });
addEventListener("dragover", event => event.preventDefault());
addEventListener("drop", event => {
  event.preventDefault();
  inside = 0;
  document.body.classList.remove("dragging");
  const item = event.dataTransfer.items[0];
  if (item?.kind === "file") openDropped(item.webkitGetAsEntry());
});

// ------------------------------------------------------- other people's use

/** The workflow for a repository. The README shows the same files. */
const WORKFLOWS = {
  pages: branch => `name: git-grow

on:
  push:
    branches: [${branch}]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

jobs:
  statistics:
    uses: Mechming/git-grow/.github/workflows/publish-pages.yml@v1
`,
  // Once a month as well, because GitHub deletes the interactive page after 90 days.
  private: branch => `name: git-grow

on:
  push:
    branches: [${branch}]
  schedule:
    - cron: "23 4 1 * *"
  workflow_dispatch:

permissions:
  contents: write

jobs:
  statistics:
    uses: Mechming/git-grow/.github/workflows/publish-private.yml@v1
`,
  garden: branch => `name: git-grow

on:
  schedule:
    - cron: "23 4 * * *"
  push:
    branches: [${branch}]
    paths: [.github/workflows/git-grow.yml]
  workflow_dispatch:

permissions:
  contents: write

jobs:
  garden:
    uses: Mechming/git-grow/.github/workflows/publish-garden.yml@v1
    secrets:
      token: \${{ secrets.GARDEN_TOKEN }}
`,
};

/** What shows the pictures of the workflow in a README. */
const PICTURES = {
  pages: place => {
    const [owner, name] = place.split("/"), host = `${owner}.github.io`;
    const page = `https://${host}/${name.toLowerCase() === host.toLowerCase() ? "" : `${name}/`}`;
    return [page, page];
  },
  private: () => ["../../tree/git-grow", "../../raw/git-grow/"],
};
const pictures = ([link, folder]) => `<!-- A banner that plays the history -->
<a href="${link}"><img src="${folder}banner.svg" alt="Lines of code over time" width="100%"></a>

<!-- A small badge -->
<a href="${link}"><img src="${folder}badge.svg" alt="Lines of code"></a>
`;

const gardenPicture = login => `<a href="${gardenLink(login)}">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="${gardenFiles(login)}garden-dark.svg">
    <img src="${gardenFiles(login)}garden-light.svg" alt="All of my commits as a garden" width="840">
  </picture>
</a>
`;
/** Only reading, and only what the person chooses there. */
const TOKEN = `https://github.com/settings/personal-access-tokens/new?${new URLSearchParams({ name: "git-grow", description: "Shows my commits as a garden", contents: "read" })}`;

const setup = $("setup");
function setupPlace() {
  if (setup.kind.value === "garden") {
    const login = person(setup.repository.value);
    return login && `${login}/${login}`;
  }
  const place = parse(setup.repository.value);
  return place?.host === "github.com" ? place.path : null;
}
function showSetup() {
  const branch = setup.branch.value.trim() || "main", place = setupPlace(), kind = setup.kind.value;
  $("setup-name").textContent = kind === "garden" ? "Your name on GitHub" : "Repository";
  setup.repository.placeholder = kind === "garden" ? "octocat" : "owner/repository";
  $("setup-file").textContent = WORKFLOWS[setup.kind.value](branch);
  $("setup-readme").textContent = kind === "garden" ? gardenPicture(place?.split("/")[0] ?? "YOUR-NAME") : pictures(PICTURES[kind](place ?? "OWNER/REPOSITORY"));
  const link = (text, path) => place
    ? Object.assign(document.createElement("a"), { textContent: text, href: `https://github.com/${place}${path}`, target: "_blank", rel: "noreferrer" })
    : text;
  const outside = (text, href) => Object.assign(document.createElement("a"), { textContent: text, href, target: "_blank", rel: "noreferrer" });
  const steps = kind === "garden"
    ? [["GitHub shows the README of a public repository with your own name on your profile. ", place ? outside("Create it", `https://github.com/new?${new URLSearchParams({ name: place.split("/")[0], visibility: "public" })}`) : "Create it", " with a README if you have none."],
      ["For your private repositories, ", outside("make a token", TOKEN), " that may read the contents of all repositories, and save it as the ", link("secret", "/settings/secrets/actions/new"), " GARDEN_TOKEN. Without it only public ones count."],
      ["Add the file with the button above and commit it. After a few minutes there is a branch ", link("garden", "/tree/garden"), "."],
      ["Put the lines below into your README. A click on the picture opens a page where every flower tells what is in it."]]
    : kind === "pages"
    ? [["Open the ", link("Pages settings", "/settings/pages"), " of the repository and choose GitHub Actions as the source."],
      ["Add the file with the button above and commit it."],
      ["After about a minute the page is online."]]
    : [["Add the file with the button above and commit it."],
      ["After about a minute there is a branch ", link("git-grow", "/tree/git-grow"), " with the charts and a link to the interactive page."]];
  $("setup-steps").replaceChildren(...steps.map(parts => {
    const item = document.createElement("li");
    item.append(...parts);
    return item;
  }));
}
setup.addEventListener("input", () => { $("setup-problem").textContent = ""; showSetup(); });
setup.addEventListener("submit", event => {
  event.preventDefault();
  const place = setupPlace(), branch = setup.branch.value.trim() || "main";
  if (!place && setup.kind.value === "garden") $("setup-problem").textContent = "Enter your name on GitHub, such as octocat.";
  else if (!place) $("setup-problem").textContent = "Enter your repository on GitHub, such as octocat/hello-world.";
  else if (!/^[\w./-]+$/.test(branch)) $("setup-problem").textContent = "This is not the name of a branch.";
  else {
    const file = new URLSearchParams({ filename: ".github/workflows/git-grow.yml", value: WORKFLOWS[setup.kind.value](branch) });
    open(`https://github.com/${place}/new/${branch}?${file}`, "_blank", "noreferrer");
  }
});
showSetup();

// ------------------------------------------------------------ start page

$("open").addEventListener("submit", event => {
  event.preventDefault();
  const place = parse($("address").value), login = person($("address").value);
  if (!place && login) {
    history.pushState(null, "", gardenLink(login));
    openGarden(login);
    return;
  }
  if (!place) {
    $("problem").textContent = "Enter a public repository such as github.com/BurntSushi/ripgrep. GitHub, GitLab and Codeberg work.";
    return;
  }
  history.pushState(null, "", address(place));
  openRemote(place);
});

/** The examples above the form come later and push it down, so this goes there twice. */
async function showForm() {
  setup.scrollIntoView();
  const place = scrollY;
  await examples;
  // Not when somebody has scrolled in the meantime.
  const still = scrollY === place;
  await new Promise(requestAnimationFrame);
  if (still) setup.scrollIntoView();
}

function route() {
  const base = new URL(document.baseURI).pathname;
  // Older links have the repository after a #.
  const text = decodeURIComponent(location.hash.slice(1));
  if (text === "setup") {
    home();
    return void showForm();
  }
  const path = text || decodeURIComponent(location.pathname).slice(base.length).replace(/^index\.html$/, "");
  if (!path) return home();
  const place = parse(path);
  if (place) openRemote(place);
  else if (person(path)) openGarden(person(path));
  else fail("This address is not a repository.");
}

function card(entry) {
  const link = Object.assign(document.createElement("a"), { className: "card", href: `${entry.name}/` });
  const words = document.createElement("div");
  const [owner, name] = entry.name.split("/");
  const line = (tag, text) => words.append(Object.assign(document.createElement(tag), { textContent: text }));
  line("span", owner);
  line("b", name);
  line("span", `${number(entry.lines)} lines, ${number(entry.commits)} commits since ${entry.since}`);
  const chart = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  chart.setAttribute("viewBox", "0 0 100 100");
  chart.setAttribute("preserveAspectRatio", "none");
  chart.setAttribute("aria-hidden", "true");
  const total = sizes => sizes.reduce((a, b) => a + b, 0), top = Math.max(...entry.growth.map(total)) * 1.08;
  const edge = n => entry.growth.map((sizes, i) => `${i / (entry.growth.length - 1) * 100} ${100 - total(sizes.slice(0, n)) / top * 100}`);
  entry.languages.forEach((language, i) => {
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", `M${[...edge(i + 1), ...edge(i).reverse()].join("L")}Z`);
    path.setAttribute("fill", language === "Other" ? "var(--other)" : `var(--c${i})`);
    chart.append(path);
  });
  link.append(words, chart);
  return link;
}

/** Loads the commits behind the title, but only when the start page is needed. */
let behind = null;
async function showStars() {
  behind ??= fetch("stars.json").then(answer => answer.json()).catch(() => null);
  const found = await behind;
  if (!found || $("source").textContent) return;
  const link = Object.assign(document.createElement("a"), { textContent: found.name, href: `${found.name}/` });
  $("source").append("Every dot is one commit to ", link, ". The larger it is, the more lines it changed.");
  stars(document.querySelector(".hero"), found);
}

$("short").textContent = new URL(document.baseURI).host + new URL(document.baseURI).pathname.replace(/\/$/, "");
$("installer").textContent = new URL("install.sh", document.baseURI).href;
addEventListener("popstate", route);
route();
const found = await examples;
if (found) {
  $("cards").append(...found.repositories.map(card));
} else {
  document.querySelector(".gallery").hidden = true;
}
