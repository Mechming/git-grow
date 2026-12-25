//! Reads the history of a repository on all cores.
//!
//! 1. One thread walks along the commits, newest first.
//! 2. Any thread finds out which files each commit changed.
//! 3. The versions of a file are compared by one thread, from new to old. Git
//!    stores old versions as small changes to newer ones, so every version is
//!    unpacked only once and in a single step.

use crate::compare::{Growth, Lines, Rules, Task, Worker, find_attributes};
use crate::history::History;
use crate::languages::{self, Kind, Language};
use crate::packs::{Packs, Reader};
use crate::queue::Queue;
use crossbeam_channel::{Receiver, Sender, unbounded};
use gix::{ObjectId, Repository, ThreadSafeRepository, oid};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::hash::BuildHasher;

/// The message tells what the user can do or at least what went wrong.
pub type Result<T> = std::result::Result<T, String>;

pub fn problem(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub path: Box<str>,
    pub language: Language,
    pub lines: u32,
    pub id: Id,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commit {
    pub id: Id,
    /// Seconds since 1970, shown by the clock of the author.
    pub authored: i64,
    /// Seconds since 1970.
    pub committed: i64,
    pub subject: Box<str>,
    pub merge: bool,
    /// Whether it is a step of the branch itself. Others came in by a merge.
    pub step: bool,
    pub added: u32,
    pub removed: u32,
    /// How much every language grew. Only known for steps and normal commits.
    pub growth: Box<[(Language, i32)]>,
}

/// The start of an object id, which is all of it for SHA-1.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Id([u8; 20]);

impl From<&oid> for Id {
    fn from(id: &oid) -> Self {
        Self(id.as_bytes()[..20].try_into().expect("ids have at least 20 bytes"))
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Everything known about a branch. The history is always complete.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    /// From large to small.
    pub files: Vec<File>,
    /// From new to old.
    pub commits: Vec<Commit>,
    tip: Option<Id>,
    rules: u64,
}

impl Stats {
    /// Changes when there is something new to save.
    pub fn version(&self) -> impl PartialEq + use<> {
        (self.tip, self.rules)
    }
}

/// What the scan reports while it runs.
pub enum Progress {
    /// All files of the newest commit. Always comes first.
    Files(Vec<File>),
    /// The next commits, from new to old.
    Commits(Vec<Commit>),
}

pub struct Raw {
    pub tree: ObjectId,
    /// The tree of the first parent.
    pub before: Option<ObjectId>,
    pub commit: Commit,
    /// Already compared at an earlier time.
    pub done: bool,
}

pub enum Job {
    /// Count the lines of files.
    Count(Vec<(Vec<u8>, Kind, ObjectId)>),
    /// Find the files that commits changed.
    Trees(usize, Vec<Raw>),
    /// Compare versions of files.
    Files(usize, Vec<Task>),
    /// Find moved files among those that came and went in one commit.
    Moves(usize, u32, Vec<Task>),
}

enum Answer {
    Counted(Vec<File>),
    /// The walk is over after this many blocks.
    Blocks(usize),
    Trees(usize, Vec<(Commit, Vec<Task>)>),
    Files(usize, Vec<Lines>),
}

/// Commits whose files are compared together.
#[derive(Default)]
struct Window {
    commits: Vec<Commit>,
    growth: Vec<Growth>,
    tasks: Vec<Task>,
    moves: Vec<(u32, Vec<Task>)>,
    open_jobs: usize,
}

const BLOCK: usize = 128;
/// More commits let a file stay longer with a thread, fewer show results sooner.
/// So the first window has the size of a block, and each one is twice as large
/// as the one before, up to this size.
const WINDOW: usize = 16 * BLOCK;
/// The files of the newest commit are counted in this many jobs.
const FILE_JOBS: usize = 16;

/// Reads everything that `old` does not know yet.
pub fn scan(
    shared: &ThreadSafeRepository,
    tip: ObjectId,
    exclude: &[String],
    old: Stats,
    report: &mut dyn FnMut(Progress),
) -> Result<Stats> {
    let repo = shared.to_thread_local();
    let packs = Packs::open(&repo);
    let mut reader = Reader::new(&repo, &packs);
    let mut head = History::new(&mut reader)?;
    let tree = head.read(tip)?.tree;
    let (attributes, marks) = find_attributes(&mut reader, tree)?;
    let choice = (languages::fingerprint(), exclude, marks);
    let fingerprint = foldhash::quality::FixedState::default().hash_one(choice);

    let old = if old.rules == fingerprint { old } else { Stats::default() };
    if old.tip == Some(Id::from(&*tip)) {
        report(Progress::Files(old.files.clone()));
        report(Progress::Commits(old.commits.clone()));
        return Ok(old);
    }
    let rules = Rules {
        exclude,
        attributes,
        counted: old.files.iter().map(|file| (file.id, (file.language, file.lines))).collect(),
    };

    // Usually only a few commits are new and the rest can stay as it is.
    let (mut new, mut rest, mut known) = (None, Vec::new(), FxHashMap::default());
    if old.tip.is_some() {
        let ids = old.commits.iter().enumerate().map(|(at, commit)| (commit.id, at)).collect();
        if let Some((commits, entry)) = History::new(&mut reader)?.since(tip, &ids, old.tip)? {
            new = Some(commits);
            rest = old.commits;
            // The branch may leave out its former last steps after a merge.
            rest[..entry].iter_mut().for_each(|commit| commit.step = false);
        } else {
            known = old.commits.into_iter().map(|commit| (commit.id, commit)).collect();
        }
    }

    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let queue = Queue::new(threads);
    let (answers, results) = unbounded();
    let mut stats = Stats { tip: Some(Id::from(&*tip)), rules: fingerprint, ..Stats::default() };
    std::thread::scope(|scope| {
        let (queue, rules, packs) = (&queue, &rules, &packs);
        for thread in 1..threads {
            let answers = answers.clone();
            scope.spawn(move || {
                work(&shared.to_thread_local(), packs, rules, thread, queue, &answers)
            });
        }
        scope.spawn(move || {
            let repo = shared.to_thread_local();
            let walked = send_files(&repo, packs, rules, tree, queue).and_then(|()| match new {
                Some(new) => Ok(send_all(new, queue)),
                None => History::new(&mut Reader::new(&repo, packs))?.all(tip, known, queue),
            });
            // Nobody listens any more when another thread found a problem.
            let _ = answers.send(walked.map(Answer::Blocks));
            work(&repo, packs, rules, 0, queue, &answers);
        });
        let result = gather(&results, queue, threads, &mut stats, report);
        queue.close();
        result
    })?;
    if !rest.is_empty() {
        stats.commits.extend_from_slice(&rest);
        report(Progress::Commits(rest));
    }
    Ok(stats)
}

/// Puts the answers together, which arrive in any order.
fn gather(
    results: &Receiver<Result<Answer>>,
    queue: &Queue<Job>,
    threads: usize,
    stats: &mut Stats,
    report: &mut dyn FnMut(Progress),
) -> Result<()> {
    let (mut files, mut uncounted) = (Vec::new(), FILE_JOBS);
    let mut blocks = FxHashMap::default();
    let (mut next_block, mut last_block) = (0, None);
    let mut windows: VecDeque<Window> = VecDeque::new();
    let (mut first_window, mut filling) = (0, Window::default());
    loop {
        match results.recv().map_err(|_| "A thread stopped too early.")?? {
            Answer::Counted(part) => {
                files.extend(part);
                uncounted -= 1;
                if uncounted == 0 {
                    files.sort_unstable_by(|a: &File, b| {
                        b.lines.cmp(&a.lines).then_with(|| a.path.cmp(&b.path))
                    });
                    stats.files = std::mem::take(&mut files);
                    report(Progress::Files(stats.files.clone()));
                }
            }
            Answer::Blocks(count) => last_block = Some(count),
            Answer::Trees(at, block) => {
                blocks.insert(at, block);
            }
            Answer::Files(at, lines) => {
                let window = &mut windows[at - first_window];
                window.open_jobs -= 1;
                for part in lines {
                    let commit = &mut window.commits[part.commit as usize];
                    commit.added += part.added;
                    commit.removed += part.removed;
                    window.growth[part.commit as usize].extend(part.growth);
                }
            }
        }
        while let Some(block) = blocks.remove(&next_block) {
            next_block += 1;
            block.into_iter().for_each(|(commit, tasks)| filling.push(commit, tasks));
            let size = WINDOW.min(BLOCK << (first_window + windows.len()).min(8));
            if filling.commits.len() >= size || last_block == Some(next_block) {
                let mut window = std::mem::take(&mut filling);
                window.start(first_window + windows.len(), queue, threads);
                windows.push_back(window);
            }
        }
        // The last block can arrive before the end of the walk is known.
        if last_block == Some(next_block) && !filling.commits.is_empty() {
            let mut window = std::mem::take(&mut filling);
            window.start(first_window + windows.len(), queue, threads);
            windows.push_back(window);
        }
        while uncounted == 0 && windows.front().is_some_and(|window| window.open_jobs == 0) {
            let commits = windows.pop_front().expect("there is a first window").finish();
            first_window += 1;
            stats.commits.extend_from_slice(&commits);
            report(Progress::Commits(commits));
        }
        if uncounted == 0 && last_block == Some(next_block) && windows.is_empty() {
            return Ok(());
        }
    }
}

impl Window {
    fn push(&mut self, commit: Commit, mut tasks: Vec<Task>) {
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

    fn start(&mut self, at: usize, queue: &Queue<Job>, threads: usize) {
        let mut parts: Vec<Vec<Task>> = Vec::new();
        parts.resize_with(threads * PARTS, Vec::new);
        for task in self.tasks.drain(..) {
            parts[task.path as usize % (threads * PARTS)].push(task);
        }
        for (part, mut tasks) in parts.into_iter().enumerate() {
            if !tasks.is_empty() {
                tasks.sort_unstable_by_key(|task| (task.path, task.commit));
                self.open_jobs += 1;
                queue.push_to(part % threads, Job::Files(at, tasks));
            }
        }
        for (commit, tasks) in self.moves.drain(..) {
            self.open_jobs += 1;
            queue.push_to(commit as usize % threads, Job::Moves(at, commit, tasks));
        }
    }

    fn finish(mut self) -> Vec<Commit> {
        for (commit, growth) in self.commits.iter_mut().zip(self.growth) {
            // Commits from an earlier time already have it.
            if commit.growth.is_empty() {
                commit.growth = growth.finish();
            }
        }
        self.commits
    }
}

/// Every thread gets its files in this many parts, so that others can help.
const PARTS: usize = 4;

fn work(
    repo: &Repository,
    packs: &Packs,
    rules: &Rules,
    thread: usize,
    queue: &Queue<Job>,
    answers: &Sender<Result<Answer>>,
) {
    let mut worker = match Worker::new(repo, packs, rules) {
        Ok(worker) => worker,
        Err(error) => return drop(answers.send(Err(error))),
    };
    while let Some(job) = queue.pop(thread) {
        let answer = match job {
            Job::Count(files) => worker.count(files).map(Answer::Counted),
            Job::Trees(at, block) => {
                let found: Result<_> =
                    block.into_iter().map(|raw| worker.find_changes(raw)).collect();
                found.map(|block| Answer::Trees(at, block))
            }
            Job::Files(at, tasks) => worker.compare(&tasks).map(|lines| Answer::Files(at, lines)),
            Job::Moves(at, commit, tasks) => {
                worker.compare_moved(commit, &tasks).map(|lines| Answer::Files(at, vec![lines]))
            }
        };
        if answers.send(answer).is_err() {
            return;
        }
    }
}

pub struct Blocks<'a> {
    queue: &'a Queue<Job>,
    block: Vec<Raw>,
    count: usize,
}

impl<'a> Blocks<'a> {
    pub fn new(queue: &'a Queue<Job>) -> Self {
        Self { queue, block: Vec::new(), count: 0 }
    }

    pub fn push(&mut self, raw: Raw) {
        self.block.push(raw);
        if self.block.len() == BLOCK {
            self.send();
        }
    }

    fn send(&mut self) {
        self.queue.push(Job::Trees(self.count, std::mem::take(&mut self.block)));
        self.count += 1;
    }

    pub fn finish(mut self) -> usize {
        if !self.block.is_empty() {
            self.send();
        }
        self.count
    }
}

fn send_all(commits: Vec<Raw>, queue: &Queue<Job>) -> usize {
    let mut blocks = Blocks::new(queue);
    commits.into_iter().for_each(|raw| blocks.push(raw));
    blocks.finish()
}

fn send_files(
    repo: &Repository,
    packs: &Packs,
    rules: &Rules,
    tree: ObjectId,
    queue: &Queue<Job>,
) -> Result<()> {
    let mut files = Vec::new();
    Worker::new(repo, packs, rules)?.compare_trees(
        None,
        Some(tree),
        &mut Vec::new(),
        &mut |change| {
            if let Some((id, kind)) = change.new {
                files.push((change.path.to_vec(), kind, id));
            }
        },
    )?;
    let size = files.len().div_ceil(FILE_JOBS).max(1);
    let mut files = files.into_iter();
    for _ in 0..FILE_JOBS {
        queue.push(Job::Count(files.by_ref().take(size).collect()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::data::Data;
    use crate::languages;
    use crate::testing::{Example, lines};

    fn files(data: &Data) -> Vec<(String, &'static str, u32)> {
        let file = |f: &super::File| (f.path.to_string(), languages::name(f.language), f.lines);
        let mut files: Vec<_> = data.files.iter().map(file).collect();
        files.sort();
        files
    }

    fn commits(data: &Data) -> Vec<(u32, u32, &str)> {
        data.work().map(|c| (c.added, c.removed, &*c.subject)).collect()
    }

    /// The size of the two largest languages at every step.
    fn growth(data: &Data) -> Vec<[i64; 2]> {
        data.steps.iter().map(|step| [step.sizes[0], step.sizes[1]]).collect()
    }

    #[test]
    fn changes_add_up_to_the_files() {
        let mut example = Example::new();
        example.write("src/main.rs", &lines(10));
        example.write("README.md", &lines(50));
        example.write("vendor/three.js", &lines(900));
        example.commit("Start");
        example.git(&["switch", "--quiet", "--create", "side"]);
        example.write("tool", &format!("#!/usr/bin/env python3\n{}", lines(3)));
        example.commit("Add a tool");
        example.git(&["switch", "--quiet", "main"]);
        example.write("src/main.rs", &lines(7));
        example.commit("Shorten");
        example.git(&["merge", "--quiet", "--no-ff", "--message", "Merge", "side"]);
        example.git(&["mv", "src/main.rs", "src/ä b.rs"]);
        example.write("src/ä b.rs", &(lines(7) + "one more"));
        example.commit("Move and change");

        let data = example.read(&[]);
        let expected = [("src/ä b.rs", "Rust", 8), ("tool", "Python", 4)];
        assert_eq!(files(&data), expected.map(|f| (f.0.to_owned(), f.1, f.2)));
        // The merge is no work of its own and moving a file adds nothing.
        assert_eq!(
            commits(&data),
            [(1, 0, "Move and change"), (0, 3, "Shorten"), (4, 0, "Add a tool"), (10, 0, "Start")]
        );
        assert_eq!(growth(&data), [[10, 0], [7, 0], [7, 4], [8, 4]]);
    }

    #[test]
    fn attributes_and_patterns_choose_the_files() {
        let mut example = Example::new();
        example.write("main.go", &lines(5));
        example.write("made.go", &lines(100));
        example.write("assets/deep/icons.js", &lines(200));
        example.write("vendor/ours.go", &lines(3));
        example.write("vendor/theirs.min.js", &lines(3));
        example.commit("Start");
        assert_eq!(example.read(&["assets/*"]).total(), 105);

        let marks = "made.go linguist-generated\nvendor/*.go -linguist-vendored\n";
        example.write(".gitattributes", marks);
        example.commit("Mark files");
        // The marks also hold for the past, although it was read already.
        let data = example.read(&["assets/*"]);
        let expected = [("main.go", "Go", 5), ("vendor/ours.go", "Go", 3)];
        assert_eq!(files(&data), expected.map(|f| (f.0.to_owned(), f.1, f.2)));
        assert_eq!(commits(&data), [(0, 0, "Mark files"), (8, 0, "Start")]);
    }

    #[test]
    fn saved_results_continue_like_a_new_start() {
        let mut example = Example::new();
        for round in 1..=300 {
            example.write(&format!("file{}.rs", round % 7), &lines(round));
            example.write("tool.py", &lines(400 - round));
            example.commit(&format!("Round {round}"));
        }
        example.git(&["branch", "old", "HEAD~150"]);
        example.git(&["switch", "--quiet", "--create", "side", "HEAD~100"]);
        example.write("side.rs", &lines(30));
        example.commit("Side");
        example.git(&["switch", "--quiet", "main"]);

        let same = |saved: &Data, new: &Data| {
            assert_eq!(files(saved), files(new));
            assert_eq!(saved.steps.len(), new.steps.len());
            assert_eq!(growth(saved), growth(new));
            let sorted = |data: &Data| {
                let mut ids: Vec<_> = data.work().map(|c| c.id.to_string()).collect();
                ids.sort();
                ids
            };
            assert_eq!(sorted(saved), sorted(new));
        };
        let new = |example: &Example| {
            example.forget();
            example.read(&[])
        };
        // Older, newer, a merge whose first parent is the other branch, and back.
        example.git(&["reset", "--quiet", "--hard", "old"]);
        example.read(&[]);
        example.git(&["reset", "--quiet", "--hard", "side"]);
        let forward = example.read(&[]);
        same(&forward, &new(&example));
        example.git(&["reset", "--quiet", "--hard", "old"]);
        example.read(&[]);
        example.write("other.rs", &lines(11));
        example.commit("Other");
        example.git(&["merge", "--quiet", "--no-ff", "--message", "Merge", "side"]);
        let merged = example.read(&[]);
        same(&merged, &new(&example));
        example.git(&["reset", "--quiet", "--hard", "HEAD^2"]);
        let switched = example.read(&[]);
        same(&switched, &new(&example));
        assert_eq!(switched.steps.len(), 201);
    }

    #[test]
    fn objects_in_packs_and_shallow_clones() {
        let mut example = Example::new();
        for round in 1..=40 {
            example.write("main.rs", &lines(100 + round));
            example.commit(&format!("Round {round}"));
        }
        let loose = example.read(&[]);
        example.forget();
        example.git(&["repack", "--quiet", "-adf", "--depth=50"]);
        let packed = example.read(&[]);
        assert_eq!(growth(&loose), growth(&packed));
        assert_eq!(commits(&loose), commits(&packed));

        let clone = example.shallow_clone(5).read(&[]);
        assert_eq!(growth(&clone), growth(&loose)[35..]);
        assert_eq!(commits(&clone)[4], (136, 0, "Round 36"));
    }
}
