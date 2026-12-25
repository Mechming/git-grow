//! The same statistics as one interactive page for the browser.

use crate::data::{Data, GROUPS};
use crate::scan::{Result, problem};
use crate::source::{Source, cache_folder};
use rustc_hash::FxHashMap;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// More boxes than these make the page slow and are too small to see.
const SHOWN_FILES: usize = 1500;

#[derive(Serialize)]
struct Page<'a> {
    languages: Vec<&'a str>,
    growth: Vec<Vec<i64>>,
    commits: Vec<(i64, u32, u32, String, &'a str)>,
    files: Vec<(String, usize, u64)>,
    name: &'a str,
    branch: &'a str,
    web: Option<&'a str>,
}

pub fn write(data: &Data, source: &Source, to: Option<&Path>) -> Result<PathBuf> {
    let text = render(data, source)?;
    let path = match to {
        Some(path) => path.to_owned(),
        None => cache_folder().join(format!("{}.html", source.name)),
    };
    let failed = |error| format!("Could not write {}: {error}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    std::fs::write(&path, text).map_err(failed)?;
    Ok(path.canonicalize().unwrap_or(path))
}

fn render(data: &Data, source: &Source) -> Result<String> {
    let groups = data.groups();
    let growth = data.steps.iter().map(|step| {
        let sizes = groups.iter().map(|&(group, _)| step.sizes[group]);
        std::iter::once(step.time).chain(sizes).collect()
    });
    let mut commits: Vec<_> = data
        .work()
        .map(|commit| {
            let id = commit.id.to_string()[..12].to_owned();
            (commit.authored, commit.added, commit.removed, id, &*commit.subject)
        })
        .collect();
    commits.sort_unstable();
    let page = Page {
        languages: groups.iter().map(|group| group.1).collect(),
        growth: growth.collect(),
        commits,
        files: boxes(data),
        name: &source.name,
        branch: &source.branch,
        web: source.web.as_deref(),
    };
    // A commit message must not be able to end the script element.
    let json = serde_json::to_string(&page).map_err(problem)?.replace('<', "\\u003c");
    Ok(include_str!("page.html").replace("/*DATA*/ null", &json))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Example, lines};

    #[test]
    fn page_is_complete_and_keeps_secrets() {
        let mut example = Example::new();
        example.write("main.rs", &lines(3));
        example.commit("Start </script><b>");
        let remote = "https://me:secret@github.com/me/thing.git";
        example.git(&["remote", "add", "origin", remote]);
        let page = render(&example.read(&[]), &example.source(&[])).unwrap();
        assert!(!page.contains("/*DATA*/"));
        assert_eq!(page.matches("</script>").count(), 1);
        assert!(page.contains(r#""web":"https://github.com/me/thing/commit/""#));
        assert!(page.contains(r#""languages":["Rust"]"#));
        assert!(!page.contains("secret"));
    }
}
