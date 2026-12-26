//! Reads a history with a single thread.

use git_grow_core::compare::{Rules, Worker};
use git_grow_core::data::Data;
use git_grow_core::history::History;
use git_grow_core::marks::Marks;
use git_grow_core::model::{Progress, Result};
use git_grow_core::packs::{Loose, Packs, Reader};
use git_grow_core::window::{self, Window};
use gix_hash::{Kind, ObjectId, oid};
use rustc_hash::FxHashMap;

pub struct Repository {
    pub packs: Packs,
    /// Objects outside of the packs, without their header.
    pub loose: LooseObjects,
}

impl Default for Repository {
    fn default() -> Self {
        Self { packs: Packs::new(Kind::Sha1), loose: LooseObjects::default() }
    }
}

#[derive(Default)]
pub struct LooseObjects(pub FxHashMap<ObjectId, Vec<u8>>);

impl Loose for LooseObjects {
    fn read(&self, id: &oid) -> Result<Option<Vec<u8>>> {
        Ok(self.0.get(id).cloned())
    }
}

/// `report` gets the numbers of finished commits and of all, or zero while
/// their number is unknown.
pub fn read(
    repository: &Repository,
    tip: ObjectId,
    report: &mut dyn FnMut(&mut Data, usize, usize),
) -> Result<Data> {
    let reader = || Reader::new(&repository.packs, &repository.loose);
    let mut first = reader();
    let tree = History(&mut first).read(tip)?.tree;
    let marks = Marks::read(&mut first, tree)?;
    let rules = Rules { exclude: &[], marks, counted: FxHashMap::default() };
    let mut worker = Worker::new(first, &rules);

    let mut data = Data::default();
    let files = worker.list(tree)?;
    let mut files = worker.count(files)?;
    files.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.path.cmp(&b.path)));
    data.add(Progress::Files(files));
    report(&mut data, 0, 0);

    let (mut commits, known) = (Vec::new(), FxHashMap::default());
    let (mut reader, mut branch) = (reader(), None);
    while !History(&mut reader).all(tip, branch.take(), &known, |raw| commits.push(raw))? {
        // Only when clocks were wrong.
        commits.clear();
        branch = Some(History(&mut reader).branch(tip)?);
    }
    let all = commits.len();
    let mut commits = commits.into_iter();
    for at in 0.. {
        let mut window = Window::default();
        for raw in commits.by_ref().take(window::size(at)) {
            let (commit, tasks) = worker.find_changes(raw)?;
            window.push(commit, tasks);
        }
        if window.is_empty() {
            break;
        }
        for tasks in window.take_tasks(1) {
            worker.compare(&tasks)?.into_iter().for_each(|lines| window.add(lines));
        }
        for (commit, tasks) in window.take_moves() {
            window.add(worker.compare_moved(commit, &tasks)?);
        }
        data.add(Progress::Commits(window.finish()));
        let done = data.commits.len();
        report(&mut data, done, all);
    }
    data.complete = true;
    Ok(data)
}
