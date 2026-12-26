//! Charts with a resolution of an eighth of a line.

use super::theme::{BACK, RULE, Rgb, SOFT, style, write_right};
use crate::data::short;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// Round numbers from zero to at least `max`.
pub fn ticks(max: i64, count: usize) -> Vec<i64> {
    let raw = max.max(1) as f64 / count.max(1) as f64;
    let power = 10f64.powf(raw.log10().floor());
    let nice = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|step| step * power >= raw);
    let step = ((nice.unwrap_or(10.0) * power) as i64).max(1);
    (0..=(max.max(1) as u64).div_ceil(step as u64) as i64).map(|at| at * step).collect()
}

/// Horizontal lines with their values. Returns the value at the upper edge.
pub fn grid(buffer: &mut Buffer, area: Rect, labels: u16, max: i64) -> i64 {
    // The largest value nearly reaches the edge, so that no line is wasted.
    let top = max.max(1) + max / 25;
    for &value in &ticks(max, usize::from(area.height / 4).clamp(1, 5))[1..] {
        let up = value as f64 / top as f64 * f64::from(area.height);
        if value > top {
            break;
        }
        let y = area.bottom() - (up.round() as u16).clamp(1, area.height);
        for x in area.left()..area.right() {
            buffer[(x, y)].set_symbol("─").set_fg(RULE.into());
        }
        let label = Rect { x: area.x - labels, width: labels, ..area };
        write_right(buffer, label, area.x - 1, y, &short(value), style(SOFT));
    }
    top
}

/// One column of colored parts that stand on top of each other.
pub fn column(buffer: &mut Buffer, area: Rect, x: u16, parts: &[(i64, Rgb)], top: i64) {
    let scale = f64::from(area.height) * 8.0 / top.max(1) as f64;
    let mut sum = 0;
    let mut edges = vec![0];
    for (value, _) in parts {
        sum += (*value).max(0);
        edges.push((sum as f64 * scale).round() as i64);
    }
    if sum > 0 && edges[parts.len()] == 0 {
        edges[parts.len()] = 1;
    }
    for row in 0..area.height {
        let (low, high) = (i64::from(row) * 8, i64::from(row) * 8 + 8);
        if low >= edges[parts.len()] {
            break;
        }
        // A character has two colors, so only the two largest parts are shown.
        let mut shares: Vec<(usize, i64, Rgb)> = Vec::new();
        for (at, (_, color)) in parts.iter().enumerate() {
            let share = edges[at + 1].min(high) - edges[at].max(low);
            if share > 0 {
                shares.push((at, share, *color));
            }
        }
        let empty = high - edges[parts.len()].min(high);
        if empty > 0 {
            shares.push((parts.len(), empty, BACK));
        }
        shares.sort_by_key(|share| std::cmp::Reverse(share.1));
        shares.truncate(2);
        shares.sort_by_key(|share| share.0);
        let cell = &mut buffer[(x, area.bottom() - 1 - row)];
        match shares[..] {
            [(_, _, only)] => cell.set_symbol(" ").set_bg(only.into()),
            [(_, lower, below), (_, upper, above)] => {
                let eighths = (lower * 8 + (lower + upper) / 2) / (lower + upper);
                cell.set_symbol(EIGHTHS[eighths.clamp(1, 7) as usize])
                    .set_fg(below.into())
                    .set_bg(above.into())
            }
            _ => cell,
        };
    }
}

/// A bar that hangs down from the upper edge.
pub fn hanging(buffer: &mut Buffer, area: Rect, x: u16, value: i64, color: Rgb, top: i64) {
    let scale = f64::from(area.height) * 8.0 / top.max(1) as f64;
    let mut left = ((value as f64 * scale).round() as i64).max(i64::from(value > 0));
    for y in area.top()..area.bottom() {
        if left <= 0 {
            break;
        }
        // The rest of the character is painted in the color of the background.
        let rest = (8 - left).max(0) as usize;
        buffer[(x, y)].set_symbol(EIGHTHS[rest]).set_fg(BACK.into()).set_bg(color.into());
        left -= 8;
    }
}

/// A horizontal bar with a fine end.
pub fn horizontal(buffer: &mut Buffer, area: Rect, part: f64, color: Rgb) {
    const PARTS: [&str; 8] = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let eighths = ((part * f64::from(area.width) * 8.0).round() as u16).max(u16::from(part > 0.0));
    for at in 0..area.width {
        let cell = &mut buffer[(area.x + at, area.y)];
        match eighths.saturating_sub(at * 8) {
            0 => break,
            8.. => cell.set_symbol("█").set_fg(color.into()),
            some => cell.set_symbol(PARTS[some as usize]).set_fg(color.into()),
        };
    }
}

/// A part of the picture for each size, as square as possible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub at: usize,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// `sizes` have to go from large to small.
pub fn treemap(sizes: &[i64], left: f64, top: f64, right: f64, bottom: f64) -> Vec<Tile> {
    let total: i64 = sizes.iter().sum();
    let (mut x, mut y, mut w, mut h) = (left, top, right - left, bottom - top);
    let mut tiles = Vec::with_capacity(sizes.len());
    if total <= 0 || w <= 0.0 || h <= 0.0 {
        return tiles;
    }
    let scale = w * h / total as f64;
    let mut start = 0;
    while start < sizes.len() && sizes[start] > 0 {
        let side = w.min(h);
        // The row grows as long as its worst tile gets closer to a square.
        let (mut end, mut sum, mut worst) = (start, 0.0, f64::INFINITY);
        while end < sizes.len() && sizes[end] > 0 {
            let next = sum + sizes[end] as f64 * scale;
            let (large, small) = (sizes[start] as f64 * scale, sizes[end] as f64 * scale);
            let square = side * side / (next * next);
            let ratio = (large * square).max(1.0 / (small * square));
            if ratio > worst {
                break;
            }
            (end, sum, worst) = (end + 1, next, ratio);
        }
        let (depth, mut along) = (sum / side, 0.0);
        for (at, &size) in sizes.iter().enumerate().take(end).skip(start) {
            let length = size as f64 * scale / depth;
            let (left, top, width, height) =
                if w >= h { (x, y + along, depth, length) } else { (x + along, y, length, depth) };
            tiles.push(Tile { at, left, top, right: left + width, bottom: top + height });
            along += length;
        }
        if w >= h {
            (x, w) = (x + depth, w - depth);
        } else {
            (y, h) = (y + depth, h - depth);
        }
        start = end;
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{ADDED, REMOVED};

    #[test]
    fn ticks_are_round_and_cover_everything() {
        assert_eq!(ticks(84_122, 4), [0, 25_000, 50_000, 75_000, 100_000]);
        assert_eq!(ticks(3, 4), [0, 1, 2, 3]);
        assert_eq!(ticks(0, 4), [0, 1]);
        for max in [1, 7, 99, 100, 101, 12_345, 1_000_000] {
            assert!(*ticks(max, 4).last().unwrap() >= max);
        }
    }

    #[test]
    fn columns_show_eighths_of_a_line() {
        let area = Rect::new(0, 0, 1, 2);
        let mut buffer = Buffer::empty(area);
        column(&mut buffer, area, 0, &[(8, ADDED), (4, REMOVED)], 16);
        assert_eq!(buffer[(0, 1)].bg, ADDED.into());
        assert_eq!((buffer[(0, 0)].symbol(), buffer[(0, 0)].fg), ("▄", REMOVED.into()));
        // Even a tiny value can be seen.
        let mut buffer = Buffer::empty(area);
        column(&mut buffer, area, 0, &[(1, ADDED)], 100_000);
        assert_eq!(buffer[(0, 1)].symbol(), "▁");
    }

    #[test]
    fn tiles_have_the_right_size() {
        let sizes = [600, 300, 200, 100, 50, 1];
        let tiles = treemap(&sizes, 0.0, 0.0, 50.0, 40.0);
        assert_eq!(tiles.len(), sizes.len());
        for tile in tiles {
            let area = (tile.right - tile.left) * (tile.bottom - tile.top);
            let expected = sizes[tile.at] as f64 * 2000.0 / 1251.0;
            assert!((area - expected).abs() < 1e-6);
            assert!(tile.right <= 50.0 + 1e-6 && tile.bottom <= 40.0 + 1e-6);
        }
        assert!(treemap(&[], 0.0, 0.0, 5.0, 5.0).is_empty());
    }
}
