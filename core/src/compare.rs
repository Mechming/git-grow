//! Finds the files that a commit changed and counts their lines.

use crate::diff::{Differ, Sketch, count_lines};
use crate::languages::{self, Kind, Language};
use crate::marks::Marks;
use crate::model::{Commit, File, Id, Raw, Result};
use crate::packs::{Object, Reader};
use crate::tree::{Entries, Entry};
use bstr::ByteSlice;
use gix_hash::ObjectId;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;
use std::hash::BuildHasher;
use std::rc::Rc;

/// Which files count, apart from their language.
pub struct Rules<'a> {
    pub exclude: &'a [String],
    pub marks: Marks,
    /// Lines of files that did not change since the last time.
    pub counted: FxHashMap<Id, (Language, u32)>,
}

/// Two versions of a file. One of them is missing if it came or went.
pub struct Task {
    /// Hashes, because only equality matters.
    pub path: u64,
    name: u64,
    /// Position in its window.
    pub commit: u32,
    /// The change of the size is enough.
    pub only_growth: bool,
    pub old: Option<(ObjectId, Kind)>,
    pub new: Option<(ObjectId, Kind)>,
}

/// The result for one commit, or for a part of it.
pub struct Lines {
    pub commit: u32,
    pub added: u32,
    pub removed: u32,
    pub growth: Growth,
}

/// Path, kind and id of a file.
pub type Uncounted = (Vec<u8>, Kind, ObjectId);

pub struct Change<'a> {
    pub path: &'a [u8],
    pub old: Option<(ObjectId, Kind)>,
    pub new: Option<(ObjectId, Kind)>,
}

/// A file that came or went.
struct Single {
    name: u64,
    id: ObjectId,
    language: Language,
    text: Object,
}

pub struct Worker<'r> {
    reader: Reader<'r>,
    rules: &'r Rules<'r>,
    /// Files that the marks say something about.
    marked: FxHashMap<Vec<u8>, Option<bool>>,
    differ: Differ,
}

impl<'r> Worker<'r> {
    pub fn new(reader: Reader<'r>, rules: &'r Rules<'r>) -> Self {
        Self { reader, rules, marked: FxHashMap::default(), differ: Differ::default() }
    }

    /// All code files of a commit, not yet counted.
    pub fn list(&mut self, tree: ObjectId) -> Result<Vec<Uncounted>> {
        let mut files = Vec::new();
        self.compare_trees(None, Some(tree), &mut Vec::new(), &mut |change| {
            if let Some((id, kind)) = change.new {
                files.push((change.path.to_vec(), kind, id));
            }
        })?;
        Ok(files)
    }

    pub fn count(&mut self, files: Vec<Uncounted>) -> Result<Vec<File>> {
        let mut counted = Vec::with_capacity(files.len());
        for (path, kind, id) in files {
            let short = Id::from(&*id);
            let known = self.rules.counted.get(&short).copied();
            let (language, lines) = match (known, kind) {
                (Some((_, lines)), Kind::Code(language)) => (language, lines),
                (Some(known), _) => known,
                (None, kind) => {
                    let text = self.reader.read_text(&id)?;
                    let Some(language) = languages::find(kind, &text) else { continue };
                    (language, count_lines(&text))
                }
            };
            let path = path.to_str_lossy().chars().filter(|c| !c.is_control()).collect::<String>();
            counted.push(File { path: path.into(), language, lines, id: short });
        }
        Ok(counted)
    }

    pub fn find_changes(&mut self, raw: Raw) -> Result<(Commit, Vec<Task>)> {
        let commit = raw.commit;
        let mut tasks = Vec::new();
        // The changes of a merge are those of the commits it brings.
        if raw.done || (commit.merge && !commit.step) {
            return Ok((commit, tasks));
        }
        self.compare_trees(raw.before, Some(raw.tree), &mut Vec::new(), &mut |change| {
            let hash = |text: &[u8]| foldhash::quality::FixedState::default().hash_one(text);
            let name = change.path.rsplit(|&byte| byte == b'/').next().unwrap_or_default();
            tasks.push(Task {
                path: hash(change.path),
                name: hash(name),
                commit: 0,
                only_growth: commit.merge,
                old: change.old,
                new: change.new,
            });
        })?;
        Ok((commit, tasks))
    }

    fn load(&mut self, side: Option<(ObjectId, Kind)>) -> Result<Option<(Language, Object)>> {
        let Some((id, kind)) = side else { return Ok(None) };
        let text = self.reader.read_text(&id)?;
        Ok(languages::find(kind, &text).map(|language| (language, text)))
    }

    pub fn compare(&mut self, tasks: &[Task]) -> Result<Vec<Lines>> {
        let mut results = Vec::with_capacity(tasks.len());
        for task in tasks {
            // The new version is the old one of the previous task.
            let (new, old) = (self.load(task.new)?, self.load(task.old)?);
            let mut lines = Lines::new(task.commit);
            match (&old, &new) {
                (Some((was, old)), Some((is, new))) if !task.only_growth => {
                    let (added, removed) = self.differ.changes(old, new);
                    if was == is {
                        lines.growth.add(*is, i64::from(added) - i64::from(removed));
                    } else {
                        // The language changed, but most lines are still the same.
                        lines.growth.add(*was, -i64::from(count_lines(old)));
                        lines.growth.add(*is, i64::from(count_lines(new)));
                    }
                    (lines.added, lines.removed) = (added, removed);
                }
                _ => {
                    if let Some((language, text)) = &new {
                        lines.came(*language, count_lines(text));
                    }
                    if let Some((language, text)) = &old {
                        lines.went(*language, count_lines(text));
                    }
                    if task.only_growth {
                        (lines.added, lines.removed) = (0, 0);
                    }
                }
            }
            results.push(lines);
        }
        Ok(results)
    }

    /// Moving a file adds nothing, only the lines that changed on the way count.
    pub fn compare_moved(&mut self, commit: u32, tasks: &[Task]) -> Result<Lines> {
        let (mut came, mut went) = (Vec::new(), Vec::new());
        for task in tasks {
            for (side, list) in [(task.old, &mut went), (task.new, &mut came)] {
                if let (Some((id, _)), Some((language, text))) = (side, self.load(side)?) {
                    list.push(Single { name: task.name, id, language, text });
                }
            }
        }
        let mut lines = Lines::new(commit);
        for (old, new) in pair_moved(&mut went, &mut came) {
            let (added, removed) = self.differ.changes(&old.text, &new.text);
            lines.added += added;
            lines.removed += removed;
            lines.growth.add(new.language, i64::from(count_lines(&new.text)));
            lines.growth.add(old.language, -i64::from(count_lines(&old.text)));
        }
        came.iter().for_each(|file| lines.came(file.language, count_lines(&file.text)));
        went.iter().for_each(|file| lines.went(file.language, count_lines(&file.text)));
        Ok(lines)
    }

    /// Reports all code files that differ between two folders.
    pub fn compare_trees(
        &mut self,
        old: Option<ObjectId>,
        new: Option<ObjectId>,
        path: &mut Vec<u8>,
        report: &mut dyn FnMut(Change),
    ) -> Result<()> {
        if old == new {
            return Ok(());
        }
        let mut load = |id: Option<ObjectId>| match id {
            Some(id) => self.reader.read(&id),
            None => Ok(Rc::default()),
        };
        let (old, new) = (load(old)?, load(new)?);
        let hash = self.reader.hash();
        let (mut olds, mut news) = (Entries::new(&old, hash), Entries::new(&new, hash));
        let (mut a, mut b) = (olds.next(), news.next());
        loop {
            let order = match (&a, &b) {
                (None, None) => return Ok(()),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(a), Some(b)) => a.order(b),
            };
            let was = if order.is_le() { std::mem::replace(&mut a, olds.next()) } else { None };
            let is = if order.is_ge() { std::mem::replace(&mut b, news.next()) } else { None };
            if let (Some(was), Some(is)) = (&was, &is)
                && was.id == is.id
                && was.is_file() == is.is_file()
            {
                continue;
            }
            let Some(any) = was.as_ref().or(is.as_ref()) else { continue };
            let length = path.len();
            if length > 0 {
                path.push(b'/');
            }
            path.extend_from_slice(any.name);
            if any.is_folder() {
                if !self.rules.marks.is_empty() || !languages::is_foreign_folder(any.name) {
                    let id = |entry: Option<Entry>| entry.map(|entry| entry.id.to_owned());
                    self.compare_trees(id(was), id(is), path, report)?;
                }
            } else if let Some(kind) = languages::by_name(any.name)
                && self.is_own(path, any.name)
            {
                let side = |entry: Option<Entry>| {
                    entry.filter(Entry::is_file).map(|entry| (entry.id.to_owned(), kind))
                };
                let change = Change { path, old: side(was), new: side(is) };
                if change.old.is_some() || change.new.is_some() {
                    report(change);
                }
            }
            path.truncate(length);
        }
    }

    fn is_own(&mut self, path: &[u8], name: &[u8]) -> bool {
        use gix_glob::wildmatch::Mode;
        let excluded = |pattern: &String| {
            gix_glob::wildmatch(pattern.as_str().into(), path.as_bstr(), Mode::empty())
        };
        if self.rules.exclude.iter().any(excluded) {
            return false;
        }
        if !self.rules.marks.is_empty() {
            let marked = match self.marked.get(path) {
                Some(marked) => *marked,
                None => {
                    let marked = self.rules.marks.is_foreign(path);
                    self.marked.insert(path.to_vec(), marked);
                    marked
                }
            };
            if let Some(foreign) = marked {
                return !foreign;
            }
            let mut folders = path.split(|&byte| byte == b'/').rev().skip(1);
            if folders.any(languages::is_foreign_folder) {
                return false;
            }
        }
        !languages::is_generated(name)
    }
}

impl Lines {
    fn new(commit: u32) -> Self {
        Self { commit, added: 0, removed: 0, growth: Growth::default() }
    }

    fn came(&mut self, language: Language, lines: u32) {
        self.added += lines;
        self.growth.add(language, i64::from(lines));
    }

    fn went(&mut self, language: Language, lines: u32) {
        self.removed += lines;
        self.growth.add(language, -i64::from(lines));
    }
}

#[derive(Default)]
pub struct Growth(Vec<(Language, i64)>);

impl Growth {
    pub fn add(&mut self, language: Language, lines: i64) {
        match self.0.iter_mut().find(|entry| entry.0 == language) {
            Some(entry) => entry.1 += lines,
            None => self.0.push((language, lines)),
        }
    }

    pub fn extend(&mut self, other: Self) {
        other.0.into_iter().for_each(|(language, lines)| self.add(language, lines));
    }

    pub fn finish(mut self) -> Box<[(Language, i32)]> {
        // Threads finish in any order, but the result is always the same.
        self.0.sort_unstable();
        let changed = self.0.into_iter().filter(|entry| entry.1 != 0);
        changed.map(|(language, lines)| (language, lines as i32)).collect()
    }
}

/// Takes out the files that were moved, also if they changed a little.
fn pair_moved(went: &mut Vec<Single>, came: &mut Vec<Single>) -> Vec<(Single, Single)> {
    // More pairs than these take long, and nobody moves so many files by hand.
    const PAIRS: usize = 200_000;
    let mut pairs = Vec::new();
    if went.is_empty() || came.is_empty() {
        return pairs;
    }
    let mut ids: FxHashMap<ObjectId, Vec<usize>> = FxHashMap::default();
    for (at, file) in went.iter().enumerate().rev() {
        ids.entry(file.id).or_default().push(at);
    }
    let mut partner: Vec<Option<usize>> =
        came.iter().map(|file| ids.get_mut(&file.id).and_then(Vec::pop)).collect();
    let mut taken: FxHashSet<usize> = partner.iter().flatten().copied().collect();

    let left = came.iter().zip(&partner).filter(|(_, partner)| partner.is_none()).count();
    if left > 0 && taken.len() < went.len() {
        let only_same_name = left * (went.len() - taken.len()) > PAIRS;
        let sketch = |file: &Single| Sketch::new(&file.text);
        let old: Vec<_> = went.iter().enumerate().filter(|(at, _)| !taken.contains(at)).collect();
        let old: Vec<_> = old.into_iter().map(|(at, file)| (at, file, sketch(file))).collect();
        let mut similar = Vec::new();
        for (at, file) in came.iter().enumerate().filter(|(at, _)| partner[*at].is_none()) {
            let new = sketch(file);
            for (from, old, old_sketch) in &old {
                let same_name = old.name == file.name;
                if only_same_name && !same_name {
                    continue;
                }
                let score = new.similarity(old_sketch);
                if score >= 0.5 {
                    similar.push((score, same_name, at, *from));
                }
            }
        }
        similar.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        for (_, _, to, from) in similar {
            if partner[to].is_none() && taken.insert(from) {
                partner[to] = Some(from);
            }
        }
    }

    let mut old: Vec<_> = std::mem::take(went).into_iter().map(Some).collect();
    for (file, partner) in std::mem::take(came).into_iter().zip(partner) {
        match partner.and_then(|at| old[at].take()) {
            Some(before) => pairs.push((before, file)),
            None => came.push(file),
        }
    }
    went.extend(old.into_iter().flatten());
    pairs
}
