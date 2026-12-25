//! Where the code is now, folder by folder.

use super::charts::{Tile, horizontal, treemap};
use super::theme::{BACK, GROUPS, INK, Pixels, SOFT, bold, style, width, write, write_right};
use super::{Action, App};
use crate::data::{Data, full, plural, short};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use rustc_hash::FxHashMap;

#[derive(Default)]
struct Node {
    name: String,
    lines: i64,
    files: u32,
    /// Color of the language with most lines.
    group: usize,
    /// From large to small. Empty for files.
    children: Vec<Node>,
}

#[derive(Default)]
pub struct State {
    root: Node,
    /// Positions of the open folders, from the outside in.
    open: Vec<usize>,
    pub selected: usize,
    tiles: Vec<Tile>,
}

impl State {
    pub fn build(&mut self, data: &Data) {
        let files = data.files.iter().filter(|file| file.lines > 0);
        let files: Vec<_> = files
            .map(|file| (&*file.path, i64::from(file.lines), data.group(file.language)))
            .collect();
        self.root = folder(String::new(), &files);
        *self = Self { root: std::mem::take(&mut self.root), ..Self::default() };
    }

    fn folder(&self) -> &Node {
        self.open.iter().fold(&self.root, |node, &at| &node.children[at])
    }

    pub fn enter(&mut self) {
        let chosen = self.folder().children.get(self.selected);
        if chosen.is_some_and(|node| !node.children.is_empty()) {
            self.open.push(self.selected);
            self.selected = 0;
        }
    }

    pub fn leave(&mut self) {
        if let Some(at) = self.open.pop() {
            self.selected = at;
        }
    }

    /// Selects the closest tile in a direction.
    fn go(&mut self, right: f64, down: f64) {
        let center = |tile: &Tile| ((tile.left + tile.right) / 2.0, (tile.top + tile.bottom) / 2.0);
        let Some(here) = self.tiles.iter().find(|tile| tile.at == self.selected).map(center) else {
            self.selected = 0;
            return;
        };
        let distance = |tile: &Tile| {
            let there = center(tile);
            let (x, y) = (there.0 - here.0, there.1 - here.1);
            let (along, aside) = (x * right + y * down, (x * down).abs() + (y * right).abs());
            (along > 0.5).then_some(along + 2.0 * aside)
        };
        let next = self.tiles.iter().filter_map(|tile| Some((distance(tile)?, tile.at)));
        if let Some((_, at)) = next.min_by(|a, b| a.0.total_cmp(&b.0)) {
            self.selected = at;
        }
    }
}

/// Paths are relative to the folder.
fn folder(name: String, files: &[(&str, i64, usize)]) -> Node {
    let mut folders: FxHashMap<&str, Vec<(&str, i64, usize)>> = FxHashMap::default();
    let mut children = Vec::new();
    for &(path, lines, group) in files {
        match path.split_once('/') {
            Some((first, rest)) => folders.entry(first).or_default().push((rest, lines, group)),
            None => {
                let name = path.to_owned();
                children.push(Node { name, lines, files: 1, group, children: Vec::new() });
            }
        }
    }
    for (first, files) in folders {
        let mut node = folder(first.to_owned(), &files);
        // Folders with nothing but another folder only cost a click.
        while node.children.len() == 1 && !node.children[0].children.is_empty() {
            let only = node.children.remove(0);
            node = Node { name: format!("{}/{}", node.name, only.name), ..only };
        }
        children.push(node);
    }
    children.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.name.cmp(&b.name)));
    let mut sizes = [0; GROUPS.len()];
    files.iter().for_each(|(_, lines, group)| sizes[*group] += lines);
    Node {
        name,
        lines: sizes.iter().sum(),
        files: files.len() as u32,
        group: (0..sizes.len()).max_by_key(|&at| (sizes[at], std::cmp::Reverse(at))).unwrap_or(0),
        children,
    }
}

impl App {
    pub(super) fn press_files(&mut self, key: KeyCode) {
        match key {
            KeyCode::Left => self.files.go(-1.0, 0.0),
            KeyCode::Right => self.files.go(1.0, 0.0),
            KeyCode::Up => self.files.go(0.0, -1.0),
            KeyCode::Down => self.files.go(0.0, 1.0),
            KeyCode::Enter => self.files.enter(),
            KeyCode::Esc | KeyCode::Backspace => self.files.leave(),
            _ => {}
        }
    }

    pub(super) fn draw_files(&mut self, buffer: &mut Buffer, area: Rect) {
        if self.data.files.is_empty() {
            write(buffer, area, area.x, area.y, "Counting the files …", style(SOFT));
            return;
        }
        // The way back to the first folder.
        let mut x = write(buffer, area, area.x, area.y, &self.source.name, bold(INK));
        let mut node = &self.files.root;
        for &at in &self.files.open {
            node = &node.children[at];
            x = write(buffer, area, x, area.y, " / ", style(SOFT));
            x = write(buffer, area, x, area.y, &node.name, bold(INK));
        }
        let about = format!("{}, {}", plural(node.files, "file"), plural(node.lines, "line"));
        write_right(buffer, area, area.right(), area.y, &about, style(SOFT));
        if !self.files.open.is_empty() {
            self.actions.push((Rect::new(area.x, area.y, x - area.x, 1), Action::Up));
        }

        let side = if area.width >= 96 { 32 } else { 0 };
        let map = Rect { y: area.y + 2, height: area.height - 4, width: area.width - side, ..area };
        let selected = self.files.selected;
        let mut tiles = draw_map(buffer, map, node, selected);
        if side > 0 {
            let place = Rect::new(map.right() + 3, map.y, side - 3, map.height);
            self.draw_languages(buffer, place);
        }
        if let Some(chosen) = node.children.get(selected) {
            let y = area.bottom() - 1;
            let mut text = plural(chosen.lines, "line");
            if !chosen.children.is_empty() {
                text = format!("{}, {text}", plural(chosen.files, "file"));
            }
            let part = 100.0 * chosen.lines as f64 / node.lines.max(1) as f64;
            let x = write(buffer, area, area.x, y, &chosen.name, bold(INK));
            write(
                buffer,
                area,
                x + 2,
                y,
                &format!("{text}, {part:.1}% of this folder"),
                style(SOFT),
            );
        }
        for tile in &tiles {
            let (left, top) = (tile.left.round() as u16, (tile.top / 2.0).round() as u16);
            let right = (tile.right.round() as u16).max(left + 1);
            let bottom = ((tile.bottom / 2.0).round() as u16).max(top + 1);
            let place = Rect::new(map.x + left, map.y + top, right - left, bottom - top);
            self.actions.push((place.intersection(map), Action::Tile(tile.at)));
        }
        tiles.shrink_to_fit();
        self.files.tiles = tiles;
    }

    fn draw_languages(&self, buffer: &mut Buffer, area: Rect) {
        let sizes = self.data.steps.last().map(|step| step.sizes).unwrap_or_default();
        let total = sizes.iter().sum::<i64>().max(1) as f64;
        write(buffer, area, area.x, area.y, "Languages", bold(INK));
        for (at, (group, name)) in self.data.groups().into_iter().enumerate() {
            let y = area.y + 2 + 3 * at as u16;
            if y + 1 >= area.bottom() {
                break;
            }
            let part = sizes[group] as f64 / total;
            write(buffer, area, area.x, y, name, style(INK));
            let text = format!("{}  {:>5.1}%", full(sizes[group]), 100.0 * part);
            write_right(buffer, area, area.right(), y, &text, style(SOFT));
            horizontal(buffer, Rect::new(area.x, y + 1, area.width, 1), part, GROUPS[group]);
        }
    }
}

/// Tiles for the content of a folder. Folders show their content in turn.
fn draw_map(buffer: &mut Buffer, area: Rect, node: &Node, selected: usize) -> Vec<Tile> {
    let mut pixels = Pixels::new(area);
    let sizes: Vec<_> = node.children.iter().map(|child| child.lines).collect();
    let (width_all, height_all) = (f64::from(area.width), f64::from(area.height) * 2.0);
    let tiles = treemap(&sizes, 0.0, 0.0, width_all, height_all);
    let (mut titles, mut inner_titles) = (Vec::new(), Vec::new());
    for tile in &tiles {
        let child = &node.children[tile.at];
        let chosen = tile.at == selected;
        let (left, right) = (tile.left.round() as usize, tile.right.round() as usize);
        // Titles need whole lines, which are two pixels high.
        let even = |value: f64| (value / 2.0).round() as usize * 2;
        let large = tile.bottom - tile.top >= 6.0 && right - left >= 6;
        let (top, bottom) = if large {
            (even(tile.top), even(tile.bottom))
        } else {
            (tile.top.round() as usize, tile.bottom.round() as usize)
        };
        // A gap to the neighbours, except for tiles that would disappear.
        let edge = |start: usize, end: usize| if end > start + 1 { end - 1 } else { end };
        let (right, bottom) = (edge(left, right), edge(top, bottom));
        let strength = if chosen { 0.75 } else { 0.42 };
        let color = GROUPS[child.group].over(BACK, strength);
        pixels.fill(left, top, right, bottom, color);
        if !large {
            continue;
        }
        titles.push((left, top / 2, right, child, color));
        if !child.children.is_empty() && bottom > top + 6 {
            let sizes: Vec<_> = child.children.iter().map(|child| child.lines).collect();
            let start = top + 2;
            for part in treemap(&sizes, left as f64, start as f64, right as f64, bottom as f64) {
                let round = |value: f64| value.round() as usize;
                let (left, top) = (round(part.left), round(part.top));
                let (right, bottom) =
                    (round(part.right).min(right), round(part.bottom).min(bottom));
                let content = &child.children[part.at];
                let strength = strength - if part.at % 2 == 0 { 0.10 } else { 0.18 };
                pixels.fill(left, top, right, bottom, GROUPS[content.group].over(BACK, strength));
                // Only where a whole line and most of the name fit.
                let line = top.div_ceil(2);
                if line * 2 + 2 <= bottom && right > left + 4 {
                    inner_titles.push((left, line, right, &content.name));
                }
            }
        }
    }
    pixels.draw(buffer, area);
    for (left, line, right, name) in inner_titles {
        if width(name) + 2 <= right - left {
            let (x, y) = (area.x + left as u16 + 1, area.y + line as u16);
            write(buffer, area, x, y, name, style(INK.over(BACK, 0.7)));
        }
    }
    for (left, line, right, child, color) in titles {
        let place = Rect::new(area.x + left as u16, area.y + line as u16, (right - left) as u16, 1);
        buffer.set_style(place, ratatui::style::Style::new().bg(color.into()));
        for position in place.positions() {
            buffer[position].set_symbol(" ");
        }
        let place = Rect { x: place.x + 1, width: place.width.saturating_sub(2), ..place };
        let name =
            if child.children.is_empty() { child.name.clone() } else { format!("{}/", child.name) };
        let end = write(buffer, place, place.x, place.y, &name, bold(INK));
        let lines = short(child.lines);
        if usize::from(end) + 1 + width(&lines) <= place.right().into() {
            write_right(buffer, place, place.right(), place.y, &lines, style(INK));
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> State {
        let files =
            [("a.rs", 10, 0), ("src/deep/b.py", 30, 1), ("src/deep/c.rs", 20, 0), ("x/y.rs", 5, 0)];
        State { root: folder(String::new(), &files), ..State::default() }
    }

    #[test]
    fn folders_with_one_folder_are_joined() {
        let state = example();
        let names: Vec<_> = state.root.children.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, ["src/deep", "a.rs", "x"]);
        assert_eq!((state.root.lines, state.root.files, state.root.group), (65, 4, 0));
        assert_eq!(state.root.children[0].group, 1);
    }

    #[test]
    fn folders_open_and_close() {
        let mut state = example();
        state.enter();
        assert_eq!(state.folder().name, "src/deep");
        // Files have nothing inside.
        state.enter();
        assert_eq!(state.folder().name, "src/deep");
        state.leave();
        state.leave();
        assert_eq!((state.folder().lines, state.selected), (65, 0));
    }
}
