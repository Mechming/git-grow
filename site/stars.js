// The commits behind the title. They light up one after the other, then they
// float and react to the pointer, which shows what each one is. The processor
// moves them, WebGL draws them.

import { full, when } from "./dashboard.js";

const DAY = 86400;

/** Seconds until all commits are there, and how long each one needs. */
const HISTORY = 4.5, BIRTH = 1.3;
/** How far the light of the pointer reaches, in pixels. */
const REACH = 210;
/** Pixels in a second and seconds of the wave after a click. */
const WAVE = 760, WAVE_LIFE = 1.5;
/** Free space above and below the commits. The years are below. */
const TOP = 30, BOTTOM = 72;
/** Numbers for each shape, see the inputs of the shader. */
const SIZE = 9;

const VERTEX = `#version 300 es
in vec2 corner;
in vec4 place;  // x, y, radius, reach of the glow
in vec4 look;   // strength of the body, strength of the glow, hollow, white
in float color;
uniform vec2 size;
uniform vec3 colors[6];
out vec2 at;
flat out vec4 body, light;
flat out vec3 tint;
void main() {
  at = corner * (place.z + place.w + 1.);
  body = place;
  light = look;
  tint = colors[int(color)];
  vec2 spot = (place.xy + at) / size * 2. - 1.;
  gl_Position = vec4(spot.x, -spot.y, 0, 1);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec2 at;
flat in vec4 body, light;
flat in vec3 tint;
uniform float pixel, dark;
out vec4 result;
void main() {
  float far = length(at), radius = body.z;
  float disc = clamp((radius - far) / pixel + .5, 0., 1.);
  // Large ones are like glass: clear inside, with a bright edge. Rings are only an edge.
  disc *= mix(1., pow(min(far / max(radius, .01), 1.), light.z < 1. ? 3. : clamp(radius * .7, 3., 18.)), light.z);
  float glow = pow(clamp(1. - max(far - radius, 0.) / body.w, 0., 1.), 3.) * (far < radius ? 1. - light.z : 1.);
  float strength = disc * light.x + glow * light.y;
  // Without this noise a wide glow has visible steps.
  strength += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - .5) / 200. * step(.001, strength);
  strength = clamp(strength, 0., 1.);
  // On a dark page the light adds up, on a bright one the color covers it.
  result = vec4(mix(tint, vec3(1), light.w * dark * disc) * strength, strength * (1. - dark));
}`;

/** Slow at the start and at the end. */
const born = part => HISTORY * (part + .6 * Math.sin(2 * Math.PI * part) / (2 * Math.PI));
/** Grows a little too far and comes back. */
const spring = part => 1 + 2.7 * (part - 1) ** 3 + 1.7 * (part - 1) ** 2;
/** Moves a value closer to another one, the same way for all frame rates. */
const closer = (from, to, speed, step) => to + (from - to) * Math.exp(-speed * step);

const dark = matchMedia("(prefers-color-scheme: dark)");
/** Red, green and blue of the languages on this page, the last one is for all others. */
function colors() {
  const probe = document.body.appendChild(document.createElement("i"));
  const found = [0, 1, 2, 3, 4, -1].map(i => {
    probe.style.color = i < 0 ? "var(--other)" : `var(--c${i})`;
    return getComputedStyle(probe).color.match(/[\d.]+/g).slice(0, 3).map(Number);
  });
  probe.remove();
  return found;
}
/** How large the dots are on small screens. */
const shrink = width => Math.min(1, .35 + width / 1400);

/**
 * Whether a graphics card draws. Otherwise the processor does it, which takes all
 * of its time, for example in virtual machines.
 */
function fast() {
  const gl = document.createElement("canvas").getContext("webgl2", { failIfMajorPerformanceCaveat: true });
  if (!gl) return false;
  const about = gl.getExtension("WEBGL_debug_renderer_info");
  const card = gl.getParameter(about ? about.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
  gl.getExtension("WEBGL_lose_context")?.loseContext();
  return !/swiftshader|llvmpipe|softpipe|software|basic render/i.test(card);
}
/** Without a graphics card there is a still picture. */
function picture(canvas, dots, words) {
  const context = canvas.getContext("2d");
  const draw = () => {
    const { clientWidth: width, clientHeight: height } = canvas, scale = devicePixelRatio || 1, found = colors();
    [canvas.width, canvas.height] = [width * scale, height * scale];
    context.scale(scale, scale);
    context.globalAlpha = .5;
    context.globalCompositeOperation = dark.matches ? "lighter" : "multiply";
    words.arrange(width, height);
    for (const dot of dots) {
      context.fillStyle = `rgb(${found[dot.color]})`;
      context.beginPath();
      context.arc(dot.homeX, dot.homeY, dot.r * shrink(width), 0, 7);
      context.fill();
    }
    words.move(Infinity);
  };
  new ResizeObserver(draw).observe(canvas);
  dark.addEventListener("change", draw);
}

const lines = ([, added, removed]) => `+${full(added)} \u2212${full(removed)}`;
const add = (parent, name, text = "", className = "") => parent.appendChild(Object.assign(document.createElement(name), { textContent: text, className }));

/** The words around the dots: the years, the largest commits and the one at the pointer. */
function texts(area, dots, { languages }) {
  const marks = area.querySelector("#marks"), years = area.querySelector("#years"), middle = area.querySelector(".words");
  const largest = [...dots].sort((a, b) => b.size - a.size).slice(0, 30);
  const card = add(area, "div", "", "tip commit");
  card.setAttribute("aria-hidden", "true");
  /** Whether two boxes have at least `gap` pixels between them. */
  const apart = (a, b, gap) => a.x > b.x + b.w + gap || b.x > a.x + a.w + gap || a.y > b.y + b.h + gap || b.y > a.y + a.h + gap;
  const box = node => ({ x: node.offsetLeft, y: node.offsetTop, w: node.offsetWidth, h: node.offsetHeight });
  let placed = [], ticks = [], title = null, shown = null, width = 0, height = 0, cardX = 0, cardY = 0, cardWidth = 0, cardHeight = 0;

  function arrange(...size) {
    [width, height] = size;
    title = box(middle);
    for (const dot of dots) {
      dot.homeX = dot.x * width;
      dot.homeY = TOP + dot.y * (height - TOP - BOTTOM);
      dot.quiet = false;
    }
    years.replaceChildren();
    ticks = [];
    let year = 0, free = 8;
    for (const { commit: [time], homeX, born } of dots) {
      const next = new Date(time * 1000).getUTCFullYear();
      if (next <= year) continue;
      year = next;
      if (homeX < free && ticks.length || homeX > width - 40) continue;
      const node = add(years, "span", year);
      node.style.left = `${Math.max(8, homeX)}px`;
      free = homeX + 48;
      ticks.push({ node, born });
    }

    // Each label goes to the side with the fewest dots, or nowhere when there is no space.
    marks.replaceChildren();
    placed = [];
    const small = shrink(width), most = width > 1100 ? 7 : 3;
    const taken = [title];
    const bubble = dot => ({ x: dot.homeX - dot.r * small, y: dot.homeY - dot.r * small, w: dot.r * small * 2, h: dot.r * small * 2 });
    for (const dot of largest) {
      if (placed.length === most) break;
      if (!taken.every(other => apart(bubble(dot), other, 0))) continue;
      const node = add(marks, "p");
      add(node, "b", dot.commit[4]);
      add(node, "span", `${lines(dot.commit)}, ${when(dot.commit[0], { month: "short", year: "numeric" })}`);
      const w = node.offsetWidth, h = node.offsetHeight, r = dot.r * small + 9, { homeX: X, homeY: Y } = dot;
      const spots = [["left", X + r, Y - h / 2], ["right", X - r - w, Y - h / 2], ["center", X - w / 2, Y - r - h], ["center", X - w / 2, Y + r]]
        .map(([align, x, y]) => ({ align, x, y, w, h }))
        .filter(spot => spot.x > 12 && spot.x + w < width - 12 && spot.y > 4 && spot.y + h < height - BOTTOM + 8)
        .filter(spot => taken.every(other => apart(spot, other, 10)) && largest.slice(0, 12).every(other => other === dot || apart(spot, bubble(other), 0)));
      const under = spot => dots.filter(other => other !== dot && !apart(spot, bubble(other), 2));
      const best = spots.map(spot => ({ ...spot, under: under(spot) })).sort((a, b) => a.under.length - b.under.length)[0];
      if (!best) {
        node.remove();
        continue;
      }
      node.style.textAlign = best.align;
      for (const other of best.under) other.quiet = true;
      taken.push(best, bubble(dot));
      placed.push({ node, dot, x: best.x - X, y: best.y - Y, w, h });
    }
  }
  /** The words follow their dots. */
  function move(time) {
    for (const { node, born } of ticks) node.classList.toggle("on", time > born);
    for (const { node, dot, w, h, ...way } of placed) {
      const x = (dot.X ?? dot.homeX) + way.x, y = (dot.Y ?? dot.homeY) + way.y;
      const covered = shown && !apart({ x, y, w, h }, { x: cardX, y: cardY, w: cardWidth, h: cardHeight }, 6);
      node.classList.toggle("on", time > dot.born + BIRTH * .6 && !covered);
      node.style.transform = `translate(${x}px, ${y}px)`;
    }
  }
  /** Tells about a commit, or about none. */
  function tell(dot, step) {
    const fresh = !shown;
    if (dot !== shown) {
      shown = dot;
      card.classList.toggle("on", Boolean(dot));
      if (dot) {
        const [time, added, removed, hash, subject, language] = dot.commit;
        card.replaceChildren();
        add(card, "p", subject, "note");
        const about = add(card, "p");
        add(about, "code", hash.slice(0, 7));
        about.append(when(time, { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }));
        const change = add(card, "p", added + removed ? "" : "No lines of code changed");
        if (added + removed) {
          add(change, "span", `+${full(added)}`).style.color = "var(--added)";
          change.append(" ");
          add(change, "span", `\u2212${full(removed)}`).style.color = "var(--removed)";
          change.append(` lines${language >= 0 ? `, mostly ${languages[language] ?? "other"}` : ""}`);
        }
        [cardWidth, cardHeight] = [card.offsetWidth, card.offsetHeight];
      }
    }
    if (!dot) return;
    // Above the dot, unless that is outside or over the title.
    const gap = dot.r + 16, above = dot.Y - gap - cardHeight, below = dot.Y + gap;
    const toX = Math.max(8, Math.min(width - cardWidth - 8, dot.X - cardWidth / 2));
    const hides = !apart({ x: toX, y: above, w: cardWidth, h: cardHeight }, title, 0) && below + cardHeight < height;
    const toY = above < 4 || hides ? below : above;
    [cardX, cardY] = fresh ? [toX, toY] : [closer(cardX, toX, 22, step), closer(cardY, toY, 22, step)];
    card.style.transform = `translate(${cardX}px, ${cardY}px)`;
  }
  return { arrange, move, tell };
}

/** Shows the commits of stars.json, see build.mjs, in `area` and follows the pointer there. */
export function stars(area, found) {
  const canvas = area.querySelector("canvas"), { commits, web } = found;
  const all = commits.map((commit, i) => {
    const [time, added, removed, , , language] = commit, size = added + removed;
    // The same on every visit.
    const chance = i * .618034 % 1;
    return {
      commit, size, chance,
      // By their number and not by their date, so that they cover the whole width.
      x: i / commits.length, y: time % DAY / DAY, r: Math.min(26, 1.5 + Math.sqrt(size) * .4),
      color: language >= 0 ? Math.min(5, language) : 5,
      born: born(i / commits.length) + chance * .4,
      // The way from its place, its speed and its light.
      dx: 0, dy: 0, vx: 0, vy: 0, heat: 0,
    };
  });
  const words = texts(area, all, found);
  const gl = fast() && canvas.getContext("webgl2", { antialias: false, powerPreference: "low-power" });
  if (!gl) return picture(canvas, all, words);
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const pointer = { x: 0, y: 0, toX: 0, toY: 0, light: 0, inside: false, reads: false, touch: false };
  /** The commit at the pointer. */
  let chosen = null, focus = 0;
  let waves = [], shapes = new Float32Array(0), count = 0;
  let width = 0, height = 0, scale = 1, time = 0, last = 0, frame = 0, visible = false, uniforms;

  function prepare() {
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    gl.useProgram(program);
    uniforms = Object.fromEntries(["size", "colors", "pixel", "dark"].map(name => [name, gl.getUniformLocation(program, name)]));
    const input = (name, length, stride, offset, each) => {
      const place = gl.getAttribLocation(program, name);
      gl.enableVertexAttribArray(place);
      gl.vertexAttribPointer(place, length, gl.FLOAT, false, stride * 4, offset * 4);
      gl.vertexAttribDivisor(place, each);
    };
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    input("corner", 2, 2, 0, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    input("place", 4, SIZE, 0, 1);
    input("look", 4, SIZE, 4, 1);
    input("color", 1, SIZE, 8, 1);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    paint();
  }
  function paint() {
    gl.uniform3fv(uniforms.colors, colors().flat().map(part => part / 255));
    gl.uniform1f(uniforms.dark, dark.matches ? 1 : 0);
  }

  function shape(...numbers) {
    shapes.set(numbers, count++ * SIZE);
  }
  function draw(step) {
    const still = calm.matches;
    time = still ? HISTORY + BIRTH + 1 : time + step;
    const before = [pointer.x, pointer.y];
    pointer.x = closer(pointer.x, pointer.toX, 14, step);
    pointer.y = closer(pointer.y, pointer.toY, 14, step);
    pointer.light = closer(pointer.light, pointer.inside ? 1 : 0, pointer.inside ? 6 : 2.5, step);
    const windX = step ? (pointer.x - before[0]) / step : 0, windY = step ? (pointer.y - before[1]) / step : 0;
    // Fast movements only play with the dots, slow ones read them.
    const reads = pointer.reads && Math.hypot(windX, windY) < 700;
    // The light around the one that is read goes down, so that it stands out.
    focus = closer(focus, chosen ? 1 : 0, 6, step);
    let best = null, close = pointer.touch ? 20 : 11;
    waves = waves.filter(wave => (wave.age += step) < WAVE_LIFE);

    // On small screens they are close together, so each one gives less light.
    const small = shrink(width), reach = REACH * small, dim = Math.min(1, Math.sqrt(width * height / 1e6));
    const needed = (all.length * 2 + 8) * SIZE;
    if (shapes.length < needed) shapes = new Float32Array(needed);
    count = 0;
    if (pointer.light > .01) {
      shape(pointer.x, pointer.y, 0, reach * 1.9, 0, .24 * dim * pointer.light, 0, 0, 0);
      shape(pointer.x, pointer.y, 0, reach * .7, 0, .16 * dim * pointer.light, 0, 0, 0);
    }
    for (const { x, y, age } of waves) {
      const left = (1 - age / WAVE_LIFE) ** 2;
      shape(x, y, age * WAVE, 60, .4 * left, .14 * left, 1, 0, 0);
    }

    const tiltX = still ? 0 : (pointer.x / width - .5) * pointer.light, tiltY = still ? 0 : (pointer.y / height - .5) * pointer.light;
    for (const dot of all) {
      const age = (time - dot.born) / BIRTH;
      if (age <= 0) continue;
      const young = Math.max(0, 1 - age), r = dot.r * small, depth = Math.min(1, dot.r / 14);
      const turn = dot.chance * 6.283, { homeX, homeY } = dot;

      // The pointer pushes them away and takes them along, a wave throws them.
      const awayX = homeX + dot.dx - pointer.x, awayY = homeY + dot.dy - pointer.y, far = Math.hypot(awayX, awayY) || 1;
      const near = Math.max(0, 1 - far / reach) * pointer.light, weight = 1 + depth * 2;
      let warm = near ** .8 * (1 - .65 * focus), pushX = awayX / far * near * near * 320 + windX * near * 1.6, pushY = awayY / far * near * near * 320 + windY * near * 1.6;
      for (const wave of waves) {
        const waveX = homeX - wave.x, waveY = homeY - wave.y, way = Math.hypot(waveX, waveY) || 1;
        const hit = Math.max(0, 1 - Math.abs(way - wave.age * WAVE) / 70) * (1 - wave.age / WAVE_LIFE);
        warm = Math.max(warm, hit * 1.2);
        pushX += waveX / way * hit * 2600;
        pushY += waveY / way * hit * 2600;
      }
      // The one that is read waits.
      if (dot === chosen) {
        [warm, dot.vx, dot.vy] = [1.2, 0, 0];
      } else if (!still) {
        dot.vx = (dot.vx + (pushX / weight - dot.dx * 38) * step) * Math.exp(-5 * step);
        dot.vy = (dot.vy + (pushY / weight - dot.dy * 38) * step) * Math.exp(-5 * step);
        dot.dx += dot.vx * step;
        dot.dy += dot.vy * step;
      }
      // Fast to light up and slow to cool down, so the pointer leaves a trail.
      dot.heat = closer(dot.heat, warm, warm > dot.heat ? 12 : 1.6, step);

      const float = still ? 0 : 1.5 + depth * 4;
      const X = dot.X = homeX + dot.dx + Math.sin(time * .5 + turn) * float - tiltX * (8 + depth * 46);
      const Y = dot.Y = homeY + dot.dy + Math.cos(time * .4 + turn * 3) * float - tiltY * (8 + depth * 46) + young ** 3 * (40 + dot.chance * 70);
      const twinkle = still ? 0 : .5 + .5 * Math.sin(time * (.7 + dot.chance) + turn * 5);
      const heat = Math.min(1.2, dot.heat + young * young), radius = r * spring(Math.min(1, age)) * (1 + heat * .25);
      if (reads && age > .5) {
        // Of all under the pointer the smallest, otherwise the closest. It does not change too easily.
        const edge = Math.hypot(X - pointer.toX, Y - pointer.toY) - radius, distance = (edge < 3 ? r - 100 : edge) - (dot === chosen ? 4 : 0);
        if (distance < close) [best, close] = [dot, distance];
      }
      // Under a label they are darker.
      const quiet = dot.quiet && dot !== chosen ? .35 : 1;
      shape(
        X, Y, radius, (5 + heat * 16) * small + r * .9,
        Math.min(1, age * 4) * (.5 + twinkle * .12 + heat * .4 * dim) * quiet, (.1 + twinkle * .06 + heat * .34) * dim * quiet, Math.max(0, Math.min(.8, (radius - 4) / 8)), heat * .6 * dim, dot.color,
      );
      // Large commits send out a ring.
      if (young && r > 6) shape(X, Y, (1 - young ** 3) * r * 4, 8, young * young * .8, young * young * .2, 1, 0, dot.color);
      if (dot === chosen) shape(X, Y, radius + 5, 6, .95, .2, 1, .7, dot.color);
    }
    chosen = best;
    area.style.cursor = chosen && web ? "pointer" : "";
    words.move(time);
    words.tell(chosen, step);

    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.bufferData(gl.ARRAY_BUFFER, shapes.subarray(0, count * SIZE), gl.STREAM_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
  }

  function next(now) {
    // After a break it goes on where it was.
    const step = Math.min(.034, (now - last) / 1000);
    last = now;
    draw(Math.max(0, step));
    frame = requestAnimationFrame(next);
  }
  function run() {
    cancelAnimationFrame(frame);
    last = performance.now();
    if (visible && width && !gl.isContextLost()) frame = requestAnimationFrame(next);
  }

  function fit() {
    [width, height, scale] = [canvas.clientWidth, canvas.clientHeight, Math.min(2, devicePixelRatio || 1)];
    if (!width || gl.isContextLost()) return;
    [canvas.width, canvas.height] = [Math.round(width * scale), Math.round(height * scale)];
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(uniforms.size, width, height);
    gl.uniform1f(uniforms.pixel, 1 / scale);
    words.arrange(width, height);
    // Now, because the new size made it empty.
    draw(0);
    run();
  }

  prepare();
  new ResizeObserver(fit).observe(canvas);
  // It rests while nobody can see it.
  new IntersectionObserver(([{ isIntersecting }]) => { visible = isIntersecting; run(); }).observe(canvas);
  dark.addEventListener("change", paint);
  canvas.addEventListener("webglcontextlost", event => { event.preventDefault(); cancelAnimationFrame(frame); });
  canvas.addEventListener("webglcontextrestored", () => { prepare(); fit(); });

  const follow = event => {
    const { left, top } = canvas.getBoundingClientRect();
    [pointer.toX, pointer.toY] = [event.clientX - left, event.clientY - top];
    // It appears where the pointer comes in and does not fly there.
    if (pointer.light < .05) [pointer.x, pointer.y] = [pointer.toX, pointer.toY];
    pointer.inside = true;
    pointer.touch = event.pointerType === "touch";
    pointer.reads = !event.target.closest(".words, #source a");
  };
  area.addEventListener("pointermove", follow);
  area.addEventListener("pointerleave", () => {
    pointer.inside = false;
    // A finger has to leave before anybody can read.
    if (!pointer.touch) pointer.reads = false;
  });
  area.addEventListener("pointercancel", () => { pointer.inside = pointer.reads = false; });
  area.addEventListener("pointerdown", event => {
    follow(event);
    if (!calm.matches && (pointer.touch || !chosen) && !event.target.closest("form, button, a")) waves = [...waves.slice(-3), { x: pointer.toX, y: pointer.toY, age: 0 }];
  });
  area.addEventListener("click", () => {
    if (chosen && web && !pointer.touch) open(web + chosen.commit[3], "_blank", "noreferrer");
  });
}
