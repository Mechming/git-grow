//! All commits as a list.

use super::theme::{ADDED, INK, PANEL, REMOVED, RULE, SOFT, bold, style, write, write_right};
use super::{Action, App};
use crate::data::{date, full};
use crate::source::open_in_browser;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Style;

#[derive(Default)]
pub struct State {
    /// Position in the sorted list.
    pub selected: usize,
    first: usize,
    by_time: bool,
    /// Positions of the commits, and for which state they are sorted.
    order: Vec<u32>,
    key: Option<(usize, bool, usize, bool)>,
}

impl State {
    pub fn scroll(&mut self, by: isize) {
        let last = self.order.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(by).min(last);
    }

    pub fn toggle_order(&mut self) {
        self.by_time = !self.by_time;
        self.selected = 0;
    }
}

impl App {
    pub(super) fn press_commits(&mut self, key: KeyCode) {
        match key {
            KeyCode::Down | KeyCode::Char('j') => self.commits.scroll(1),
            KeyCode::Up | KeyCode::Char('k') => self.commits.scroll(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.commits.scroll(20),
            KeyCode::PageUp => self.commits.scroll(-20),
            KeyCode::Home => self.commits.selected = 0,
            KeyCode::End => self.commits.scroll(isize::MAX),
            KeyCode::Char('s') => self.commits.toggle_order(),
            KeyCode::Enter => self.open_commit(),
            _ => {}
        }
    }

    pub(super) fn open_commit(&mut self) {
        let Some(&at) = self.commits.order.get(self.commits.selected) else { return };
        let id = self.data.commits[at as usize].id;
        self.notice = Some(match &self.source.web {
            Some(web) => {
                let link = format!("{web}{id}");
                let opened = open_in_browser(&link);
                (if opened { format!("Opened {link}") } else { link }, false)
            }
            None => (format!("Commit {id}"), false),
        });
    }

    fn sort_commits(&mut self) {
        let state = &mut self.commits;
        let key = (self.data.commits.len(), self.data.complete, self.range, state.by_time);
        if state.key == Some(key) {
            return;
        }
        let range = self.summary.from..self.summary.to;
        let all = self.data.commits.iter().enumerate();
        let shown = all.filter(|(_, commit)| !commit.merge && range.contains(&commit.authored));
        state.order = shown.map(|(at, _)| at as u32).collect();
        let commit = |at: &u32| &self.data.commits[*at as usize];
        if state.by_time {
            state.order.sort_by_key(|at| std::cmp::Reverse(commit(at).authored));
        } else {
            let size = |at: &u32| u64::from(commit(at).added) + u64::from(commit(at).removed);
            state.order.sort_by_key(|at| std::cmp::Reverse(size(at)));
        }
        state.key = Some(key);
        state.selected = state.selected.min(state.order.len().saturating_sub(1));
    }

    pub(super) fn draw_commits(&mut self, buffer: &mut Buffer, area: Rect) {
        self.sort_commits();
        let title = if self.commits.by_time { "Newest commits" } else { "Largest commits" };
        let end = write(buffer, area, area.x, area.y, title, bold(INK));
        self.actions.push((Rect::new(area.x, area.y, end - area.x, 1), Action::Sort));
        let count = self.commits.order.len();
        if count == 0 {
            write(buffer, area, area.x, area.y + 2, "No commits in this time range.", style(SOFT));
            return;
        }
        let position =
            format!("{} of {}", full(self.commits.selected as i64 + 1), full(count as i64));
        write_right(buffer, area, area.right(), area.y, &position, style(SOFT));

        let list = Rect { y: area.y + 2, height: area.height - 2, ..area };
        let rows = usize::from(list.height);
        let state = &mut self.commits;
        state.first = state.first.clamp((state.selected + 1).saturating_sub(rows), state.selected);
        state.first = state.first.min(count.saturating_sub(rows));
        let shown: Vec<_> = state.order.iter().skip(state.first).take(rows).copied().collect();
        // They show how much of a commit is new.
        let bars = if list.width >= 100 { 12 } else { 0 };
        for (row, &at) in shown.iter().enumerate() {
            let commit = &self.data.commits[at as usize];
            let y = list.y + row as u16;
            let line = Rect::new(list.x, y, list.width, 1);
            let position = state.first + row;
            if position == state.selected {
                buffer.set_style(line, Style::new().bg(PANEL.into()));
            }
            self.actions.push((line, Action::Commit(position)));
            let time = date(commit.authored).format("%d %b %Y %H:%M").to_string();
            write(buffer, line, line.x, y, &time, style(SOFT));
            let numbers = line.right() - 18 - bars;
            let subject = Rect { width: numbers - line.x - 1, ..line };
            write(buffer, subject, line.x + 19, y, &commit.subject, style(INK));
            let color = |lines: u32, color| style(if lines > 0 { color } else { RULE });
            let (added, removed) = (commit.added, commit.removed);
            write_right(
                buffer,
                line,
                numbers + 8,
                y,
                &format!("+{}", full(added)),
                color(added, ADDED),
            );
            write_right(
                buffer,
                line,
                numbers + 17,
                y,
                &format!("−{}", full(removed)),
                color(removed, REMOVED),
            );
            let changed = u64::from(added) + u64::from(removed);
            if bars > 0 && changed > 0 {
                let parts = u64::from(bars - 2);
                // Even a small part is visible.
                let least = u64::from(added > 0);
                let most = parts - u64::from(removed > 0);
                let green = (u64::from(added) * parts / changed).clamp(least, most) as u16;
                for at in 0..bars - 2 {
                    let color = if at < green { ADDED } else { REMOVED };
                    buffer[(numbers + 19 + at, y)].set_symbol("▄").set_fg(color.into());
                }
            }
        }
    }
}
