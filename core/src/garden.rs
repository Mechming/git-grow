//! All commits of a person as a garden: a flower for every month and a dot for
//! every commit. Those who wrote more get flowers for quarters or years and dots
//! for several commits.
//!
//! It knows only sums. Names of repositories, messages and days never get here,
//! so that work in private repositories can be shown as well. Where nobody may read
//! those, GitHub still tells how many contributions somebody made there. They are
//! dots without a color.

use crate::data::{DAY, GROUPS, date, full, plural};
use crate::languages::{self, LANGUAGES, Language};
use crate::model::Commit;
use crate::picture::{Theme, escape};
use chrono::Datelike;
use serde::Serialize;
use std::f64::consts::PI;
use std::fmt::Write;
use std::iter::repeat_n;

const WIDTH: f64 = 840.0;
const HEIGHT: f64 = 400.0;
const GROUND: f64 = 360.0;
/// From the edge to the first and the last root.
const SIDE: f64 = 30.0;
/// The words at the top left end here.
const WORDS: f64 = 128.0;
/// The length of a period in months and how many of them look good. More flowers
/// get too small, and more dots make the file too large.
const PERIODS: [(i64, i64); 2] = [(1, 36), (3, 24)];
const MOST_DOTS: u64 = 800;
/// Seconds until the last flower starts to grow.
const SEASON: f64 = 3.4;

/// Also the data of the interactive page.
#[derive(Serialize, Debug, PartialEq)]
pub struct Garden {
    pub name: String,
    /// What a flower stands for: month, quarter or year.
    pub period: &'static str,
    /// How many commits a dot stands for.
    pub per: u64,
    /// Whether more than half of the commits are in private repositories.
    pub private: bool,
    pub since: String,
    pub commits: u64,
    pub added: u64,
    pub removed: u64,
    /// Private contributions of which only the number is known.
    pub hidden: u64,
    /// The most frequent ones and the rest, in the order of their colors.
    pub languages: Vec<&'static str>,
    pub width: f64,
    pub height: f64,
    pub ground: f64,
    /// Positions on the ground with their words.
    pub times: Vec<(f64, String)>,
    pub flowers: Vec<Flower>,
}

#[derive(Serialize, Debug, PartialEq, Default, Clone)]
pub struct Flower {
    pub label: String,
    pub commits: u64,
    pub added: u64,
    pub removed: u64,
    pub hidden: u64,
    /// Commits and net lines of every language.
    pub parts: Vec<(u64, i64)>,
    /// Dots of every language.
    pub dots: Vec<u64>,
    /// Dots of the private contributions.
    pub buds: u64,
    /// When it grows, from 0 to 1.
    pub time: f64,
    /// Where it leaves the ground, and the middle of its head.
    pub root: f64,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

impl Flower {
    fn all_dots(&self) -> u64 {
        self.dots.iter().sum::<u64>() + self.buds
    }
}

/// The distance of the dots to each other.
fn space(garden: &Garden) -> f64 {
    let space = |flower: &Flower| (flower.radius - 1.0) / (flower.all_dots() as f64).sqrt();
    garden.flowers.first().map_or(1.0, space)
}

/// Position on a calendar of months.
pub fn month(time: i64) -> i64 {
    let date = date(time);
    i64::from(date.year()) * 12 + i64::from(date.month0())
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The name of the period with this length and position, both in months.
fn label(length: i64, at: i64) -> String {
    let (year, month) = (at.div_euclid(12), at.rem_euclid(12));
    match length {
        1 => format!("{} {year}", MONTHS[month as usize]),
        3 => format!("Q{} {year}", month / 3 + 1),
        _ => year.to_string(),
    }
}

/// When it was written. Some clocks were wrong, so neither the time before Git
/// can import something useful nor the future counts.
fn written(commit: &Commit, now: i64) -> Option<i64> {
    const FIRST: i64 = 10 * 365 * DAY;
    [commit.authored, commit.committed].into_iter().find(|time| (FIRST..now + DAY).contains(time))
}

/// The month of the first real commit. Some people give a few commits a date long
/// before all others, as a joke or by accident, which would leave no room for the
/// rest. Those count with the first real ones.
fn beginning(mut months: Vec<i64>) -> Option<i64> {
    const GAP: i64 = 36;
    months.sort_unstable();
    let few = months.len() / 50;
    let after = (1..=few).rev().find(|&at| months[at] - months[at - 1] > GAP);
    months.get(after.unwrap_or(0)).copied()
}

fn main_language(commit: &Commit) -> Option<Language> {
    let most = commit.growth.iter().max_by_key(|(_, lines)| lines.unsigned_abs());
    most.map(|(language, _)| *language)
}

/// `hidden` has months, see `month`, and how many private contributions of them only
/// have a number. `private` tells whether most of the commits are private.
///
/// `None` without any work. Merges are no work of their own.
pub fn plant(
    name: &str,
    commits: &[Commit],
    hidden: &[(i64, u64)],
    private: bool,
    now: i64,
) -> Option<Garden> {
    let mut commits: Vec<_> = commits
        .iter()
        .filter(|commit| !commit.merge)
        .filter_map(|commit| Some((month(written(commit, now)?), commit)))
        .collect();
    let secret = hidden.iter().flat_map(|&(month, many)| repeat_n(month, many as usize));
    let months: Vec<_> = commits.iter().map(|(month, _)| *month).chain(secret).collect();
    let last = *months.iter().max()?;
    let first = beginning(months)?;
    commits.iter_mut().for_each(|(month, _)| *month = first.max(*month));
    let count = |length: i64| last.div_euclid(length) - first.div_euclid(length) + 1;
    let length = PERIODS.iter().find(|it| count(it.0) <= it.1).map_or(12, |it| it.0);
    let (start, count) = (first.div_euclid(length), count(length));

    let mut often = vec![0u64; LANGUAGES.len()];
    commits.iter().filter_map(|(_, commit)| main_language(commit)).for_each(|language| {
        often[language as usize] += 1;
    });
    let mut own: Vec<_> = (0..often.len()).filter(|&at| often[at] > 0).collect();
    own.sort_by_key(|&at| std::cmp::Reverse(often[at]));
    own.truncate(GROUPS - 1);
    let group = |language: Option<Language>| {
        language.and_then(|it| own.iter().position(|&at| at == it as usize)).unwrap_or(own.len())
    };

    let empty = Flower { parts: vec![(0, 0); own.len() + 1], ..Flower::default() };
    let mut flowers = vec![empty; count as usize];
    for (month, commit) in &commits {
        let flower = &mut flowers[(month.div_euclid(length) - start) as usize];
        flower.commits += 1;
        flower.added += u64::from(commit.added);
        flower.removed += u64::from(commit.removed);
        flower.parts[group(main_language(commit))].0 += 1;
        for &(language, lines) in &commit.growth {
            flower.parts[group(Some(language))].1 += i64::from(lines);
        }
    }
    for &(month, many) in hidden.iter().filter(|(_, many)| *many > 0) {
        flowers[(first.max(month).div_euclid(length) - start) as usize].hidden += many;
    }

    let secret: u64 = flowers.iter().map(|flower| flower.hidden).sum();
    let all = commits.len() as u64 + secret;
    let powers = (0..).map(|power| 10u64.pow(power));
    let mut steps = powers.flat_map(|power| [power, 2 * power, 5 * power]);
    let per = steps.find(|per| all / per <= MOST_DOTS).expect("one is large enough");
    let across = |at: f64| SIDE + at * (WIDTH - 2.0 * SIDE);
    let part = |at: i64| if count == 1 { 0.6 } else { at as f64 / (count - 1) as f64 };
    for (at, flower) in flowers.iter_mut().enumerate() {
        flower.label = label(length, (start + at as i64) * length);
        flower.time = part(at as i64);
        flower.root = across(flower.time);
        let commits = flower.parts.iter().map(|part| part.0);
        flower.dots = share(&commits.chain([flower.hidden]).collect::<Vec<_>>(), per);
        flower.buds = flower.dots.pop().unwrap_or(0);
    }
    flowers.retain(|flower| flower.commits + flower.hidden > 0);

    let mut languages: Vec<_> = own.iter().map(|&at| languages::name(at as Language)).collect();
    if flowers.iter().any(|flower| flower.parts[own.len()] != (0, 0)) {
        languages.push("Other");
    }
    let mut garden = Garden {
        name: name.to_owned(),
        period: [(1, "month"), (3, "quarter")]
            .iter()
            .find(|it| it.0 == length)
            .map_or("year", |it| it.1),
        per,
        private,
        since: label(1, first),
        commits: commits.len() as u64,
        hidden: secret,
        added: flowers.iter().map(|flower| flower.added).sum(),
        removed: flowers.iter().map(|flower| flower.removed).sum(),
        languages,
        width: WIDTH,
        height: HEIGHT,
        ground: GROUND,
        times: times(length, start, count, |at| across(part(at))),
        flowers,
    };
    arrange(&mut garden);
    Some(garden)
}

/// Turns commits into dots, so that all of them together are right as well.
fn share(parts: &[u64], per: u64) -> Vec<u64> {
    let all: u64 = parts.iter().sum();
    if all == 0 {
        return vec![0; parts.len()];
    }
    let mut dots: Vec<_> = parts.iter().map(|part| part / per).collect();
    let wanted = ((all + per / 2) / per).max(1);
    let mut order: Vec<_> = (0..parts.len()).collect();
    // The same rest helps the smaller one, which would have no dot at all.
    order.sort_by_key(|&at| (std::cmp::Reverse(parts[at] % per), dots[at]));
    for &at in order.iter().cycle().take(wanted.saturating_sub(dots.iter().sum()) as usize) {
        dots[at] += 1;
    }
    dots
}

/// The years below the ground, and the first period if there is room.
fn times(length: i64, start: i64, count: i64, x: impl Fn(i64) -> f64) -> Vec<(f64, String)> {
    let mut times: Vec<(f64, String)> = Vec::new();
    for at in 0..count {
        let month = (start + at) * length;
        if month.rem_euclid(12) == 0 || at == 0 {
            let mut words = label(length, month);
            if month.rem_euclid(12) == 0 {
                words = month.div_euclid(12).to_string();
            } else if length == 1 {
                words = format!("{} {}", &words[..3], month.div_euclid(12));
            }
            times.push((round(x(at)), words));
        }
    }
    if times.len() > 1 && times[1].0 - times[0].0 < 62.0 && start * length % 12 != 0 {
        times.remove(0);
    }
    // Every second or third year is enough when there are many.
    let every = times.len().div_ceil(15);
    times.into_iter().step_by(every).collect()
}

// ------------------------------------------------------------------ places

/// The same number from 0 to 1 for the same flower every time.
fn chance(seed: f64) -> f64 {
    ((seed * 127.1 + 11.7).sin() * 43758.5453).rem_euclid(1.0)
}

fn round(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

type Points = [(f64, f64); 13];

/// The curve of a stem has these points besides the root and the head.
fn bends(root: f64, x: f64, y: f64) -> [(f64, f64); 2] {
    let middle = f64::midpoint(GROUND, y);
    [(root, middle), (x, middle + 14.0)]
}

fn stem(root: f64, x: f64, y: f64) -> Points {
    let [one, two] = bends(root, x, y);
    std::array::from_fn(|step| {
        let t = step as f64 / 12.0;
        let s = 1.0 - t;
        let (a, b, c, d) = (s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t);
        (a * root + b * one.0 + c * two.0 + d * x, a * GROUND + b * one.1 + c * two.1 + d * y)
    })
}

struct Placed {
    x: f64,
    y: f64,
    radius: f64,
    stem: Points,
}

fn near(a: (f64, f64), b: (f64, f64), distance: f64) -> bool {
    let (x, y) = (a.0 - b.0, a.1 - b.1);
    x * x + y * y < distance * distance
}

/// Finds a place for every flower, the large ones first. They get smaller until
/// all of them fit.
fn arrange(garden: &mut Garden) {
    let words = lines(garden).iter().map(|line| width(line, 14.0)).fold(0.0, f64::max);
    let words = words.max(legend(garden).last().map_or(0.0, |(x, name, _)| x + width(name, 13.0)));
    let mut order: Vec<_> = (0..garden.flowers.len()).collect();
    order.sort_by_key(|&at| std::cmp::Reverse(garden.flowers[at].all_dots()));
    let mut space = 6.4;
    loop {
        // Below this size any place is better than none.
        let strict = space > 2.4;
        let mut placed: Vec<Placed> = Vec::new();
        for &at in &order {
            let flower = &garden.flowers[at];
            let radius = space * (flower.all_dots() as f64).sqrt() + 1.0;
            match place(flower.root, radius, at, words + 24.0, &placed, strict) {
                Some(new) => placed.push(new),
                None => break,
            }
        }
        if placed.len() == order.len() || space < 1.0 {
            for (&at, new) in order.iter().zip(placed) {
                let flower = &mut garden.flowers[at];
                (flower.x, flower.y, flower.radius) = (new.x, new.y, new.radius);
            }
            return;
        }
        space *= 0.93;
    }
}

fn place(
    root: f64,
    radius: f64,
    at: usize,
    words: f64,
    placed: &[Placed],
    strict: bool,
) -> Option<Placed> {
    // Small ones have more freedom, so that a row of them does not look like a hedge.
    let free = 35.0 + (60.0 - radius).max(0.0) * 1.6;
    let wish = GROUND - 30.0 - radius * 1.9 - free * chance(at as f64);
    let mut best: Option<(f64, Placed)> = None;
    let steps = |from: f64, to: f64| {
        (0..).map(move |step| from + f64::from(step) * 4.0).take_while(move |&at| at <= to)
    };
    for y in steps(radius + 6.0, GROUND - radius - 16.0) {
        for x in steps((radius + 4.0).max(root - 200.0), (WIDTH - radius - 4.0).min(root + 200.0)) {
            if x - radius < words && y - radius < WORDS {
                continue;
            }
            let aside = (x - root).abs();
            // Stems grow up, not along the ground.
            let flat = (aside - (GROUND - y) * 0.85).max(0.0);
            let mut cost = aside * 1.2 + (y - wish).abs() + flat * 8.0;
            if best.as_ref().is_some_and(|best| cost >= best.0)
                || placed.iter().any(|it| near((x, y), (it.x, it.y), it.radius + radius + 6.0))
            {
                continue;
            }
            let stem = stem(root, x, y);
            let covers = |x, y, radius: f64, stem: &Points| {
                stem.iter().any(|&point| near((x, y), point, radius + 5.0))
            };
            for other in placed {
                // No stem runs across another flower, if possible.
                if covers(other.x, other.y, other.radius, &stem)
                    || covers(x, y, radius, &other.stem)
                {
                    cost += if strict { f64::INFINITY } else { 60.0 };
                }
                let crosses = stem.iter().any(|&a| other.stem.iter().any(|&b| near(a, b, 8.0)));
                cost += if crosses { 25.0 } else { 0.0 };
            }
            if cost.is_finite() && best.as_ref().is_none_or(|best| cost < best.0) {
                best = Some((cost, Placed { x, y, radius, stem }));
            }
        }
    }
    // Smaller flowers look better than stems that have to go a long way.
    best.filter(|best| !strict || best.0 < 300.0).map(|best| best.1)
}

// ------------------------------------------------------------------- words

/// About how wide a text is, because an SVG cannot find out.
fn width(text: &str, size: f64) -> f64 {
    let letter = |letter: char| match letter {
        ' ' | 'i' | 'l' | 'j' | 'f' | 't' | '.' | ',' | '·' | '/' | 'I' => 0.31,
        'r' | 's' | '-' => 0.45,
        'm' | 'w' | 'M' | 'W' => 0.88,
        'A'..='Z' | '+' | '#' => 0.69,
        _ => 0.58,
    };
    text.chars().map(letter).sum::<f64>() * size
}

/// The large number: net lines, or without any code the private contributions.
pub fn total(garden: &Garden) -> i64 {
    match garden.commits {
        0 => garden.hidden as i64,
        _ => garden.added as i64 - garden.removed as i64,
    }
}

/// What stands below it.
pub fn lines(garden: &Garden) -> [String; 2] {
    let Garden { per, commits, hidden, since, .. } = garden;
    let what = match (commits, hidden) {
        (0, _) => format!("private contributions since {since}"),
        (_, 0) => format!("net lines of code in {} since {since}", plural(*commits, "commit")),
        _ => format!("net lines of public code in {} since {since}", plural(*commits, "commit")),
    };
    let more = match (commits, hidden) {
        (0, _) | (_, 0) => String::new(),
        _ => format!("and {} · ", plural(*hidden, "private contribution")),
    };
    let dot = match (per, hidden) {
        (1, 0) => "one dot per commit".to_owned(),
        (1, _) => "one dot each".to_owned(),
        (_, 0) => format!("one dot for {} commits", full(*per)),
        _ => format!("one dot for {}", full(*per)),
    };
    let private = if garden.private { " · mostly private" } else { "" };
    let mut second = format!("{more}{dot} · one flower per {}{private}", garden.period);
    second[..1].make_ascii_uppercase();
    [what, second]
}

/// The languages with their positions and colors.
fn legend(garden: &Garden) -> Vec<(f64, &'static str, usize)> {
    let mut x = 8.0;
    let languages = garden.languages.iter().enumerate();
    let private = (garden.hidden > 0).then_some(("Private", PRIVATE));
    languages
        .map(|(at, &name)| (name, color(garden, at)))
        .chain(private)
        .map(|(name, color)| {
            let at = x;
            x += width(name, 13.0) + 32.0;
            (round(at), name, color)
        })
        .collect()
}

// ----------------------------------------------------------------- picture

struct Colors {
    ink: &'static str,
    soft: &'static str,
    rule: &'static str,
    stem: &'static str,
    /// The last one is for private contributions.
    groups: [&'static str; GROUPS + 1],
    glow: f64,
}

/// The color of private contributions, whose dots are almost empty.
const PRIVATE: usize = GROUPS;

/// The background is that of GitHub.
const LIGHT: Colors = Colors {
    ink: "#1f2328",
    soft: "#59636e",
    rule: "#d1d9e0",
    stem: "#7fb58f",
    groups: ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#a3a3a3", "#8c93b8"],
    glow: 0.16,
};
const DARK: Colors = Colors {
    ink: "#f0f6fc",
    soft: "#9198a1",
    rule: "#3d444d",
    stem: "#2f6b46",
    groups: ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#75757a", "#8a90b8"],
    glow: 0.3,
};

/// Seconds after which a flower leaves the ground.
fn begin(flower: &Flower) -> f64 {
    0.3 + SEASON * flower.time
}

/// Seconds that a head needs to open.
fn opening(flower: &Flower) -> f64 {
    (0.25 + flower.all_dots() as f64 * 0.012).min(1.6)
}

/// The color of "Other" is always the last one.
fn color(garden: &Garden, at: usize) -> usize {
    if garden.languages.get(at).is_none_or(|&name| name == "Other") { GROUPS - 1 } else { at }
}

/// Draws an SVG without a background that grows once when somebody opens it.
pub fn draw(garden: &Garden, theme: Theme) -> String {
    let dark = theme == Theme::Dark;
    let colors = if dark { &DARK } else { &LIGHT };
    let title = format!("{}: {} {}", escape(&garden.name), full(total(garden)), lines(garden)[0]);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" \
         width=\"{WIDTH}\" height=\"{HEIGHT}\" role=\"img\" aria-label=\"{title}\">\
         <title>{title}</title><style>\
         text{{font:14px system-ui,-apple-system,'Segoe UI','DejaVu Sans',sans-serif;fill:{soft}}}\
         .n{{font-size:42px;font-weight:680;letter-spacing:-1.4px;fill:{ink}}}.y{{font-size:13px}}\
         .r{{transform:translateY(-{strip}px);animation:r {end:.1}s steps({FRAMES}) backwards}}\
         .s{{fill:none;stroke:{stem};stroke-linecap:round;stroke-dasharray:1;\
         animation:s .9s cubic-bezier(.3,0,.2,1) backwards}}\
         .l{{fill:{stem};transform-box:fill-box;animation:d .5s ease-out backwards}}\
         .p{{animation:p 7s ease-in-out infinite alternate}}\
         .g{{animation:g 1.2s ease-out backwards}}\
         .d circle{{transform-box:fill-box;transform-origin:center;\
         animation:d .45s cubic-bezier(.3,1.6,.5,1) backwards}}\
         @keyframes r{{from{{transform:none}}to{{transform:translateY(-{strip}px)}}}}\
         @keyframes s{{from{{stroke-dashoffset:1}}to{{stroke-dashoffset:0}}}}\
         @keyframes d{{from{{transform:scale(0)}}to{{transform:scale(1)}}}}\
         @keyframes g{{from{{opacity:0}}}}\
         @keyframes p{{from{{transform:rotate(-.7deg)}}to{{transform:rotate(.7deg)}}}}",
        soft = colors.soft,
        ink = colors.ink,
        stem = colors.stem,
        end = end(garden),
        strip = FRAMES * STRIP,
    );
    for (at, color) in colors.groups.iter().enumerate() {
        let _ = match at {
            PRIVATE => write!(
                out,
                ".c{at}{{fill:{color};fill-opacity:.28;stroke:{color};stroke-width:1.3}}"
            ),
            _ => write!(out, ".c{at}{{fill:{color}}}"),
        };
    }
    out.push_str(if dark { FIREFLIES } else { BUTTERFLIES });
    out.push_str(
        "@media(prefers-reduced-motion:reduce){.b{display:none}*{animation:none!important}}\
         </style><defs>",
    );
    for (at, color) in colors.groups.iter().enumerate() {
        let _ = write!(
            out,
            "<radialGradient id=\"g{at}\"><stop offset=\".3\" stop-color=\"{color}\" \
             stop-opacity=\"{}\"/><stop offset=\"1\" stop-color=\"{color}\" stop-opacity=\"0\"/>\
             </radialGradient>",
            colors.glow
        );
    }
    out.push_str("</defs>");
    draw_ground(&mut out, garden, colors);
    // Small flowers are in front.
    let mut order: Vec<_> = garden.flowers.iter().collect();
    order.sort_by(|a, b| b.radius.total_cmp(&a.radius));
    order.into_iter().for_each(|flower| draw_flower(&mut out, garden, flower));
    draw_animals(&mut out, garden, dark);
    draw_words(&mut out, garden);
    out.push_str("</svg>\n");
    out
}

/// How often the number of lines changes while the garden grows.
const FRAMES: u32 = 40;
/// The numbers are below each other and roll through a window, so there are never
/// two at the same time.
const STRIP: u32 = 60;

/// Seconds until everything has grown.
fn end(garden: &Garden) -> f64 {
    let end = |flower: &Flower| begin(flower) + 0.6 + opening(flower);
    garden.flowers.iter().map(end).fold(0.0, f64::max)
}

fn draw_words(out: &mut String, garden: &Garden) {
    let end = end(garden);
    out.push_str("<clipPath id=\"w\"><path d=\"M0 0h420v54h-420z\"/></clipPath><g clip-path=\"url(#w)\"><g class=\"r\">");
    for frame in 0..=FRAMES {
        let time = end * f64::from(frame) / f64::from(FRAMES);
        let grown = garden.flowers.iter().map(|flower| {
            let part = (time - begin(flower) - 0.4) / (opening(flower) + 0.2);
            let lines = flower.added as f64 - flower.removed as f64;
            part.clamp(0.0, 1.0) * if garden.commits == 0 { flower.hidden as f64 } else { lines }
        });
        let number = if frame == FRAMES { total(garden) } else { grown.sum::<f64>() as i64 };
        let y = 42 + frame * STRIP;
        let _ = write!(out, "<text class=\"n\" x=\"6\" y=\"{y}\">{}</text>", full(number));
    }
    out.push_str("</g></g>");
    for (line, y) in lines(garden).iter().zip([66, 87]) {
        let _ = write!(out, "<text x=\"8\" y=\"{y}\">{}</text>", escape(line));
    }
    for (x, name, color) in legend(garden) {
        let _ = write!(
            out,
            "<circle class=\"c{color}\" cx=\"{}\" cy=\"109\" r=\"{}\"/><text class=\"y\" \
             x=\"{}\" y=\"113.5\">{name}</text>",
            round(x + 5.0),
            if color == PRIVATE { 4.4 } else { 5.0 },
            round(x + 15.0)
        );
    }
}

fn draw_ground(out: &mut String, garden: &Garden, colors: &Colors) {
    let _ = write!(
        out,
        "<path d=\"M8 {GROUND}.5H{}\" stroke=\"{}\"/><path d=\"",
        WIDTH - 8.0,
        colors.rule
    );
    // Some grass, which has no meaning.
    for at in 0..46 {
        let x = 14.0 + (f64::from(at) + chance(f64::from(at) + 0.5)) * 17.6;
        let high = 4.0 + 7.0 * chance(f64::from(at) + 0.2);
        let lean = 6.0 * chance(f64::from(at) + 0.7) - 3.0;
        let _ = write!(
            out,
            "M{} {GROUND}q0 {} {} {}m{} {}q0 {} {} {}",
            round(x),
            round(-high * 0.6),
            round(lean),
            round(-high),
            round(2.5 - lean),
            round(high),
            round(-high * 0.4),
            round(2.0 - lean * 0.4),
            round(-high * 0.65)
        );
    }
    let _ = write!(
        out,
        "\" fill=\"none\" stroke=\"{}\" stroke-linecap=\"round\" opacity=\".55\"/>",
        colors.stem
    );
    for (x, words) in &garden.times {
        // Long words at the edge must not leave the picture.
        let from = width(words, 13.0) / 2.0;
        let middle = x.clamp(8.0 + from, WIDTH - 8.0 - from);
        let _ = write!(
            out,
            "<path d=\"M{x} {GROUND}v6\" stroke=\"{}\"/><text class=\"y\" x=\"{}\" y=\"{}\" \
             text-anchor=\"middle\">{words}</text>",
            colors.rule,
            round(middle),
            GROUND + 23.0
        );
    }
}

fn draw_flower(out: &mut String, garden: &Garden, flower: &Flower) {
    let &Flower { root, x, y, radius, .. } = flower;
    let (begin, opening, seed) = (begin(flower), opening(flower), root);
    let [one, two] = bends(root, x, y);
    let _ = write!(
        out,
        "<g class=\"p\" style=\"transform-origin:{}px {GROUND}px;animation-delay:{:.1}s\">\
         <path class=\"s\" pathLength=\"1\" stroke-width=\"{}\" style=\"animation-delay:{begin:.2}s\" \
         d=\"M{} {GROUND}C{} {} {} {} {} {}\"/>",
        round(root),
        -7.0 * chance(seed + 50.0),
        round(1.4 + (radius / 24.0).min(3.0)),
        round(root),
        round(one.0),
        round(one.1),
        round(two.0),
        round(two.1),
        round(x),
        round(y)
    );
    let size = (6.0 + radius / 6.0).min(15.0);
    let side = if chance(seed + 9.0) < 0.5 { -1.0 } else { 1.0 };
    let _ = write!(
        out,
        "<path class=\"l\" style=\"transform-origin:{} 100%;animation-delay:{:.2}s\" \
         d=\"M{} {}q{} {} {} {}q{} {} {} {}z\"/>",
        if side < 0.0 { "100%" } else { "0" },
        begin + 0.35,
        round(root),
        round(GROUND - (GROUND - y) * 0.2),
        round(side * size * 0.2),
        round(-size * 0.8),
        round(side * size),
        round(-size * 0.8),
        round(-side * size * 0.1),
        round(size * 0.8),
        round(-side * size),
        round(size * 0.8)
    );

    // One ring for every language, the most frequent one outside.
    let dots = flower.dots.iter().enumerate();
    let mut rings: Vec<_> = dots.map(|(at, &many)| (many, color(garden, at))).collect();
    rings.push((flower.buds, PRIVATE));
    rings.sort_by_key(|ring| ring.0);
    let outside = rings.last().map_or(PRIVATE, |ring| ring.1);
    let _ = write!(
        out,
        "<circle class=\"g\" cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"url(#g{outside})\" \
         style=\"animation-delay:{:.2}s\"/><g class=\"d\">",
        round(x),
        round(y),
        // It must not end at the edge of the picture.
        round((radius * 1.45 + 5.0).min(x).min(y).min(WIDTH - x)),
        begin + 0.6
    );
    let (space, count) = (space(garden), flower.all_dots());
    let dots = rings.iter().flat_map(|&(many, color)| repeat_n(color, many as usize));
    for (index, color) in dots.enumerate() {
        // Like the seeds of a sunflower every dot has the same room.
        let far = if count == 1 { 0.0 } else { space * (index as f64 + 0.5).sqrt() };
        let angle = seed + index as f64 * PI * (3.0 - 5f64.sqrt());
        let _ = write!(
            out,
            "<circle class=\"c{color}\" cx=\"{}\" cy=\"{}\" r=\"{}\" style=\"animation-delay:{:.2}s\"/>",
            round(x + far * angle.cos()),
            round(y + far * angle.sin()),
            // The line of a circle needs room as well.
            round(space * 0.7 - if color == PRIVATE { 0.6 } else { 0.0 }),
            begin + 0.6 + opening * index as f64 / count as f64
        );
    }
    out.push_str("</g></g>");
}

const FIREFLIES: &str = ".b{fill:#ffe9a3;opacity:0;animation:b 9s ease-in-out infinite}\
    @keyframes b{0%,100%{opacity:0}20%{opacity:.9;transform:translate(14px,-18px)}\
    35%{opacity:.15}50%{opacity:.8;transform:translate(-10px,-34px)}65%{opacity:.1}\
    80%{opacity:.85;transform:translate(16px,-14px)}}";
const BUTTERFLIES: &str = ".b{animation:b 16s ease-in-out infinite}\
    .w{transform-box:fill-box;animation:w .34s ease-in-out infinite alternate}\
    @keyframes w{from{transform:scaleX(1)}to{transform:scaleX(.25)}}\
    @keyframes b{0%,100%{transform:none}20%{transform:translate(46px,-34px) rotate(14deg)}\
    40%{transform:translate(98px,4px) rotate(-8deg)}60%{transform:translate(60px,30px) \
    rotate(-20deg)}80%{transform:translate(-24px,-16px) rotate(8deg)}}";

/// Only for fun. They come when everything has grown.
fn draw_animals(out: &mut String, garden: &Garden, dark: bool) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Id;

    const NOW: i64 = 1_798_240_683;
    const RUST: Language = 39;

    fn commit(authored: i64, added: u32, removed: u32) -> Commit {
        let zero = gix_hash::ObjectId::null(gix_hash::Kind::Sha1);
        Commit {
            id: Id::from(&*zero),
            authored,
            committed: authored,
            subject: "secret".into(),
            merge: false,
            step: true,
            added,
            removed,
            growth: [(RUST, added as i32 - removed as i32)].into(),
        }
    }

    fn check(garden: &Garden) {
        let sum = |pick: fn(&Flower) -> u64| garden.flowers.iter().map(pick).sum::<u64>();
        assert_eq!(sum(|flower| flower.commits), garden.commits);
        assert_eq!(sum(|flower| flower.parts.iter().map(|part| part.0).sum()), garden.commits);
        assert_eq!(sum(|flower| flower.hidden), garden.hidden);
        assert!(sum(Flower::all_dots) <= MOST_DOTS + garden.flowers.len() as u64);
        for (at, flower) in garden.flowers.iter().enumerate() {
            assert!(flower.x - flower.radius >= 0.0 && flower.x + flower.radius <= WIDTH);
            assert!(flower.y - flower.radius >= 0.0 && flower.y + flower.radius <= GROUND);
            for other in &garden.flowers[..at] {
                let apart = flower.radius + other.radius;
                assert!(!near((flower.x, flower.y), (other.x, other.y), apart), "{}", flower.label);
            }
        }
        for theme in [Theme::Light, Theme::Dark] {
            let picture = draw(garden, theme);
            assert!(picture.starts_with("<svg ") && picture.ends_with("</svg>\n"));
            assert!(!picture.contains("NaN") && !picture.replace("infinite", "").contains("inf"));
            assert!(!picture.contains("secret"));
            assert!(picture.len() < 160_000, "{}", picture.len());
        }
    }

    #[test]
    fn months_languages_and_lines_add_up() {
        assert_eq!(plant("me", &[], &[(24_000, 0)], false, NOW), None);
        let mut commits = vec![commit(NOW, 10, 2), commit(NOW - 40 * DAY, 5, 5)];
        commits.push(Commit { growth: Box::default(), ..commit(NOW, 0, 0) });
        commits.push(Commit { merge: true, ..commit(NOW, 100, 0) });
        // A clock that was wrong, once with a useful second time and once without.
        commits.push(Commit { committed: NOW, ..commit(0, 1, 0) });
        commits.push(commit(NOW + 900 * DAY, 1, 0));
        let garden = plant("a<b>", &commits, &[], true, NOW).unwrap();
        assert_eq!((garden.commits, garden.added, garden.removed), (4, 16, 7));
        assert_eq!((garden.period, garden.per), ("month", 1));
        assert_eq!(garden.languages, ["Rust", "Other"]);
        let labels: Vec<_> = garden.flowers.iter().map(|flower| &*flower.label).collect();
        assert_eq!(labels, ["November 2026", "December 2026"]);
        assert_eq!(garden.flowers[1].parts, [(2, 9), (1, 0)]);
        assert!(
            draw(&garden, Theme::Light).contains("a&lt;b&gt;: 9 net lines of code in 4 commits")
        );
        check(&garden);
    }

    #[test]
    fn many_commits_get_fewer_flowers_and_dots() {
        for (years, count, period) in
            [(1, 3000, "month"), (2, 900, "month"), (5, 9000, "quarter"), (17, 60_000, "year")]
        {
            let step = years * 365 * DAY / count;
            let commits: Vec<_> = (0..count).map(|at| commit(NOW - at * step, 3, 1)).collect();
            let garden = plant("me", &commits, &[], false, NOW).unwrap();
            assert_eq!(garden.period, period);
            check(&garden);
        }
    }

    #[test]
    fn a_joke_about_the_past_takes_no_room() {
        let mut commits: Vec<_> = (0..100).map(|at| commit(NOW - at * 5 * DAY, 2, 0)).collect();
        commits.push(commit(NOW - 36 * 365 * DAY, 7, 0));
        let garden = plant("me", &commits, &[], false, NOW).unwrap();
        assert_eq!((garden.commits, garden.added, &*garden.since), (101, 207, "August 2025"));
        check(&garden);
        // Two old ones among ten are no joke.
        commits.truncate(8);
        commits.extend([1, 2].map(|at| commit(NOW - 9 * 365 * DAY - at, 1, 0)));
        assert_eq!(plant("me", &commits, &[], false, NOW).unwrap().since, "December 2017");
    }

    #[test]
    fn private_contributions_have_only_a_number() {
        let today = month(NOW);
        let commits = [commit(NOW, 10, 2), commit(NOW, 1, 0)];
        // Also in months without any commits.
        let hidden = [(today - 5, 40), (today - 4, 0), (today, 3)];
        let garden = plant("me", &commits, &hidden, false, NOW).unwrap();
        assert_eq!((garden.commits, garden.hidden, garden.per), (2, 43, 1));
        assert_eq!(garden.flowers.len(), 2);
        assert_eq!((garden.flowers[0].buds, &*garden.since), (40, "July 2026"));
        assert_eq!((garden.flowers[1].buds, garden.flowers[1].all_dots()), (3, 5));
        let picture = draw(&garden, Theme::Light);
        // One of them explains the others.
        assert_eq!(picture.matches("<circle class=\"c6\"").count(), 44);
        assert!(picture.contains("me: 9 net lines of public code in 2 commits since July 2026"));
        assert!(picture.contains("And 43 private contributions · one dot each"));
        check(&garden);

        let garden = plant("me", &[], &[(today - 200, 7000), (today, 9000)], false, NOW).unwrap();
        assert_eq!((garden.period, garden.languages.len()), ("year", 0));
        assert!(draw(&garden, Theme::Dark).contains("me: 16,000 private contributions since"));
        check(&garden);
    }

    #[test]
    fn dots_are_shared_fairly() {
        assert_eq!(share(&[3, 0], 1), [3, 0]);
        assert_eq!(share(&[14, 4, 2], 10), [1, 1, 0]);
        // Even a single commit is visible.
        assert_eq!(share(&[0, 1], 50), [0, 1]);
        assert_eq!(share(&[0], 50), [0]);
    }
}
