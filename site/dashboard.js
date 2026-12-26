// Shows the statistics of one repository. Used by the website and by the page
// that the program in the terminal writes, so it needs no other file.

const HOUR = 3600, DAY = 24 * HOUR;
const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const LEFT = 44;
const sum = values => values.reduce((a, b) => a + b, 0);
const largest = values => values.reduce((a, b) => Math.max(a, b), 0);
export const full = n => Math.round(n).toLocaleString("en-US");
const signed = (sign, n) => n ? sign + full(n) : "0";
const short = n => {
  const [value, unit] = Math.abs(n) >= 999950 ? [n / 1e6, "M"] : Math.abs(n) >= 1000 ? [n / 1000, "K"] : [n, ""];
  return `${+Math.abs(value).toFixed(1)}${unit}`;
};
const plural = (n, word) => `${full(n)} ${word}${n === 1 ? "" : "s"}`;
// Times are already on the right clock, so they are shown as if they were UTC.
// Making a format takes much longer than using it.
const formats = new Map();
export const when = (t, options) => {
  const key = JSON.stringify(options);
  if (!formats.has(key)) formats.set(key, new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", ...options }));
  return formats.get(key).format(t * 1000);
};
const weekday = t => (Math.floor(t / DAY) + 3) % 7;
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
// How things move: fast at first, or slow at both ends, or a little too far and back.
const EASE = "cubic-bezier(.2, .8, .2, 1)";
const slowEnd = part => 1 - (1 - part) ** 3;
const slowEnds = part => part < .5 ? 2 * part * part : 1 - (2 - 2 * part) ** 2 / 2;
const spring = part => 1 + 2.7 * (part - 1) ** 3 + 1.7 * (part - 1) ** 2;
const mix = (from, to, part) => from + (to - from) * part;
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

function html(name, attributes = {}, ...children) {
  const node = document.createElement(name);
  for (const key in attributes) node.setAttribute(key, attributes[key]);
  node.append(...children.filter(child => child != null));
  return node;
}
function svg(parent, name, attributes = {}, text) {
  const node = document.createElementNS("http://www.w3.org/2000/svg", name);
  for (const key in attributes) node.setAttribute(key, attributes[key]);
  if (text != null) node.textContent = text;
  return parent.appendChild(node);
}
function drawing(parent, height, label) {
  const width = Math.max(280, parent.clientWidth);
  parent.replaceChildren();
  return [svg(parent, "svg", { viewBox: `0 0 ${width} ${height}`, height, role: "group", "aria-label": label }), width];
}

/** Round numbers from zero to at least `max`. */
function ticks(max, count = 4) {
  const raw = Math.max(max, 1) / count, power = 10 ** Math.floor(Math.log10(raw));
  const step = Math.max(1, [1, 2, 5, 10].find(n => n * power >= raw) * power);
  return Array.from({ length: Math.ceil(Math.max(max, 1) / step) + 1 }, (_, i) => i * step);
}

/** Tiles as square as possible. `items` need a `size`. */
export function treemap(items, x, y, w, h) {
  const scale = w * h / sum(items.map(item => item.size)), out = [];
  const rest = items.filter(item => item.size > 0).sort((a, b) => b.size - a.size);
  for (let start = 0; start < rest.length;) {
    const side = Math.min(w, h);
    let end = start, area = 0, worst = Infinity;
    while (end < rest.length) {
      const next = area + rest[end].size * scale, square = side * side / (next * next);
      const ratio = Math.max(rest[start].size * scale * square, 1 / (rest[end].size * scale * square));
      if (ratio > worst) break;
      [end, area, worst] = [end + 1, next, ratio];
    }
    const deep = area / side;
    let along = 0;
    for (const item of rest.slice(start, end)) {
      const length = item.size * scale / deep;
      out.push(w >= h ? { item, x, y: y + along, w: deep, h: length } : { item, x: x + along, y, w: length, h: deep });
      along += length;
    }
    if (w >= h) { x += deep; w -= deep; } else { y += deep; h -= deep; }
    start = end;
  }
  return out;
}

/** Files as folders with folders. One that holds only another one is joined with it. */
function folders(files) {
  const root = { name: "", size: 0, count: 0, sizes: [], children: new Map() };
  for (const [path, language, size] of files) {
    let node = root;
    const parts = path.split("/"), name = parts.pop();
    const add = to => { to.size += size; to.count++; to.sizes[language] = (to.sizes[language] ?? 0) + size; };
    add(root);
    for (const part of parts) {
      if (!node.children.has(part)) node.children.set(part, { name: part, size: 0, count: 0, sizes: [], children: new Map() });
      add(node = node.children.get(part));
    }
    node.children.set(`${name}/`, { name, path, size, language });
  }
  const finish = node => {
    if (!node.children) return node;
    let children = [...node.children.values()].map(finish);
    let name = node.name;
    if (children.length === 1 && children[0].children && name) {
      name += `/${children[0].name}`;
      children = children[0].children;
    }
    const most = Math.max(...node.sizes.filter(Boolean), 0);
    return { ...node, name, children, language: Math.max(0, node.sizes.indexOf(most)) };
  };
  return finish(root);
}

/** Hours, days, weeks or months, depending on the length of the range. */
function buckets(from, to) {
  const span = to - from;
  const unit = span <= 2 * DAY ? "hour" : span <= 62 * DAY ? "day" : span <= 400 * DAY ? "week" : "month";
  const start = {
    hour: t => t - t % HOUR,
    day: t => t - t % DAY,
    week: t => t - t % DAY - weekday(t) * DAY,
    month: t => { const d = new Date(t * 1000); return Date.UTC(d.getUTCFullYear(), d.getUTCMonth()) / 1000; },
  }[unit];
  const length = { hour: HOUR, day: DAY, week: 7 * DAY, month: 32 * DAY }[unit];
  const list = [], index = new Map();
  for (let t = start(from); t < to; t = start(t + length)) {
    index.set(t, list.length);
    list.push({ t, added: 0, removed: 0, commits: 0 });
  }
  list.forEach((bucket, i) => { bucket.end = list[i + 1]?.t ?? to; });
  return { unit, list, find: t => list[index.get(start(t))] };
}

/** Builds the dashboard in `root`. Returns a function that shows other data. */
export function dashboard(root, data, { animate = true } = {}) {
  root.classList.add("dashboard");
  let range = Infinity, year = null, folder = [], first, end, tree, DATE, TIME;
  let reveal = () => {};
  /** What was visible before, because changes start there: time and scale, numbers, clock. */
  let seen = null, counted = null, turned = null;
  const color = i => i < 0 || i == null || data.languages[i] === "Other" ? "var(--other)" : `var(--c${i})`;

  const tipBox = html("div", { class: "tip" });
  const title = html("h1"), about = html("p"), ranges = html("div", { class: "controls", role: "group", "aria-label": "Time range" });
  const numbers = html("div", { class: "numbers" });
  const languages = html("div", { class: "legend" }), growth = html("div"), sky = html("div");
  const changesTitle = html("h2"), changes = html("div"), table = html("table");
  const calendar = html("div"), years = html("div", { class: "controls" });
  const busiest = html("p"), clock = html("div"), commits = html("table", { class: "commits" });
  const path = html("div", { class: "path" }), map = html("div", { class: "map" });
  const swatch = (color, name) => html("span", {}, html("i", { style: `background:${color}` }), name);
  const head = (...children) => html("div", { class: "head" }, ...children);
  root.replaceChildren(
    html("header", {}, html("div", {}, title, about), ranges),
    numbers,
    html("section", {}, head(html("h2", {}, "Lines of code"), languages), growth),
    html("section", {}, head(html("h2", {}, "Every commit"), html("p", {}, "By date and time of day. Larger commits have larger dots.")), sky),
    html("section", {},
      head(changesTitle, html("div", { class: "legend" }, swatch("var(--added)", "Added"), swatch("var(--removed)", "Removed"))),
      changes,
      html("details", {}, html("summary", {}, "Show as table"), html("div", { class: "scroll" }, table))),
    html("div", { class: "pair" },
      html("section", {}, head(html("h2", {}, "Commits per day"), years), calendar),
      html("section", {}, head(html("h2", {}, "Around the clock"), busiest), clock)),
    html("section", {}, head(html("h2", {}, "Largest commits")), html("div", { class: "scroll" }, commits)),
    html("section", {}, head(html("h2", {}, "Where the code is now"), path), map),
    tipBox,
  );

  // ------------------------------------------------------------- movement

  /** Everything that moves now, with a way to stop it and one to go to its end. */
  const moving = new Set();
  function tween(duration, paint, ease = slowEnd) {
    const start = performance.now();
    let frame = 0;
    const one = {
      stop: () => { cancelAnimationFrame(frame); moving.delete(one); },
      finish: () => { one.stop(); paint(1); },
    };
    const step = now => {
      const part = clamp((now - start) / duration, 0, 1);
      if (part === 1) return one.finish();
      paint(ease(part));
      frame = requestAnimationFrame(step);
    };
    moving.add(one);
    paint(0);
    if (moving.has(one)) frame = requestAnimationFrame(step);
    return one;
  }

  /** Parts that start when they are scrolled into view. */
  const waiting = new Map();
  const arrival = new IntersectionObserver(entries => {
    for (const { isIntersecting, target } of entries) if (isIntersecting) arrive(target);
  }, { threshold: .2 });
  function arrive(node, still = false) {
    const start = waiting.get(node);
    waiting.delete(node);
    arrival.unobserve(node);
    start?.(still);
  }
  function whenSeen(node, start) {
    waiting.set(node, start);
    arrival.observe(node);
  }
  /** Elements with the class "step" appear one after the other, in the order of --i from 0 to 1. */
  function wave(node, wait) {
    node.classList.remove("wait", "wave");
    if (calm()) return;
    if (!wait) return node.classList.add("wave");
    node.classList.add("wait");
    whenSeen(node, still => {
      node.classList.remove("wait");
      if (!still) node.classList.add("wave");
    });
  }
  /** For what is drawn again. All others still have to appear. */
  function forget(...nodes) {
    for (const node of nodes) if (waiting.delete(node)) arrival.unobserve(node);
  }
  /** On paper everything is there. */
  function settle() {
    for (const node of [...waiting.keys()]) arrive(node, true);
    for (const one of [...moving]) one.finish();
  }

  // ------------------------------------------------------------- tooltips

  function tip(x, y, heading, rows, note) {
    const box = tipBox;
    box.replaceChildren(html("p", {}, heading));
    for (const [color, name, value] of rows) {
      box.append(html("div", {}, color && html("i", { style: `background:${color}` }), html("span", {}, name), html("b", {}, value)));
    }
    if (note) box.append(html("p", { class: "note" }, note));
    box.classList.add("on");
    const left = x + 16 + box.offsetWidth > innerWidth ? x - 16 - box.offsetWidth : x + 16;
    const top = Math.min(y, innerHeight - box.offsetHeight - 8);
    box.style.transform = `translate(${Math.max(4, left) + scrollX}px, ${Math.max(4, top) + scrollY}px)`;
  }
  const hide = () => tipBox.classList.remove("on");
  function hover(node, name, show) {
    node.setAttribute("tabindex", 0);
    node.setAttribute("aria-label", name);
    node.addEventListener("pointermove", event => show(event.clientX, event.clientY));
    node.addEventListener("focus", () => {
      if (!node.matches(":focus-visible")) return;
      const box = node.getBoundingClientRect();
      show(box.right, box.top);
    });
    node.addEventListener("pointerleave", hide);
    node.addEventListener("blur", hide);
  }

  // --------------------------------------------------------------- charts

  function timeLabels(chart, from, to, x, y, width) {
    const steps = [1, 3, 6, 12, 24, 48, 168, 336, 720, 2190, 4380, 8766, 17532, 43830, 87660].map(hours => hours * HOUR);
    const step = steps.find(step => (to - from) / step * 74 <= width) ?? steps.at(-1);
    // From a month on, labels stand at the start of a month.
    const months = Math.round(step / (30.4 * DAY));
    const place = (t, text) => {
      if (x(t) >= LEFT - 1 && x(t) < width - 24) svg(chart, "text", { x: x(t), y, "text-anchor": x(t) < LEFT + 24 ? "start" : "middle" }, text);
    };
    if (months >= 1) {
      const date = new Date(from * 1000);
      const at = date.getUTCFullYear() * 12 + date.getUTCMonth();
      for (let month = Math.ceil((at + 1) / months) * months; ; month += months) {
        const t = Date.UTC(Math.floor(month / 12), month % 12) / 1000;
        if (t >= to) break;
        place(t, months % 12 ? when(t, { month: "short", year: "numeric" }) : String(Math.floor(month / 12)));
      }
      return;
    }
    for (let t = Math.ceil(from / step) * step; t < to; t += step) {
      place(t, t % DAY ? when(t, { hour: "2-digit", minute: "2-digit" }) : when(t, { day: "numeric", month: "short" }));
    }
  }

  /** `zoom` is what was visible before, when the time range changes. */
  function drawGrowth(from, to, zoom) {
    const H = 340, [chart, W] = drawing(growth, H, "Lines of code over time, by language");
    const total = point => sum(point.slice(1)), column = t => Math.floor((t - from) / (to - from) * (W - LEFT));
    const before = data.growth.filter(point => point[0] < from).at(-1);
    // One step per pixel is all that a long history can show.
    const points = data.growth.filter(point => point[0] >= from && point[0] <= to)
      .filter((point, i, all) => i === all.length - 1 || column(point[0]) !== column(all[i + 1][0]));
    if (before) points.unshift([from, ...before.slice(1)]);
    if (!points.length) return () => {};
    const marks = ticks(largest(points.map(total))), top = marks.at(-1);
    const x = t => LEFT + (t - from) / (to - from) * (W - LEFT), y = v => H - 26 - v / top * (H - 50);
    for (const v of marks) {
      svg(chart, "line", { class: "grid", x1: LEFT, x2: W, y1: y(v), y2: y(v) });
      svg(chart, "text", { x: LEFT - 10, y: y(v) + 4, "text-anchor": "end" }, short(v));
    }
    const id = `reveal-${Math.random().toString(36).slice(2)}`;
    const window = svg(svg(chart, "clipPath", { id }), "rect", { x: LEFT, y: 0, width: W - LEFT, height: H });
    const areas = svg(svg(chart, "g", { "clip-path": `url(#${id})` }), "g");
    // The new range starts where it was in the old one. All of them end today.
    if (zoom) {
      areas.style.transformOrigin = `${W}px ${H - 26}px`;
      areas.animate([{ transform: `scale(${clamp((to - from) / (zoom.to - zoom.from), .03, 12)}, ${top / zoom.top})` }, { transform: "none" }], { duration: 700, easing: EASE });
      chart.classList.add("fresh");
    }
    seen = { from, to, top };
    // The size stays the same between two steps, so the edges are stairs.
    const edge = n => points.flatMap((point, k) => {
      const level = y(sum(point.slice(1, n + 1)));
      return [[x(point[0]), level], [x(points[k + 1]?.[0] ?? to), level]];
    });
    const line = edge => edge.map(point => point.map(v => v.toFixed(1)).join(" ")).join("L");
    data.languages.forEach((_, i) => {
      const shade = svg(chart, "linearGradient", { id: `${id}-${i}`, gradientUnits: "userSpaceOnUse", x1: 0, x2: 0, y1: 24, y2: H - 26 });
      svg(shade, "stop", { offset: 0, "stop-color": color(i) });
      svg(shade, "stop", { offset: 1, "stop-color": color(i), "stop-opacity": .78 });
      svg(areas, "path", { d: `M${line([...edge(i + 1), ...edge(i).reverse()])}Z`, fill: `url(#${id}-${i})` });
      if (i) svg(areas, "path", { d: `M${line(edge(i))}`, fill: "none", stroke: "var(--bg)", "stroke-width": 1.5, "vector-effect": "non-scaling-stroke" });
    });
    timeLabels(chart, from, to, x, H - 6, W);
    // The front while the history plays, with the date and the size at that time.
    const front = svg(chart, "g", { class: "front" }), beam = svg(chart, "linearGradient", { id: `${id}-beam`, x1: 0, x2: 0, y1: 0, y2: 1 });
    for (const [offset, strength] of [[0, 0], [.3, .7], [1, .15]]) svg(beam, "stop", { offset, "stop-color": "var(--ink)", "stop-opacity": strength });
    svg(front, "rect", { x: -.75, y: 0, width: 1.5, height: H - 26, fill: `url(#${id}-beam)` });
    const spot = svg(front, "g");
    svg(spot, "circle", { class: "halo", r: 11 });
    svg(spot, "circle", { class: "core", r: 4 });
    const now = svg(front, "text"), last = svg(chart, "text", { class: "strong" });
    const span = to - from, dates = span > 90 * DAY ? { month: "short", year: "numeric" } : span > 2 * DAY ? { day: "numeric", month: "short" } : { hour: "2-digit", minute: "2-digit" };

    const cross = svg(chart, "line", { class: "cross", y1: 10, y2: H - 26 });
    const area = svg(chart, "rect", { class: "hit", x: LEFT, y: 0, width: W - LEFT, height: H - 26, tabindex: 0, "aria-label": "Use the arrow keys to read the sizes" });
    const beads = data.languages.map((_, i) => svg(chart, "circle", { class: "bead", r: 4, fill: color(i) }));
    let at = points.length - 1;
    const show = (t, pointerY) => {
      at = Math.max(0, points.findLastIndex(point => point[0] <= t));
      const point = points[at], box = chart.getBoundingClientRect();
      cross.setAttribute("x1", x(t));
      cross.setAttribute("x2", x(t));
      cross.style.visibility = "visible";
      beads.forEach((bead, i) => {
        bead.setAttribute("cx", x(t));
        bead.setAttribute("cy", y(sum(point.slice(1, i + 2))));
        // Not on languages that are too thin to see.
        bead.style.visibility = y(0) - y(point[i + 1]) > 3 ? "visible" : "hidden";
      });
      const rows = data.languages.map((name, i) => [color(i), name, full(point[i + 1])]).filter((_, i) => point[i + 1]);
      tip(box.left + x(t), pointerY ?? box.top + 24, when(t, TIME), [[null, "Total", full(total(point))], ...rows]);
    };
    const leave = () => {
      for (const node of [cross, ...beads]) node.style.visibility = "hidden";
      hide();
    };
    area.addEventListener("pointermove", event => {
      const px = event.clientX - chart.getBoundingClientRect().left;
      show(from + (px - LEFT) / (W - LEFT) * (to - from), event.clientY);
    });
    area.addEventListener("keydown", event => {
      const move = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
      if (!move) return;
      event.preventDefault();
      show(points[Math.min(points.length - 1, Math.max(0, at + move))][0]);
    });
    area.addEventListener("focus", () => { if (area.matches(":focus-visible")) show(points[at][0]); });
    area.addEventListener("pointerleave", leave);
    area.addEventListener("blur", leave);
    let level = null;
    return until => {
      const place = clamp(x(until), LEFT, W), plays = until < to, size = total(points[Math.max(0, points.findLastIndex(point => point[0] <= until))]);
      // The areas have stairs, but the light glides.
      level = plays && level != null ? mix(level, y(size), .25) : y(size);
      window.setAttribute("width", place - LEFT);
      const side = place < LEFT + 90 ? { x: 10, anchor: "start" } : { x: plays ? -10 : 0, anchor: "end" };
      front.classList.toggle("on", plays && until > from);
      front.setAttribute("transform", `translate(${place.toFixed(1)} 0)`);
      spot.setAttribute("transform", `translate(0 ${level.toFixed(1)})`);
      now.textContent = when(until, dates);
      last.textContent = full(size);
      last.style.opacity = until > from ? 1 : 0;
      for (const [text, x, up] of [[now, side.x, 27], [last, place + side.x, 11]]) {
        text.setAttribute("x", x.toFixed(1));
        text.setAttribute("y", Math.max(up === 11 ? 28 : 12, level - up).toFixed(1));
        text.setAttribute("text-anchor", side.anchor);
      }
    };
  }

  /** Every commit as a dot, like stars. */
  function drawSky(from, to, shown, zoom) {
    const H = 380, W = Math.max(280, sky.clientWidth), bottom = H - 26, scale = devicePixelRatio || 1;
    const canvas = html("canvas", { width: W * scale, height: H * scale, role: "img", "aria-label": `${plural(shown.length, "commit")} by date and time of day` });
    canvas.style.height = `${H}px`;
    const [axes] = drawing(sky, H, "Date and time of day");
    axes.style.position = "absolute";
    axes.style.pointerEvents = "none";
    // Dots that are new or close to the pointer are on a second one.
    const lights = html("canvas", { class: "lights", width: W * scale, height: H * scale });
    lights.style.height = `${H}px`;
    const layers = html("div", {}, canvas, lights), stage = html("div", {}, layers);
    sky.replaceChildren(html("div", { style: "position:relative" }, axes, stage));
    if (zoom) {
      axes.classList.add("fresh");
      layers.style.transformOrigin = `${W - 6}px 0`;
      stage.style.clipPath = `inset(0 0 26px ${LEFT}px)`;
      layers.animate([{ transform: `scaleX(${clamp((to - from) / (zoom.to - zoom.from), .03, 12)})`, opacity: .2 }, { transform: "none", opacity: 1 }], { duration: 700, easing: EASE })
        .finished.then(() => { stage.style.clipPath = ""; }, () => {});
    }
    const x = t => LEFT + (t - from) / (to - from) * (W - LEFT - 6), y = t => 8 + t % DAY / DAY * (bottom - 16);
    for (const hour of [0, 6, 12, 18, 24]) {
      const level = 8 + hour / 24 * (bottom - 16);
      svg(axes, "line", { class: "grid", x1: LEFT, x2: W, y1: level, y2: level });
      svg(axes, "text", { x: LEFT - 10, y: level + 4, "text-anchor": "end" }, `${hour}:00`);
    }
    timeLabels(axes, from, to, x, H - 6, W);
    const ring = svg(axes, "circle", { class: "ring", r: 0 });

    const context = canvas.getContext("2d"), light = lights.getContext("2d");
    light.scale(scale, scale);
    // The browser calculates the colors of the theme.
    const probe = root.appendChild(html("i"));
    const colors = [...data.languages.map((_, i) => color(i)), "var(--other)"].map(value => {
      probe.style.color = value;
      return getComputedStyle(probe).color;
    });
    probe.remove();
    const dark = matchMedia("(prefers-color-scheme: dark)").matches;
    const strength = Math.min(.8, Math.max(.22, 14 / Math.sqrt(shown.length)));
    const crowd = Math.min(1, Math.max(.45, 30 / Math.sqrt(shown.length)));
    const dots = shown.map(commit => ({
      commit, x: x(commit[0]), y: y(commit[0]),
      r: Math.min(30, 1.3 + Math.sqrt(commit[1] + commit[2]) * .42 * crowd),
      color: colors[commit[5] < 0 || commit[5] == null ? colors.length - 1 : commit[5]],
    }));
    // Overlapping dots glow in the dark and get darker on paper.
    lights.style.mixBlendMode = dark ? "screen" : "multiply";
    light.globalCompositeOperation = dark ? "lighter" : "source-over";
    const disc = (context, dot, r, alpha) => {
      context.fillStyle = dot.color;
      context.globalAlpha = clamp(alpha, 0, 1);
      context.beginPath();
      context.arc(dot.x, dot.y, Math.max(0, r), 0, 7);
      context.fill();
    };
    const usual = dot => dot.r > 6 ? strength * .55 : strength;
    // In a long history only the larger ones get their own entrance.
    const plain = dots.length > 4000 ? dots.map(dot => dot.r).sort((a, b) => b - a)[2500] : 0;
    const reach = clamp(110 * Math.sqrt(4000 / dots.length), 40, 110);
    const pointer = { x: 0, y: 0, light: 0, inside: false };
    let next = 0, young = [], frame = 0, before = 0;
    const loop = now => {
      const step = Math.min(.05, (now - before) / 1000);
      before = now;
      light.clearRect(0, 0, W, H);
      young = young.filter(({ dot, start }) => {
        const age = (now - start) / 650, rest = 1 - age;
        if (age >= 1) return void disc(context, dot, dot.r, usual(dot));
        disc(light, dot, dot.r * spring(Math.max(0, age)), usual(dot) + rest * rest * .45);
        disc(light, dot, dot.r * (1 + rest * .6) + 2 * rest, rest * rest * .2);
        if (dot.r > 8) {
          light.strokeStyle = dot.color;
          light.lineWidth = 1.5;
          light.globalAlpha = rest * rest * .8;
          light.beginPath();
          light.arc(dot.x, dot.y, dot.r + Math.min(dot.r * 2, 28) * slowEnd(Math.max(0, age)), 0, 7);
          light.stroke();
        }
        return true;
      });
      pointer.light = mix(pointer.inside ? 1 : 0, pointer.light, Math.exp(-9 * step));
      if (pointer.light > .01) {
        for (const dot of around(pointer.x, pointer.y, reach)) {
          const near = (1 - Math.hypot(dot.x - pointer.x, dot.y - pointer.y) / reach) * pointer.light;
          if (near <= 0) continue;
          disc(light, dot, dot.r * (1 + near * .35), near * .75);
          disc(light, dot, dot.r + 7 * near, near * near * .3);
        }
      }
      frame = young.length || pointer.light > .01 ? requestAnimationFrame(loop) : 0;
      if (!frame) moving.delete(glow);
    };
    const glow = {
      stop: () => { cancelAnimationFrame(frame); frame = 0; moving.delete(glow); },
      finish: () => { for (const { dot } of young) disc(context, dot, dot.r, usual(dot)); young = []; light.clearRect(0, 0, W, H); glow.stop(); },
    };
    const wake = () => {
      if (frame) return;
      moving.add(glow);
      before = performance.now();
      frame = requestAnimationFrame(loop);
    };
    /** `still` means that they are there at once. */
    const paintUntil = (until, still) => {
      if (!next || until < (dots[next - 1]?.commit[0] ?? 0)) {
        next = 0;
        young = [];
        context.setTransform(scale, 0, 0, scale, 0, 0);
        context.clearRect(0, 0, W, H);
        context.globalCompositeOperation = dark ? "lighter" : "multiply";
      }
      const start = performance.now();
      for (; next < dots.length && dots[next].commit[0] <= until; next++) {
        const dot = dots[next];
        if (still || dot.r < plain || young.length > 2000) disc(context, dot, dot.r, usual(dot));
        else young.push({ dot, start });
      }
      if (young.length) wake();
    };
    // Only the dots close to the pointer have to be compared.
    const cells = new Map(), cell = (x, y) => `${Math.floor(x / 40)},${Math.floor(y / 40)}`;
    for (const dot of dots) {
      const key = cell(dot.x, dot.y);
      if (!cells.has(key)) cells.set(key, []);
      cells.get(key).push(dot);
    }
    const around = (x, y, reach) => {
      const found = [];
      for (let left = Math.floor((x - reach) / 40); left <= (x + reach) / 40; left++) {
        for (let top = Math.floor((y - reach) / 40); top <= (y + reach) / 40; top++) found.push(...cells.get(`${left},${top}`) ?? []);
      }
      return found;
    };
    const nearest = event => {
      const box = canvas.getBoundingClientRect(), px = event.clientX - box.left, py = event.clientY - box.top;
      let best = null, close = Infinity;
      for (const dot of around(px, py, 40)) {
        const distance = Math.hypot(dot.x - px, dot.y - py) - dot.r;
        if (distance < close) [best, close] = [dot, distance];
      }
      return close < 12 ? best : null;
    };
    canvas.addEventListener("pointermove", event => {
      const dot = nearest(event), box = canvas.getBoundingClientRect();
      Object.assign(pointer, { x: event.clientX - box.left, y: event.clientY - box.top, inside: true });
      wake();
      canvas.style.cursor = dot && data.web ? "pointer" : "";
      ring.setAttribute("r", dot ? dot.r + 3 : 0);
      if (!dot) return hide();
      ring.setAttribute("cx", dot.x);
      ring.setAttribute("cy", dot.y);
      const [t, added, removed, , subject, language] = dot.commit;
      const rows = [["var(--added)", "Added", full(added)], ["var(--removed)", "Removed", full(removed)]];
      tip(event.clientX, event.clientY, when(t, TIME) + (language >= 0 ? `, mostly ${data.languages[language]}` : ""), rows, subject);
    });
    canvas.addEventListener("pointerleave", () => { pointer.inside = false; ring.setAttribute("r", 0); hide(); });
    canvas.addEventListener("click", event => {
      const dot = nearest(event);
      if (dot && data.web) open(data.web + dot.commit[3], "_blank", "noreferrer");
    });
    return paintUntil;
  }

  function drawChanges(from, to, shown, zoom) {
    const { unit, list, find } = buckets(from, to);
    for (const [t, added, removed] of shown) {
      const bucket = find(t);
      if (bucket) { bucket.added += added; bucket.removed += removed; bucket.commits++; }
    }
    changesTitle.textContent = `Changes per ${unit}`;
    const H = 260, [chart, W] = drawing(changes, H, "Lines added and removed");
    const most = largest(list.map(bucket => bucket.removed)), marks = ticks(Math.max(largest(list.map(bucket => bucket.added)), most), 3);
    const top = marks.at(-1), step = marks[1], bottom = Math.ceil(most / step) * step;
    const y = v => 18 + (top - v) / (top + bottom) * (H - 50), slot = (W - LEFT) / list.length, wide = Math.max(1, Math.min(28, slot * .72));
    for (let v = -bottom; v <= top; v += step) {
      svg(chart, "line", { class: "grid", x1: LEFT, x2: W, y1: y(v), y2: y(v) });
      svg(chart, "text", { x: LEFT - 10, y: y(v) + 4, "text-anchor": "end" }, short(v));
    }
    const label = bucket => unit === "hour" ? when(bucket.t, TIME) : unit === "month" ? when(bucket.t, { month: "long", year: "numeric" }) : (unit === "week" ? "Week of " : "") + when(bucket.t, DATE);
    const peak = list.reduce((a, b) => b.added > a.added ? b : a);
    const together = svg(chart, "g"), groups = list.map((bucket, i) => {
      const middle = LEFT + slot * (i + .5), left = middle - wide / 2;
      const group = svg(together, "g", { class: "mark change", style: `outline: none; --i: ${1 - i / list.length}` });
      svg(group, "rect", { class: "hit", x: LEFT + slot * i, y: 0, width: slot, height: H - 26 });
      const bar = (value, color, sign) => {
        if (!value) return;
        const start = y(0) - sign, h = Math.max(1, Math.abs(y(sign * value) - y(0)) - 1), r = Math.min(4, h, wide / 2);
        svg(group, "path", { class: "bar", style: `transform-origin: 0 ${y(0)}px`, fill: color, d: `M${left} ${start}v${-sign * (h - r)}q0 ${-sign * r} ${r} ${-sign * r}h${wide - 2 * r}q${r} 0 ${r} ${sign * r}v${sign * (h - r)}z` });
      };
      bar(bucket.added, "var(--added)", 1);
      bar(bucket.removed, "var(--removed)", -1);
      if (bucket === peak && bucket.added) {
        const end = middle > W - 30 ? { x: W, "text-anchor": "end" } : { x: Math.max(middle, LEFT + 20), "text-anchor": "middle" };
        svg(group, "text", { class: "strong", y: y(bucket.added) - 6, ...end }, full(bucket.added));
      }
      if (bucket.commits) hover(group, `${label(bucket)}: ${full(bucket.added)} added, ${full(bucket.removed)} removed`, (px, py) =>
        tip(px, py, label(bucket), [["var(--added)", "Added", full(bucket.added)], ["var(--removed)", "Removed", full(bucket.removed)], [null, "Commits", full(bucket.commits)]]));
      return group;
    });
    timeLabels(chart, from, to, t => LEFT + (t - from) / (to - from) * (W - LEFT), H - 6, W);
    let at = 0;
    const rows = list.map(bucket => {
      while (at < data.growth.length && data.growth[at][0] < bucket.end) at++;
      const size = data.growth[at - 1] ?? [0, ...data.languages.map(() => 0)];
      return [label(bucket), full(bucket.commits), full(bucket.added), full(bucket.removed), ...size.slice(1).map(full)];
    });
    fillTable(table, [unit[0].toUpperCase() + unit.slice(1), "Commits", "Added", "Removed", ...data.languages], rows.filter((_, i) => list[i].commits).reverse().slice(0, 500));
    const paint = until => groups.forEach((group, i) => group.classList.toggle("on", list[i].t <= until));
    if (zoom) chart.classList.add("fresh");
    // So many at the same time only move together.
    if (zoom && groups.length > 70) {
      paint(to);
      together.style.transformOrigin = `0 ${y(0)}px`;
      together.animate([{ transform: "scaleY(0)" }, { transform: "none" }], { duration: 600, easing: EASE });
    } else if (zoom) {
      // The browser has to see them without a height first.
      chart.getBoundingClientRect();
    }
    return until => {
      // Only a new range starts with the newest, otherwise the time decides.
      if (until < to) chart.classList.remove("fresh");
      paint(until);
    };
  }

  function drawCalendar(motion) {
    const counts = new Map();
    for (const [t] of data.commits) {
      const day = Math.floor(t / DAY);
      counts.set(day, (counts.get(day) ?? 0) + 1);
    }
    const newest = new Date(end * 1000).getUTCFullYear(), oldest = new Date(first * 1000).getUTCFullYear();
    // As many years as the clock next to it is high.
    const count = Math.min(3, newest - oldest + 1), last = Math.min(newest, Math.max(oldest + count - 1, year ?? newest));
    const go = (by, text, name) => {
      const button = html("button", { type: "button", "aria-label": name }, text);
      button.disabled = last + by < oldest + count - 1 || last + by > newest;
      button.addEventListener("click", () => { year = last + by; drawCalendar("now"); });
      return button;
    };
    years.replaceChildren(...(oldest + count - 1 < newest ? [go(-1, "‹", "Earlier"), go(1, "›", "Later")] : []));
    const width = Math.max(280, calendar.clientWidth), size = Math.min(13, (width - 38) / 54), high = size * 7 + 20;
    forget(calendar.firstElementChild);
    const [chart] = drawing(calendar, count * high + 4, `Commits per day until ${last}`);
    const start = year => Date.UTC(year, 0) / 1000 / DAY;
    const most = largest([...counts].filter(([day]) => day >= start(last - count + 1) && day < start(last + 1)).map(([, n]) => n));
    for (let row = 0; row < count; row++) {
      const year = last - row, top = row * high + 16, offset = weekday(start(year) * DAY);
      svg(chart, "text", { class: "strong", x: 0, y: top + size * .8 }, String(year));
      for (let day = start(year); day < start(year + 1); day++) {
        const n = counts.get(day) ?? 0, place = day - start(year) + offset, x = 38 + Math.floor(place / 7) * size;
        const date = new Date(day * DAY * 1000), every = size < 8 ? 3 : 1;
        if (row === 0 && date.getUTCDate() === 1 && date.getUTCMonth() % every === 0) svg(chart, "text", { x, y: 10 }, when(day * DAY, { month: "short" }));
        const fill = n ? `color-mix(in oklab, var(--c0) ${Math.round(28 + 72 * n / most)}%, var(--bg))` : "color-mix(in oklab, var(--ink) 6%, var(--bg))";
        const box = svg(chart, "rect", { x, y: top + place % 7 * size, width: size - 2, height: size - 2, rx: size / 5, fill });
        if (!n) continue;
        box.classList.add("mark", "step");
        box.style.setProperty("--i", (Math.floor(place / 7) / 53).toFixed(2));
        const name = when(day * DAY, { day: "numeric", month: "long", year: "numeric" });
        hover(box, `${name}: ${plural(n, "commit")}`, (x, y) => tip(x, y, name, [[null, "Commits", full(n)]]));
      }
    }
    if (motion) wave(chart, motion === "wait");
  }

  function drawClock(shown, wait) {
    const hours = Array(24).fill(0), days = Array(7).fill(0);
    for (const [t] of shown) { hours[Math.floor(t % DAY / HOUR)]++; days[weekday(t)]++; }
    const best = hours.indexOf(largest(hours));
    busiest.textContent = shown.length ? `Most often between ${best}:00 and ${best + 1}:00` : "No commits in this time range";
    const H = 250, [chart, W] = drawing(clock, H, "Commits by hour and by weekday");
    const R = Math.min(104, W * .25), inner = R / 3, cx = R + 26, cy = H / 2, most = Math.max(1, largest(hours));
    const point = (angle, r) => `${(cx + Math.sin(angle) * r).toFixed(2)} ${(cy - Math.cos(angle) * r).toFixed(2)}`;
    for (const r of [inner, R]) svg(chart, "circle", { class: "grid", cx, cy, r, fill: "none" });
    const parts = hours.map((count, hour) => {
      const part = svg(chart, "path", { class: "mark", fill: "var(--c0)" }), name = `${hour}:00 to ${hour + 1}:00`;
      if (count) hover(part, `${name}: ${plural(count, "commit")}`, (x, y) => tip(x, y, name, [[null, "Commits", full(count)]]));
      return part;
    });
    [["0", 0, -R - 7], ["6", R + 8, 4], ["12", 0, R + 17], ["18", -R - 8, 4]].forEach(([text, dx, dy]) =>
      svg(chart, "text", { x: cx + dx, y: cy + dy, "text-anchor": dx > 0 ? "start" : dx < 0 ? "end" : "middle" }, text));
    const left = cx + R + 44, room = W - left - 92, peak = Math.max(1, largest(days));
    const bars = days.map((count, day) => {
      const y = cy - 98 + day * 30;
      svg(chart, "text", { x: left, y: y + 12 }, WEEKDAYS[day]);
      return [svg(chart, "rect", { x: left + 36, y, height: 16, rx: 4, fill: "var(--c0)" }), svg(chart, "text", { class: "strong", y: y + 12 }, full(count))];
    });
    const goal = [...hours.map(count => count / most), ...days.map(count => count / peak)], start = wait || !turned ? goal.map(() => 0) : turned;
    const pose = part => {
      // One after the other, around the clock and down the week.
      turned = goal.map((size, i) => mix(start[i], size, slowEnd(clamp(part * 1.7 - (i < 24 ? i / 24 : (i - 24) / 7) * .7, 0, 1))));
      parts.forEach((part, hour) => {
        const a = (hour + .08) / 24 * 2 * Math.PI, b = (hour + .92) / 24 * 2 * Math.PI;
        // The area of a part shows its number, not the length.
        const r = Math.sqrt(inner ** 2 + (R ** 2 - inner ** 2) * turned[hour]);
        part.setAttribute("d", turned[hour] ? `M${point(a, inner)}L${point(a, r)}A${r} ${r} 0 0 1 ${point(b, r)}L${point(b, inner)}A${inner} ${inner} 0 0 0 ${point(a, inner)}Z` : "");
      });
      bars.forEach(([bar, text], day) => {
        const width = turned[24 + day] ? Math.max(2, room * turned[24 + day]) : 0;
        bar.setAttribute("width", width);
        text.setAttribute("x", left + 44 + width);
      });
    };
    const same = goal.every((size, i) => size === start[i]);
    if (calm() || same) return pose(1);
    if (!wait) return void tween(700, pose, part => part);
    pose(0);
    whenSeen(clock, still => still ? pose(1) : tween(1100, pose, part => part));
  }

  function fillTable(node, names, rows) {
    const line = (cells, kind) => html("tr", {}, ...cells.map(cell => cell instanceof Node ? cell : html(kind, {}, cell)));
    node.replaceChildren(html("thead", {}, line(names, "th")), html("tbody", {}, ...rows.map(cells => line(cells, "td"))));
  }

  function drawLargest(shown, motion) {
    const rows = [...shown].sort((a, b) => b[1] + b[2] - a[1] - a[2]).slice(0, 10).map(([t, added, removed, id, subject]) => [
      when(t, TIME),
      html("td", {}, data.web ? html("a", { href: data.web + id, target: "_blank", rel: "noreferrer" }, subject) : subject),
      signed("+", added), signed("−", removed),
    ]);
    fillTable(commits, ["Time", "Commit", "Added", "Removed"], rows);
    commits.querySelectorAll("tbody tr").forEach((row, i) => {
      row.classList.add("step");
      row.style.setProperty("--i", i / 10);
    });
    if (motion) wave(commits, motion === "wait");
  }

  /**
   * Folders and files of the open folder. `motion` has the tile that was opened,
   * or the name of the folder that was closed, or waits for the first look.
   */
  function drawMap(motion = {}) {
    let node = tree;
    const steps = [html("button", { type: "button" }, data.name)];
    for (const name of folder) {
      node = node.children.find(child => child.name === name && child.children) ?? node;
      steps.push(html("button", { type: "button" }, name));
    }
    steps.forEach((button, i) => button.addEventListener("click", () => {
      const closed = folder[i];
      folder = folder.slice(0, i);
      drawMap({ closed });
    }));
    path.replaceChildren(...steps.flatMap((button, i) => i ? ["/", button] : [button]), html("span", {}, `${plural(node.count ?? 1, "file")}, ${plural(node.size, "line")}`));
    forget(map.firstElementChild);
    const old = map.firstElementChild, H = 560, [chart, W] = drawing(map, H, "Files by number of lines");
    let group;
    const fits = (text, width, size) => text.length * size * .58 < width - 10;
    const tile = (box, item, strength, parts) => {
      const w = Math.max(.5, box.w - 2), h = Math.max(.5, box.h - 2);
      const shape = svg(group, "rect", { class: "mark", x: box.x, y: box.y, width: w, height: h, rx: Math.min(4, w / 4, h / 4), fill: `color-mix(in oklab, ${color(item.language)} ${strength}%, var(--bg))` });
      const place = [...parts, item.name].join("/");
      const about = item.children ? `${plural(item.count, "file")}, ${plural(item.size, "line")}` : plural(item.size, "line");
      hover(shape, `${place}: ${about}`, (x, y) => tip(x, y, place, [[color(item.language), item.children ? plural(item.count, "file") : data.languages[item.language], plural(item.size, "line")]]));
      return shape;
    };
    const enter = (shape, box, names) => {
      shape.classList.add("open");
      const go = () => { hide(); folder = [...folder, ...names]; drawMap({ opened: box }); };
      shape.addEventListener("click", go);
      shape.addEventListener("keydown", event => { if (event.key === "Enter") go(); });
    };
    const boxes = treemap(node.children ?? [node], 0, 0, W, H);
    for (const box of boxes) {
      group = svg(chart, "g", { class: "step", style: `--i: ${((box.x / W + box.y / H) / 2).toFixed(2)}` });
      const { item } = box, inside = item.children && box.w > 30 && box.h > 34;
      const shape = tile(box, item, inside ? 24 : 46, folder);
      if (item.children) enter(shape, box, [item.name]);
      if (inside) {
        for (const part of treemap(item.children, box.x + 4, box.y + 22, box.w - 10, box.h - 28)) {
          const shape = tile(part, part.item, part.item.children ? 40 : 50, [...folder, item.name]);
          enter(shape, box, [item.name]);
          if (part.h > 20 && fits(part.item.name, part.w, 11.5)) svg(group, "text", { class: "file", x: part.x + 6, y: part.y + 15 }, part.item.name);
        }
      }
      const size = short(item.size), long = fits(`${item.name}   ${size}`, box.w, 12);
      if (box.h > 20 && fits(item.name, box.w, 12)) svg(group, "text", { class: "strong folder", x: box.x + 7, y: box.y + 15 }, item.name);
      if (box.h > 20 && long) svg(group, "text", { class: "folder", x: box.x + box.w - 9, y: box.y + 15, "text-anchor": "end" }, size);
    }
    if (motion.wait) wave(chart, true);
    const { opened = boxes.find(({ item }) => item.children && item.name === motion.closed) } = motion;
    if (!opened || !old || calm()) return;
    // Both views move together, as if the camera did. A tiny tile counts as a larger one.
    const w = Math.max(opened.w, W / 14), h = Math.max(opened.h, H / 14);
    const x = clamp(opened.x + (opened.w - w) / 2, 0, W - w), y = clamp(opened.y + (opened.h - h) / 2, 0, H - h);
    const far = `translate(${x}px, ${y}px) scale(${w / W}, ${h / H})`, close = `scale(${W / w}, ${H / h}) translate(${-x}px, ${-y}px)`;
    const timing = { duration: 460, easing: "cubic-bezier(.3, .7, .1, 1)" };
    old.classList.add("leaves");
    old.setAttribute("aria-hidden", "true");
    if (motion.closed) chart.after(old);
    else chart.before(old);
    chart.animate([{ transform: motion.closed ? close : far, opacity: 0 }, { opacity: 1, offset: .5 }, { transform: "none", opacity: 1 }], timing);
    old.animate([{ transform: "none", opacity: 1 }, { transform: motion.closed ? far : close, opacity: 0 }], timing).finished.then(() => old.remove(), () => old.remove());
  }

  // ----------------------------------------------------------- everything

  const RANGES = [["All", Infinity], ["Year", 365 * DAY], ["30 days", 30 * DAY], ["7 days", 7 * DAY], ["24 hours", DAY]];

  /** `motion` is "wait" for the first look and "zoom" for another time range. */
  function draw(motion) {
    hide();
    for (const one of [...moving]) one.stop();
    forget(sky, changes, clock, commits);
    if (calm()) motion = undefined;
    if (!data.growth.length || !data.commits.length) return;
    first = Math.min(data.growth[0][0], data.commits[0][0]);
    end = Math.max(data.growth.at(-1)[0], data.commits.at(-1)[0]);
    // Dates of a long history need their year.
    DATE = { day: "numeric", month: "short", ...(end - first > 300 * DAY && { year: "numeric" }) };
    TIME = { ...DATE, hour: "2-digit", minute: "2-digit" };
    if (range !== Infinity && range >= end - first) range = Infinity;
    // Whole days or hours, so that no bar shows only a part of its time.
    const unit = Math.min(range, end - first) <= 2 * DAY ? HOUR : DAY;
    const to = Math.floor(end / unit) * unit + unit, from = range === Infinity ? Math.floor(first / unit) * unit : to - range;
    const shown = data.commits.filter(commit => commit[0] >= from && commit[0] < to);

    const [owner, name] = data.name.includes("/") ? [`${data.name.slice(0, data.name.lastIndexOf("/") + 1)}`, data.name.slice(data.name.lastIndexOf("/") + 1)] : ["", data.name];
    const words = [owner && html("span", {}, owner), name].filter(Boolean);
    const address = data.web?.replace(/(\/-)?\/commit\/$/, "");
    title.replaceChildren(...(address ? [html("a", { href: address, target: "_blank", rel: "noreferrer" }, ...words)] : words));
    const day = t => when(t, { day: "numeric", month: "short", year: "numeric" });
    about.textContent = `${data.branch}, ${day(first)} to ${day(end)}`;

    const play = html("button", { type: "button", class: "play" }, "Play");
    let playing = null;
    play.addEventListener("click", () => {
      if (playing) return playing.finish();
      settle();
      play.classList.add("playing");
      play.lastChild.data = "Stop";
      playing = tween(Math.min(12000, 5000 + shown.length), part => {
        reveal(part === 1 ? to : mix(from, to, part));
        play.style.setProperty("--part", part);
        if (part < 1) return;
        playing = null;
        play.classList.remove("playing");
        play.lastChild.data = "Play";
      }, slowEnds);
    });
    const choices = RANGES.filter(([, length]) => length === Infinity || length < end - first).map(([text, length]) => {
      const button = html("button", { type: "button", "aria-pressed": length === range }, text);
      button.addEventListener("click", () => {
        if (length === range) return;
        range = length;
        draw("zoom");
      });
      return button;
    });
    const chosen = () => ranges.querySelector("[aria-pressed=true]"), was = chosen()?.getBoundingClientRect();
    ranges.replaceChildren(play, ...(choices.length > 1 ? choices : []));
    if (motion === "zoom" && was && chosen()) {
      const is = chosen().getBoundingClientRect();
      chosen().animate([{ transform: `translate(${was.left - is.left}px, ${was.top - is.top}px)`, width: `${was.width}px` }, { transform: "none", width: `${is.width}px` }], { duration: 380, easing: EASE, pseudoElement: "::before" });
    }
    languages.replaceChildren(...data.languages.map((name, i) => swatch(color(i), name)));

    // Sums up to every commit, for the numbers while the history plays.
    let added = 0, removed = 0, days = 0, before = -1;
    const sums = shown.map(([t, plus, minus]) => {
      const day = Math.floor(t / DAY);
      if (day !== before) { days++; before = day; }
      return [added += plus, removed += minus, days];
    });
    const values = ["Lines of code", "Commits", "Lines added", "Lines removed", "Days with commits"].map(name => {
      const value = html("b");
      return [value, html("div", {}, value, html("span", {}, name))];
    });
    numbers.replaceChildren(...values.map(value => value[1]));
    const write = numbers => {
      counted = numbers;
      const [size, commits, added, removed, days] = numbers.map(Math.round);
      [full(size), full(commits), signed("+", added), signed("−", removed), full(days)].forEach((text, i) => { values[i][0].textContent = text; });
    };
    const count = until => {
      const at = until >= to ? shown.length : shown.findIndex(commit => commit[0] > until), commits = at < 0 ? shown.length : at;
      const size = data.growth[data.growth.findLastIndex(point => point[0] <= until)];
      return [size ? sum(size.slice(1)) : 0, commits, ...(sums[commits - 1] ?? [0, 0, 0])];
    };
    // Only what is on the screen moves.
    const [near, above, below] = [growth, sky, changes].map(node => {
      const { top, bottom } = node.getBoundingClientRect();
      return motion === "zoom" && bottom > 0 && top < innerHeight ? seen : null;
    });
    const old = counted, lines = drawGrowth(from, to, near), dots = drawSky(from, to, shown, above), bars = drawChanges(from, to, shown, below);
    reveal = (until, still) => {
      for (const part of [lines, dots, bars]) part(until, still);
      write(count(until));
    };
    if (motion === "wait") {
      reveal(from - 1, true);
      const run = (parts, duration) => tween(duration, part => parts.forEach(paint => paint(part === 1 ? to : mix(from, to, part))), slowEnds);
      run([lines, until => write(count(until))], 1900);
      for (const [node, paint] of [[sky, dots], [changes, bars]]) whenSeen(node, still => still ? paint(to, true) : run([paint], 1700));
    } else {
      reveal(to, true);
      const goal = count(to);
      if (old && !calm() && old.some((number, i) => number !== goal[i])) tween(700, part => write(goal.map((number, i) => part === 1 ? number : mix(old[i], number, part))));
    }
    // It always shows whole years.
    if (motion !== "zoom") drawCalendar(motion);
    drawClock(shown, motion === "wait");
    drawLargest(shown, motion === "wait" ? motion : motion && "now");
  }

  function show(next, { animate = false } = {}) {
    data = next;
    tree = folders(data.files);
    draw(animate ? "wait" : undefined);
    drawMap({ wait: animate && !calm() });
  }
  show(data, { animate });

  let width = innerWidth;
  const resize = () => { if (innerWidth !== width) { width = innerWidth; draw(); drawMap(); } };
  addEventListener("resize", resize);
  const theme = matchMedia("(prefers-color-scheme: dark)"), repaint = () => draw();
  theme.addEventListener("change", repaint);
  addEventListener("beforeprint", settle);
  return {
    show,
    close: () => {
      for (const one of [...moving]) one.stop();
      arrival.disconnect();
      removeEventListener("resize", resize);
      removeEventListener("beforeprint", settle);
      theme.removeEventListener("change", repaint);
      root.replaceChildren();
    },
  };
}
