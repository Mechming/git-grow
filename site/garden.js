// The garden of a person: every dot is a commit, every flower a part of a year.
// Used by the website and by the page that the program in the terminal writes,
// so it needs no other file. It draws what core/src/garden.rs has arranged.

const TURN = Math.PI * (3 - Math.sqrt(5));
/** Seconds until the last flower starts to grow, and that a stem needs. */
const SEASON = 3.4, STEM = .9;
/** Room around the garden for flowers that open. garden.css knows it as well. */
const EDGE = 17;

/** Draws the garden into `root` and returns how to remove it. */
export function garden(root, data) {
  const number = n => Math.round(n).toLocaleString("en-US").replace("-", "−");
  const count = (n, word) => `${number(n)} ${word}${n === 1 ? "" : "s"}`;
  const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
  const html = (name, attributes = {}, ...children) => {
    const node = document.createElement(name);
    for (const key in attributes) node.setAttribute(key, attributes[key]);
    node.append(...children.filter(child => child != null));
    return node;
  };
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const net = item => item.added - item.removed;
  /** What the large number counts: lines, or without any code the private contributions. */
  const amount = item => data.commits ? net(item) : item.hidden;
  const variable = at => data.languages[at] === "Other" || at >= data.languages.length ? "--other" : `--c${at}`;

  // ---------------------------------------------------------------- words

  const total = html("b", {}, number(amount(data)));
  const thing = data.hidden ? "contribution" : "commit";
  const dot = data.per === 1 ? `One dot per ${thing}` : `One dot for ${number(data.per)} ${thing}s`;
  const what = !data.commits ? "private contributions" : `net lines of ${data.hidden ? "public " : ""}code in ${count(data.commits, "commit")}`;
  const name = html("a", { href: `https://github.com/${encodeURIComponent(data.name)}` }, data.name);
  const legend = html("div", { class: "legend" }, ...data.languages.map((language, at) =>
    html("span", {}, html("i", { style: `background: var(${variable(at)})` }), language)),
    data.hidden ? html("span", {}, html("i", { class: "private" }), "Private") : null);
  const about = html("div", { class: "about" },
    html("h1", {}, name), total,
    html("p", {}, `${what} since ${data.since}`),
    data.commits && data.hidden ? html("p", {}, `and ${count(data.hidden, "private contribution")}`) : null,
    legend);
  const canvas = html("canvas", { tabindex: 0, role: "img", "aria-label": `${count(data.flowers.length, "flower")}, one for every ${data.period} with ${thing}s. Use the arrow keys to go through them, or the table below.` });
  const sky = Math.min(...data.flowers.map(flower => flower.y - flower.radius)) / data.width;
  const field = html("div", { class: "field", style: `--sky: ${Math.max(0, sky)}` }, canvas);
  const spoken = html("p", { class: "unseen", role: "status" });
  const tip = html("div", { class: "tip" });
  const again = html("button", { type: "button", class: "play" }, "Grow again");
  const helper = html("button", { type: "button", class: "helper" }, "Drop the duck");
  const hunter = html("button", { type: "button", class: "helper" }, "Release the goose");
  const score = html("span", { class: "score", role: "status" });
  const cells = (tag, ...texts) => html("tr", {}, ...texts.map(text => html(tag, {}, text)));
  const table = html("details", {}, html("summary", {}, "Show as a table"), html("div", { class: "scroll" }, html("table", {},
    cells("th", data.period[0].toUpperCase() + data.period.slice(1), "Commits", "Net lines", "Added", "Removed", ...(data.hidden ? ["Private contributions"] : [])),
    ...data.flowers.toReversed().map(flower => cells("td", flower.label, number(flower.commits), number(net(flower)), number(flower.added), number(flower.removed), ...(data.hidden ? [number(flower.hidden)] : []))))));
  const page = html("div", { class: "dashboard garden" },
    html("div", { class: "bed" }, about, field, spoken),
    html("div", { class: "below" },
      html("p", {}, `${dot}, one flower per ${data.period}${data.private ? ", mostly from private repositories" : ""}. Touch a flower, or click to shake it. `, html("span", { class: "hunt" }, "Bugs come to eat it, so smash them.")),
      html("div", { class: "controls" }, score, helper, hunter, again)),
    table, tip);
  root.replaceChildren(page);
  // The newest flowers are at the end.
  field.scrollLeft = field.scrollWidth;

  // --------------------------------------------------------------- plants

  const seeds = data.flowers.map(flower => {
    const all = flower.dots.reduce((a, b) => a + b, flower.buds), space = (flower.radius - 1) / Math.sqrt(all);
    // One ring for every language, the most frequent one outside.
    const rings = [...flower.dots, flower.buds].map((many, language) => ({ many, language })).sort((a, b) => a.many - b.many || a.language - b.language);
    const dots = rings.flatMap(({ many, language }) => Array(many).fill(language)).map((language, i) => {
      const far = all === 1 ? 0 : space * Math.sqrt(i + .5), angle = flower.root + i * TURN;
      // Place in the flower, and how far away it is at the moment.
      // A bug can eat it for some seconds.
      return { language, far, angle, x: 0, y: 0, vx: 0, vy: 0, size: 1, gone: 0 };
    });
    const begin = .3 + SEASON * flower.time, opening = Math.min(1.6, .25 + all * .012);
    return { flower, dots, space, begin, opening, main: rings.at(-1).language, phase: flower.root * 1.7, lean: 0, speed: 0, glow: 0 };
  });
  // Small flowers are in front.
  const order = seeds.toSorted((a, b) => b.flower.radius - a.flower.radius);
  const end = Math.max(...seeds.map(seed => seed.begin + .6 + seed.opening)) + .5;

  const { width, height, ground } = data;
  /** Position of private contributions among the languages and "Other". */
  const PRIVATE = data.flowers[0].dots.length;
  const context = canvas.getContext("2d");
  let scale = 1, colors = {}, dark = false, glows = [];
  function resize() {
    const box = canvas.clientWidth, ratio = Math.min(devicePixelRatio || 1, 2.5);
    canvas.width = Math.round(box * ratio);
    canvas.height = Math.round(box * (height + EDGE) / (width + 2 * EDGE) * ratio);
    scale = canvas.width / (width + 2 * EDGE);
    wake();
  }
  function paint() {
    const probe = page.appendChild(html("i"));
    const color = name => { probe.style.color = `var(${name})`; return getComputedStyle(probe).color; };
    colors = { ink: color("--ink"), soft: color("--soft"), rule: color("--rule"), stem: color("--stem"), groups: data.flowers[0].dots.map((_, at) => color(variable(at))) };
    colors.groups.push(color("--private"));
    const [, ...sky] = color("--bg").match(/(\d+)\D+(\d+)\D+(\d+)/);
    dark = sky.reduce((a, b) => a + +b, 0) < 380;
    probe.remove();
    glows = colors.groups.map(color => {
      const sprite = Object.assign(document.createElement("canvas"), { width: 128, height: 128 });
      const brush = sprite.getContext("2d"), light = brush.createRadialGradient(64, 64, 8, 64, 64, 64);
      light.addColorStop(0, color);
      light.addColorStop(1, color.replace("rgb(", "rgba(").replace(")", ", 0)"));
      brush.fillStyle = light;
      brush.fillRect(0, 0, 128, 128);
      return sprite;
    });
    wake();
  }

  // Fireflies in the dark and butterflies in the light.
  const animals = Array.from({ length: 12 }, (_, i) => ({ x: width * (i + .5) / 12, y: ground - 60 - 90 * Math.random(), vx: 0, vy: 0, way: Math.random() * 7, wing: Math.random() * 7, color: i % 2 }));

  // ----------------------------------------------------------------- bugs

  /** It looks to the right and stands on 0, like the one in the picture. */
  const BUG = {
    antennae: new Path2D("M0-1q2-4 5-4M1 0q3-2 6-1"), shell: new Path2D("M-10-3.5C-10-17 9-17 9-3.5z"),
    dots: new Path2D("M-6.6-7a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0M-1.7-10.5a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0M3-6.8a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0"),
  };
  /** Parts of drawings: what they are filled with, their path, and maybe a line around. */
  const drawing = parts => parts.map(([fill, path, ...line]) => [fill, new Path2D(path), ...line]);
  const SPROUT = drawing([["#69db7c", "M6.3-46h1.4v6h-1.4zM7-45C3-51-3-50-3-46.5 0-43.5 5-43.5 7-45zM7-45C10-52 17-52 17-48 14-44 9-43.5 7-45z"]]);
  const DUCK = drawing([
    ["#ffd43b", "M-22-14C-25-21-20-24-17-20-14-16-9-15-4-16H11C19-15 22-10 19-5 16 0 8 0 0 0-12 0-21-3-22-14z"],
    ["#ffd43b", "M-7-27a14 14 0 1 0 28 0a14 14 0 1 0-28 0"],
    ["#ff922b", "M19-27.5C23-30.5 29-28 28-24.5 25-21 20-21 18-23z"], ["#ffa94d", "M5.3-21.5a3.2 2 0 1 0 6.4 0a3.2 2 0 1 0-6.4 0"],
  ]);
  const WING = drawing([["#fab005", "M-14-12C-12-3-1-3 2-11-3-9-9-9-14-12z"]]);
  const EYE = drawing([
    ["#1f2328", "M9.1-29a3.4 3.4 0 1 0 6.8 0a3.4 3.4 0 1 0-6.8 0"],
    ["#fff", "M12.4-30.3a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0-2.6 0M10.9-27.6a.6 .6 0 1 0 1.2 0a.6 .6 0 1 0-1.2 0"],
  ]);
  const LINE = "#1f2328";
  const BODY = drawing([["#fff", "M19-38C9-46-2-51.5-13-53-18-55-21-60.5-25-59.5-28.5-58-26.5-50-24.5-44-22-38-23.5-32-21.5-27-22.5-21-20-16.5-14-15.2-5-13.4 5-13.4 12-15.2 20-17.5 24.5-25 23.5-32z", LINE, 1.3]]);
  const KNIFE = drawing([["#f1e08f", "M-13-3.1h9a3 3 0 0 1 3 3v.2a3 3 0 0 1-3 3h-9a3 3 0 0 1-3-3v-.2a3 3 0 0 1 3-3z", LINE, 1.3], ["#a9b1b8", "M1-2.8H18C21-2.8 22.5-1.2 22.5 .6 22.5 2.4 21 3 18.5 3H1z", LINE, 1.3]]);
  const HEAD = drawing([
    ["#fff", "M14-38.5C21-42 27-40 31-41.5 34-45.5 41-45.5 43.5-41.5 45.5-37.5 44-32.5 39.5-31.5 34-30.5 28-32 20-28", LINE, 1.3], ["#fb8b24", "M43-42.5C47-41.5 51.5-37 53-32.5 53.5-29.8 50.5-28.3 47.5-28.8 44.5-29.3 42-30.5 40-31.8 42.5-34.5 43.5-38.5 43-42.5z", LINE, 1.3],
    [LINE, "M37.1-39a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0"],
  ]);
  const legs = ["#e8790f", "#fb8b24"].map(color => [drawing([[color, "M-3-1.5L-1.7 11H1.9L3.2-1.5z", LINE, 1.3]]), drawing([[color, "M-1.9 9.5C1 9.3 2 10 3.5 11 6.5 12 10 12.3 13 13.3 14.8 14 14.3 15.8 12.5 15.8L9.5 15.5C9.3 16.6 7 16.6 6 15.6L.5 15.9C-2.5 16-3.2 13.5-1.9 9.5z", LINE, 1.3]])]);
  /** The part of a step, the angles of a leg and its foot, and how far it is stretched. */
  const RUN = [[0, -40, 40, 1], [.125, -18.7, 18.7, 1], [.25, 0, 0, 1], [.375, 18.7, -18.7, 1], [.5, 40, -30, 1], [.62, 48, -14, .74], [.78, -5, 38, .56], [.9, -44, 32, .88], [1, -40, 40, 1]];
  /** How far a step of both legs goes. */
  const STEP = 41 * 1.1;
  function pose(part) {
    const at = RUN.findIndex(it => it[0] > part), [a, b] = [RUN[at - 1], RUN[at]], mix = (part - a[0]) / (b[0] - a[0]);
    return a.slice(1).map((value, i) => value + (b[i + 1] - value) * mix);
  }
  const FIXES = ["off by one", "typo", "race condition", "null pointer", "missing semicolon", "works on my machine", "wrong branch", "infinite loop", "time zones", "it was the cache", "it was DNS", "merge conflict", "undefined is not a function"];
  const FEW = 6, BITES = 7, any = list => list[Math.floor(Math.random() * list.length)];
  let bugs = [], drops = [], says = [], blows = [], duck = null, goose = null, hunt = 0, fixed = 0, jolt = 0, calmness = 14;

  function enter() {
    const way = Math.random() < .5 ? 1 : -1;
    bugs.push({
      x: way > 0 ? -20 : width + 20, y: ground, way, pace: 24 + 30 * Math.random(), step: 0, tilt: 0, fear: 0, turned: false,
      // Most of them are hungry.
      goal: Math.random() < .65 ? any(seeds) : null, at: 0, bites: 0, wait: 0, fall: null,
      feature: Math.random() < .14,
    });
  }
  function say(x, y, text, color = "good") {
    x = clamp(x, 90, width - 90);
    // Above what somebody else is saying there.
    while (says.some(it => it.age < 1.2 && Math.abs(it.x - x) < 190 && Math.abs(it.y - y) < 17)) y -= 18;
    says.push({ x, y, text, color, age: 0 });
  }
  /** The closest bug around a place. */
  const prey = (x, y, reach) => bugs.map(bug => ({ bug, far: Math.hypot(bug.x - x, bug.y - 7 - y) })).filter(it => it.far < reach).sort((a, b) => a.far - b.far)[0]?.bug;

  function smash(bug, by) {
    bugs = bugs.filter(other => other !== bug);
    // What it has eaten grows again.
    bug.goal?.dots.forEach(dot => { dot.gone = Math.min(dot.gone, .4 * Math.random()); });
    // Not in front of the duck.
    const high = duck ? 124 : 30;
    if (bug.feature) say(bug.x, bug.y - high, "that was a feature!", "rare");
    else {
      fixed++;
      say(bug.x, bug.y - high, `fix: ${by ?? any(FIXES)}`);
      score.textContent = `${count(fixed, "bug")} fixed`;
    }
    for (let i = 0; i < 16; i++) {
      const angle = Math.PI * (1 + Math.random()), power = 60 + 190 * Math.random();
      drops.push({ x: bug.x, y: bug.y - 5, vx: Math.cos(angle) * power, vy: Math.sin(angle) * power, size: 1.2 + 2.4 * Math.random(), age: 0, color: bug.feature ? "#a371f7" : "#94d82d" });
    }
    push(bug.x, .5, 80);
    if (fixed && fixed % 10 === 0 && !bug.feature && !duck) drop();
  }
  /** A blow moves everything around it. */
  function push(x, power, reach) {
    jolt = Math.max(jolt, power);
    for (const seed of seeds) seed.speed += Math.sign(seed.flower.x - x || 1) * power * Math.exp(-(((seed.flower.x - x) / reach) ** 2));
  }
  function strike(x, y, reach) {
    if (goose && Math.abs(x - goose.x) < 48 && y > ground - 70) {
      // Nobody hits the goose.
      Object.assign(goose, { hop: 1, honk: 0, left: 11 });
      return true;
    }
    const bug = prey(x, y, reach);
    if (!bug && !prey(x, y, 90)) return false;
    blows.push({ x: bug?.x ?? x, y: bug ? bug.y - 4 : y, age: 0 });
    if (bug) smash(bug);
    else say(x, y - 26, "cannot reproduce", "soft");
    return true;
  }
  /** Talking to a rubber duck fixes everything around it. */
  function drop() {
    if (duck || still.matches) return;
    const busy = x => bugs.filter(bug => Math.abs(bug.x - x) < 150).length;
    const x = bugs.length ? bugs.toSorted((a, b) => busy(b.x) - busy(a.x))[0].x : width * (.25 + .5 * Math.random());
    duck = { x: clamp(x, 70, width - 70), y: -40, vy: 0, down: null };
    wake();
  }
  /** A goose with a knife. Bugs know what that means. */
  function release() {
    if (goose || still.matches) return;
    // It starts where it has the longer way to the others.
    const middle = bugs.reduce((sum, bug) => sum + bug.x, 0) / (bugs.length || 1), way = bugs.length && middle < width / 2 ? -1 : 1;
    goose = { x: way > 0 ? -90 : width + 90, way, step: 0, honk: .5, hop: 0, left: 11 };
    wake();
  }
  function chase(passed) {
    if (!goose) {
      // It also comes by itself when there is something to do.
      if (bugs.length > 2 && (calmness -= passed) < 0) release();
      return;
    }
    calmness = 24;
    goose.left -= passed;
    // Its feet stay where they are on the ground.
    goose.step = (goose.step + 205 * passed / STEP) % 1;
    goose.hop = Math.max(0, goose.hop - passed * 3);
    if ((goose.honk -= passed) < 0) {
      say(goose.x + 40 * goose.way, ground - 84, "HONK!", "loud");
      goose.honk = 1.6 + 1.6 * Math.random();
    }
    const ahead = bugs.filter(bug => !bug.at && bug.fall === null && bug.x > 0 && bug.x < width);
    const next = goose.left > 0 && ahead.sort((a, b) => Math.abs(a.x - goose.x) - Math.abs(b.x - goose.x))[0];
    if (next && Math.abs(next.x - goose.x) > 30) goose.way = Math.sign(next.x - goose.x);
    goose.x += goose.way * 205 * passed;
    for (const bug of ahead) if (Math.abs(bug.x - goose.x - 62 * goose.way) < 16) smash(bug, "goose");
    if (goose.x < -100 || goose.x > width + 100) goose = null;
  }

  /** Lets them run, climb, eat and fall. */
  function crawl(passed, time) {
    chase(passed);
    if (time > end && (hunt -= passed) <= 0) {
      if (bugs.length < FEW) enter();
      hunt = 1.4 + 3.4 * Math.random();
    }
    for (const bug of bugs) {
      const knife = Boolean(goose) && !bug.at && Math.abs(bug.x - goose.x) < 190;
      const near = knife || pointer.inside && Math.hypot(bug.x - pointer.x, bug.y - 6 - pointer.y) < 64;
      bug.fear = clamp(bug.fear + (near ? 7 : -1.1) * passed, 0, 1);
      const pace = bug.pace * (1 + 2.6 * bug.fear);
      bug.step = (bug.step + Math.min(pace / 15.5, 10) * passed) % 1;
      if (bug.fall !== null) {
        bug.fall += 620 * passed;
        bug.y += bug.fall * passed;
        bug.tilt += 9 * passed;
        if (bug.y >= ground) Object.assign(bug, { y: ground, fall: null, tilt: 0, goal: null });
      } else if (!bug.at) {
        // Away from there, but it cannot decide again and again.
        if (near && !bug.turned && ((knife ? goose : pointer).x - bug.x) * bug.way > 0) bug.way *= -1;
        bug.turned = near;
        bug.x += bug.way * pace * passed;
        if (bug.goal && Math.abs(bug.x - bug.goal.flower.root) < pace * passed + 1) bug.at = .001;
      } else {
        const { goal } = bug, [hx, hy] = head(goal), { root, y } = goal.flower, middle = (ground + y) / 2;
        if (bug.at < 1) {
          bug.at = Math.min(1, bug.at + pace * passed / (ground - y));
          const t = bug.at, s = 1 - t, a = 3 * t * s * s, b = 3 * t * t * s;
          const x = (s ** 3 + a) * root + (b + t ** 3) * hx, up = s ** 3 * ground + a * middle + b * (middle + 14) + t ** 3 * hy;
          if (Math.hypot(x - bug.x, up - bug.y) > .01) bug.tilt = Math.atan2(up - bug.y, (x - bug.x) * bug.way);
          [bug.x, bug.y] = [x, up];
        } else {
          // At the head it goes from dot to dot.
          bug.food ??= any(goal.dots.filter(dot => !dot.gone));
          if (!bug.food || bug.bites >= BITES || near) { Object.assign(bug, { at: 0, fall: 0, food: null }); continue; }
          const [x, up] = spot(goal, bug.food, hx, hy), dx = x - bug.x, dy = up + 5 - bug.y, far = Math.hypot(dx, dy);
          if (far > 2) {
            const step = Math.min(far, 46 * passed);
            bug.x += dx / far * step;
            bug.y += dy / far * step;
            if (Math.abs(dx) > 1) bug.way = Math.sign(dx);
            bug.tilt *= Math.exp(-8 * passed);
          } else if ((bug.wait += passed) > .3) {
            bug.food.gone = 9;
            Object.assign(bug, { food: null, wait: 0, bites: bug.bites + 1 });
          }
        }
      }
    }
    bugs = bugs.filter(bug => bug.x > -30 && bug.x < width + 30);
    for (const seed of seeds) for (const dot of seed.dots) {
      dot.gone = Math.max(0, dot.gone - passed);
      dot.size += ((dot.gone ? 0 : 1) - dot.size) * Math.min(1, passed * 8);
    }
    for (const it of drops) {
      it.age += passed;
      if (it.y < ground - 1) { it.vy += 700 * passed; it.x += it.vx * passed; it.y = Math.min(ground - 1, it.y + it.vy * passed); }
    }
    drops = drops.filter(it => it.age < 2.6);
    for (const list of [says, blows]) for (const it of list) it.age += passed;
    says = says.filter(it => it.age < 1.9);
    blows = blows.filter(it => it.age < .4);
    jolt *= Math.exp(-passed * 9);
    if (!duck) return;
    if (duck.down === null) {
      duck.vy += 1900 * passed;
      duck.y = Math.min(ground, duck.y + duck.vy * passed);
      if (duck.y < ground) return;
      duck.down = 0;
      push(duck.x, 1.6, 260);
      for (const seed of seeds) if (Math.abs(seed.flower.x - duck.x) < 220) for (const dot of seed.dots) dot.vy -= 90 + 160 * Math.random();
      const hit = bugs.filter(bug => Math.abs(bug.x - duck.x) < 150);
      say(duck.x, ground - 118, hit.length ? "quack!" : "quack?", "rare");
      hit.forEach(bug => smash(bug));
    } else if ((duck.down += passed) > 1.7) {
      duck.y -= 900 * passed * (duck.down - 1.6) * 5;
      if (duck.y < -60) duck = null;
    }
  }

  function drawBugs(time) {
    context.lineCap = "round";
    for (const { x, y, size, age, color } of drops) {
      context.globalAlpha = clamp((2.6 - age) / .8, 0, 1);
      context.fillStyle = color;
      context.beginPath();
      // On the ground they are flat.
      context.ellipse(x, y, y < ground - 1 ? size : size * 1.9, y < ground - 1 ? size : size * .6, 0, 0, 7);
      context.fill();
    }
    context.globalAlpha = 1;
    for (const bug of bugs) {
      context.save();
      context.translate(bug.x, bug.y);
      context.scale(bug.way * 1.35, 1.35);
      context.rotate(bug.tilt);
      context.strokeStyle = context.fillStyle = colors.soft;
      context.lineWidth = 1.3;
      context.beginPath();
      // Three of six legs are always on the ground, the others swing forward above it.
      for (let leg = 0; leg < 6; leg++) {
        const x = [-6, -4, -1, 1, 7, 5][leg], part = (bug.step + leg % 2 / 2) % 1;
        const angle = (part < .5 ? part * 4 - 1 : 3 - part * 4) * .66, long = part < .5 ? 5 : 3.6;
        context.moveTo(x, -5);
        context.lineTo(x - Math.sin(angle) * long, -5 + Math.cos(angle) * long);
      }
      context.stroke();
      context.save();
      context.translate(11, -9);
      context.rotate(.17 * Math.sin(time * 7 + bug.pace));
      context.stroke(BUG.antennae);
      context.restore();
      context.beginPath();
      context.arc(10, -7, 3.6, 0, 7);
      context.fill();
      context.fillStyle = bug.feature ? "#a371f7" : "#f03e3e";
      context.fill(BUG.shell);
      context.fillStyle = "#1f2328";
      context.fill(BUG.dots);
      context.restore();
      if (bug.fear > .5 || bug.feature) word(bug.x, bug.y - (bug.at ? 26 : 24), bug.fear > .5 ? "!" : "feature", bug.feature ? "#a371f7" : "#f03e3e", bug.fear > .5 ? 17 : 12);
    }
    for (const { x, y, age } of blows) {
      // A hammer that comes from the right.
      const down = Math.min(1, age / .09) ** 2;
      context.save();
      context.globalAlpha = clamp((.4 - age) / .15, 0, 1);
      context.translate(x + 36, y - 4);
      context.rotate((1 - down) * 1.2);
      context.fillStyle = "#b08968";
      context.fillRect(-30, -3, 48, 5);
      context.fillStyle = "#868e96";
      context.beginPath();
      context.roundRect(-46, -15, 19, 28, 4);
      context.fill();
      context.restore();
    }
    if (goose) {
      const { x, way, step, hop } = goose, turn = angle => context.rotate(angle * Math.PI / 180);
      // The body is lowest when a foot is far away from it.
      const wave = Math.cos(step * 4 * Math.PI);
      context.save();
      context.translate(x, ground - 30 * Math.sin(Math.PI * hop));
      context.scale(way * 1.1, 1.1);
      context.lineJoin = "round";
      context.translate(0, 1.85 + 1.85 * wave);
      turn(1.6 * wave);
      legs.forEach(([leg, foot], at) => {
        const [angle, flat, long] = pose((step + at / 2) % 1);
        context.save();
        context.translate(at ? 7 : -13, -16);
        turn(angle);
        context.scale(1, long);
        sketch(leg);
        context.translate(0, 11);
        turn(flat);
        context.translate(0, -11);
        sketch(foot);
        context.restore();
      });
      sketch(BODY);
      context.translate(18, -35);
      turn(-4 * wave);
      context.translate(-18, 35);
      context.save();
      context.translate(48, -33.5);
      turn(-31 + 15 * Math.sin(time * 9));
      sketch(KNIFE);
      context.restore();
      sketch(HEAD);
      context.restore();
    }
    if (duck) {
      const { x, y, down } = duck, flat = down === null ? 0 : Math.exp(-down * 7) * Math.cos(down * 26) * .32;
      context.save();
      context.translate(x, y);
      context.scale(2.3 * (1 + flat), 2.3 * (1 - flat));
      sketch(DUCK);
      const part = (px, py, act, parts) => { context.save(); context.translate(px, py); act(); context.translate(-px, -py); sketch(parts); context.restore(); };
      // It needs its wing to get up again.
      part(-13, -12, () => context.rotate(down > 1.55 ? .6 + .7 * Math.sin(down * 38) : 0), WING);
      part(7, -41, () => context.rotate(.16 * Math.sin(time * 4) - .5 * flat), SPROUT);
      part(12.5, -29, () => context.scale(1, time % 2.3 < .12 ? .1 : 1), EYE);
      context.restore();
    }
    for (const { x, y, text, color, age } of says) {
      context.globalAlpha = clamp((1.9 - age) / .5, 0, 1);
      word(x, y - 16 * rise(age / 1.9), text, { good: dark ? "#3fb950" : "#1a7f37", rare: "#a371f7", loud: "#f08c00", soft: colors.soft }[color], (color === "loud" ? 19 : 14) * Math.min(1, .4 + age * 6));
    }
    context.globalAlpha = 1;
  }
  function sketch(parts) {
    for (const [fill, path, line, thick = 1] of parts) {
      if (fill) { context.fillStyle = fill; context.fill(path); }
      if (line) { context.strokeStyle = line; context.lineWidth = thick; context.stroke(path); }
    }
  }
  function word(x, y, text, color, size) {
    context.font = `600 ${size}px ui-monospace, SFMono-Regular, Menlo, monospace`;
    context.textAlign = "center";
    context.fillStyle = color;
    context.fillText(text, x, y);
  }

  // ---------------------------------------------------------------- input

  const pointer = { x: 0, y: 0, wind: 0, inside: false };
  let active = null;
  const place = event => {
    const { left, top, size } = where();
    return [(event.clientX - left) / size, (event.clientY - top) / size];
  };
  /** Where the garden starts on the screen, and how large one of its units is. */
  function where() {
    const box = canvas.getBoundingClientRect(), size = box.width / (width + 2 * EDGE);
    return { left: box.left + EDGE * size, top: box.top + EDGE * size, size };
  }
  const under = (x, y) => order.findLast(seed => Math.hypot(seed.hx - x, seed.hy - y) < seed.flower.radius * 1.12 + 6) ?? null;

  function choose(seed) {
    if (seed === active) return;
    active = seed;
    canvas.classList.toggle("over", Boolean(seed));
    tip.classList.toggle("on", Boolean(seed));
    wake();
    if (!seed) return;
    const { flower } = seed;
    const line = (words, value) => html("div", {}, words, html("b", {}, value));
    const parts = flower.parts.map(([commits, lines], at) => ({ commits, lines, at })).filter(part => part.commits).sort((a, b) => b.commits - a.commits);
    const fill = ({ at }) => `background: var(${variable(at)})`;
    const code = flower.commits ? [
      line("Commits", number(flower.commits)), line("Net lines", number(net(flower))),
      line("Added", number(flower.added)), line("Removed", number(flower.removed))] : [];
    tip.replaceChildren(
      html("b", { class: "when" }, flower.label), ...code,
      ...(flower.hidden ? [line("Private contributions", number(flower.hidden))] : []),
      html("div", { class: "bar" }, ...parts.map(part => html("i", { style: `--n: ${part.commits}; ${fill(part)}` })),
        flower.hidden ? html("i", { class: "private", style: `--n: ${flower.hidden}` }) : null),
      ...parts.map(part => html("div", { class: "language" }, html("i", { style: fill(part) }), data.languages[part.at] ?? "Other", html("b", {}, count(part.commits, "commit")))));
    const { left, top, size } = where(), home = page.getBoundingClientRect();
    const own = tip.getBoundingClientRect(), far = (flower.radius * 1.35 + 14) * size;
    const middle = left + flower.x * size, right = middle + far;
    // Beside the flower where there is room, otherwise below or above it.
    let x = right + own.width < innerWidth - 8 ? right : middle - far - own.width, y = top + flower.y * size - own.height / 2;
    if (x < 8) {
      x = clamp(middle - own.width / 2, 8, innerWidth - own.width - 8);
      y = top + flower.y * size + far;
      if (y + own.height > innerHeight - 8) y = top + flower.y * size - far - own.height;
    }
    y = clamp(y, 8, Math.max(8, innerHeight - own.height - 8));
    page.style.position = "relative";
    tip.style.transform = `translate(${x - home.left}px, ${y - home.top}px)`;
  }
  function shake(seed) {
    if (still.matches) return;
    for (const dot of seed.dots) {
      const angle = dot.angle + Math.random() - .5, power = 160 + 260 * Math.random();
      dot.vx += Math.cos(angle) * power;
      dot.vy += Math.sin(angle) * power - 90;
    }
    seed.speed += (Math.random() < .5 ? -1 : 1) * .5;
    wake();
  }
  canvas.addEventListener("pointermove", event => {
    const [x, y] = place(event);
    if (pointer.inside) pointer.wind = clamp(pointer.wind + (x - pointer.x) * .5, -40, 40);
    Object.assign(pointer, { x, y, inside: true });
    const bug = prey(x, y, 30);
    canvas.classList.toggle("aim", Boolean(bug));
    choose(bug ? null : under(x, y));
    wake();
  });
  canvas.addEventListener("pointerleave", () => { pointer.inside = false; choose(null); });
  canvas.addEventListener("pointerdown", event => {
    const [x, y] = place(event);
    // Fingers are less exact.
    if (strike(x, y, event.pointerType === "mouse" ? 26 : 38)) return choose(null);
    const seed = under(x, y);
    choose(seed);
    if (seed) shake(seed);
  });
  canvas.addEventListener("keydown", event => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (event.key === "Escape") return choose(null);
    if ((event.key === "Enter" || event.key === " ") && active) { event.preventDefault(); return shake(active); }
    if (!step) return;
    event.preventDefault();
    const at = seeds.indexOf(active), next = at < 0 ? (step > 0 ? 0 : seeds.length - 1) : clamp(at + step, 0, seeds.length - 1);
    pointer.inside = false;
    choose(seeds[next]);
    const { flower } = seeds[next];
    field.scrollTo({ left: flower.x / width * canvas.clientWidth - field.clientWidth / 2 });
    spoken.textContent = `${flower.label}: ${count(flower.commits, "commit")}, ${number(net(flower))} net lines${flower.hidden ? `, ${count(flower.hidden, "private contribution")}` : ""}`;
  });
  canvas.addEventListener("blur", () => choose(null));

  // -------------------------------------------------------------- drawing

  let start = null, before = null, waiting = 0, closed = false;
  const rise = part => 1 - (1 - clamp(part, 0, 1)) ** 3;
  const pop = part => part <= 0 ? 0 : part >= 1 ? 1 : 1 + 2.4 * (part - 1) ** 3 + 1.4 * (part - 1) ** 2;

  function wake() {
    if (!waiting && !closed) waiting = requestAnimationFrame(frame);
  }
  function frame(now) {
    waiting = 0;
    if (closed) return;
    start ??= now;
    const calm = still.matches, time = calm ? 1e6 : (now - start) / 1000;
    // A page in the background comes back after a long time.
    const passed = Math.min(.05, (now - (before ?? now)) / 1000);
    before = now;
    if (!calm) for (let left = passed; left > 0; left -= 1 / 120) move(Math.min(left, 1 / 120), time);
    draw(time, calm);
    let grown = 0;
    for (const seed of seeds) grown += amount(seed.flower) * clamp((time - seed.begin - .4) / (seed.opening + .2), 0, 1);
    total.textContent = number(time > end ? amount(data) : grown);
    if (!calm) wake();
  }

  /** Everything hangs on springs, so it can be pushed around. */
  function move(passed, time) {
    crawl(passed, time);
    pointer.wind *= Math.exp(-passed * 3.5);
    for (const seed of seeds) {
      const { flower } = seed;
      const close = Math.exp(-(((flower.x - pointer.x) / 130) ** 2));
      const wanted = .013 * Math.sin(time * .9 + seed.phase) + pointer.wind * .0035 * close;
      seed.speed += ((wanted - seed.lean) * 26 - seed.speed * 3.4) * passed;
      seed.lean += seed.speed * passed;
      seed.glow += ((seed === active ? 1 : 0) - seed.glow) * Math.min(1, passed * 9);
      const [hx, hy] = head(seed), busy = pointer.inside && seed === active;
      for (const dot of seed.dots) {
        if (busy) {
          // The blossom opens around the pointer.
          const [x, y] = spot(seed, dot, hx, hy), dx = x + dot.x - pointer.x, dy = y + dot.y - pointer.y, far = Math.hypot(dx, dy) + .01;
          if (far < 26) {
            const push = (1 - far / 26) * 2600 * passed;
            dot.vx += dx / far * push;
            dot.vy += dy / far * push;
          }
        }
        dot.vx += (-dot.x * 90 - dot.vx * 9) * passed;
        dot.vy += (-dot.y * 90 - dot.vy * 9) * passed;
        dot.x += dot.vx * passed;
        dot.y += dot.vy * passed;
      }
    }
    for (const animal of animals) {
      animal.way += (Math.random() - .5) * 9 * passed;
      animal.wing += passed * 17;
      let ax = Math.cos(animal.way) * 34, ay = Math.sin(animal.way * 1.3) * 26 + (ground - 120 - animal.y) * .12;
      if (pointer.inside) {
        const dx = pointer.x - animal.x, dy = pointer.y - animal.y, far = Math.hypot(dx, dy) + 1;
        // They are curious but keep a little distance.
        const pull = far < 230 ? (far > 34 ? 75 : -190) : 0;
        ax += dx / far * pull;
        ay += dy / far * pull;
      }
      if (animal.x < 20) ax += 60;
      if (animal.x > width - 20) ax -= 60;
      animal.vx = (animal.vx + ax * passed) * (1 - 1.1 * passed);
      animal.vy = (animal.vy + ay * passed) * (1 - 1.1 * passed);
      animal.x += animal.vx * passed;
      animal.y = Math.min(ground - 8, animal.y + animal.vy * passed);
    }
  }
  /** The middle of a flower when its stem leans. */
  function head({ flower, lean }) {
    const x = flower.x - flower.root, y = flower.y - ground, sin = Math.sin(lean), cos = Math.cos(lean);
    return [flower.root + x * cos - y * sin, ground + x * sin + y * cos];
  }
  function spot(seed, dot, hx, hy) {
    const far = dot.far * (1 + .16 * seed.glow), angle = dot.angle + seed.lean;
    return [hx + far * Math.cos(angle), hy + far * Math.sin(angle)];
  }

  // The same quiet sky as in the picture, a little deeper when the pointer moves.
  const chance = seed => { const value = Math.sin(seed * 127.1 + 11.7) * 43758.5453; return value - Math.floor(value); };
  const stars = Array.from({ length: 70 }, (_, at) => ({ x: width * chance(at + .4), y: 230 * chance(at + .8) - EDGE, size: .5 + .6 * chance(at + .6), light: .25 + .5 * chance(at + .1), phase: 7 * chance(at) }));
  const hills = [[74, 30, 0], [34, 17, 2.4]].map(([base, high, turn], at) => {
    const hill = step => [step * 42 - 42, ground - base - high * (Math.sin((step * 42 - 42) / 97 + turn) + .6 * Math.sin((step * 42 - 42) / 41 + at)) / 1.6];
    const path = new Path2D(`M-42 ${ground}V${hill(0)[1]}`);
    for (let step = 0; step < 22; step++) { const [x, y] = hill(step), [next, after] = hill(step + 1); path.quadraticCurveTo(x, y, (x + next) / 2, (y + after) / 2); }
    path.lineTo(width + 42, ground);
    return path;
  });
  /** Where the most room is, if there is enough for the moon. */
  const moon = (() => {
    const places = [38, 54, 70].flatMap(y => Array.from({ length: 32 }, (_, i) => [width * .5 + i * 12, y]));
    const room = ([x, y]) => Math.min(70, ...data.flowers.map(flower => Math.hypot(flower.x - x, flower.y - y) - flower.radius));
    const best = places.sort((a, b) => room(b) - room(a))[0];
    return room(best) > 34 ? best : null;
  })();
  const CRESCENT = new Path2D("M4-13A13.5 13.5 0 1 0 13 5 11.5 11.5 0 0 1 4-13z"), SUN = new Path2D("M-13 0a13 13 0 1 0 26 0a13 13 0 1 0-26 0");
  const CLOUD = new Path2D("M0 0h62a11 11 0 0 0-6-20 20 20 0 0 0-36-6 14 14 0 0 0-20 26z");
  let depth = 0;
  function drawSky(time, calm) {
    depth += ((pointer.inside && !calm ? (pointer.x / width - .5) * 2 : 0) - depth) * .05;
    const light = dark ? "248, 238, 194" : "255, 214, 107";
    if (moon) {
      context.save();
      context.translate(moon[0] - 5 * depth, moon[1]);
      const glow = context.createRadialGradient(0, 0, 8, 0, 0, 40);
      glow.addColorStop(0, `rgba(${light}, .3)`);
      glow.addColorStop(1, `rgba(${light}, 0)`);
      context.fillStyle = glow;
      context.fillRect(-40, -40, 80, 80);
      context.fillStyle = `rgba(${light}, .9)`;
      context.fill(dark ? CRESCENT : SUN);
      context.restore();
    }
    if (dark) for (const { x, y, size, light, phase } of stars) {
      context.globalAlpha = light * (calm ? 1 : .6 + .4 * Math.sin(time * .9 + phase));
      context.fillStyle = "#fff";
      context.beginPath();
      context.arc(x - 3 * depth, y, size, 0, 7);
      context.fill();
    } else [[.52, 104], [.7, 156], [.86, 34]].forEach(([part, y], at) => {
      context.save();
      context.globalAlpha = .55;
      context.fillStyle = "#dce8f6";
      context.translate(width * part - 7 * depth + (calm ? 0 : 20 * Math.sin(time * .07 + at * 2)), y);
      context.fill(CLOUD);
      context.restore();
    });
    context.globalAlpha = 1;
    [dark ? ["91, 116, 184", .17] : ["157, 184, 220", .26], dark ? ["47, 143, 107", .17] : ["154, 208, 171", .34]].forEach(([color, strong], at) => {
      const fade = context.createLinearGradient(0, 0, width, 0);
      for (const [place, part] of [[0, 0], [.16, 1], [.84, 1], [1, 0]]) fade.addColorStop(place, `rgba(${color}, ${strong * part})`);
      context.save();
      context.fillStyle = fade;
      context.beginPath();
      context.rect(0, -EDGE, width, height);
      context.clip();
      context.translate((at ? -14 : -8) * depth, 0);
      context.fill(hills[at]);
      context.restore();
    });
  }

  function draw(time, calm) {
    context.setTransform(scale, 0, 0, scale, EDGE * scale, EDGE * scale);
    context.clearRect(-EDGE, -EDGE, width + 2 * EDGE, height + EDGE);
    if (jolt > .02 && !calm) context.translate(jolt * 5 * (Math.random() - .5), jolt * 7 * (Math.random() - .5));
    drawSky(time, calm);
    context.lineCap = "round";
    context.strokeStyle = colors.rule;
    context.lineWidth = 1;
    context.beginPath();
    context.moveTo(8, ground + .5);
    context.lineTo(width - 8, ground + .5);
    context.stroke();
    context.fillStyle = colors.soft;
    context.font = "13px system-ui, sans-serif";
    context.textAlign = "center";
    for (const [x, text] of data.times) {
      const half = context.measureText(text).width / 2 + 8;
      context.fillText(text, clamp(x, half, width - half), ground + 23);
    }
    const dim = Math.max(0, ...seeds.map(seed => seed.glow));
    for (const seed of order) {
      const { flower } = seed;
      const tall = calm ? 1 : rise((time - seed.begin) / STEM);
      // Nobody can touch what has not grown yet.
      if (tall <= 0) { [seed.hx, seed.hy] = [NaN, NaN]; continue; }
      const [hx, hy] = head(seed);
      [seed.hx, seed.hy] = [hx, hy];
      if (calm) seed.glow = seed === active ? 1 : 0;
      context.globalAlpha = 1 - .62 * dim * (1 - seed.glow);
      stem(seed, tall, hx, hy);
      const open = (time - seed.begin - .6) / seed.opening;
      const light = clamp(open, 0, 1) * ((dark ? .32 : .17) + .3 * seed.glow), far = Math.min(flower.radius * (1.45 + .35 * seed.glow) + 6, hx + EDGE, width + EDGE - hx, hy + EDGE);
      if (light > 0) {
        const alpha = context.globalAlpha;
        context.globalAlpha = alpha * light;
        context.drawImage(glows[seed.main], hx - far, hy - far, 2 * far, 2 * far);
        context.globalAlpha = alpha;
      }
      const size = seed.space * .7 * (1 + .14 * seed.glow);
      seed.dots.forEach((dot, i) => {
        const part = calm ? 1 : pop((time - seed.begin - .6 - seed.opening * i / seed.dots.length) / .45);
        if (part <= 0 || dot.size < .05) return;
        const [x, y] = spot(seed, dot, hx, hy);
        // Nobody knows what is in the private ones.
        const empty = dot.language === PRIVATE;
        context.beginPath();
        context.arc(x + dot.x, y + dot.y, Math.max(.4, size - (empty ? .6 : 0)) * part * dot.size, 0, 7);
        context.fillStyle = context.strokeStyle = colors.groups[dot.language];
        if (!empty) return context.fill();
        const alpha = context.globalAlpha;
        context.globalAlpha = alpha * .28;
        context.fill();
        context.globalAlpha = alpha;
        context.lineWidth = 1.3;
        context.stroke();
      });
    }
    context.globalAlpha = 1;
    if (calm) return;
    fly(clamp((time - end * .6) / 2, 0, 1), time);
    drawBugs(time);
  }
  function stem({ flower, glow }, tall, hx, hy) {
    const middle = (ground + flower.y) / 2, points = [[flower.root, ground], [flower.root, middle], [hx, middle + 14], [hx, hy]];
    // The first part of a curve is a curve again.
    const mix = (a, b) => [a[0] + (b[0] - a[0]) * tall, a[1] + (b[1] - a[1]) * tall];
    const [a, b, c, d] = points, ab = mix(a, b), bc = mix(b, c), cd = mix(c, d), abc = mix(ab, bc), bcd = mix(bc, cd);
    context.strokeStyle = colors.stem;
    context.lineWidth = 1.4 + Math.min(3, flower.radius / 24) + glow * .8;
    context.beginPath();
    context.moveTo(...a);
    context.bezierCurveTo(...ab, ...abc, ...mix(abc, bcd));
    context.stroke();
    const size = Math.min(15, 6 + flower.radius / 6) * clamp(tall * 2 - .6, 0, 1), side = Math.sin(flower.root * 9) < 0 ? -1 : 1;
    const y = ground - (ground - flower.y) * .2;
    context.fillStyle = colors.stem;
    context.beginPath();
    context.moveTo(flower.root, y);
    context.quadraticCurveTo(flower.root + side * size * .2, y - size * .8, flower.root + side * size, y - size * .8);
    context.quadraticCurveTo(flower.root + side * size * .9, y, flower.root, y);
    context.fill();
  }
  function fly(shown, time) {
    if (!shown) return;
    animals.forEach((animal, i) => {
      if (dark) {
        const light = shown * (.35 + .65 * Math.max(0, Math.sin(time * 1.4 + i * 2.1)));
        context.fillStyle = "#ffe9a3";
        context.globalAlpha = light * .22;
        context.beginPath();
        context.arc(animal.x, animal.y, 5, 0, 7);
        context.fill();
        context.globalAlpha = light;
        context.beginPath();
        context.arc(animal.x, animal.y, 1.5, 0, 7);
        context.fill();
      } else if (i % 4 === 0) {
        const open = .3 + .7 * Math.abs(Math.sin(animal.wing));
        context.save();
        context.globalAlpha = shown;
        context.translate(animal.x, animal.y);
        context.rotate(clamp(animal.vx / 90, -.5, .5));
        context.fillStyle = i % 8 ? "#ee7fac" : "#f2a600";
        for (const side of [-1, 1]) {
          context.beginPath();
          context.ellipse(side * 4 * open, -2.5, 4.2 * open, 4.4, side * .5, 0, 7);
          context.ellipse(side * 3 * open, 3, 3 * open, 3.2, -side * .4, 0, 7);
          context.fill();
        }
        context.restore();
      }
      context.globalAlpha = 1;
    });
  }

  again.addEventListener("click", () => {
    start = null;
    [bugs, drops, says, blows, duck, goose, hunt] = [[], [], [], [], null, null, 0];
    choose(null);
    wake();
  });
  helper.addEventListener("click", drop);
  hunter.addEventListener("click", release);
  const themes = matchMedia("(prefers-color-scheme: dark)"), sizes = new ResizeObserver(resize);
  themes.addEventListener("change", paint);
  still.addEventListener("change", wake);
  paint();
  sizes.observe(canvas);
  return {
    close() {
      closed = true;
      cancelAnimationFrame(waiting);
      sizes.disconnect();
      themes.removeEventListener("change", paint);
      still.removeEventListener("change", wake);
      root.replaceChildren();
    },
  };
}
