//! The interface in the terminal.

mod charts;
mod commits;
mod files;
mod growth;
mod rhythm;
mod theme;

use crate::data::{self, Bucket, DAY, Data, HOUR, Unit, date, full, plural};
use crate::model::Result;
use crate::page;
use crate::source::{self, News, Source};
use crossbeam_channel::{Receiver, Sender, unbounded};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Position, Rect};
use std::sync::Arc;
use std::time::Duration;
use theme::{ACCENT, ADDED, BACK, INK, PANEL, REMOVED, RULE, SOFT, bold, fill, style, width};
use theme::{write, write_center, write_right};

enum Message {
    News(News),
    Terminal(Event),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Growth,
    Rhythm,
    Commits,
    Files,
}

const VIEWS: [(View, &str); 4] = [
    (View::Growth, "Growth"),
    (View::Rhythm, "Rhythm"),
    (View::Commits, "Commits"),
    (View::Files, "Files"),
];

const RANGES: [(&str, i64); 5] = [
    ("All", i64::MAX),
    ("Year", 365 * DAY),
    ("30 days", 30 * DAY),
    ("7 days", 7 * DAY),
    ("24 hours", DAY),
];

/// What a click on a place does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    View(View),
    Range(usize),
    Time(i64),
    Commit(usize),
    Sort,
    Tile(usize),
    Up,
}

/// Numbers for the chosen time range. Calculated again when something changed.
#[derive(Default)]
struct Summary {
    key: Option<(usize, bool, usize)>,
    from: i64,
    to: i64,
    /// The whole history.
    first: i64,
    last: i64,
    commits: u64,
    added: u64,
    removed: u64,
    unit: Option<Unit>,
    buckets: Vec<Bucket>,
    /// Commits by weekday and hour.
    hours: [[u32; 24]; 7],
    /// Days with commits, from old to new.
    days: Vec<(i64, u32)>,
}

pub struct App {
    source: Arc<Source>,
    data: Data,
    /// A newer version that is still being read.
    next: Option<Data>,
    fetching: bool,
    took: Option<Duration>,
    /// The last line shows this until the next key.
    notice: Option<(String, bool)>,
    failed: bool,
    view: View,
    range: usize,
    summary: Summary,
    time: Option<i64>,
    /// Width of the chart in Growth.
    columns: u16,
    commits: commits::State,
    files: files::State,
    help: bool,
    actions: Vec<(Rect, Action)>,
    pointer: Option<Position>,
}

pub fn run(source: Source, fetch: bool) -> Result<()> {
    let source = Arc::new(source);
    let (sender, messages) = unbounded();
    let (news, reader) = (sender.clone(), source.clone());
    std::thread::spawn(move || reader.read(fetch, &|item| drop(news.send(Message::News(item)))));

    let mut terminal = ratatui::try_init().map_err(|error| format!("No terminal: {error}"))?;
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    let restore = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(std::io::stdout(), DisableMouseCapture);
        restore(info);
    }));
    std::thread::spawn(move || forward_events(&sender));
    let mut app = App::new(source);
    let result = app.run(&mut terminal, &messages);
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn forward_events(sender: &Sender<Message>) {
    while let Ok(event) = event::read() {
        if sender.send(Message::Terminal(event)).is_err() {
            return;
        }
    }
}

impl App {
    fn new(source: Arc<Source>) -> Self {
        let shallow = source.shallow.then(|| {
            let text =
                "This clone has only a part of the history. `git fetch --unshallow` gets the rest.";
            (text.to_owned(), false)
        });
        Self {
            source,
            data: Data::default(),
            next: None,
            fetching: false,
            took: None,
            notice: shallow,
            failed: false,
            view: View::Growth,
            range: 0,
            summary: Summary::default(),
            time: None,
            columns: 0,
            commits: commits::State::default(),
            files: files::State::default(),
            help: false,
            actions: Vec::new(),
            pointer: None,
        }
    }

    fn run(
        &mut self,
        terminal: &mut ratatui::DefaultTerminal,
        messages: &Receiver<Message>,
    ) -> Result<()> {
        loop {
            terminal
                .draw(|frame| self.draw(frame))
                .map_err(|error| format!("Could not draw: {error}"))?;
            // Sleeps until something happens and then takes all of it.
            let mut message = messages.recv().ok();
            while let Some(current) = message {
                if self.handle(current) {
                    return Ok(());
                }
                message = messages.try_recv().ok();
            }
        }
    }

    /// Returns whether to quit.
    fn handle(&mut self, message: Message) -> bool {
        match message {
            Message::News(news) => self.hear(news),
            Message::Terminal(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                return self.press(key);
            }
            Message::Terminal(Event::Mouse(mouse)) => self.point(mouse),
            Message::Terminal(_) => {}
        }
        false
    }

    fn hear(&mut self, news: News) {
        match news {
            // A complete picture stays until the new one is complete as well.
            News::Start if self.data.complete => self.next = Some(Data::default()),
            News::Start => self.data = Data::default(),
            News::Progress(progress) => {
                self.next.as_mut().unwrap_or(&mut self.data).add(progress);
                if self.next.is_none() {
                    self.data.update_steps(crate::clock_offset);
                    if self.data.commits.is_empty() {
                        self.files.build(&self.data);
                    }
                }
            }
            News::Done(took) => {
                if let Some(next) = self.next.take() {
                    let new = next.work().count().saturating_sub(self.data.work().count());
                    if new > 0 {
                        self.notice =
                            Some((format!("{} fetched", plural(new as i64, "new commit")), false));
                    }
                    self.data = next;
                }
                self.data.complete = true;
                self.data.update_steps(crate::clock_offset);
                self.took.get_or_insert(took);
                self.files.build(&self.data);
                self.summary.key = None;
            }
            News::Fetching => self.fetching = true,
            News::Fetched(result) => {
                self.fetching = false;
                if let Err(message) = result {
                    self.notice = Some((message, true));
                }
            }
            News::Failed(message) => {
                self.fetching = false;
                self.failed = true;
                self.notice = Some((message, true));
            }
        }
    }

    fn press(&mut self, key: KeyEvent) -> bool {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.help {
            self.help = false;
            return matches!(key.code, KeyCode::Char('q'))
                || (control && key.code == KeyCode::Char('c'));
        }
        if !self.failed {
            self.notice = None;
        }
        let at = VIEWS.iter().position(|(view, _)| *view == self.view).unwrap_or(0);
        match key.code {
            KeyCode::Char('q') => return true,
            KeyCode::Char('c') if control => return true,
            KeyCode::Char('?') | KeyCode::F(1) => self.help = true,
            KeyCode::Tab => self.view = VIEWS[(at + 1) % VIEWS.len()].0,
            KeyCode::BackTab => self.view = VIEWS[(at + VIEWS.len() - 1) % VIEWS.len()].0,
            KeyCode::Char(digit @ '1'..='4') => {
                self.view = VIEWS[digit as usize - '1' as usize].0;
            }
            KeyCode::Char('+' | '=' | ']') => self.change_range(1),
            KeyCode::Char('-' | '[') => self.change_range(-1),
            KeyCode::Char('h') => self.write_page(),
            _ => match self.view {
                View::Growth => self.press_growth(key.code),
                View::Commits => self.press_commits(key.code),
                View::Files => self.press_files(key.code),
                View::Rhythm => {}
            },
        }
        false
    }

    fn point(&mut self, mouse: MouseEvent) {
        let position = Position::new(mouse.column, mouse.row);
        self.pointer = Some(position);
        // Later things are on top of earlier ones.
        let hit = self.actions.iter().rev().find(|(area, _)| area.contains(position));
        let hit = hit.map(|(_, action)| *action);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.help = false;
                if let Some(action) = hit {
                    self.act(action);
                }
            }
            MouseEventKind::Moved | MouseEventKind::Drag(_) => match hit {
                Some(Action::Time(time)) => self.time = Some(time),
                Some(Action::Tile(tile)) => self.files.selected = tile,
                _ if self.view == View::Growth => self.time = None,
                _ => {}
            },
            MouseEventKind::ScrollDown if self.view == View::Commits => self.commits.scroll(3),
            MouseEventKind::ScrollUp if self.view == View::Commits => self.commits.scroll(-3),
            MouseEventKind::ScrollDown if self.view == View::Growth => self.change_range(-1),
            MouseEventKind::ScrollUp if self.view == View::Growth => self.change_range(1),
            _ => {}
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::View(view) => self.view = view,
            Action::Range(range) => self.range = range,
            Action::Time(time) => self.time = Some(time),
            Action::Commit(at) if self.commits.selected == at => self.open_commit(),
            Action::Commit(at) => self.commits.selected = at,
            Action::Sort => self.commits.toggle_order(),
            Action::Tile(tile) => {
                self.files.selected = tile;
                self.files.enter();
            }
            Action::Up => self.files.leave(),
        }
    }

    /// Ranges that are longer than the history show nothing new.
    fn has_range(&self, range: usize) -> bool {
        range == 0 || RANGES[range].1 < self.summary.last - self.summary.first
    }

    fn change_range(&mut self, by: isize) {
        let mut range = self.range;
        while let Some(next) = range.checked_add_signed(by).filter(|&next| next < RANGES.len()) {
            range = next;
            if self.has_range(range) {
                self.range = range;
                return;
            }
        }
    }

    fn write_page(&mut self) {
        if !self.data.complete {
            self.notice = Some(("The history is not complete yet.".into(), true));
            return;
        }
        self.notice = Some(match page::write(&self.data, &self.source, None) {
            Ok(path) => {
                let opened = source::open_in_browser(&path.to_string_lossy());
                let what = if opened { "Opened" } else { "Wrote" };
                (format!("{what} {}", path.display()), false)
            }
            Err(message) => (message, true),
        });
    }

    fn summarize(&mut self) {
        let key = (self.data.commits.len(), self.data.complete, self.range);
        if self.summary.key == Some(key) {
            return;
        }
        let (first, last) = self.data.span().unwrap_or_default();
        let length = RANGES[self.range].1;
        // Whole days or hours, so that no bar shows only a part of its time.
        let unit = if length.min(last - first) <= 2 * DAY { HOUR } else { DAY };
        let to = last - last.rem_euclid(unit) + unit;
        let from = if self.range == 0 { first - first.rem_euclid(unit) } else { to - length };
        let unit = Unit::for_span(to - from);
        let mut summary = Summary {
            key: Some(key),
            buckets: data::buckets(&self.data, unit, from, to),
            unit: Some(unit),
            from,
            to,
            first,
            last,
            ..Summary::default()
        };
        let mut days = std::collections::BTreeMap::new();
        for commit in self.data.work() {
            *days.entry(commit.authored.div_euclid(DAY)).or_default() += 1;
            if (from..to).contains(&commit.authored) {
                summary.commits += 1;
                summary.added += u64::from(commit.added);
                summary.removed += u64::from(commit.removed);
                let (day, hour) = (data::weekday(commit.authored), data::hour(commit.authored));
                summary.hours[day as usize][hour as usize] += 1;
            }
        }
        summary.days = days.into_iter().collect();
        self.summary = summary;
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let buffer = frame.buffer_mut();
        self.actions.clear();
        fill(buffer, area, BACK);
        if area.width < 50 || area.height < 16 {
            let middle = area.y + area.height / 2;
            let text = "Please make the window larger.";
            return write_center(buffer, area, area.x + area.width / 2, middle, text, style(SOFT));
        }
        self.summarize();
        let inner = Rect::new(area.x + 2, area.y + 1, area.width - 4, area.height - 2);
        self.draw_header(buffer, inner);
        let compact = inner.height < 26;
        let mut y = inner.y + if compact { 1 } else { 2 };
        self.draw_numbers(buffer, inner, y);
        y += if compact { 2 } else { 3 };
        self.draw_views(buffer, inner, y);
        y += 2;
        let footer = inner.bottom();
        let content = Rect::new(inner.x, y, inner.width, footer - y - 1);
        if self.data.commits.is_empty() && !self.data.complete && self.view != View::Files {
            let text = if self.failed { "" } else { "Reading the history …" };
            write(buffer, content, content.x, content.y, text, style(SOFT));
        } else if self.data.complete && self.data.groups().is_empty() {
            let text = "There is no code in this repository that git-grow knows.";
            write(buffer, content, content.x, content.y, text, style(SOFT));
        } else {
            match self.view {
                View::Growth => self.draw_growth(buffer, content),
                View::Rhythm => self.draw_rhythm(buffer, content),
                View::Commits => self.draw_commits(buffer, content),
                View::Files => self.draw_files(buffer, content),
            }
        }
        self.draw_footer(buffer, Rect::new(inner.x, footer, inner.width, 1));
        if self.help {
            draw_help(buffer, area);
        }
    }

    fn draw_header(&mut self, buffer: &mut Buffer, area: Rect) {
        // Ranges first, because the name can be shortened.
        let shown: Vec<_> = (0..RANGES.len()).filter(|&range| self.has_range(range)).collect();
        let mut right = area.right();
        if shown.len() > 1 {
            for &range in shown.iter().rev() {
                let text = format!(" {} ", RANGES[range].0);
                let place = Rect::new(
                    right.saturating_sub(width(&text) as u16),
                    area.y,
                    width(&text) as u16,
                    1,
                );
                let chosen = range == self.range;
                write(
                    buffer,
                    area,
                    place.x,
                    place.y,
                    &text,
                    if chosen { bold(INK) } else { style(SOFT) },
                );
                if chosen {
                    buffer.set_style(place, ratatui::style::Style::new().bg(RULE.into()));
                }
                self.actions.push((place, Action::Range(range)));
                right = place.x;
            }
        }
        let room = Rect { width: right.saturating_sub(area.x + 1), height: 1, ..area };
        let x = write(buffer, room, area.x, area.y, &self.source.name, bold(INK));
        let mut about = self.source.branch.clone();
        if self.summary.key.is_some() && !self.data.commits.is_empty() {
            let day = |time| date(time).format("%-d %b %Y").to_string();
            about += &format!(", {} to {}", day(self.summary.from), day(self.summary.to - 1));
        }
        write(buffer, room, x + 2, area.y, &about, style(SOFT));
    }

    fn draw_numbers(&self, buffer: &mut Buffer, area: Rect, y: u16) {
        let summary = &self.summary;
        let days = summary
            .days
            .iter()
            .filter(|(day, _)| (summary.from..summary.to).contains(&(day * DAY)));
        let numbers = [
            (full(self.data.total()), "lines of code", INK),
            (full(summary.commits), "commits", INK),
            (format!("+{}", full(summary.added)), "added", ADDED),
            (format!("−{}", full(summary.removed)), "removed", REMOVED),
            (full(days.count() as i64), "active days", INK),
        ];
        let step = (area.width / numbers.len() as u16).min(22);
        for (at, (number, name, color)) in numbers.iter().enumerate() {
            let x = area.x + step * at as u16;
            let place = Rect { x, width: step - 1, ..area };
            write(buffer, place, x, y, number, bold(*color));
            write(buffer, place, x, y + 1, name, style(SOFT));
        }
    }

    fn draw_views(&mut self, buffer: &mut Buffer, area: Rect, y: u16) {
        let mut x = area.x;
        for position in Rect::new(area.x, y + 1, area.width, 1).positions() {
            buffer[position].set_symbol("─").set_fg(RULE.into());
        }
        for (view, name) in VIEWS {
            let chosen = view == self.view;
            let end = write(buffer, area, x, y, name, if chosen { bold(INK) } else { style(SOFT) });
            if chosen {
                for x in x..end {
                    buffer[(x, y + 1)].set_symbol("━").set_fg(ACCENT.into());
                }
            }
            self.actions.push((Rect::new(x, y, end - x + 2, 1), Action::View(view)));
            x = end + 3;
        }
    }

    fn draw_footer(&self, buffer: &mut Buffer, area: Rect) {
        let mut right = area.right();
        let state = if self.failed {
            String::new()
        } else if !self.data.complete {
            format!("Reading {}", plural(self.data.commits.len() as i64, "commit"))
        } else if self.fetching {
            format!("Fetching {}", self.source.branch)
        } else {
            self.took.map_or(String::new(), |took| match took.as_millis() {
                time @ ..1000 => format!("Read in {time} ms"),
                time => format!("Read in {:.1} s", time as f64 / 1000.0),
            })
        };
        write_right(buffer, area, right, area.y, &state, style(SOFT));
        right = right.saturating_sub(width(&state) as u16 + 2);
        let area = Rect { width: right.saturating_sub(area.x), ..area };
        if let Some((text, problem)) = &self.notice {
            write(buffer, area, area.x, area.y, text, style(if *problem { REMOVED } else { INK }));
            return;
        }
        let special: &[(&str, &str)] = match self.view {
            View::Growth => &[("←→", "time")],
            View::Rhythm => &[],
            View::Commits => &[("↑↓", "select"), ("s", "sort"), ("Enter", "open")],
            View::Files => &[("←↑↓→", "select"), ("Enter", "open"), ("Esc", "back")],
        };
        let common =
            [("Tab", "view"), ("- +", "range"), ("h", "web page"), ("?", "help"), ("q", "quit")];
        let mut x = area.x;
        for (key, what) in special.iter().chain(&common) {
            if usize::from(x) + width(key) + width(what) + 1 > area.right().into() {
                break;
            }
            x = write(buffer, area, x, area.y, key, bold(INK));
            x = write(buffer, area, x + 1, area.y, what, style(SOFT)) + 3;
        }
    }
}

fn draw_help(buffer: &mut Buffer, area: Rect) {
    let keys = [
        ("Tab, 1 to 4", "Change the view"),
        ("- and +", "Longer or shorter time range"),
        ("← and →", "Move through time in Growth"),
        ("↑ and ↓", "Select a commit"),
        ("s", "Sort commits by size or time"),
        ("Enter", "Open the commit or the folder"),
        ("Esc, Backspace", "Leave the folder"),
        ("h", "Open all of it as a web page"),
        ("q", "Quit"),
    ];
    let (wide, high) = (54.min(area.width), (keys.len() as u16 + 6).min(area.height));
    let place =
        Rect::new(area.x + (area.width - wide) / 2, area.y + (area.height - high) / 2, wide, high);
    fill(buffer, place, PANEL);
    let inner = Rect::new(place.x + 3, place.y + 1, wide - 6, high - 2);
    write(buffer, inner, inner.x, inner.y, "Keys", bold(INK));
    for (at, (key, what)) in keys.iter().enumerate() {
        write(buffer, inner, inner.x, inner.y + 2 + at as u16, key, bold(ACCENT));
        write(buffer, inner, inner.x + 17, inner.y + 2 + at as u16, what, style(INK));
    }
    let end = inner.y + keys.len() as u16 + 3;
    write(buffer, inner, inner.x, end, "The mouse works as well.", style(SOFT));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Example, lines};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn example() -> Example {
        let mut example = Example::new();
        for round in 1..60 {
            example.write(&format!("src/part{}/file{round}.rs", round % 5), &lines(round * 3));
            example.write("tool.py", &lines(100 - round));
            example.write("docs/note.md", &lines(round));
            example.commit(&format!("Round {round} with a rather long description"));
        }
        example
    }

    fn draw(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().to_string()
    }

    fn press(app: &mut App, key: KeyCode) {
        app.handle(Message::Terminal(Event::Key(key.into())));
    }

    #[test]
    fn all_views_show_the_history() {
        let example = example();
        let mut app = App::new(Arc::new(example.source(&[])));
        assert!(draw(&mut app, 100, 30).contains("Reading the history"));
        let (sender, news) = unbounded();
        app.source.clone().read(false, &|item| sender.send(item).unwrap());
        while let Ok(item) = news.try_recv() {
            app.hear(item);
            draw(&mut app, 100, 30);
        }
        let growth = draw(&mut app, 120, 40);
        for text in ["example", "5,351", "59", "Rust 5.3K", "Python 41", "Changes per day"] {
            assert!(growth.contains(text), "{text} is missing in\n{growth}");
        }
        press(&mut app, KeyCode::Left);
        assert!(draw(&mut app, 120, 40).contains("Round 59"));
        press(&mut app, KeyCode::Tab);
        assert!(draw(&mut app, 120, 40).contains("Longest streak   3 days"));
        press(&mut app, KeyCode::Tab);
        assert!(draw(&mut app, 120, 40).contains("1 of 59"));
        press(&mut app, KeyCode::Tab);
        assert!(draw(&mut app, 120, 40).contains("src/"));
        press(&mut app, KeyCode::Enter);
        assert!(draw(&mut app, 120, 40).contains("example / src"));
    }

    /// Any key and click at any size must not stop the program.
    #[test]
    fn survives_all_sizes_and_keys() {
        let example = example();
        let mut app = App::new(Arc::new(example.source(&[])));
        let (sender, news) = unbounded();
        app.source.clone().read(false, &|item| sender.send(item).unwrap());
        news.try_iter().for_each(|item| app.hear(item));
        let keys = [
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::PageDown,
            KeyCode::PageUp,
            KeyCode::Tab,
            KeyCode::BackTab,
            KeyCode::Char('+'),
            KeyCode::Char('-'),
            KeyCode::Char('s'),
            KeyCode::Char('?'),
        ];
        let mut state = 7u32;
        let mut random = |below: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as usize % below
        };
        // Links would open a browser, but the example has no website.
        assert!(app.source.web.is_none());
        for _ in 0..3000 {
            let (width, height) = (random(180) as u16 + 1, random(60) as u16 + 1);
            draw(&mut app, width, height);
            if random(3) == 0 {
                let kinds = [MouseEventKind::Down(MouseButton::Left), MouseEventKind::Moved];
                app.handle(Message::Terminal(Event::Mouse(MouseEvent {
                    kind: kinds[random(2)],
                    column: random(width.into()) as u16,
                    row: random(height.into()) as u16,
                    modifiers: KeyModifiers::NONE,
                })));
            } else {
                press(&mut app, keys[random(keys.len())]);
            }
        }
    }
}
