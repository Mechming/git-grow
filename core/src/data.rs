//! Everything that the interface and the page show, calculated from the files
//! and commits. Works at any time while the history is still being read.

use crate::languages::{self, LANGUAGES, Language};
use crate::model::{Commit, File, Progress};
use chrono::{DateTime, Datelike};

pub const HOUR: i64 = 3600;
pub const DAY: i64 = 24 * HOUR;

/// More colors than these are hard to tell apart. Other languages share one.
const OWN_COLOR: usize = 5;
pub const GROUPS: usize = OWN_COLOR + 1;
pub type Sizes = [i64; GROUPS];

/// The size of the branch from this time on, on the local clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub time: i64,
    pub sizes: Sizes,
    /// Position of its commit.
    pub commit: usize,
}

#[derive(Default)]
pub struct Data {
    pub files: Vec<File>,
    /// From new to old.
    pub commits: Vec<Commit>,
    /// From old to new.
    pub steps: Vec<Step>,
    pub complete: bool,
    /// Whether all changes together make exactly the files.
    pub exact: bool,
    /// Languages with their own color, the largest first.
    pub own: Vec<Language>,
    group: Vec<u8>,
}

impl Data {
    pub fn add(&mut self, progress: Progress) {
        match progress {
            Progress::Files(files) => {
                self.commits.clear();
                self.files = files;
                self.choose_colors(&self.sizes_now());
            }
            Progress::Commits(commits) => self.commits.extend(commits),
        }
    }

    /// Calculates the size at every step, back from the size of today. `offset`
    /// is the difference between the local clock and UTC at a time in seconds.
    pub fn update_steps(&mut self, offset: impl Fn(i64) -> i64) {
        if self.complete {
            // Languages that only existed in the past deserve a color as well.
            let mut size = self.sizes_now();
            let mut peak = size.clone();
            for commit in self.commits.iter().filter(|commit| commit.step) {
                for &(language, lines) in &commit.growth {
                    size[language as usize] -= i64::from(lines);
                    peak[language as usize] = peak[language as usize].max(size[language as usize]);
                }
            }
            self.choose_colors(&peak);
        }
        let mut sizes = Sizes::default();
        for (language, lines) in self.sizes_now().iter().enumerate() {
            sizes[self.group(language as Language)] += lines;
        }
        self.steps.clear();
        let mut latest = i64::MAX;
        for (at, commit) in self.commits.iter().enumerate().filter(|(_, commit)| commit.step) {
            // Clocks can be wrong, but the order of the steps is known.
            latest = latest.min(commit.committed + offset(commit.committed));
            self.steps.push(Step { time: latest, sizes, commit: at });
            for &(language, lines) in &commit.growth {
                sizes[self.group[language as usize] as usize] -= i64::from(lines);
            }
        }
        self.steps.reverse();
        self.exact = self.complete && sizes == Sizes::default();
    }

    fn sizes_now(&self) -> Vec<i64> {
        let mut sizes = vec![0; LANGUAGES.len()];
        self.files.iter().for_each(|file| sizes[file.language as usize] += i64::from(file.lines));
        sizes
    }

    fn choose_colors(&mut self, sizes: &[i64]) {
        let mut order: Vec<_> = (0..LANGUAGES.len()).filter(|&at| sizes[at] > 0).collect();
        order.sort_by_key(|&at| std::cmp::Reverse(sizes[at]));
        self.own = order.iter().take(OWN_COLOR).map(|&at| at as Language).collect();
        self.group = vec![OWN_COLOR as u8; LANGUAGES.len()];
        for (at, &language) in self.own.iter().enumerate() {
            self.group[language as usize] = at as u8;
        }
    }

    /// Position of the color of a language.
    pub fn group(&self, language: Language) -> usize {
        self.group.get(language as usize).map_or(OWN_COLOR, |&group| group.into())
    }

    /// Names of the colors that are in use, with their positions.
    pub fn groups(&self) -> Vec<(usize, &'static str)> {
        let own =
            self.own.iter().enumerate().map(|(at, &language)| (at, languages::name(language)));
        let others = self.steps.iter().any(|step| step.sizes[OWN_COLOR] != 0)
            || self.files.iter().any(|file| self.group(file.language) == OWN_COLOR);
        own.chain(others.then_some((OWN_COLOR, "Other"))).collect()
    }

    pub fn total(&self) -> i64 {
        self.files.iter().map(|file| i64::from(file.lines)).sum()
    }

    /// Commits without merges, from new to old, with their positions.
    pub fn work(&self) -> impl Iterator<Item = &Commit> {
        self.commits.iter().filter(|commit| !commit.merge)
    }

    /// First and last moment of the history.
    pub fn span(&self) -> Option<(i64, i64)> {
        let times = || {
            let steps = self.steps.iter().map(|step| step.time);
            steps.chain(self.work().map(|commit| commit.authored))
        };
        Some((times().min()?, times().max()?))
    }
}

/// Times are already on the right clock, so they are read as if they were UTC.
pub fn date(time: i64) -> DateTime<chrono::Utc> {
    DateTime::from_timestamp(time, 0).unwrap_or_default()
}

/// Monday is 0.
pub fn weekday(time: i64) -> i64 {
    (time.div_euclid(DAY) + 3).rem_euclid(7)
}

pub fn hour(time: i64) -> i64 {
    time.rem_euclid(DAY) / HOUR
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Hour,
    Day,
    Week,
    Month,
}

impl Unit {
    /// The unit that shows a time span in a readable number of bars.
    pub fn for_span(span: i64) -> Self {
        let units = [(2, Self::Hour), (62, Self::Day), (400, Self::Week)];
        let fits = units.into_iter().find(|(days, _)| span <= days * DAY);
        fits.map_or(Self::Month, |(_, unit)| unit)
    }

    pub fn start(self, time: i64) -> i64 {
        match self {
            Self::Hour => time - time.rem_euclid(HOUR),
            Self::Day => time - time.rem_euclid(DAY),
            Self::Week => time - time.rem_euclid(DAY) - weekday(time) * DAY,
            Self::Month => {
                let day = time - time.rem_euclid(DAY);
                day - i64::from(date(time).day0()) * DAY
            }
        }
    }

    pub fn next(self, start: i64) -> i64 {
        match self {
            Self::Hour => start + HOUR,
            Self::Day => start + DAY,
            Self::Week => start + 7 * DAY,
            Self::Month => self.start(start + 32 * DAY),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Bucket {
    pub start: i64,
    pub added: u64,
    pub removed: u64,
    pub commits: u64,
}

pub fn buckets(data: &Data, unit: Unit, from: i64, to: i64) -> Vec<Bucket> {
    let mut start = unit.start(from);
    let mut buckets = Vec::new();
    while start < to {
        buckets.push(Bucket { start, ..Bucket::default() });
        start = unit.next(start);
    }
    for commit in data.work().filter(|commit| (from..to).contains(&commit.authored)) {
        let at = buckets.partition_point(|bucket| bucket.start <= commit.authored);
        if let Some(bucket) = at.checked_sub(1).and_then(|at| buckets.get_mut(at)) {
            bucket.added += u64::from(commit.added);
            bucket.removed += u64::from(commit.removed);
            bucket.commits += 1;
        }
    }
    buckets
}

/// 1234567 as 1,234,567.
pub fn full(number: impl Into<i128>) -> String {
    let number = number.into();
    let digits = number.unsigned_abs().to_string();
    let mut text = String::from(if number < 0 { "−" } else { "" });
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// 1234567 as 1.2M.
pub fn short(number: i64) -> String {
    let size = number.unsigned_abs() as f64;
    let (value, unit) = match size {
        999_950.0.. => (size / 1e6, "M"),
        1000.0.. => (size / 1e3, "K"),
        _ => (size, ""),
    };
    let text = if value >= 100.0 || unit.is_empty() {
        format!("{value:.0}")
    } else {
        format!("{value:.1}").trim_end_matches(".0").to_owned()
    };
    format!("{}{text}{unit}", if number < 0 { "−" } else { "" })
}

pub fn plural(count: impl Into<i128> + Copy, word: &str) -> String {
    format!("{} {word}{}", full(count), if count.into() == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_readable() {
        assert_eq!(full(1_234_567), "1,234,567");
        assert_eq!(full(-1000), "−1,000");
        assert_eq!(full(7), "7");
        assert_eq!(short(950), "950");
        assert_eq!(short(1500), "1.5K");
        assert_eq!(short(20_000), "20K");
        assert_eq!(short(10_980), "11K");
        assert_eq!(short(999_999), "1M");
        assert_eq!(plural(1, "commit"), "1 commit");
        assert_eq!(plural(2, "commit"), "2 commits");
    }

    #[test]
    fn units_start_where_a_calendar_does() {
        // Friday, 25 December 2026, 23:18:03.
        let time = 1_798_240_683;
        let at = |unit: Unit| date(unit.start(time)).format("%a %-d %b %H:%M").to_string();
        assert_eq!(at(Unit::Hour), "Fri 25 Dec 23:00");
        assert_eq!(at(Unit::Day), "Fri 25 Dec 00:00");
        assert_eq!(at(Unit::Week), "Mon 21 Dec 00:00");
        assert_eq!(at(Unit::Month), "Tue 1 Dec 00:00");
        let next = date(Unit::Month.next(Unit::Month.start(time)));
        assert_eq!(next.format("%-d %b %Y").to_string(), "1 Jan 2027");
        assert_eq!((weekday(time), hour(time)), (4, 23));
    }
}
