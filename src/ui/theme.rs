//! Colors and small drawing helpers. The interface paints its own background,
//! so that all colors fit to each other in any terminal.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const BACK: Rgb = Rgb(0x10, 0x11, 0x14);
pub const PANEL: Rgb = Rgb(0x1c, 0x1e, 0x23);
pub const RULE: Rgb = Rgb(0x2a, 0x2c, 0x33);
pub const SOFT: Rgb = Rgb(0x8d, 0x90, 0x9a);
pub const INK: Rgb = Rgb(0xec, 0xec, 0xee);
pub const ACCENT: Rgb = GROUPS[0];
pub const ADDED: Rgb = Rgb(0x98, 0x87, 0xef);
pub const REMOVED: Rgb = Rgb(0xeb, 0x62, 0x63);
/// Neighbours in this order can be told apart by color-blind people as well.
pub const GROUPS: [Rgb; crate::data::GROUPS] = [
    Rgb(0x33, 0x8c, 0xed),
    Rgb(0xe7, 0x66, 0x24),
    Rgb(0x00, 0xa8, 0x88),
    Rgb(0xd2, 0x8e, 0x05),
    Rgb(0xe2, 0x4d, 0x8b),
    Rgb(0x75, 0x75, 0x7a),
];

impl Rgb {
    /// A part of this color on top of another one.
    pub fn over(self, below: Self, part: f64) -> Self {
        let mix = |a: u8, b: u8| (f64::from(a) * part + f64::from(b) * (1.0 - part)).round() as u8;
        Self(mix(self.0, below.0), mix(self.1, below.1), mix(self.2, below.2))
    }

    /// The closest of the 256 colors that every terminal has.
    fn indexed(self) -> u8 {
        let level = |value: u8| match value {
            ..48 => 0,
            48..115 => 1,
            _ => (value - 35) / 40,
        };
        let value = |level: u8| if level == 0 { 0 } else { 55 + 40 * level };
        let distance = |r: u8, g: u8, b: u8| {
            let square = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
            square(self.0, r) + square(self.1, g) + square(self.2, b)
        };
        let (r, g, b) = (level(self.0), level(self.1), level(self.2));
        let brightness = (u32::from(self.0) + u32::from(self.1) + u32::from(self.2)) / 3;
        let step = (brightness.saturating_sub(3) / 10).min(23) as u8;
        let gray = 8 + 10 * step;
        if distance(gray, gray, gray) < distance(value(r), value(g), value(b)) {
            232 + step
        } else {
            16 + 36 * r + 6 * g + b
        }
    }
}

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        static TRUE_COLOR: OnceLock<bool> = OnceLock::new();
        let known = || {
            let is = |name, values: &[&str]| {
                std::env::var(name).is_ok_and(|text| values.iter().any(|part| text.contains(part)))
            };
            is("COLORTERM", &["truecolor", "24bit"])
                || is("TERM", &["direct", "kitty", "alacritty", "ghostty", "foot", "wezterm"])
                || std::env::var_os("WT_SESSION").is_some()
        };
        if *TRUE_COLOR.get_or_init(known) {
            Self::Rgb(color.0, color.1, color.2)
        } else {
            Self::Indexed(color.indexed())
        }
    }
}

pub fn style(color: Rgb) -> Style {
    Style::new().fg(color.into())
}

pub fn bold(color: Rgb) -> Style {
    style(color).add_modifier(Modifier::BOLD)
}

/// Writes text into a line and returns the position after it. Text that does
/// not fit ends with an ellipsis.
pub fn write(buffer: &mut Buffer, area: Rect, x: u16, y: u16, text: &str, style: Style) -> u16 {
    let area = area.intersection(buffer.area);
    if y < area.top() || y >= area.bottom() || x < area.left() || x >= area.right() {
        return x;
    }
    let room = usize::from(area.right() - x);
    let (end, _) = buffer.set_stringn(x, y, text, room, style);
    if width(text) > room {
        buffer[(area.right() - 1, y)].set_symbol("…");
    }
    end
}

pub fn write_right(buffer: &mut Buffer, area: Rect, right: u16, y: u16, text: &str, style: Style) {
    let x = right.saturating_sub(width(text) as u16).max(area.left());
    write(buffer, area, x, y, text, style);
}

pub fn write_center(
    buffer: &mut Buffer,
    area: Rect,
    center: u16,
    y: u16,
    text: &str,
    style: Style,
) {
    let half = width(text) as u16 / 2;
    let last = area.right().saturating_sub(width(text) as u16);
    let x = center.saturating_sub(half).min(last).max(area.left());
    write(buffer, area, x, y, text, style);
}

pub fn width(text: &str) -> usize {
    ratatui::text::Span::raw(text).width()
}

pub fn fill(buffer: &mut Buffer, area: Rect, color: Rgb) {
    let area = area.intersection(buffer.area);
    for position in area.positions() {
        buffer[position].reset();
        buffer[position].set_bg(color.into());
    }
}

/// Picture elements with half the height of a character, which makes them
/// nearly square.
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    colors: Vec<Rgb>,
}

impl Pixels {
    pub fn new(area: Rect) -> Self {
        let (width, height) = (area.width.into(), usize::from(area.height) * 2);
        Self { width, height, colors: vec![BACK; width * height] }
    }

    pub fn fill(&mut self, left: usize, top: usize, right: usize, bottom: usize, color: Rgb) {
        for y in top..bottom.min(self.height) {
            let row = y * self.width;
            self.colors[row + left.min(self.width)..row + right.min(self.width)].fill(color);
        }
    }

    pub fn draw(&self, buffer: &mut Buffer, area: Rect) {
        for (at, position) in area.positions().enumerate() {
            let (x, y) = (at % self.width, at / self.width);
            let (top, bottom) =
                (self.colors[2 * y * self.width + x], self.colors[(2 * y + 1) * self.width + x]);
            let cell = &mut buffer[position];
            cell.reset();
            cell.set_bg(bottom.into());
            if top != bottom {
                cell.set_symbol("▀").set_fg(top.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_have_a_close_neighbour() {
        assert_eq!(Rgb(0, 0, 0).indexed(), 16);
        assert_eq!(Rgb(255, 255, 255).indexed(), 231);
        assert_eq!(Rgb(255, 0, 0).indexed(), 196);
        assert_eq!(BACK.indexed(), 233);
    }
}
