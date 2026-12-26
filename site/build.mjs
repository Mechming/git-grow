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
function page({ title, description, path, preview, content = "" }) {
  const values = {
    BASE: new URL(ADDRESS).pathname,
    TITLE: escape(title),
    DESCRIPTION: escape(description),
    ADDRESS: ADDRESS + path,
    PREVIEW: ADDRESS + preview,
    CONTENT: content,
  };
  return template.replace(/\{\{([A-Z]+)\}\}/g, (_, name) => values[name]);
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
  await writeFile(join(place, "index.html"), page({
    title: `${name}: ${number(lines)} lines of code over time`,
    description: `${facts} See how it grew by language, with every commit: ${languages}.`,
    path: `${name}/`,
    preview: `${name}/card.png`,
    content: `<article class="dashboard"><h1>${name}</h1><p>${facts} Languages: ${languages}. Calculated on ${date}.</p><img src="${name}/dark.svg" alt="Lines of code and commits of ${name} over time" width="960" height="936"></article>`,
  }));
  console.log(`${name}: ${commits} commits`);
  return { data, entry: { name, date, growth, languages: data.languages, lines, commits, since } };
}

/** Commits as [x, y, radius, language], x and y from 0 to 1000, the radius in tenths. */
function stars({ name, commits }) {
  const every = Math.ceil(commits.length / MOST_STARS);
  // By their number and not by their date, so that they cover the whole width.
  const dots = commits.filter((_, i) => i % every === 0).map(([time, added, removed, , , language], i, all) => [
    Math.round(i / all.length * 1000),
    Math.round(time % DAY / DAY * 1000),
    Math.round(Math.min(26, 1.5 + Math.sqrt(added + removed) * .4) * 10),
    language,
  ]);
  return { name, dots };
}

await mkdir(folder, { recursive: true });
const files = ["dashboard.css", "site.css", "dashboard.js", "engine.js", "site.js", "worker.js", "icon.svg", "preview.png", "install.sh"];
await Promise.all([buildEngine(), ...files.map(file => copyFile(here(file), join(folder, file)))]);

// Other READMEs show this picture, so its address must not change.
await copyFile(here("button.svg"), join(folder, "button.svg"));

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
  await writeFile(join(folder, "examples.json"), JSON.stringify({ repositories, stars: stars(behind.data) }));
  const addresses = ["", ...repositories.map(({ name }) => `${name}/`)];
  const entries = addresses.map(path => `<url><loc>${ADDRESS}${path}</loc><lastmod>${today.toISOString().slice(0, 10)}</lastmod></url>`);
  await writeFile(join(folder, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${entries.join("")}</urlset>\n`);
}

const start = page({
  title: "git-grow: watch the code of any Git repository grow",
  description: "Lines of code over time by language, every commit and where the code is now. For any public GitHub repository or a folder on your computer, counted in your browser. Free and open source.",
  path: "",
  preview: "preview.png",
});
await writeFile(join(folder, "index.html"), start);
// GitHub shows this page for all other addresses, such as owner/repository.
await writeFile(join(folder, "404.html"), start.replace('<link rel="canonical"', '<meta name="robots" content="noindex">\n<link rel="canonical"'));
