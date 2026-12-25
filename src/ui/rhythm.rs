//! When the work happens.

use super::App;
use super::theme::{ACCENT, BACK, INK, PANEL, Rgb, SOFT, bold, style, write, write_right};
use crate::data::{DAY, date, full, plural, weekday};
use chrono::Datelike;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const LABELS: u16 = 5;

/// Stronger for more commits, and never invisible.
fn heat(count: u32, max: u32) -> Rgb {
    match count {
        0 => PANEL,
        _ => ACCENT.over(BACK, 0.25 + 0.75 * f64::from(count) / f64::from(max.max(1))),
    }
}

impl App {
    pub(super) fn draw_rhythm(&self, buffer: &mut Buffer, area: Rect) {
        let calendar = Rect { height: 10.min(area.height), ..area };
        if area.height < 20 {
            return self.draw_hours(buffer, area);
        }
        self.draw_calendar(buffer, calendar);
        let y = calendar.bottom() + u16::from(area.height >= 24);
        let rest = Rect { y, height: area.bottom() - y, ..area };
        self.draw_hours(buffer, Rect { height: rest.height.min(10), ..rest });
        if rest.height >= 12 {
            self.draw_records(buffer, Rect { y: rest.y + 11, height: rest.height - 11, ..rest });
        }
    }

    fn draw_calendar(&self, buffer: &mut Buffer, area: Rect) {
        let summary = &self.summary;
        write(buffer, area, area.x, area.y, "Commits per day", bold(INK));
        let today = (summary.to - 1).div_euclid(DAY);
        let weeks = i64::from((area.width - LABELS) / 2).min(54);
        let monday = today - weekday(today * DAY) - (weeks - 1) * 7;
        let shown = summary.days.iter().filter(|(day, _)| (monday..=today).contains(day));
        let max = shown.clone().map(|(_, count)| *count).max().unwrap_or(1);
        for (row, name) in DAYS.iter().enumerate().step_by(2) {
            write(buffer, area, area.x, area.y + 2 + row as u16, name, style(SOFT));
        }
        let mut counts = vec![0; (weeks * 7) as usize];
        shown.for_each(|(day, count)| counts[(day - monday) as usize] = *count);
        let (mut month, mut free) = (0, 0);
        for (at, &count) in counts.iter().enumerate() {
            let day = monday + at as i64;
            let (x, row) = (area.x + LABELS + (at / 7 * 2) as u16, (at % 7) as u16);
            if row == 0 {
                let start = date(day * DAY);
                if start.month() != month && x >= free {
                    // Not next to a month that has only one week here.
                    if month != 0 || start.day() <= 14 {
                        let name = start.format("%b").to_string();
                        free = write(buffer, area, x, area.y + 1, &name, style(SOFT)) + 1;
                    }
                    month = start.month();
                }
            }
            if day <= today {
                buffer[(x, area.y + 2 + row)].set_symbol("■").set_fg(heat(count, max).into());
            }
        }
    }

    fn draw_hours(&self, buffer: &mut Buffer, area: Rect) {
        let hours = &self.summary.hours;
        let max = hours.iter().flatten().copied().max().unwrap_or(0);
        let x = write(buffer, area, area.x, area.y, "Commits by hour", bold(INK));
        write(buffer, area, x + 3, area.y, "on the clock of the author", style(SOFT));
        let wide = ((area.width - LABELS) / 24).clamp(1, 4);
        for hour in (0..24).step_by(if wide < 3 { 6 } else { 3 }) {
            let x = area.x + LABELS + hour * wide;
            write(buffer, area, x, area.y + 1, &format!("{hour}"), style(SOFT));
        }
        for (row, counts) in
            hours.iter().enumerate().take(usize::from(area.height.saturating_sub(2)))
        {
            let y = area.y + 2 + row as u16;
            write(buffer, area, area.x, y, DAYS[row], style(SOFT));
            for (hour, &count) in counts.iter().enumerate() {
                let x = area.x + LABELS + hour as u16 * wide;
                for x in x..x + (wide - 1).max(1) {
                    // Slightly lower than the line, so that the rows have a gap.
                    buffer[(x, y)].set_symbol("▆").set_fg(heat(count, max).into());
                }
            }
        }
        let sums = area.x + LABELS + 24 * wide + 2;
        if sums + 12 < area.right() {
            let most = hours.iter().map(|day| day.iter().sum::<u32>()).max().unwrap_or(0);
            for (row, counts) in
                hours.iter().enumerate().take(usize::from(area.height.saturating_sub(2)))
            {
                let (sum, y) = (counts.iter().sum::<u32>(), area.y + 2 + row as u16);
                write_right(buffer, area, sums + 6, y, &full(sum), style(INK));
                let bar = Rect::new(sums + 8, y, (area.right() - sums - 8).min(30), 1);
                super::charts::horizontal(
                    buffer,
                    bar,
                    f64::from(sum) / f64::from(most.max(1)),
                    ACCENT,
                );
            }
        }
    }

    fn draw_records(&self, buffer: &mut Buffer, area: Rect) {
        let summary = &self.summary;
        let range = summary.from.div_euclid(DAY)..summary.to.div_euclid(DAY).max(1);
        let days: Vec<_> = summary.days.iter().filter(|(day, _)| range.contains(day)).collect();
        let Some(&&(best, most)) = days.iter().max_by_key(|(_, count)| *count) else { return };
        let (mut run, mut longest, mut end, mut before) = (0, 0, 0, i64::MIN);
        for (day, _) in &days {
            run = if before.checked_add(1) == Some(*day) { run + 1 } else { 1 };
            if run > longest {
                (longest, end) = (run, *day);
            }
            before = *day;
        }
        let hours: [u32; 24] =
            std::array::from_fn(|hour| summary.hours.iter().map(|day| day[hour]).sum());
        let hour = (0..24).max_by_key(|&hour| hours[hour]).unwrap_or(0);
        let day = |day: i64| date(day * DAY).format("%-d %b %Y").to_string();
        let average = (summary.added + summary.removed) / summary.commits.max(1);
        let records = [
            ("Busiest day", format!("{}, {}", day(best), plural(most, "commit"))),
            (
                "Busiest hour",
                format!("{hour}:00 to {}:00, {}", hour + 1, plural(hours[hour], "commit")),
            ),
            ("Longest streak", format!("{}, until {}", plural(longest, "day"), day(end))),
            ("Average commit", format!("{} changed", plural(average, "line"))),
        ];
        for (at, (name, value)) in records.iter().enumerate() {
            let y = area.y + at as u16;
            write(buffer, area, area.x, y, name, style(SOFT));
            write(buffer, area, area.x + 17, y, value, style(INK));
        }
    }
}
