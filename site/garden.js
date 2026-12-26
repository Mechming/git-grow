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
  const cells = (tag, ...texts) => html("tr", {}, ...texts.map(text => html(tag, {}, text)));
  const table = html("details", {}, html("summary", {}, "Show as a table"), html("div", { class: "scroll" }, html("table", {},
    cells("th", data.period[0].toUpperCase() + data.period.slice(1), "Commits", "Net lines", "Added", "Removed", ...(data.hidden ? ["Private contributions"] : [])),
    ...data.flowers.toReversed().map(flower => cells("td", flower.label, number(flower.commits), number(net(flower)), number(flower.added), number(flower.removed), ...(data.hidden ? [number(flower.hidden)] : []))))));
  const page = html("div", { class: "dashboard garden" },
    html("div", { class: "bed" }, about, field, spoken),
    html("div", { class: "below" },
      html("p", {}, `${dot}, one flower per ${data.period}${data.private ? ", mostly from private repositories" : ""}. Touch a flower, or click to shake it.`),
      html("div", { class: "controls" }, again)),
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
      return { language, far, angle, x: 0, y: 0, vx: 0, vy: 0 };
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
    choose(under(x, y));
    wake();
  });
  canvas.addEventListener("pointerleave", () => { pointer.inside = false; choose(null); });
  canvas.addEventListener("pointerdown", event => {
    const seed = under(...place(event));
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

  function draw(time, calm) {
    context.setTransform(scale, 0, 0, scale, EDGE * scale, EDGE * scale);
    context.clearRect(-EDGE, -EDGE, width + 2 * EDGE, height + EDGE);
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
        if (part <= 0) return;
        const [x, y] = spot(seed, dot, hx, hy);
        // Nobody knows what is in the private ones.
        const empty = dot.language === PRIVATE;
        context.beginPath();
        context.arc(x + dot.x, y + dot.y, Math.max(.4, size - (empty ? .6 : 0)) * part, 0, 7);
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
    if (!calm) fly(clamp((time - end * .6) / 2, 0, 1), time);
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

  again.addEventListener("click", () => { start = null; choose(null); wake(); });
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
