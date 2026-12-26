// Calculates the examples of the website with the program for the terminal.
//
//     node gallery/build.mjs PROGRAM FOLDER

import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

const run = promisify(execFile);
const [program, folder] = process.argv.slice(2);
/** The one whose commits are behind the title of the start page. */
const STARS = "BurntSushi/ripgrep", MOST_STARS = 2500, POINTS = 80, DAY = 86400;
const names = (await readFile(new URL("repositories.txt", import.meta.url), "utf8")).split("\n").filter(Boolean);
const date = new Date().toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
await mkdir(folder, { recursive: true });
const work = await mkdtemp(join(tmpdir(), "gallery-"));

async function calculate(name) {
  const clone = join(work, name.replace("/", "-"));
  await run("git", ["clone", "--quiet", "--bare", "--single-branch", `https://github.com/${name}.git`, clone]);
  const { stdout } = await run(program, [clone, "--json", "--no-fetch"], { maxBuffer: 1 << 30 });
  await rm(clone, { recursive: true });
  const data = { ...JSON.parse(stdout), name };
  const file = `${name.replace("/", "-").toLowerCase()}.json`;
  await writeFile(join(folder, file), JSON.stringify(data));
  const first = data.growth[0][0], last = data.growth.at(-1)[0];
  let at = 0;
  const growth = Array.from({ length: POINTS }, (_, i) => {
    const time = first + (last - first) * i / (POINTS - 1);
    while (at + 1 < data.growth.length && data.growth[at + 1][0] <= time) at++;
    return data.growth[at].slice(1);
  });
  console.log(`${name}: ${data.commits.length} commits`);
  return {
    data,
    entry: {
      name, file, date, growth,
      languages: data.languages,
      lines: data.growth.at(-1).slice(1).reduce((a, b) => a + b),
      commits: data.commits.length,
      since: new Date(data.commits[0][0] * 1000).getUTCFullYear(),
    },
  };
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

const results = [];
try {
  // Two at a time, because each one uses all cores.
  for (let i = 0; i < names.length; i += 2) results.push(...await Promise.all(names.slice(i, i + 2).map(calculate)));
} finally {
  await rm(work, { recursive: true, force: true });
}
const repositories = results.map(result => result.entry);
const behind = results.find(result => result.entry.name === STARS) ?? results[0];
await writeFile(join(folder, "index.json"), JSON.stringify({ repositories, stars: stars(behind.data) }));
