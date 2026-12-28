// Builds the website:
//
//     node site/build.mjs FOLDER [PROGRAM [EXAMPLES]]
//
// With the program for the terminal it also calculates the examples, all from
// examples.txt or only a number of them. The environment variable ADDRESS is
// the address of the website and CHROME the browser that makes the previews.

import { execFile } from "node:child_process";
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const [, , target = "dist", program, limit] = process.argv, folder = resolve(target);
const ADDRESS = process.env.ADDRESS ?? "https://mechming.github.io/git-grow/";
const CHROME = process.env.CHROME ?? "google-chrome";
const here = path => fileURLToPath(new URL(path, import.meta.url));
/** The one whose commits are behind the title of the start page. */
const STARS = "BurntSushi/ripgrep", MOST_STARS = 2500, POINTS = 80, DAY = 86400;

const number = n => n.toLocaleString("en-US");
const escape = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;");
const today = new Date();
const date = today.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
const template = await readFile(here("index.html"), "utf8");

/** The page with other words for search engines and previews. */
function page({ title, description, path, preview, cards, content = "" }) {
  const values = {
    BASE: new URL(ADDRESS).pathname,
    TITLE: escape(title),
    DESCRIPTION: escape(description),
    ADDRESS: ADDRESS + path,
    PREVIEW: ADDRESS + preview,
    CARDS: cards,
    CONTENT: content,
    // Without scripts a search engine sees the example and not the start page.
    START: content && " hidden",
    RESULT: content ? "" : " hidden",
  };
  return template.replace(/\{\{([A-Z]+)\}\}/g, (_, name) => values[name]);
}

/** The link to an example. The website draws the chart into it. */
function card({ name, lines, commits, since }) {
  const [owner, repository] = name.split("/");
  return `<a class="card" href="${name}/"><div><span>${owner}</span><b>${repository}</b><span>${number(lines)} lines, ${number(commits)} commits since ${since}</span></div><svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"></svg></a>`;
}

async function buildEngine() {
  const output = process.env.CARGO_TARGET_DIR ?? here("../target");
  await run("cargo", ["build", "--locked", "--release", "--package", "git-grow-web", "--target", "wasm32-unknown-unknown"], { cwd: here(".."), maxBuffer: 1 << 26 });
  await copyFile(join(output, "wasm32-unknown-unknown/release/git_grow_web.wasm"), join(folder, "engine.wasm"));
}

async function takePicture(from, to) {
  const profile = await mkdtemp(join(tmpdir(), "chrome-"));
  await run(CHROME, ["--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", `--user-data-dir=${profile}`, "--window-size=1200,630", "--virtual-time-budget=1000", `--screenshot=${to}`, `file://${from}`]);
  await rm(profile, { recursive: true, force: true });
}

async function calculate(name, work) {
  const clone = join(work, name.replace("/", "-"));
  await run("git", ["clone", "--quiet", "--bare", "--single-branch", `https://github.com/${name}.git`, clone]);
  const place = join(folder, name);
  await mkdir(place, { recursive: true });
  const { stdout } = await run(program, [clone, "--json", "--no-fetch", "--svg", place], { maxBuffer: 1 << 30 });
  await rm(clone, { recursive: true });
  const data = { ...JSON.parse(stdout), name };
  if (!data.exact) throw new Error("The changes do not add up to the files.");
  await writeFile(join(place, "data.json"), JSON.stringify(data));
  await takePicture(join(place, "card.svg"), join(place, "card.png"));

  const first = data.growth[0][0], last = data.growth.at(-1)[0], sizes = data.growth.at(-1).slice(1);
  let at = 0;
  const growth = Array.from({ length: POINTS }, (_, i) => {
    const time = first + (last - first) * i / (POINTS - 1);
    while (at + 1 < data.growth.length && data.growth[at + 1][0] <= time) at++;
    return data.growth[at].slice(1);
  });
  const lines = sizes.reduce((a, b) => a + b), commits = data.commits.length;
  const since = new Date(data.commits[0][0] * 1000).getUTCFullYear();
  const parts = data.languages.map((language, i) => [language, sizes[i] / lines * 100]).filter(([, part]) => part >= .5);
  const languages = parts.map(([language, part]) => `${language} ${part.toFixed(1)}%`).join(", ");
  const facts = `${name} has ${number(lines)} lines of code and ${number(commits)} commits since ${since}.`;
  const words = {
    title: `${name}: ${number(lines)} lines of code over time`,
    description: `${facts} See how it grew by language, with every commit: ${languages}.`,
    path: `${name}/`,
    preview: `${name}/card.png`,
    content: `<article class="dashboard"><h1>${name}</h1><p>${facts} Languages: ${languages}. Calculated on ${date}.</p><picture><source media="(prefers-color-scheme: dark)" srcset="${name}/dark.svg"><img src="${name}/light.svg" alt="Lines of code and commits of ${name} over time" width="960" height="936"></picture></article>`,
  };
  console.log(`${name}: ${commits} commits`);
  return { data, words, entry: { name, date, growth, languages: data.languages, lines, commits, since } };
}

/** The commits behind the title, not all of them when there are very many. */
function stars({ name, web, languages, commits }) {
  const every = Math.ceil(commits.length / MOST_STARS);
  return { name, web, languages, commits: commits.filter((_, i) => i % every === 0) };
}

await mkdir(folder, { recursive: true });
const files = ["dashboard.css", "site.css", "dashboard.js", "engine.js", "site.js", "stars.js", "worker.js", "icon.svg", "preview.png", "install.sh", "indexnow.txt"];
await Promise.all([buildEngine(), ...files.map(file => copyFile(here(file), join(folder, file)))]);

// Other READMEs show this picture, so its address must not change.
await copyFile(here("button.svg"), join(folder, "button.svg"));

let cards = "";
const names = (await readFile(here("examples.txt"), "utf8")).split("\n").filter(Boolean).slice(0, limit);
if (program) {
  const work = await mkdtemp(join(tmpdir(), "examples-")), results = [];
  const waiting = [...names];
  const next = async () => {
    for (let name; (name = waiting.shift());) {
      try {
        results.push(await calculate(name, work));
      } catch (error) {
        // One that cannot be loaded must not stop the others.
        console.log(`::warning::${name} is missing: ${error.message.split("\n")[0]}`);
      }
    }
  };
  try {
    await Promise.all([next(), next(), next()]);
  } finally {
    await rm(work, { recursive: true, force: true });
  }
  if (results.length < names.length / 2) throw new Error("Most examples are missing.");
  results.sort((a, b) => names.indexOf(a.entry.name) - names.indexOf(b.entry.name));
  const behind = results.find(({ entry }) => entry.name === STARS) ?? results[0];
  const repositories = results.map(({ entry }) => entry);
  await writeFile(join(folder, "examples.json"), JSON.stringify({ repositories }));
  await writeFile(join(folder, "stars.json"), JSON.stringify(stars(behind.data)));
  cards = repositories.map(card).join("");
  await Promise.all(results.map(({ words }) => writeFile(join(folder, words.path, "index.html"), page({ ...words, cards }))));
  const addresses = ["", ...repositories.map(({ name }) => `${name}/`)];
  const entries = addresses.map(path => `<url><loc>${ADDRESS}${path}</loc><lastmod>${today.toISOString().slice(0, 10)}</lastmod></url>`);
  await writeFile(join(folder, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${entries.join("")}</urlset>\n`);
}

const start = page({
  title: "git-grow: lines of code over time for any Git repository",
  description: "See how the code of any GitHub repository or folder grew: lines by language over time and every commit. In your browser, terminal, README and GitHub profile. Free and open source.",
  path: "",
  preview: "preview.png",
  cards,
});
await writeFile(join(folder, "index.html"), start);
// GitHub shows this page for all other addresses, such as owner/repository.
await writeFile(join(folder, "404.html"), start.replace('<link rel="canonical"', '<meta name="robots" content="noindex">\n<link rel="canonical"'));
