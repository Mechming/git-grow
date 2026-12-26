//! Commits whose files are compared together.

use crate::compare::{Growth, Lines, Task};
use crate::model::Commit;

/// More commits let a file stay longer with a thread, fewer show results sooner.
/// So every window is twice as large as the one before, between these sizes.
const SMALLEST: usize = 128;
const LARGEST: usize = 2048;

pub fn size(window: usize) -> usize {
    LARGEST.min(SMALLEST << window.min(8))
}

#[derive(Default)]
pub struct Window {
    commits: Vec<Commit>,
    growth: Vec<Growth>,
    tasks: Vec<Task>,
    moves: Vec<(u32, Vec<Task>)>,
}

impl Window {
    pub fn len(&self) -> usize {
        self.commits.len()
    }

    pub fn is_empty(&self) -> bool {
        self.commits.is_empty()
    }

    pub fn push(&mut self, commit: Commit, mut tasks: Vec<Task>) {
        let at = self.commits.len() as u32;
        tasks.iter_mut().for_each(|task| task.commit = at);
        let came = |task: &Task| task.old.is_none();
        let went = |task: &Task| task.new.is_none();
        if !commit.merge && tasks.iter().any(came) && tasks.iter().any(went) {
            let single = |task: &mut Task| came(task) || went(task);
            self.moves.push((at, tasks.extract_if(.., single).collect()));
        }
        self.tasks.append(&mut tasks);
        self.growth.push(Growth::default());
        self.commits.push(commit);
    }

    /// The work in this number of parts. All versions of a file are in the same
    /// part, one after the other from new to old.
    pub fn take_tasks(&mut self, count: usize) -> Vec<Vec<Task>> {
        let mut parts: Vec<Vec<Task>> = Vec::new();
        parts.resize_with(count, Vec::new);
        for task in self.tasks.drain(..) {
            parts[(task.path % count as u64) as usize].push(task);
        }
        for tasks in &mut parts {
            tasks.sort_unstable_by_key(|task| (task.path, task.commit));
        }
        parts
    }

    /// Files that came and went in the same commit, by the position of the commit.
    pub fn take_moves(&mut self) -> Vec<(u32, Vec<Task>)> {
        std::mem::take(&mut self.moves)
    }

    pub fn add(&mut self, lines: Lines) {
        let commit = &mut self.commits[lines.commit as usize];
        commit.added += lines.added;
        commit.removed += lines.removed;
        self.growth[lines.commit as usize].extend(lines.growth);
    }

    pub fn finish(mut self) -> Vec<Commit> {
        for (commit, growth) in self.commits.iter_mut().zip(self.growth) {
            // Commits from an earlier time already have it.
            if commit.growth.is_empty() {
                commit.growth = growth.finish();
            }
        }
        self.commits
    }
}
