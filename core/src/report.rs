//! The statistics as JSON for the page in the browser.

use crate::data::{Data, GROUPS};
use crate::model::{Commit, Result, problem};
use rustc_hash::FxHashMap;
use serde::Serialize;

/// More boxes than these make the page slow and are too small to see.
const SHOWN_FILES: usize = 1500;

#[derive(Serialize)]
struct Page<'a> {
    languages: Vec<&'a str>,
    growth: Vec<Vec<i64>>,
    /// Time, added and removed lines, id, subject and the language that changed
    /// most, or -1.
    commits: Vec<(i64, u32, u32, String, &'a str, i32)>,
    files: Vec<(String, usize, u64)>,
    name: &'a str,
    branch: &'a str,
    web: Option<&'a str>,
    /// The numbers fit together. Otherwise there is a mistake in git-grow.
    exact: bool,
}

pub fn json(data: &Data, name: &str, branch: &str, web: Option<&str>) -> Result<String> {
    let groups = data.groups();
    let growth = data.steps.iter().map(|step| {
        let sizes = groups.iter().map(|&(group, _)| step.sizes[group]);
        std::iter::once(step.time).chain(sizes).collect()
    });
    let own = data.own.len();
    let main_language = |commit: &Commit| {
        let most = commit.growth.iter().max_by_key(|(_, lines)| lines.unsigned_abs());
        most.map_or(-1, |(language, _)| data.group(*language).min(own) as i32)
    };
    let mut commits: Vec<_> = data
        .work()
        .map(|commit| {
            let id = commit.id.to_string()[..12].to_owned();
            (
                commit.authored,
                commit.added,
                commit.removed,
                id,
                &*commit.subject,
                main_language(commit),
            )
        })
        .collect();
    commits.sort_unstable();
    let page = Page {
        languages: groups.iter().map(|group| group.1).collect(),
        growth: growth.collect(),
        commits,
        files: boxes(data),
        name,
        branch,
        web,
        exact: data.exact,
    };
    // A commit message must not be able to end a script element.
    Ok(serde_json::to_string(&page).map_err(problem)?.replace('<', "\\u003c"))
}

/// The largest files. The rest of a folder shares one box per language.
fn boxes(data: &Data) -> Vec<(String, usize, u64)> {
    let own = data.own.len();
    let group = |language| data.group(language).min(own).min(GROUPS - 1);
    let (large, small) = data.files.split_at(data.files.len().min(SHOWN_FILES));
    let mut boxes: Vec<_> = large
        .iter()
        .map(|file| (file.path.to_string(), group(file.language), u64::from(file.lines)))
        .collect();
    let mut rest: FxHashMap<(String, usize), (u64, u64)> = FxHashMap::default();
    for file in small {
        let folder = file.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let folder = folder.splitn(3, '/').take(2).map(|part| format!("{part}/")).collect();
        let entry = rest.entry((folder, group(file.language))).or_default();
        *entry = (entry.0 + 1, entry.1 + u64::from(file.lines));
    }
    boxes.extend(rest.into_iter().map(|((folder, group), (count, lines))| {
        (format!("{folder}{count} smaller files"), group, lines)
    }));
    boxes
}
