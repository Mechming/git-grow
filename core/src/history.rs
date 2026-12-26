//! Walks along the commits of a branch.

use crate::model::{Commit, Id, Raw, Result, problem};
use crate::packs::Reader;
use bstr::{BStr, ByteSlice};
use gix_hash::{ObjectId, oid};
use gix_object::CommitRef;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BinaryHeap;
use std::hash::BuildHasher;

pub struct History<'a, 'r>(pub &'a mut Reader<'r>);

pub struct Read {
    commit: Commit,
    author: u64,
    pub tree: ObjectId,
    parents: Vec<ObjectId>,
}

impl History<'_, '_> {
    pub fn read(&mut self, id: ObjectId) -> Result<Read> {
        let object = self.0.read(&id)?;
        let hash = self.0.hash();
        let data = CommitRef::from_bytes(&object, hash).map_err(problem)?;
        let (seconds, offset) = time(data.author);
        // A clone with a limited depth ends at these commits.
        let parents = if self.0.is_end(&id) { Vec::new() } else { data.parents().collect() };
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
            author: address(data.author),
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
        let worked = self.walk(
            tip,
            None,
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
        Ok(entry.filter(|_| reached && worked).map(|entry| (new, entry)))
    }

    /// All commits, newest first. Those that are known are done already. Returns
    /// false when wrong clocks led to a dead end. Then the caller has to forget
    /// everything and try again with the `branch`, which takes a bit longer.
    pub fn all(
        &mut self,
        tip: ObjectId,
        branch: Option<Branch>,
        known: &FxHashMap<Id, Commit>,
        mut visit: impl FnMut(Raw),
    ) -> Result<bool> {
        self.walk(
            tip,
            branch,
            |_, _| false,
            |mut raw| {
                if let Some(old) = known.get(&raw.commit.id)
                    && (old.step || !raw.commit.merge || !raw.commit.step)
                {
                    raw.commit = Commit { step: raw.commit.step, ..old.clone() };
                    raw.done = true;
                }
                visit(raw);
            },
        )
    }

    /// The steps of the branch, which are the first parents from the tip on.
    pub fn branch(&mut self, tip: ObjectId) -> Result<Branch> {
        let mut branch = Branch::default();
        let mut next = Some(tip);
        while let Some(id) = next.filter(|id| branch.ids.insert(*id)) {
            let read = self.read(id)?;
            next = read.parents.first().copied();
            branch.waiting.insert(id, read);
        }
        Ok(branch)
    }

    /// Visits all commits, newest first. `skip` gets every commit when it is
    /// found and whether it continues the branch. A skipped one is not visited.
    /// Steps of the branch always come in their order, whatever their clocks say.
    fn walk(
        &mut self,
        tip: ObjectId,
        mut branch: Option<Branch>,
        mut skip: impl FnMut(&oid, bool) -> bool,
        mut visit: impl FnMut(Raw),
    ) -> Result<bool> {
        // Commits are read once, when they are found, and wait for their turn.
        let mut open: FxHashMap<ObjectId, Read> = FxHashMap::default();
        let mut seen = FxHashSet::default();
        let mut heap = BinaryHeap::new();
        let mut next_step = Some(tip);
        // The tree of a skipped parent is needed as well.
        let mut skipped_trees: FxHashMap<ObjectId, ObjectId> = FxHashMap::default();
        if !skip(&tip, true) {
            let first = self.read(tip)?;
            heap.push((first.commit.committed, tip));
            open.insert(tip, first);
            seen.insert(tip);
        }
        while let Some((time, id)) = heap.pop() {
            let mut read = open.remove(&id).expect("commits on the heap are open");
            read.commit.step = next_step == Some(id);
            if read.commit.step {
                next_step = read.parents.first().copied();
            }
            let mut before = None;
            for (at, &parent) in read.parents.iter().enumerate() {
                let on_branch = read.commit.step && at == 0;
                // Steps wait for the step after them.
                let waits = !on_branch && branch.as_ref().is_some_and(|b| b.ids.contains(&parent));
                if !waits && (!seen.contains(&parent) || on_branch) {
                    if skip(&parent, on_branch) {
                        if at == 0 && !skipped_trees.contains_key(&parent) {
                            skipped_trees.insert(parent, self.read(parent)?.tree);
                        }
                    } else if seen.insert(parent) {
                        let waiting = branch.as_mut().and_then(|b| b.waiting.remove(&parent));
                        let next = waiting.map_or_else(|| self.read(parent), Ok)?;
                        // Not before this one, even if its clock was ahead.
                        let limit = if on_branch { time } else { i64::MAX };
                        heap.push((next.commit.committed.min(limit), parent));
                        open.insert(parent, next);
                    } else if !open.contains_key(&parent) {
                        // It had its turn already, without being a step.
                        return Ok(false);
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
            let Read { commit, author, tree, .. } = read;
            visit(Raw { tree, before, commit, author, done: false });
        }
        Ok(true)
    }
}

/// The steps of a branch.
#[derive(Default)]
pub struct Branch {
    ids: FxHashSet<ObjectId>,
    /// Those that did not have their turn yet.
    waiting: FxHashMap<ObjectId, Read>,
}

/// Stands for the address of a person. Only equality matters.
pub fn person(address: &[u8]) -> u64 {
    foldhash::quality::FixedState::default().hash_one(address.to_ascii_lowercase())
}

fn address(line: &BStr) -> u64 {
    let end = line.rfind_byte(b'>').unwrap_or(line.len());
    let start = line[..end].rfind_byte(b'<').map_or(end, |at| at + 1);
    person(line[start..end].trim())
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
