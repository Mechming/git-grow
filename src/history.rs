//! Walks along the commits of a branch.

use crate::packs::Reader;
use crate::queue::Queue;
use crate::scan::{Blocks, Commit, Id, Job, Raw, Result, problem};
use gix::bstr::{BStr, ByteSlice};
use gix::objs::CommitRef;
use gix::{ObjectId, oid};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BinaryHeap;

pub struct History<'a, 'r> {
    reader: &'a mut Reader<'r>,
    shallow: FxHashSet<ObjectId>,
}

pub struct Read {
    commit: Commit,
    pub tree: ObjectId,
    parents: Vec<ObjectId>,
}

impl<'a, 'r> History<'a, 'r> {
    pub fn new(reader: &'a mut Reader<'r>) -> Result<Self> {
        let ends = reader.repo().shallow_commits().map_err(problem)?;
        let shallow = ends.iter().flat_map(|commits| commits.iter().copied()).collect();
        Ok(Self { reader, shallow })
    }

    pub fn read(&mut self, id: ObjectId) -> Result<Read> {
        let object = self.reader.read(&id)?;
        let hash = self.reader.repo().object_hash();
        let data = CommitRef::from_bytes(&object, hash).map_err(problem)?;
        let (seconds, offset) = time(data.author);
        // A clone with a limited depth ends at these commits.
        let parents =
            if self.shallow.contains(&id) { Vec::new() } else { data.parents().collect() };
        Ok(Read {
            commit: Commit {
                id: Id::from(&*id),
                authored: seconds + offset,
                committed: time(data.committer).0,
                subject: subject(data.message),
                merge: parents.len() > 1,
                step: false,
                added: 0,
                removed: 0,
                growth: Box::default(),
            },
            tree: data.tree(),
            parents,
        })
    }

    /// The commits after the known ones, and the position of the known step
    /// where the branch goes on. `None` if the known history does not continue.
    pub fn since(
        &mut self,
        tip: ObjectId,
        known: &FxHashMap<Id, usize>,
        old_tip: Option<Id>,
    ) -> Result<Option<(Vec<Raw>, usize)>> {
        let (mut reached, mut entry) = (false, None);
        let mut new = Vec::new();
        self.walk(
            tip,
            |id, on_branch| {
                let id = Id::from(id);
                let at = known.get(&id).copied();
                reached |= Some(id) == old_tip;
                if on_branch && at.is_some() {
                    entry = at;
                }
                at.is_some()
            },
            |raw| new.push(raw),
        )?;
        Ok(entry.filter(|_| reached).map(|entry| (new, entry)))
    }

    pub fn all(
        &mut self,
        tip: ObjectId,
        mut known: FxHashMap<Id, Commit>,
        queue: &Queue<Job>,
    ) -> Result<usize> {
        let mut blocks = Blocks::new(queue);
        self.walk(
            tip,
            |_, _| false,
            |mut raw| {
                if let Some(old) = known.remove(&raw.commit.id)
                    && (old.step || !raw.commit.merge || !raw.commit.step)
                {
                    raw.commit = Commit { step: raw.commit.step, ..old };
                    raw.done = true;
                }
                blocks.push(raw);
            },
        )?;
        Ok(blocks.finish())
    }

    /// Visits all commits, newest first. `skip` gets every commit when it is
    /// found and whether it continues the branch. A skipped one is not visited.
    fn walk(
        &mut self,
        tip: ObjectId,
        mut skip: impl FnMut(&oid, bool) -> bool,
        mut visit: impl FnMut(Raw),
    ) -> Result<()> {
        // Commits are read once, when they are found, and wait for their turn.
        let mut open: FxHashMap<ObjectId, Read> = FxHashMap::default();
        let mut seen = FxHashSet::default();
        let mut heap = BinaryHeap::new();
        let mut branch = Some(tip);
        // The tree of a skipped parent is needed as well.
        let mut skipped_trees: FxHashMap<ObjectId, ObjectId> = FxHashMap::default();
        if !skip(&tip, true) {
            let first = self.read(tip)?;
            heap.push((first.commit.committed, tip));
            open.insert(tip, first);
            seen.insert(tip);
        }
        while let Some((_, id)) = heap.pop() {
            let mut read = open.remove(&id).expect("commits on the heap are open");
            read.commit.step = branch == Some(id);
            if read.commit.step {
                branch = read.parents.first().copied();
            }
            let mut before = None;
            for (at, &parent) in read.parents.iter().enumerate() {
                let on_branch = read.commit.step && at == 0;
                if !seen.contains(&parent) || on_branch {
                    if skip(&parent, on_branch) {
                        if at == 0 && !skipped_trees.contains_key(&parent) {
                            skipped_trees.insert(parent, self.read(parent)?.tree);
                        }
                    } else if seen.insert(parent) {
                        let next = self.read(parent)?;
                        heap.push((next.commit.committed, parent));
                        open.insert(parent, next);
                    }
                }
                if at == 0 {
                    let tree = open.get(&parent).map(|next| next.tree);
                    before = Some(match tree.or_else(|| skipped_trees.get(&parent).copied()) {
                        Some(tree) => tree,
                        // Wrong clocks can bring a parent before its child.
                        None => self.read(parent)?.tree,
                    });
                }
            }
            visit(Raw { tree: read.tree, before, commit: read.commit, done: false });
        }
        Ok(())
    }
}

/// Seconds since 1970 and the offset of the clock from a line such as
/// `Name <mail> 1700000000 +0100`.
fn time(line: &BStr) -> (i64, i64) {
    let mut words = line.trim().rsplit(|&byte| byte == b' ');
    let mut number = || words.next()?.to_str().ok()?.parse::<i64>().ok();
    let zone = number().unwrap_or(0);
    let seconds = number().unwrap_or(0);
    let offset = (zone / 100 * 60 + zone % 100) * 60;
    // Some old tools wrote impossible zones.
    (seconds, if offset.abs() <= 16 * 3600 { offset } else { 0 })
}

/// The first paragraph in one line, as `git log --format=%s` shows it.
fn subject(message: &BStr) -> Box<str> {
    let text = message.to_str_lossy();
    let lines = text.trim_start().lines().map(str::trim_end).take_while(|line| !line.is_empty());
    let line = lines.collect::<Vec<_>>().join(" ");
    // Control characters could change the terminal.
    line.chars().filter(|c| !c.is_control()).take(300).collect::<String>().into()
}
