//! Lines of code over time, and the changes that led there.

use super::charts::{column, grid, hanging};
use super::theme::{ADDED, GROUPS, INK, PANEL, REMOVED, SOFT, bold, fill, style, width};
use super::theme::{write, write_right};
use super::{Action, App};
use crate::data::{Bucket, DAY, HOUR, Sizes, Unit, date, full, plural, short};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

/// Room for the numbers on the left.
const LABELS: u16 = 6;

impl App {
    pub(super) fn press_growth(&mut self, key: KeyCode) {
        let (from, to) = (self.summary.from, self.summary.to);
        // The next change of the size in this direction, but at least a column
        // of the chart further. Long histories have many changes in each one.
        let now = self.time.unwrap_or(to);
        let column = (to - from) / i64::from(self.columns.max(1));
        let steps = &self.data.steps;
        match key {
            KeyCode::Left => {
                let at = steps.partition_point(|step| step.time <= now - column.max(1));
                let time = at.checked_sub(1).map(|at| steps[at].time);
                self.time = Some(time.unwrap_or(now).max(from));
            }
            KeyCode::Right => {
                let at = steps.partition_point(|step| step.time < now + column.max(1));
                self.time = steps.get(at).map(|step| step.time);
            }
            KeyCode::Home => self.time = Some(from),
            KeyCode::End | KeyCode::Esc => self.time = None,
            _ => {}
        }
    }

    pub(super) fn draw_growth(&mut self, buffer: &mut Buffer, area: Rect) {
        self.draw_legend(buffer, area);
        let below = if area.height >= 14 { (area.height / 3).max(6) } else { 0 };
        let plot = Rect {
            x: area.x + LABELS,
            y: area.y + 2,
            width: area.width - LABELS,
            height: area.height - 3 - below,
        };
        self.columns = plot.width;
        self.draw_sizes(buffer, plot);
        self.draw_times(buffer, Rect { y: plot.bottom(), height: 1, ..plot });
        if below > 0 {
            let place = Rect { y: plot.bottom() + 1, height: below, ..area };
            self.draw_changes(buffer, place);
        }
        // Everything in this column belongs to this moment.
        let whole = Rect { height: area.height, y: area.y, ..plot };
        for x in 0..plot.width {
            let time = self.time_at(plot, x);
            let place = Rect::new(plot.x + x, whole.y + 2, 1, whole.height - 2);
            self.actions.push((place, Action::Time(time)));
        }
        if let Some(time) =
            self.time.filter(|time| (self.summary.from..=self.summary.to).contains(time))
        {
            self.draw_moment(buffer, plot, area, time);
        }
    }

    fn draw_legend(&self, buffer: &mut Buffer, area: Rect) {
        let x = write(buffer, area, area.x, area.y, "Lines of code", bold(INK));
        let sizes = self.data.steps.last().map(|step| step.sizes);
        let mut x = x + 3;
        for (group, name) in self.data.groups() {
            let size = sizes.map_or(0, |sizes| sizes[group]);
            if x + width(name) as u16 + 9 > area.right() {
                break;
            }
            x = write(buffer, area, x, area.y, "■ ", style(GROUPS[group]));
            x = write(buffer, area, x, area.y, name, style(INK));
            x = write(buffer, area, x + 1, area.y, &short(size), style(SOFT)) + 2;
        }
    }

    fn time_at(&self, plot: Rect, x: u16) -> i64 {
        let span = (self.summary.to - self.summary.from) as i128;
        let part = span * (2 * i128::from(x) + 2) / (2 * i128::from(plot.width.max(1)));
        self.summary.from + part as i64 - 1
    }

    fn column_of(&self, plot: Rect, time: i64) -> u16 {
        let span = (self.summary.to - self.summary.from).max(1) as i128;
        let at = i128::from(time - self.summary.from) * i128::from(plot.width) / span;
        plot.x + (at.max(0) as u16).min(plot.width - 1)
    }

    /// The sizes at a moment, if they are known already.
    fn sizes_at(&self, time: i64) -> Option<(Sizes, usize)> {
        let at = self.data.steps.partition_point(|step| step.time <= time).checked_sub(1)?;
        Some((self.data.steps[at].sizes, at))
    }

    fn draw_sizes(&self, buffer: &mut Buffer, plot: Rect) {
        let columns: Vec<_> =
            (0..plot.width).map(|x| self.sizes_at(self.time_at(plot, x))).collect();
        let max = columns.iter().flatten().map(|(sizes, _)| sizes.iter().sum()).max();
        let top = grid(buffer, plot, LABELS, max.unwrap_or(0));
        for (x, sizes) in columns.iter().enumerate() {
            let Some((sizes, _)) = sizes else { continue };
            let parts: Vec<_> = sizes.iter().copied().zip(GROUPS).collect();
            column(buffer, plot, plot.x + x as u16, &parts, top);
        }
    }

    fn draw_times(&self, buffer: &mut Buffer, area: Rect) {
        let (from, to) = (self.summary.from, self.summary.to);
        let most = i64::from(area.width / 11).max(1);
        let days = [1, 2, 7, 14].map(|days| days * DAY);
        let hours = [1, 2, 3, 6, 12].map(|hours| hours * HOUR);
        let step = hours.into_iter().chain(days).find(|step| (to - from) / step <= most);
        let mut times = Vec::new();
        if let Some(step) = step {
            let start =
                if step == 7 * DAY || step == 14 * DAY { Unit::Week.start(from) } else { from };
            let mut time = start - start.rem_euclid(step.min(DAY));
            while time < to {
                times.push(time);
                time += step;
            }
        } else {
            let months = [1, 2, 3, 6, 12, 24, 60, 120];
            let span = (to - from) / (30 * DAY);
            let step = months.into_iter().find(|step| span / step <= most).unwrap_or(240);
            let mut time = Unit::Month.start(from);
            while time < to {
                use chrono::Datelike;
                let day = date(time);
                if (i64::from(day.year()) * 12 + i64::from(day.month0())) % step == 0 {
                    times.push(time);
                }
                time = Unit::Month.next(time);
            }
        }
        let format = match step {
            Some(step) if step < DAY => "%H:%M",
            Some(_) => "%-d %b",
            None => "%b %Y",
        };
        let mut free = area.x;
        for time in times.into_iter().filter(|&time| time >= from) {
            // The start of a day is more useful than midnight.
            let midnight = format == "%H:%M" && time.rem_euclid(DAY) == 0;
            let text = date(time).format(if midnight { "%-d %b" } else { format }).to_string();
            let x = self.column_of(area, time);
            if x >= free && x + width(&text) as u16 <= area.right() {
                free = write(buffer, area, x, area.y, &text, style(SOFT)) + 2;
            }
        }
    }

    fn draw_changes(&self, buffer: &mut Buffer, area: Rect) {
        let summary = &self.summary;
        let unit = summary.unit.unwrap_or(Unit::Day);
        let plot = Rect {
            x: area.x + LABELS,
            y: area.y + 2,
            width: area.width - LABELS,
            height: area.height - 2,
        };
        // Long histories have more months than there are columns.
        let together = summary.buckets.len().div_ceil(plot.width.into()).max(1);
        let bars: Vec<Bucket> = summary
            .buckets
            .chunks(together)
            .map(|part| Bucket {
                start: part[0].start,
                added: part.iter().map(|bucket| bucket.added).sum(),
                removed: part.iter().map(|bucket| bucket.removed).sum(),
                commits: part.iter().map(|bucket| bucket.commits).sum(),
            })
            .collect();
        let title = match together {
            1 => format!("Changes per {}", unit.name()),
            many => format!("Changes per {many} {}s", unit.name()),
        };
        let x = write(buffer, area, area.x, area.y + 1, &title, bold(INK));
        let x = write(buffer, area, x + 3, area.y + 1, "■ ", style(ADDED));
        let x = write(buffer, area, x, area.y + 1, "added", style(INK));
        let x = write(buffer, area, x + 2, area.y + 1, "■ ", style(REMOVED));
        write(buffer, area, x, area.y + 1, "removed", style(INK));

        let added = bars.iter().map(|bar| bar.added).max().unwrap_or(0) as f64;
        let removed = bars.iter().map(|bar| bar.removed).max().unwrap_or(0) as f64;
        if added + removed == 0.0 || plot.height < 2 {
            return;
        }
        // Both directions have the same scale.
        let share = f64::from(plot.height) * added / (added + removed);
        let upper = (share.round() as u16).clamp(1, plot.height - 1);
        let (up, down) = (
            Rect { height: upper, ..plot },
            Rect { y: plot.y + upper, height: plot.height - upper, ..plot },
        );
        let per_line = (added / f64::from(up.height)).max(removed / f64::from(down.height));
        let top = |area: Rect| ((per_line * f64::from(area.height)).ceil() as i64).max(1);
        let label = Rect { x: area.x, width: LABELS, ..area };
        write_right(
            buffer,
            label,
            plot.x - 1,
            up.y,
            &format!("+{}", short(added as i64)),
            style(SOFT),
        );
        if removed > 0.0 {
            let text = format!("−{}", short(removed as i64));
            write_right(buffer, label, plot.x - 1, down.bottom() - 1, &text, style(SOFT));
        }
        let count = bars.len() as u32;
        for (at, bar) in bars.iter().enumerate() {
            let edge = |at: u32| (at * u32::from(plot.width) / count) as u16;
            let (left, right) = (edge(at as u32), edge(at as u32 + 1));
            // A gap between bars, but only where there is enough room.
            let right = if right - left >= 3 { right - 1 } else { right };
            for x in left..right.min(left + 12) {
                column(buffer, up, plot.x + x, &[(bar.added as i64, ADDED)], top(up));
                hanging(buffer, down, plot.x + x, bar.removed as i64, REMOVED, top(down));
            }
        }
    }

    /// A line through the charts and a box with all numbers of this moment.
    fn draw_moment(&self, buffer: &mut Buffer, plot: Rect, area: Rect, time: i64) {
        let x = self.column_of(plot, time);
        for y in plot.top()..plot.bottom() {
            let cell = &mut buffer[(x, y)];
            cell.set_symbol("│").set_fg(INK.into());
        }
        let Some((sizes, at)) = self.sizes_at(time) else { return };
        let commit = &self.data.commits[self.data.steps[at].commit];
        let groups: Vec<_> =
            self.data.groups().into_iter().filter(|(group, _)| sizes[*group] != 0).collect();
        let wide = 40.min(plot.width);
        let high = (groups.len() as u16 + 5).min(area.height);
        let left = if x > plot.x + plot.width / 2 { x.saturating_sub(wide + 1) } else { x + 2 };
        let left = left.clamp(area.x, area.right() - wide);
        let place = Rect::new(left, plot.y, wide, high);
        fill(buffer, place, PANEL);
        let inner = Rect::new(place.x + 2, place.y, wide - 4, high);
        let long = self.summary.to - self.summary.from > 300 * DAY;
        let format = if long { "%-d %b %Y" } else { "%-d %b, %H:%M" };
        write(buffer, inner, inner.x, inner.y, &date(time).format(format).to_string(), style(SOFT));
        let total = plural(sizes.iter().sum::<i64>(), "line");
        write_right(buffer, inner, inner.right(), inner.y, &total, bold(INK));
        for (line, (group, name)) in groups.iter().enumerate() {
            let y = inner.y + 1 + line as u16;
            let x = write(buffer, inner, inner.x, y, "■ ", style(GROUPS[*group]));
            write(buffer, inner, x, y, name, style(INK));
            write_right(buffer, inner, inner.right(), y, &full(sizes[*group]), style(INK));
        }
        let y = inner.y + groups.len() as u16 + 2;
        write(buffer, inner, inner.x, y, "Last commit", style(SOFT));
        write(buffer, inner, inner.x, y + 1, &commit.subject, style(INK));
    }
}
