//! Reads the history of a repository on all cores.
//!
//! 1. One thread walks along the commits, newest first.
//! 2. Any thread finds out which files each commit changed.
//! 3. The versions of a file are compared by one thread, from new to old. Git
//!    stores old versions as small changes to newer ones, so every version is
//!    unpacked only once and in a single step.

use crate::queue::Queue;
use crossbeam_channel::{Receiver, Sender, unbounded};
use git_grow_core::compare::{Lines, Rules, Task, Uncounted, Worker};
use git_grow_core::history::{Branch, History};
use git_grow_core::languages;
use git_grow_core::marks::Marks;
use git_grow_core::model::{Commit, File, Id, Progress, Raw, Result, Stats, problem};
use git_grow_core::packs::{Bytes, Loose, Packs, Reader};
use git_grow_core::window::{self, Window};
use gix::{ObjectId, Repository, ThreadSafeRepository, oid};
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::hash::BuildHasher;
use std::path::Path;

/// Lets the library of Git find what is not in a pack file.
pub struct Objects(pub Repository);

impl Loose for Objects {
    fn read(&self, id: &oid) -> Result<Option<Vec<u8>>> {
        use gix::objs::Find;
        let mut buffer = Vec::new();
        let found = self.0.objects.try_find(id, &mut buffer).map_err(problem)?;
        Ok(found.map(|object| object.data.to_vec()))
    }
}

pub fn open_packs(repo: &Repository) -> Result<Packs> {
    let mut packs = Packs::new(repo.object_hash());
    let ends = repo.shallow_commits().map_err(problem)?;
    packs.ends = ends.iter().flat_map(|commits| commits.iter().copied()).collect();
    let folder = repo.common_dir().join("objects/pack");
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<_> = files
        .map(|file| (file.metadata().map_or(0, |data| data.len()), file.path()))
        .filter(|(_, path)| path.extension().is_some_and(|ending| ending == "idx"))
        .collect();
    // Most objects are in the largest pack.
    paths.sort_unstable_by(|a, b| b.cmp(a));
    for (_, path) in paths {
        let map = |path: &Path| {
            let file = std::fs::File::open(path).ok()?;
            // SAFETY: Git never changes these files, it only replaces them.
            Some(Bytes::Mapped(unsafe { memmap2::Mmap::map(&file) }.ok()?))
        };
        // Git finds the objects of files that cannot be opened here.
        if let (Some(index), Some(pack)) = (map(&path), map(&path.with_extension("pack"))) {
            let _ = packs.add(index, pack);
        }
    }
    Ok(packs)
}

enum Job {
    /// Count the lines of files.
    Count(Vec<Uncounted>),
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
    /// The walk has to start again.
    DeadEnd,
    Trees(usize, Vec<(Commit, Vec<Task>)>),
    Files(usize, Vec<Lines>),
}

const BLOCK: usize = 128;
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
    let objects = Objects(shared.to_thread_local());
    let packs = open_packs(&objects.0)?;
    let mut reader = Reader::new(&packs, &objects);
    let tree = History(&mut reader).read(tip)?.tree;
    let marks = Marks::read(&mut reader, tree)?;
    let choice = (languages::fingerprint(), exclude, marks.describe());
    let fingerprint = foldhash::quality::FixedState::default().hash_one(choice);

    let old = if old.rules == fingerprint { old } else { Stats::default() };
    if old.tip == Some(Id::from(&*tip)) {
        report(Progress::Files(old.files.clone()));
        report(Progress::Commits(old.commits.clone()));
        return Ok(old);
    }
    let rules = Rules {
        exclude,
        marks,
        counted: old.files.iter().map(|file| (file.id, (file.language, file.lines))).collect(),
    };

    // Usually only a few commits are new and the rest can stay as it is.
    let (mut new, mut rest, mut known) = (None, Vec::new(), FxHashMap::default());
    if old.tip.is_some() {
        let ids = old.commits.iter().enumerate().map(|(at, commit)| (commit.id, at)).collect();
        if let Some((commits, entry)) = History(&mut reader).since(tip, &ids, old.tip)? {
            new = Some(commits);
            rest = old.commits;
            // The branch may leave out its former last steps after a merge.
            rest[..entry].iter_mut().for_each(|commit| commit.step = false);
        } else {
            known = old.commits.into_iter().map(|commit| (commit.id, commit)).collect();
        }
    }

    let mut stats = Stats::default();
    let mut branch = None;
    while !read(
        shared,
        &packs,
        tip,
        tree,
        &rules,
        (new.take(), &known),
        branch.take(),
        &mut stats,
        report,
    )? {
        // Only when clocks were wrong, so the usual case does not have to wait.
        branch = Some(History(&mut reader).branch(tip)?);
    }
    stats.tip = Some(Id::from(&*tip));
    stats.rules = fingerprint;
    if !rest.is_empty() {
        stats.commits.extend_from_slice(&rest);
        report(Progress::Commits(rest));
    }
    Ok(stats)
}

/// Reads the new commits, or all of them. Returns false when wrong clocks led to
/// a dead end.
#[expect(clippy::too_many_arguments)]
fn read(
    shared: &ThreadSafeRepository,
    packs: &Packs,
    tip: ObjectId,
    tree: ObjectId,
    rules: &Rules,
    (new, known): (Option<Vec<Raw>>, &FxHashMap<Id, Commit>),
    branch: Option<Branch>,
    stats: &mut Stats,
    report: &mut dyn FnMut(Progress),
) -> Result<bool> {
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let queue = Queue::new(threads);
    let (answers, results) = unbounded();
    *stats = Stats::default();
    std::thread::scope(|scope| {
        let queue = &queue;
        for thread in 1..threads {
            let answers = answers.clone();
            scope.spawn(move || {
                let objects = Objects(shared.to_thread_local());
                work(Worker::new(Reader::new(packs, &objects), rules), thread, queue, &answers);
            });
        }
        scope.spawn(move || {
            let objects = Objects(shared.to_thread_local());
            let mut worker = Worker::new(Reader::new(packs, &objects), rules);
            let mut blocks = Blocks { queue, block: Vec::new(), count: 0 };
            let walked = worker.list(tree).and_then(|files| {
                send_files(files, queue);
                match new {
                    Some(new) => new.into_iter().for_each(|raw| blocks.push(raw)),
                    None => {
                        let mut reader = Reader::new(packs, &objects);
                        let visit = |raw| blocks.push(raw);
                        if !History(&mut reader).all(tip, branch, known, visit)? {
                            return Ok(Answer::DeadEnd);
                        }
                    }
                }
                Ok(Answer::Blocks(blocks.finish()))
            });
            // Nobody listens any more when another thread found a problem.
            let _ = answers.send(walked);
            work(worker, 0, queue, &answers);
        });
        let result = gather(&results, queue, threads, stats, report);
        queue.close();
        result
    })
}

/// Puts the answers together, which arrive in any order.
fn gather(
    results: &Receiver<Result<Answer>>,
    queue: &Queue<Job>,
    threads: usize,
    stats: &mut Stats,
    report: &mut dyn FnMut(Progress),
) -> Result<bool> {
    let (mut files, mut uncounted) = (Vec::new(), FILE_JOBS);
    let mut blocks = FxHashMap::default();
    let (mut next_block, mut last_block) = (0, None);
    // Windows with the number of their open jobs.
    let mut windows: VecDeque<(Window, usize)> = VecDeque::new();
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
            Answer::DeadEnd => return Ok(false),
            Answer::Trees(at, block) => {
                blocks.insert(at, block);
            }
            Answer::Files(at, lines) => {
                let (window, open) = &mut windows[at - first_window];
                *open -= 1;
                lines.into_iter().for_each(|lines| window.add(lines));
            }
        }
        while let Some(block) = blocks.remove(&next_block) {
            next_block += 1;
            block.into_iter().for_each(|(commit, tasks)| filling.push(commit, tasks));
            let at = first_window + windows.len();
            if filling.len() >= window::size(at) {
                windows.push_back(start(std::mem::take(&mut filling), at, queue, threads));
            }
        }
        if last_block == Some(next_block) && !filling.is_empty() {
            let at = first_window + windows.len();
            windows.push_back(start(std::mem::take(&mut filling), at, queue, threads));
        }
        while uncounted == 0 && windows.front().is_some_and(|(_, open)| *open == 0) {
            let commits = windows.pop_front().expect("there is a first window").0.finish();
            first_window += 1;
            stats.commits.extend_from_slice(&commits);
            report(Progress::Commits(commits));
        }
        if uncounted == 0 && last_block == Some(next_block) && windows.is_empty() {
            return Ok(true);
        }
    }
}

/// Every thread gets its files in this many parts, so that others can help.
const PARTS: usize = 4;

fn start(mut window: Window, at: usize, queue: &Queue<Job>, threads: usize) -> (Window, usize) {
    let mut open = 0;
    for (part, tasks) in window.take_tasks(threads * PARTS).into_iter().enumerate() {
        if !tasks.is_empty() {
            queue.push_to(part % threads, Job::Files(at, tasks));
            open += 1;
        }
    }
    for (commit, tasks) in window.take_moves() {
        queue.push_to(commit as usize % threads, Job::Moves(at, commit, tasks));
        open += 1;
    }
    (window, open)
}

fn work(mut worker: Worker, thread: usize, queue: &Queue<Job>, answers: &Sender<Result<Answer>>) {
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

/// Neighbouring commits, which one thread looks at together.
struct Blocks<'a> {
    queue: &'a Queue<Job>,
    block: Vec<Raw>,
    count: usize,
}

impl Blocks<'_> {
    fn push(&mut self, raw: Raw) {
        self.block.push(raw);
        if self.block.len() == BLOCK {
            self.send();
        }
    }

    fn send(&mut self) {
        self.queue.push(Job::Trees(self.count, std::mem::take(&mut self.block)));
        self.count += 1;
    }

    fn finish(&mut self) -> usize {
        if !self.block.is_empty() {
            self.send();
        }
        self.count
    }
}

fn send_files(files: Vec<Uncounted>, queue: &Queue<Job>) {
    let size = files.len().div_ceil(FILE_JOBS).max(1);
    let mut files = files.into_iter();
    for _ in 0..FILE_JOBS {
        queue.push(Job::Count(files.by_ref().take(size).collect()));
    }
}

#[cfg(test)]
mod tests {
    use crate::data::Data;
    use crate::testing::{Example, lines};
    use git_grow_core::languages;

    fn files(data: &Data) -> Vec<(String, &'static str, u32)> {
        let file = |f: &git_grow_core::model::File| {
            (f.path.to_string(), languages::name(f.language), f.lines)
        };
        let mut files: Vec<_> = data.files.iter().map(file).collect();
        files.sort();
        files
    }

    fn commits(data: &Data) -> Vec<(u32, u32, &str)> {
        data.work().map(|c| (c.added, c.removed, &*c.subject)).collect()
    }

    /// The size of the two largest languages at every step.
    fn growth(data: &Data) -> Vec<[i64; 2]> {
        assert!(data.exact);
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

    /// The clock of one computer was behind, so its commit looks older than the
    /// one before it, which another branch reaches first.
    #[test]
    fn wrong_clocks_do_not_hide_steps() {
        let mut example = Example::new();
        for (hour, count) in [(1, 10), (50, 20)] {
            example.write("a.rs", &lines(count));
            example.commit_at(hour, "On time");
        }
        example.git(&["switch", "--quiet", "--create", "side"]);
        example.write("b.rs", &lines(5));
        example.commit_at(60, "Side");
        example.git(&["switch", "--quiet", "main"]);
        example.write("a.rs", &lines(30));
        example.commit_at(2, "Clock behind");
        example.at(70);
        example.git(&["merge", "--quiet", "--no-ff", "--message", "Merge", "side"]);
        let check = |data: &Data| {
            assert!(data.exact);
            assert_eq!(growth(data), [[10, 0], [20, 0], [30, 0], [35, 0]]);
            assert_eq!(data.work().count(), 4);
        };
        check(&example.read(&[]));
        // Also when it continues from an earlier state.
        example.write("a.rs", &lines(31));
        example.commit_at(3, "Behind again");
        let data = example.read(&[]);
        assert!(data.exact);
        assert_eq!(data.steps.len(), 5);
        example.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
        check(&example.read(&[]));
    }

    #[test]
    fn a_new_language_does_not_change_all_lines() {
        let mut example = Example::new();
        let header = |more: &str| format!("{}{more}", lines(20));
        example.write("a.h", &header("int b;\n"));
        example.commit("Start");
        example.write("a.h", &header("std::string b;\n"));
        example.commit("Use a class");
        let data = example.read(&[]);
        assert_eq!(files(&data), [("a.h".to_owned(), "C++", 21)]);
        assert_eq!(commits(&data), [(1, 1, "Use a class"), (21, 0, "Start")]);
        // C first and then C++.
        assert_eq!(growth(&data), [[21, 0], [0, 21]]);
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
