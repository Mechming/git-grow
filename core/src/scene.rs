//! What happens around the flowers: the sky, small animals, and bugs that meet a
//! rubber duck, a goose and a commit. It is only for fun and shows no numbers.
//! site/garden.js has the same drawings for the page where people can take part.

use crate::data::GROUPS;
use crate::garden::{
    Flower, GROUND, Garden, PRIVATE, WIDTH, WORDS, chance, color, end, near, round, width, words,
};
use std::fmt::Write;

// ---------------------------------------------------------------------- sky

/// The place in the sky with the most room, if there is enough for the moon.
fn gap_in_the_sky(garden: &Garden) -> Option<(f64, f64)> {
    let room = |(x, y): (f64, f64)| {
        let away = |it: &Flower| (it.x - x).hypot(it.y - y) - it.radius;
        garden.flowers.iter().map(away).fold(70.0, f64::min)
    };
    let from = words(garden) + 60.0;
    let across = (0..).map(|at| from + 10.0 * f64::from(at)).take_while(|x| *x < WIDTH - 50.0);
    let places = across.flat_map(|x| [38.0, 54.0, 70.0].map(|y| (x, y)));
    places.max_by(|a, b| room(*a).total_cmp(&room(*b))).filter(|place| room(*place) > 34.0)
}

/// Something quiet behind the flowers. It fades out at the edges, because the
/// background is that of the page.
pub fn draw_sky(out: &mut String, garden: &Garden, dark: bool) {
    let (back, front, light) = match dark {
        true => (("#5b74b8", 0.17), ("#2f8f6b", 0.17), "#f8eec2"),
        false => (("#9db8dc", 0.26), ("#9ad0ab", 0.34), "#ffd66b"),
    };
    out.push_str("<style>.t{animation:t 3.5s ease-in-out infinite alternate}@keyframes t{to{opacity:.1}}\
        .j{animation:j 40s ease-in-out infinite alternate}@keyframes j{to{transform:translateX(46px)}}</style>");
    for (at, (color, strong)) in [back, front].into_iter().enumerate() {
        let _ = write!(out, "<linearGradient id=\"h{at}\">");
        for (place, part) in [(0.0, 0.0), (0.16, 1.0), (0.84, 1.0), (1.0, 0.0)] {
            let _ = write!(
                out,
                "<stop offset=\"{place}\" stop-color=\"{color}\" stop-opacity=\"{}\"/>",
                strong * part
            );
        }
        out.push_str("</linearGradient>");
    }
    let _ = write!(
        out,
        "<radialGradient id=\"m\"><stop offset=\".2\" stop-color=\"{light}\" stop-opacity=\".3\"/>\
         <stop offset=\"1\" stop-color=\"{light}\" stop-opacity=\"0\"/></radialGradient>"
    );
    let moon = gap_in_the_sky(garden);
    if let Some((x, y)) = moon {
        let _ = write!(
            out,
            "<g transform=\"translate({x:.0} {y})\"><circle r=\"38\" fill=\"url(#m)\"/><path fill=\"{light}\" \
             opacity=\".9\" d=\"{}\"/></g>",
            if dark {
                "M4-13A13.5 13.5 0 1 0 13 5 11.5 11.5 0 0 1 4-13z"
            } else {
                "M-13 0a13 13 0 1 0 26 0a13 13 0 1 0-26 0"
            }
        );
    }
    let words = words(garden);
    if dark {
        for at in 0..44 {
            let seed = f64::from(at);
            let (x, y) =
                (12.0 + (WIDTH - 24.0) * chance(seed + 0.4), 8.0 + 220.0 * chance(seed + 0.8));
            let behind =
                garden.flowers.iter().any(|it| near((x, y), (it.x, it.y), it.radius + 4.0));
            if behind
                || x < words + 12.0 && y < WORDS
                || moon.is_some_and(|it| near((x, y), it, 24.0))
            {
                continue;
            }
            let twinkle = if at % 3 == 0 { " class=\"t\"" } else { "" };
            let _ = write!(
                out,
                "<circle{twinkle} style=\"animation-delay:-{:.1}s\" cx=\"{}\" cy=\"{}\" r=\"{:.1}\" fill=\"#fff\" \
                 opacity=\"{:.2}\"/>",
                7.0 * chance(seed),
                round(x),
                round(y),
                0.5 + 0.6 * chance(seed + 0.6),
                0.25 + 0.5 * chance(seed + 0.1)
            );
        }
    } else {
        for (at, y) in [96.0, 150.0, 44.0].into_iter().enumerate() {
            let x = words + 40.0 + (WIDTH - words - 170.0) * (at as f64 / 2.0);
            let _ = write!(
                out,
                "<g class=\"j\" style=\"animation-delay:-{}s\"><path fill=\"#dce8f6\" opacity=\".55\" \
                 d=\"M{x:.0} {y}h62a11 11 0 0 0-6-20 20 20 0 0 0-36-6 14 14 0 0 0-20 26z\"/></g>",
                at * 17
            );
        }
    }
    for (at, (base, high)) in [(74.0, 30.0), (34.0, 17.0)].into_iter().enumerate() {
        let hill = |step: i32| {
            let x = f64::from(step) * 42.0;
            let wave = (x / 97.0 + 2.4 * at as f64).sin() + 0.6 * (x / 41.0 + at as f64).sin();
            (x, GROUND - base - high * wave / 1.6)
        };
        let _ = write!(out, "<path fill=\"url(#h{at})\" d=\"M0 {GROUND}V{}", round(hill(0).1));
        for step in 0..20 {
            let ((x, y), (next, after)) = (hill(step), hill(step + 1));
            let _ = write!(
                out,
                "Q{x} {} {} {}",
                round(y),
                f64::midpoint(x, next),
                round(f64::midpoint(y, after))
            );
        }
        let _ = write!(out, "L{WIDTH} {}V{GROUND}z\"/>", round(hill(20).1));
    }
}

// ------------------------------------------------------------------ animals

pub const FIREFLIES: &str = ".b{fill:#ffe9a3;opacity:0;animation:b 9s ease-in-out infinite}\
    @keyframes b{0%,100%{opacity:0}20%{opacity:.9;transform:translate(14px,-18px)}\
    35%{opacity:.15}50%{opacity:.8;transform:translate(-10px,-34px)}65%{opacity:.1}\
    80%{opacity:.85;transform:translate(16px,-14px)}}";
pub const BUTTERFLIES: &str = ".b{animation:b 16s ease-in-out infinite}\
    .w{transform-box:fill-box;animation:w .34s ease-in-out infinite alternate}\
    @keyframes w{from{transform:scaleX(1)}to{transform:scaleX(.25)}}\
    @keyframes b{0%,100%{transform:none}20%{transform:translate(46px,-34px) rotate(14deg)}\
    40%{transform:translate(98px,4px) rotate(-8deg)}60%{transform:translate(60px,30px) \
    rotate(-20deg)}80%{transform:translate(-24px,-16px) rotate(8deg)}}";

/// Only for fun. They come when everything has grown.
pub fn draw_animals(out: &mut String, garden: &Garden, dark: bool) {
    let start = end(garden);
    if dark {
        for at in 0..9 {
            let seed = f64::from(at) + 0.3;
            let _ = write!(
                out,
                "<circle class=\"b\" cx=\"{}\" cy=\"{}\" r=\"1.7\" style=\"animation-delay:{:.1}s\"/>",
                round(40.0 + 85.0 * f64::from(at) + 60.0 * chance(seed)),
                round(GROUND - 30.0 - 110.0 * chance(seed + 7.0)),
                start * 0.7 + 6.0 * chance(seed + 3.0)
            );
        }
        return;
    }
    for (at, color) in [(0u8, "#f2a600"), (1, "#ee7fac")] {
        let seed = f64::from(at);
        let wing = "c-2 -7 -9 -8 -9 -3 0 3 3 5 9 3 -5 0 -7 3 -5 5 2 2 5 -1 5 -5z";
        let _ = write!(
            out,
            "<g transform=\"translate({} {})\"><g class=\"b\" fill=\"{color}\" \
             style=\"animation-delay:{:.1}s\"><path class=\"w\" style=\"transform-origin:right\" \
             d=\"M0 0{wing}\"/><g transform=\"scale(-1 1)\"><path class=\"w\" \
             style=\"transform-origin:right\" d=\"M0 0{wing}\"/></g></g></g>",
            round(180.0 + 360.0 * seed),
            round(GROUND - 150.0 + 40.0 * chance(seed)),
            -5.0 * seed
        );
    }
}

// -------------------------------------------------------------------- bugs

/// A rubber duck, which everybody who programs should talk to. This one grows. The
/// class for the wing comes later.
const DUCK: &str = "<g class=\"q\" fill=\"#69db7c\"><path d=\"M6.3-46h1.4v6h-1.4z\"/>\
    <path d=\"M7-45C3-51-3-50-3-46.5 0-43.5 5-43.5 7-45z\"/>\
    <path d=\"M7-45C10-52 17-52 17-48 14-44 9-43.5 7-45z\"/></g><g fill=\"#ffd43b\">\
    <path d=\"M-22-14C-25-21-20-24-17-20-14-16-9-15-4-16H11C19-15 22-10 19-5 16 0 8 0 0 0-12 0-21-3-22-14z\"/>\
    <circle cx=\"7\" cy=\"-27\" r=\"14\"/></g>\
    <path class=\"zf\" fill=\"#fab005\" d=\"M-14-12C-12-3-1-3 2-11-3-9-9-9-14-12z\"/>\
    <path fill=\"#ff922b\" d=\"M19-27.5C23-30.5 29-28 28-24.5 25-21 20-21 18-23z\"/>\
    <ellipse fill=\"#ff8787\" opacity=\".7\" cx=\"8.5\" cy=\"-21.5\" rx=\"3.2\" ry=\"2\"/>\
    <g class=\"i\"><circle fill=\"#1f2328\" cx=\"12.5\" cy=\"-29\" r=\"3.4\"/><g fill=\"#fff\">\
    <circle cx=\"13.7\" cy=\"-30.3\" r=\"1.3\"/><circle cx=\"11.5\" cy=\"-27.6\" r=\".6\"/></g></g>";

/// Peace was never an option. It looks to the right and stands on 0.
const GOOSE: &str = "<g class=\"gb\" stroke=\"#1f2328\" stroke-width=\"1.3\" stroke-linejoin=\"round\" \
    stroke-linecap=\"round\" fill=\"#fff\">{legs}\
    <path d=\"M19-38C9-46-2-51.5-13-53-18-55-21-60.5-25-59.5-28.5-58-26.5-50-24.5-44-22-38-23.5-32-21.5-27\
    -22.5-21-20-16.5-14-15.2-5-13.4 5-13.4 12-15.2 20-17.5 24.5-25 23.5-32z\"/><g class=\"gn\"><g class=\"gk\"><rect fill=\"#f1e08f\" x=\"-16\" y=\"-3.1\" width=\"15\" height=\"6.2\" rx=\"3\"/>\
    <path fill=\"#a9b1b8\" d=\"M1-2.8H18C21-2.8 22.5-1.2 22.5 .6 22.5 2.4 21 3 18.5 3H1z\"/></g>\
    <path d=\"M14-38.5C21-42 27-40 31-41.5 34-45.5 41-45.5 43.5-41.5 45.5-37.5 44-32.5 39.5-31.5 \
    34-30.5 28-32 20-28\"/>\
    <path fill=\"#fb8b24\" d=\"M43-42.5C47-41.5 51.5-37 53-32.5 53.5-29.8 50.5-28.3 47.5-28.8 \
    44.5-29.3 42-30.5 40-31.8 42.5-34.5 43.5-38.5 43-42.5z\"/>\
    <circle fill=\"#1f2328\" stroke=\"none\" cx=\"38.5\" cy=\"-39\" r=\"1.4\"/></g></g>";
/// A leg of it, from the hip to a flat foot.
const LEG: &str = "<path d=\"M-3-1.5L-1.7 11H1.9L3.2-1.5z\"/><path class=\"gf\" \
    d=\"M-1.9 9.5C1 9.3 2 10 3.5 11 6.5 12 10 12.3 13 13.3 14.8 14 14.3 15.8 12.5 15.8\
    L9.5 15.5C9.3 16.6 7 16.6 6 15.6L.5 15.9C-2.5 16-3.2 13.5-1.9 9.5z\"/>";
/// How its legs run: the part of a step, the angles of the leg and of the foot, and how
/// far the leg is stretched. The first half pushes along the ground at an even speed.
const RUN: [(f64, f64, f64, f64); 9] = [
    (0.0, -40.0, 40.0, 1.0),
    (12.5, -18.7, 18.7, 1.0),
    (25.0, 0.0, 0.0, 1.0),
    (37.5, 18.7, -18.7, 1.0),
    (50.0, 40.0, -30.0, 1.0),
    (62.0, 48.0, -14.0, 0.74),
    (78.0, -5.0, 38.0, 0.56),
    (90.0, -44.0, 32.0, 0.88),
    (100.0, -40.0, 40.0, 1.0),
];
/// How far a step of both legs goes.
const STEP: f64 = 41.0;
const SIZE: f64 = 1.1;

const HONK: &str = "HONK!";
const LOUD: &str = " style=\"font-size:18px;fill:#f08c00\"";

/// What is left of a bug.
const SPLAT: &str = "<path fill=\"#94d82d\" d=\"M-15 0C-12-4-7-2-5-6-3-9 2-9 4-5 7-2 12-4 16 0z\"/>\
    <g fill=\"#94d82d\"><circle cx=\"-21\" cy=\"-9\" r=\"2.2\"/><circle cx=\"-13\" cy=\"-18\" r=\"1.6\"/>\
    <circle cx=\"13\" cy=\"-20\" r=\"2\"/><circle cx=\"22\" cy=\"-10\" r=\"1.7\"/>\
    <circle cx=\"-27\" cy=\"-1\" r=\"1.4\"/><circle cx=\"28\" cy=\"-1\" r=\"1.8\"/></g>";

/// It looks to the right and stands on 0. There are legs for every pace, in pixels per
/// second, and the story shows the right ones.
fn bug(color: &str, dark: bool, legs: &[(String, f64)]) -> String {
    let line = if dark { "#c9d1d9" } else { "#3d444d" };
    let mut out = format!(
        "<g transform=\"scale(1.35)\"><g stroke=\"{line}\" stroke-width=\"1.3\" \
         stroke-linecap=\"round\" fill=\"none\">"
    );
    for (class, pace) in legs {
        if *pace == 0.0 {
            let _ = write!(out, "<path class=\"{class}\" d=\"M-6-5L-7.5 0M-1-5L-1 0M6-5L7.5 0\"/>");
            continue;
        }
        // Three of six legs are always on the ground. Nobody can see more than ten
        // steps in a second.
        let _ = write!(
            out,
            "<g class=\"{class}\" style=\"--p:{:.2}s\"><g class=\"e o\"><path d=\"M-4-5V0\"/>\
             <path d=\"M1-5V0\"/><path d=\"M5-5V0\"/></g><g class=\"e\"><path d=\"M-6-5V0\"/>\
             <path d=\"M-1-5V0\"/><path d=\"M7-5V0\"/></g></g>",
            (15.5 / pace).max(0.1)
        );
    }
    let _ = write!(
        out,
        "<path class=\"x\" d=\"M11-10q2-4 5-4M12-9q3-2 6-1\"/></g>\
         <circle cx=\"10\" cy=\"-7\" r=\"3.6\" fill=\"{line}\"/>\
         <path fill=\"{color}\" d=\"M-10-3.5C-10-17 9-17 9-3.5z\"/><g fill=\"#1f2328\" opacity=\".75\">\
         <circle cx=\"-5\" cy=\"-7\" r=\"1.6\"/><circle cx=\"0\" cy=\"-10.5\" r=\"1.7\"/>\
         <circle cx=\"4.5\" cy=\"-6.8\" r=\"1.5\"/></g></g>"
    );
    out
}

fn goose() -> String {
    let leg = |class: &str, color: &str, x: i32| {
        format!(
            "<g transform=\"translate({x} -16)\"><g class=\"gl {class}\" fill=\"{color}\">{LEG}</g></g>"
        )
    };
    let legs = leg("o", "#e8790f", -13) + &leg("", "#fb8b24", 7);
    format!("<g transform=\"scale({SIZE})\">{}</g>", GOOSE.replace("{legs}", &legs))
}

/// How everything moves that repeats all the time.
fn motion(pace: f64) -> String {
    let mut out = format!(
        ".gb,.gn,.gk,.gl,.gf{{animation:gl {:.3}s linear infinite}}\
         .gb{{animation-name:gb}}.gn{{animation-name:gn;transform-origin:18px -35px}}\
         .gf{{animation-name:gf;transform-origin:0 11px}}.gk{{animation-name:gk;animation-duration:.7s}}\
         .o,.o .gf{{animation-delay:{:.3}s}}",
        STEP * SIZE / pace,
        STEP * SIZE / pace / -2.0
    );
    let (mut legs, mut feet) = (String::new(), String::new());
    for (part, leg, foot, long) in RUN {
        let _ = write!(legs, "{part}%{{transform:rotate({leg}deg) scaleY({long})}}");
        let _ = write!(feet, "{part}%{{transform:rotate({foot}deg)}}");
    }
    let _ = write!(out, "@keyframes gl{{{legs}}}@keyframes gf{{{feet}}}");
    // The body is lowest when a foot is far away from it.
    out + "@keyframes gb{0%,50%,100%{transform:translateY(3.7px) rotate(1.6deg)}\
        25%,75%{transform:rotate(-1.6deg)}}\
        @keyframes gn{0%,50%,100%{transform:rotate(-4deg)}25%,75%{transform:rotate(3deg)}}\
        @keyframes gk{0%,100%{transform:translate(48px,-33.5px) rotate(-26deg)}\
        35%{transform:translate(48px,-33.5px) rotate(-46deg)}50%{transform:translate(50px,-33px) rotate(-14deg)}}\
        .e path{transform-box:fill-box;transform-origin:50% 0;animation:e var(--p) linear infinite}\
        .e.o path{animation-delay:calc(var(--p)*-.5)}\
        @keyframes e{0%,100%{transform:rotate(-38deg)}50%{transform:rotate(38deg)}75%{transform:scaleY(.6)}}\
        .x{transform-origin:11px -9px;animation:x .45s ease-in-out infinite alternate}\
        @keyframes x{from{transform:rotate(-9deg)}to{transform:rotate(11deg)}}\
        .f{animation:f .5s ease-in-out infinite alternate}\
        @keyframes f{from{transform:rotate(-4deg)}to{transform:rotate(4deg)}}\
        .q{transform-origin:7px -41px;animation:q .8s ease-in-out infinite alternate}\
        @keyframes q{from{transform:rotate(-9deg)}to{transform:rotate(9deg)}}\
        .i{transform-box:fill-box;transform-origin:center;animation:i 2.3s linear infinite}\
        @keyframes i{0%,90%,100%{transform:none}94%,96%{transform:scaleY(.1)}}"
}

/// A story that repeats: what somebody or something looks like at which second.
struct Story {
    start: f64,
    length: f64,
    style: String,
    actors: String,
}

impl Story {
    fn animate(&mut self, class: &str, steps: &[(f64, String)]) {
        let _ = write!(
            self.style,
            ".{class}{{animation:{class} {:.2}s linear {:.2}s infinite backwards}}@keyframes {class}{{",
            self.length, self.start
        );
        for (at, look) in steps {
            let _ = write!(self.style, "{:.2}%{{{look}}}", at / self.length * 100.0);
        }
        self.style.push('}');
    }

    fn enter(&mut self, class: &str, steps: &[(f64, String)], drawing: &str) {
        self.animate(class, steps);
        let _ = write!(self.actors, "<g class=\"{class}\">{drawing}</g>");
    }

    /// A bug with legs for everything that it does: when it starts to walk at which pace.
    fn bug(&mut self, class: &str, color: &str, dark: bool, paces: &[(f64, f64)]) -> String {
        let mut legs = Vec::new();
        for (at, &(from, pace)) in paces.iter().enumerate() {
            let to = paces.get(at + 1).map_or(self.length, |next| next.0);
            let name = format!("{class}{}", char::from(b'a' + at as u8));
            let look = |shown: bool| {
                format!("animation-timing-function:step-end;opacity:{}", u8::from(shown))
            };
            let steps = [(0.0, look(at == 0)), (from, look(true)), (to, look(false))];
            // The first one starts at 0 and the last one ends with everything.
            let steps = &steps[usize::from(at == 0)..];
            self.animate(&name, steps);
            legs.push((name, pace));
        }
        bug(color, dark, &legs)
    }

    /// Walks from one place to another, waits and gets hit.
    fn victim(&mut self, class: &str, walk: [(f64, f64); 2], hit: f64, drawing: &str) {
        let [(leave, from), (arrive, to)] = walk;
        let place = |x: f64| format!("opacity:1;transform:translate({x:.0}px,{GROUND}px)");
        let flat = format!("transform:translate({to:.0}px,{GROUND}px) scale(1.5,.1)");
        self.enter(
            class,
            &[
                (0.0, place(from)),
                (leave, place(from)),
                (arrive, place(to)),
                (hit, place(to)),
                (hit + 0.05, format!("opacity:1;{flat}")),
                (hit + 0.4, format!("opacity:0;{flat}")),
                (self.length, format!("opacity:0;{flat}")),
            ],
            drawing,
        );
    }

    fn splat(&mut self, class: &str, x: f64, hit: f64) {
        let look = |opacity: u8, size: f64| {
            format!("opacity:{opacity};transform:translate({x:.0}px,{GROUND}px) scale({size})")
        };
        let steps = [
            (0.0, look(0, 0.2)),
            (hit, look(0, 0.2)),
            (hit + 0.03, look(1, 0.3)),
            (hit + 0.18, look(1, 1.12)),
            (hit + 0.3, look(1, 1.0)),
            (hit + 3.4, look(1, 1.0)),
            (hit + 4.2, look(0, 1.0)),
            (self.length, look(0, 1.0)),
        ];
        self.enter(class, &steps, SPLAT);
    }

    /// Words that rise and disappear.
    fn say(&mut self, class: &str, x: f64, y: f64, at: f64, words: &str) {
        // Long words at the edge must not leave the picture.
        let half = width(words, 14.0) / 2.0 + 14.0;
        let x = x.clamp(half, WIDTH - half);
        let look = |opacity: u8, up: f64, size: f64| {
            format!("opacity:{opacity};transform:translate({x:.0}px,{:.0}px) scale({size})", y - up)
        };
        let steps = [
            (0.0, look(0, 0.0, 0.4)),
            (at, look(0, 0.0, 0.4)),
            (at + 0.18, look(1, 8.0, 1.15)),
            (at + 0.3, look(1, 9.0, 1.0)),
            (at + 1.7, look(1, 18.0, 1.0)),
            (at + 2.3, look(0, 26.0, 1.0)),
            (self.length, look(0, 26.0, 1.0)),
        ];
        self.enter(
            class,
            &steps,
            &format!("<text class=\"m\"{}>{words}</text>", if words == HONK { LOUD } else { "" }),
        );
    }
}

/// The place on the ground that is far from all stems.
fn clearing(garden: &Garden, from: i32, to: i32, not: f64) -> f64 {
    let room = |x: f64| {
        let roots = garden.flowers.iter().map(|flower| (flower.root - x).abs());
        roots.fold((x - not).abs() / 3.0, f64::min).min(40.0)
    };
    let places = (from..=to).step_by(5).map(f64::from);
    places.max_by(|a, b| room(*a).total_cmp(&room(*b))).unwrap_or(from.into())
}

/// Bugs come when everything has grown. One meets a duck, one is fixed by a commit
/// that falls from its flower, and one is a feature.
pub fn draw_bugs(out: &mut String, garden: &Garden, dark: bool) {
    const PACE: f64 = 58.0;
    const CHASE: f64 = 175.0;
    const RED: &str = "#f03e3e";
    let middle = garden.flowers.iter().filter(|flower| (240.0..640.0).contains(&flower.x));
    let largest = |a: &&Flower, b: &&Flower| a.radius.total_cmp(&b.radius);
    let Some(flower) = middle.max_by(largest).or(garden.flowers.iter().max_by(largest)) else {
        return;
    };
    let second = flower.x.clamp(60.0, WIDTH - 60.0);
    let first = clearing(garden, 150, 420, second);

    let arrive = (first + 40.0) / PACE;
    let duck = arrive + 0.45;
    let away = duck + 0.6;
    let chase = (duck + 3.2).max(away + (first + 40.0) / CHASE + 0.4);
    let caught = chase + (WIDTH + 200.0) / CHASE;
    let leave = caught + 1.2;
    let below = leave + (WIDTH + 40.0 - second) / PACE;
    let commit = below + 0.4;
    let feature = commit + 3.0;
    let mut story = Story {
        start: end(garden) + 0.4,
        length: feature + 11.0,
        style: motion(CHASE),
        actors: String::new(),
    };

    let look = |opacity: f64, size: f64| {
        format!("opacity:{opacity};transform:translate({first:.0}px,{GROUND}px) scale({size})")
    };
    let steps = [
        (0.0, look(0.0, 0.2)),
        (duck - 0.4, look(0.0, 0.2)),
        (duck, look(0.4, 1.0)),
        (duck + 2.62, look(0.4, 1.0)),
        (duck + 3.0, look(0.0, 0.3)),
        (story.length, look(0.0, 0.2)),
    ];
    story.enter("zg", &steps, "<ellipse rx=\"30\" ry=\"4\"/>");
    let red = story.bug("z1", RED, dark, &[(0.0, PACE), (arrive, 0.0)]);
    story.victim("z1", [(0.0, -40.0), (arrive, first)], duck, &red);
    story.splat("z2", first, duck);
    // The one behind it has seen enough, but something else is waiting there.
    let behind = first - 54.0;
    let look = |x: f64, up: f64, way: i8| {
        format!("transform:translate({x:.0}px,{:.0}px) scale({way},1)", GROUND - up)
    };
    let gone = away + (behind + 40.0) / CHASE;
    let steps = [
        (0.0, look(-94.0, 0.0, 1)),
        (arrive, look(behind, 0.0, 1)),
        (duck + 0.05, look(behind, 0.0, 1)),
        (duck + 0.18, look(behind - 4.0, 13.0, 1)),
        (duck + 0.32, look(behind - 6.0, 0.0, 1)),
        (away - 0.05, look(behind - 6.0, 0.0, 1)),
        (away, look(behind - 6.0, 0.0, -1)),
        (gone, look(-40.0, 0.0, -1)),
        (chase - 0.02, look(-40.0, 0.0, -1)),
        (chase, look(-20.0, 0.0, 1)),
        // The goose gets closer all the time.
        (caught, look(WIDTH + 146.0, 0.0, 1)),
        (story.length, look(WIDTH + 146.0, 0.0, 1)),
    ];
    let paces = [(0.0, PACE), (arrive, 0.0), (away, CHASE)];
    let red = story.bug("z0", RED, dark, &paces);
    story.enter("z0", &steps, &red);
    let look = |x: f64| format!("transform:translate({x:.0}px,{GROUND}px)");
    let steps = [
        (0.0, look(-140.0)),
        (chase, look(-140.0)),
        (caught, look(WIDTH + 60.0)),
        (story.length, look(WIDTH + 60.0)),
    ];
    story.enter("za", &steps, &goose());
    for (class, part) in [("zb", 0.3), ("zc", 0.66)] {
        let x = -140.0 + (WIDTH + 200.0) * part;
        story.say(class, x + 60.0, GROUND - 62.0, chase + (caught - chase) * part, HONK);
    }
    story.say("zd", WIDTH, GROUND - 26.0, caught + 0.2, "fix: goose");
    let look = |up: f64, size: &str, more: &str| {
        let y = GROUND - up;
        format!("{more}transform:translate({first:.0}px,{y:.0}px) scale({size})")
    };
    let (fall, jump) = (
        "animation-timing-function:cubic-bezier(.6,0,1,.7);",
        "animation-timing-function:ease-out;",
    );
    let steps = [
        (0.0, look(GROUND + 60.0, "1.1", "")),
        (duck - 0.4, look(GROUND + 60.0, "1.1", fall)),
        (duck, look(0.0, "1,1.25", "")),
        (duck + 0.08, look(0.0, "1.5,.72", jump)),
        (duck + 0.32, look(24.0, "1.03,1.18", fall)),
        (duck + 0.54, look(0.0, "1.22,.98", jump)),
        (duck + 0.7, look(0.0, "1.1", "")),
        (duck + 2.3, look(0.0, "1.1", jump)),
        (duck + 2.5, look(0.0, "1.28,.9", jump)),
        (duck + 2.62, look(0.0, "1,1.24", fall)),
        (duck + 3.1, look(GROUND + 60.0, "1.1", "")),
        (story.length, look(GROUND + 60.0, "1.1", "")),
    ];
    story.enter("z3", &steps, DUCK);
    // It needs its wing to get up again.
    let look = |angle: i8| format!("transform:rotate({angle}deg)");
    let mut steps = vec![(0.0, look(0)), (duck + 2.55, look(0))];
    steps.extend(
        (0..6).map(|at| (duck + 2.62 + 0.08 * f64::from(at), look([70, -10][at as usize % 2]))),
    );
    steps.push((story.length, look(0)));
    story.animate("zf", &steps);
    story.say("z4", first, GROUND - 86.0, duck + 0.1, "fix: off by one");

    let red = story.bug("z5", RED, dark, &[(0.0, PACE), (below, 0.0)]);
    let walk = [(leave, WIDTH + 40.0), (below, second)];
    story.victim("z5", walk, commit, &format!("<g transform=\"scale(-1 1)\">{red}</g>"));
    story.splat("z6", second, commit);
    let look = |opacity: u8, x: f64, y: f64, size: f64, more: &str| {
        format!("{more}opacity:{opacity};transform:translate({x:.1}px,{y:.1}px) scale({size})")
    };
    // It leaves from the lower edge of the flower.
    let (from, ground) = (flower.y + flower.radius * 0.8, GROUND - 7.0);
    let steps = [
        (0.0, look(0, flower.x, from, 0.6, "")),
        (commit - 0.62, look(0, flower.x, from, 0.6, "")),
        (commit - 0.5, look(1, flower.x, from, 1.0, fall)),
        (commit, look(1, second, ground, 1.0, jump)),
        (commit + 0.25, look(1, second + 12.0, ground - 22.0, 1.0, fall)),
        (commit + 0.5, look(1, second + 22.0, ground, 1.0, jump)),
        (commit + 1.0, look(1, second + 34.0, ground, 1.0, "")),
        (commit + 2.2, look(1, second + 34.0, ground, 1.0, "")),
        (commit + 2.6, look(0, second + 34.0, ground, 0.4, "")),
        (story.length, look(0, second + 34.0, ground, 0.4, "")),
    ];
    let rings = flower.dots.iter().enumerate().map(|(at, &many)| (many, color(garden, at)));
    // A language is nicer to look at than the rest.
    let seed = rings.chain([(flower.buds, PRIVATE)]).filter(|ring| ring.0 > 0);
    let seed = seed.max_by_key(|&(many, color)| (color < GROUPS - 1, many));
    let seed = seed.map_or(PRIVATE, |ring| ring.1);
    story.enter("z7", &steps, &format!("<circle class=\"c{seed}\" r=\"7\"/>"));
    story.say("z8", second, GROUND - 26.0, commit + 0.1, "fix: typo");

    let look = |x: f64| format!("transform:translate({x:.0}px,{GROUND}px)");
    let steps = [
        (0.0, look(-60.0)),
        (feature, look(-60.0)),
        (feature + 5.0, look(WIDTH * 0.52)),
        // As if nothing had happened.
        (feature + 6.0, look(WIDTH * 0.52)),
        (feature + 10.4, look(WIDTH + 60.0)),
        (story.length, look(WIDTH + 60.0)),
    ];
    let line = if dark { "#c9d1d9" } else { "#3d444d" };
    let sign = format!(
        "<g class=\"f\"><path d=\"M-1-14V-30\" stroke=\"{line}\" stroke-width=\"1.5\"/>\
         <rect x=\"-29\" y=\"-46\" width=\"56\" height=\"17\" rx=\"4\" fill=\"#8957e5\"/>\
         <text class=\"m\" x=\"-1\" y=\"-34\" style=\"font-size:11px;fill:#fff\">feature</text></g>{}",
        story.bug(
            "z9",
            "#a371f7",
            dark,
            &[(0.0, 99.0), (feature + 5.0, 0.0), (feature + 6.0, 99.0)]
        )
    );
    story.enter("z9", &steps, &sign);

    // Everything trembles for a moment.
    let look = |y: f64| format!("transform:translateY({y}px)");
    let tremble = |at: f64, power: f64| {
        [(0.0, 0.0), (0.05, power), (0.13, -0.6 * power), (0.21, 0.3 * power), (0.3, 0.0)]
            .map(|(after, y)| (at + after, look(y)))
    };
    let rest = [(0.0, look(0.0)), (story.length, look(0.0))];
    let mut steps = [&tremble(duck, 4.0)[..], &tremble(commit, 1.5), &rest].concat();
    steps.sort_by(|a, b| a.0.total_cmp(&b.0));
    story.animate("k", &steps);

    let _ = write!(
        out,
        "<style>.m{{font:600 14px ui-monospace,SFMono-Regular,Menlo,monospace;fill:{};\
         text-anchor:middle}}.zf{{transform-origin:-13px -12px}}{}</style>\
         <g class=\"z\">{}</g>",
        if dark { "#3fb950" } else { "#1a7f37" },
        story.style,
        story.actors
    );
}
