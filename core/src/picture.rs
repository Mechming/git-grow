//! The statistics as a picture, for places that show no interactive page, such
//! as the README of a repository.

use crate::data::{DAY, Data, GROUPS, date, full, hour, short, weekday};
use chrono::Datelike;
use rustc_hash::FxHashMap;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Light,
    Dark,
}

struct Colors {
    ink: &'static str,
    soft: &'static str,
    rule: &'static str,
    empty: &'static str,
    groups: [&'static str; GROUPS],
    /// How dots mix that lie on top of each other.
    blend: &'static str,
}

const LIGHT: Colors = Colors {
    ink: "#17181b",
    soft: "#62656e",
    rule: "#e4e4e2",
    empty: "#eeeeec",
    groups: ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#a3a3a3"],
    blend: "multiply",
};
const DARK: Colors = Colors {
    ink: "#ededf0",
    soft: "#9296a1",
    rule: "#2b2f37",
    empty: "#1d2026",
    groups: ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#75757a"],
    blend: "screen",
};

const WIDTH: i64 = 960;
const HEIGHT: i64 = 936;
/// Room for the numbers on the left.
const LEFT: i64 = 48;
const PLOT: i64 = WIDTH - LEFT;

/// Draws everything into one SVG without a background. `name` is for people
/// who cannot see it.
pub fn draw(data: &Data, name: &str, theme: Theme) -> String {
    let colors = if theme == Theme::Dark { &DARK } else { &LIGHT };
    let mut out = String::new();
    let (first, last) = data.span().unwrap_or_default();
    let (from, to) = (first - first.rem_euclid(DAY), last - last.rem_euclid(DAY) + DAY);
    let title = format!("{}: {} lines of code", escape(name), full(data.total()));
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" \
         width=\"{WIDTH}\" height=\"{HEIGHT}\" role=\"img\" aria-label=\"{title}\">\
         <title>{title}</title><style>\
         text{{font:13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:{soft}}}\
         .h{{font-size:16px;font-weight:600;fill:{ink}}}\
         .n{{font-size:30px;font-weight:650;letter-spacing:-1px;fill:{ink}}}\
         .g{{stroke:{rule}}}\
         .r{{animation:r 2.4s cubic-bezier(.4,0,.2,1)}}\
         @keyframes r{{from{{clip-path:inset(0 100% 0 0)}}to{{clip-path:inset(0)}}}}\
         @media(prefers-reduced-motion:reduce){{.r{{animation:none}}}}\
         </style>",
        soft = colors.soft,
        ink = colors.ink,
        rule = colors.rule,
    );
    draw_numbers(&mut out, data);
    draw_growth(&mut out, data, colors, from, to);
    draw_commits(&mut out, data, colors, from, to);
    draw_calendar(&mut out, data, colors, last);
    draw_hours(&mut out, data, colors);
    out.push_str("</svg>\n");
    out
}

/// A small picture with its own background, to share and to put into a README.
/// It has the size that websites show for links.
pub fn draw_card(data: &Data, name: &str) -> String {
    const WIDTH: i64 = 1200;
    const HEIGHT: i64 = 630;
    let mut out = String::new();
    let (first, last) = data.span().unwrap_or_default();
    let span = (first - first.rem_euclid(DAY), last - last.rem_euclid(DAY) + DAY);
    let title = format!("{}: {} lines of code", escape(name), full(data.total()));
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" \
         width=\"{WIDTH}\" height=\"{HEIGHT}\" role=\"img\" aria-label=\"{title}\">\
         <title>{title}</title><style>\
         text{{font-family:system-ui,-apple-system,'Segoe UI','DejaVu Sans',sans-serif}}\
         </style><defs><clipPath id=\"c\"><rect width=\"{WIDTH}\" height=\"{HEIGHT}\" rx=\"24\"/>\
         </clipPath><linearGradient id=\"f\" x2=\"0\" y2=\"1\"><stop offset=\".6\" stop-color=\"#0e0f12\"/>\
         <stop offset=\"1\" stop-color=\"#0e0f12\" stop-opacity=\"0\"/></linearGradient></defs>\
         <g clip-path=\"url(#c)\"><rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"#0e0f12\"/>"
    );
    let sky = Place { left: 0, top: 150, right: WIDTH, bottom: HEIGHT };
    draw_dots(&mut out, data, &DARK, span, sky, 1.3);
    let most = data.steps.iter().map(|step| step.sizes.iter().sum::<i64>()).max().unwrap_or(0);
    let growth = Place { left: 0, top: 350, right: WIDTH, bottom: HEIGHT };
    draw_areas(&mut out, data, &DARK, span, growth, most.max(1));
    // The words stay readable on top of the dots.
    let _ = write!(out, "<rect width=\"{WIDTH}\" height=\"400\" fill=\"url(#f)\"/>");

    let (owner, short_name) = name.rsplit_once('/').unwrap_or(("", name));
    let mut y = 104;
    let mut line = |x: i64, y: i64, size: i64, color: &str, bold: bool, words: &str| {
        let weight = if bold { 700 } else { 400 };
        let _ = write!(
            out,
            "<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\" font-weight=\"{weight}\" \
             fill=\"{color}\">{}</text>",
            escape(words)
        );
    };
    if !owner.is_empty() {
        line(64, 82, 34, DARK.soft, false, owner);
        y = 162;
    }
    // Long names get smaller letters, so that they fit.
    let size = (1900 / short_name.chars().count().max(1) as i64).clamp(36, 84);
    line(60, y, size, DARK.ink, true, short_name);
    let since = date(first).year();
    let numbers = format!(
        "{} lines of code, {} commits since {since}",
        full(data.total()),
        full(data.work().count() as i64)
    );
    line(64, y + 58, 32, DARK.ink, false, &numbers);
    let sizes = data.steps.last().map(|step| step.sizes).unwrap_or_default();
    let total = data.total().max(1);
    let mut x = 64;
    let mut squares = String::new();
    for (group, language) in data.groups() {
        let part = sizes[group] * 100 / total;
        if part == 0 {
            continue;
        }
        let words = format!("{language} {part}%");
        let color = DARK.groups[group];
        let _ = write!(
            squares,
            "<rect x=\"{x}\" y=\"{}\" width=\"18\" height=\"18\" rx=\"5\" fill=\"{color}\"/>",
            y + 86
        );
        line(x + 28, y + 103, 24, DARK.soft, false, &words);
        x += 64 + words.chars().count() as i64 * 13;
    }
    out.push_str(&squares);
    let _ = writeln!(
        out,
        "<text x=\"1136\" y=\"82\" font-size=\"28\" font-weight=\"600\" text-anchor=\"end\" \
         fill=\"{}\">git-grow</text></g></svg>",
        DARK.soft
    );
    out
}

/// Text for HTML and SVG.
pub fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    text.replace('"', "&quot;")
}

fn text(out: &mut String, x: i64, y: i64, attributes: &str, text: &str) {
    let _ = write!(out, "<text x=\"{x}\" y=\"{y}\"{attributes}>{}</text>", escape(text));
}

const HEADING: &str = " class=\"h\"";
const RIGHT: &str = " text-anchor=\"end\"";

fn draw_numbers(out: &mut String, data: &Data) {
    let (mut added, mut removed, mut commits) = (0i64, 0i64, 0i64);
    let mut days = rustc_hash::FxHashSet::default();
    for commit in data.work() {
        added += i64::from(commit.added);
        removed += i64::from(commit.removed);
        commits += 1;
        days.insert(commit.authored.div_euclid(DAY));
    }
    let numbers = [
        (full(data.total()), "Lines of code"),
        (full(commits), "Commits"),
        (format!("+{}", full(added)), "Lines added"),
        (format!("−{}", full(removed)), "Lines removed"),
        (full(days.len() as i64), "Days with commits"),
    ];
    for (at, (number, name)) in numbers.iter().enumerate() {
        text(out, at as i64 * 198, 34, " class=\"n\"", number);
        text(out, at as i64 * 198, 56, "", name);
    }
}

fn grid(out: &mut String, y: i64, label: &str) {
    let _ = write!(out, "<path class=\"g\" d=\"M{LEFT} {y}H{WIDTH}\"/>");
    text(out, LEFT - 10, y + 4, RIGHT, label);
}

/// The days, months or years below a chart.
fn draw_times(out: &mut String, from: i64, to: i64, y: i64) {
    let days = (to - from) / DAY;
    let x = |time: i64| LEFT + (time - from) * PLOT / (to - from).max(1);
    let mut label = |time: i64, format: &str| {
        let anchor = if x(time) < LEFT + 20 { "" } else { " text-anchor=\"middle\"" };
        if (LEFT..WIDTH - 16).contains(&x(time)) {
            text(out, x(time), y, anchor, &date(time).format(format).to_string());
        }
    };
    if days <= 90 {
        let step = [1, 2, 7, 14].into_iter().find(|step| days / step <= 13).unwrap_or(14);
        (0..days).step_by(step as usize).for_each(|day| label(from + day * DAY, "%-d %b"));
        return;
    }
    let steps = [1, 2, 3, 6, 12, 24, 60, 120];
    let step = steps.into_iter().find(|step| days / 30 / step <= 11).unwrap_or(240);
    for day in 0..days {
        let time = from + day * DAY;
        let day = date(time);
        if day.day() == 1 && (i64::from(day.year()) * 12 + i64::from(day.month0())) % step == 0 {
            label(time, if step % 12 == 0 { "%Y" } else { "%b %Y" });
        }
    }
}

/// The corners of a chart.
#[derive(Clone, Copy)]
struct Place {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

/// The size of every language over time. `most` is the value at the upper edge.
fn draw_areas(
    out: &mut String,
    data: &Data,
    colors: &Colors,
    (from, to): (i64, i64),
    place: Place,
    most: i64,
) {
    let Place { left, top, right, bottom } = place;
    let y = |value: i64| bottom as f64 - value as f64 / most as f64 * (bottom - top) as f64;
    // Every language covers everything below it, so the largest sum comes first.
    for group in (0..GROUPS).rev() {
        if data.steps.iter().all(|step| step.sizes[group] == 0) {
            continue;
        }
        let _ = write!(out, "<path fill=\"{}\" d=\"M{left} {bottom}", colors.groups[group]);
        let mut level = String::new();
        for column in 0..right - left {
            let time = from + (to - from) * (column + 1) / (right - left) - 1;
            let at = data.steps.partition_point(|step| step.time <= time);
            let size =
                at.checked_sub(1).map_or(0, |at| data.steps[at].sizes[..=group].iter().sum());
            let next = format!("{:.1}", y(size));
            if next != level {
                let _ = write!(out, "H{}V{next}", left + column);
                level = next;
            }
        }
        let _ = write!(out, "H{right}V{bottom}z\"/>");
    }
}

fn draw_growth(out: &mut String, data: &Data, colors: &Colors, from: i64, to: i64) {
    const TOP: i64 = 126;
    const BOTTOM: i64 = 366;
    text(out, 0, 104, HEADING, "Lines of code");
    let mut x = 134;
    for (group, name) in data.groups() {
        let color = colors.groups[group];
        let _ = write!(
            out,
            "<rect x=\"{x}\" y=\"94\" width=\"10\" height=\"10\" rx=\"3\" fill=\"{color}\"/>"
        );
        text(out, x + 16, 104, "", name);
        x += 40 + name.len() as i64 * 8;
    }
    let total = |sizes: &[i64; GROUPS]| sizes.iter().sum::<i64>();
    let most = data.steps.iter().map(|step| total(&step.sizes)).max().unwrap_or(0).max(1);
    // Round numbers up to at least the largest size.
    let raw = most as f64 / 4.0;
    let power = 10f64.powf(raw.log10().floor()).max(1.0);
    let factor = [1.0, 2.0, 5.0, 10.0].into_iter().find(|step| step * power >= raw);
    let step = (factor.unwrap_or(10.0) * power) as i64;
    let top = (most as u64).div_ceil(step as u64) as i64 * step;
    let y = |value: i64| BOTTOM as f64 - value as f64 / top as f64 * (BOTTOM - TOP) as f64;
    for value in (0..=top).step_by(step as usize) {
        grid(out, y(value).round() as i64, &short(value));
    }
    out.push_str("<g class=\"r\">");
    let place = Place { left: LEFT, top: TOP, right: WIDTH, bottom: BOTTOM };
    draw_areas(out, data, colors, (from, to), place, top);
    out.push_str("</g>");
    draw_times(out, from, to, BOTTOM + 20);
}

/// All commits by date and time of day.
fn draw_dots(
    out: &mut String,
    data: &Data,
    colors: &Colors,
    (from, to): (i64, i64),
    place: Place,
    scale: f64,
) {
    let Place { left, top, right, bottom } = place;
    let count = data.work().count() as f64;
    let crowd = (30.0 / count.sqrt()).clamp(0.45, 1.0);
    let strength = (16.0 / count.sqrt()).clamp(0.3, 0.8);
    // Dots of the same kind share a path, which keeps the file small. Those in
    // one path do not add up where they overlap, so there are a few for each.
    const LAYERS: usize = 4;
    let mut paths: FxHashMap<(usize, u32, usize), String> = FxHashMap::default();
    for (at, commit) in data.work().enumerate() {
        let lines = f64::from(commit.added) + f64::from(commit.removed);
        let size = (2.6 + lines.sqrt() * 0.84 * crowd).min(56.0) * scale;
        let size = if size < 12.0 { size.round() } else { (size / 4.0).round() * 4.0 } as u32;
        let most = commit.growth.iter().max_by_key(|(_, lines)| lines.unsigned_abs());
        let group = most.map_or(GROUPS - 1, |(language, _)| data.group(*language));
        let x = left as f64
            + (commit.authored - from) as f64 / (to - from) as f64 * (right - left) as f64;
        let day = commit.authored.rem_euclid(DAY) as f64 / DAY as f64;
        let y = top as f64 + day * (bottom - top) as f64;
        let path = paths.entry((group, size, at % LAYERS)).or_default();
        let _ = write!(path, "M{x:.0} {y:.0}h0");
    }
    let mut paths: Vec<_> = paths.into_iter().collect();
    // Large dots are in the back.
    paths.sort_unstable_by_key(|((group, size, layer), _)| (u32::MAX - size, *group, *layer));
    let _ = write!(
        out,
        "<g fill=\"none\" stroke-linecap=\"round\" style=\"mix-blend-mode:{}\">",
        colors.blend
    );
    for ((group, size, _), path) in paths {
        let opacity = if size > 12 { strength * 0.5 } else { strength };
        let _ = write!(
            out,
            "<path stroke=\"{}\" stroke-width=\"{size}\" opacity=\"{opacity:.2}\" \
             style=\"mix-blend-mode:{}\" d=\"{path}\"/>",
            colors.groups[group], colors.blend
        );
    }
    out.push_str("</g>");
}

fn draw_commits(out: &mut String, data: &Data, colors: &Colors, from: i64, to: i64) {
    const TOP: i64 = 446;
    const BOTTOM: i64 = 716;
    text(out, 0, 426, HEADING, "Every commit");
    text(out, 122, 426, "", "by date and time of day, larger commits have larger dots");
    for hour in [0, 6, 12, 18, 24] {
        grid(out, TOP + hour * (BOTTOM - TOP) / 24, &format!("{hour}:00"));
    }
    let place = Place { left: LEFT, top: TOP, right: WIDTH, bottom: BOTTOM };
    out.push_str("<g class=\"r\">");
    draw_dots(out, data, colors, (from, to), place, 1.0);
    out.push_str("</g>");
    draw_times(out, from, to, BOTTOM + 20);
}

/// Number of commits as a strength from 0.25 to 1.
fn heat(count: u32, most: u32) -> f64 {
    0.25 + 0.75 * f64::from(count) / f64::from(most.max(1))
}

fn draw_calendar(out: &mut String, data: &Data, colors: &Colors, last: i64) {
    const TOP: i64 = 812;
    const SIZE: i64 = 11;
    const WEEKS: i64 = 53;
    text(out, 0, 776, HEADING, "Commits per day");
    let today = last.div_euclid(DAY);
    let monday = today - weekday(last) - (WEEKS - 1) * 7;
    let mut days = vec![0u32; (WEEKS * 7) as usize];
    for commit in data.work() {
        let at = commit.authored.div_euclid(DAY) - monday;
        if let Some(day) = usize::try_from(at).ok().and_then(|at| days.get_mut(at)) {
            *day += 1;
        }
    }
    for (row, name) in [(0, "Mon"), (2, "Wed"), (4, "Fri")] {
        text(out, 0, TOP + row * SIZE + 9, "", name);
    }
    let most = days.iter().copied().max().unwrap_or(0);
    let mut free = 0;
    for (at, &count) in days.iter().enumerate() {
        let (at, day) = (at as i64, monday + at as i64);
        if day > today {
            break;
        }
        let (x, y) = (34 + at / 7 * SIZE, TOP + at % 7 * SIZE);
        if date(day * DAY).day() == 1 && x >= free {
            text(out, x, TOP - 8, "", &date(day * DAY).format("%b").to_string());
            free = x + 34;
        }
        let (color, opacity) = match count {
            0 => (colors.empty, 1.0),
            _ => (colors.groups[0], heat(count, most)),
        };
        let _ = write!(
            out,
            "<rect x=\"{x}\" y=\"{y}\" width=\"9\" height=\"9\" rx=\"2\" fill=\"{color}\" \
             opacity=\"{opacity:.2}\"/>"
        );
    }
}

fn draw_hours(out: &mut String, data: &Data, colors: &Colors) {
    const START: i64 = 680;
    const BOTTOM: i64 = 890;
    text(out, START, 776, HEADING, "Commits by hour");
    let mut hours = [0i64; 24];
    data.work().for_each(|commit| hours[hour(commit.authored) as usize] += 1);
    let most = hours.iter().copied().max().unwrap_or(0).max(1);
    let _ = write!(out, "<path class=\"g\" d=\"M{START} {BOTTOM}.5H{WIDTH}\"/>");
    for (hour, &count) in hours.iter().enumerate() {
        let x = START as f64 + hour as f64 * 11.7;
        let high = if count > 0 { (count * 88 / most).max(2) } else { 0 };
        let _ = write!(
            out,
            "<rect x=\"{x:.1}\" y=\"{}\" width=\"9\" height=\"{high}\" rx=\"2\" fill=\"{}\"/>",
            BOTTOM - high,
            colors.groups[0]
        );
        if hour % 6 == 0 {
            text(out, x as i64, BOTTOM + 18, "", &format!("{hour}:00"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_history_is_no_problem() {
        let picture = draw(&Data::default(), "a<b>&\"c\"", Theme::Light);
        assert!(picture.contains("a&lt;b&gt;&amp;&quot;c&quot;: 0 lines of code"));
        assert!(!picture.contains("NaN") && !picture.contains("inf"));
        let card = draw_card(&Data::default(), "a/<b>");
        assert!(card.contains("&lt;b&gt;") && !card.contains("NaN") && !card.contains("inf"));
    }
}
