//! Reads what one person wrote in all of their repositories.

use crate::github::{Account, Repository};
use crate::model::{Commit, Result, problem};
use crate::scan::{Objects, open_packs};
use crate::source::cache_folder;
use git_grow_core::compare::{Rules, Task, Worker};
use git_grow_core::history::History;
use git_grow_core::marks::Marks;
use git_grow_core::packs::Reader;
use git_grow_core::window::{self, Window};
use gix::ObjectId;
use rustc_hash::{FxHashMap, FxHashSet};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Above this size in KB only the files that the person changed are downloaded.
const LARGE: u64 = 60_000;
/// Files above this size are hardly ever written by hand.
const LARGEST_FILE: &str = "blob:limit=1m";
/// Most of the time goes into waiting for the server.
const THREADS: usize = 8;

pub struct Work {
    pub commits: Vec<Commit>,
    /// More than half of them are in private repositories.
    pub private: bool,
    /// So many repositories could not be read.
    pub missing: usize,
}

pub fn read(account: &Account, exclude: &[String]) -> Result<Work> {
    let all = &account.repositories;
    let folder = Folder::new()?;
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let results = Mutex::new(Vec::new());
    results.lock().map_err(problem)?.resize_with(all.len(), || None);
    // Names are nowhere in the output, because everybody can read the log of a
    // workflow in a public repository.
    let shown = std::io::stderr().is_terminal();
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(all.len()) {
            scope.spawn(|| {
                while let at = next.fetch_add(1, Ordering::Relaxed)
                    && let Some(repository) = all.get(at)
                {
                    let place = folder.0.join(at.to_string());
                    let commits = download(repository, &place).and_then(|()| {
                        own(&place, &account.addresses, exclude, repository.size > LARGE)
                    });
                    let _ = std::fs::remove_dir_all(&place);
                    results.lock().expect("no thread stopped")[at] = commits.ok();
                    let done = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if shown {
                        eprint!("\rReading repository {done} of {}", all.len());
                        let _ = std::io::stderr().flush();
                    }
                }
            });
        }
    });
    if shown {
        eprint!("\r\x1b[K");
    }
    let results = results.into_inner().map_err(problem)?;
    let missing = results.iter().filter(|commits| commits.is_none()).count();
    if missing > 0 && missing == all.len() {
        return Err("None of the repositories could be read.".into());
    }
    let (mut commits, mut private, mut seen) = (Vec::new(), 0, FxHashSet::default());
    for (repository, found) in all.iter().zip(results) {
        // Forks have the same commits as the original, which came before.
        let new = found.into_iter().flatten().filter(|commit| seen.insert(commit.id));
        let before = commits.len();
        commits.extend(new);
        private += if repository.private { commits.len() - before } else { 0 };
    }
    Ok(Work { private: private * 2 > commits.len(), commits, missing })
}

/// Goes away with everything inside.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Self> {
        let folder = cache_folder().join(format!("garden-{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(problem)?;
        Ok(Self(folder))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(arguments: &[&str], input: &str) -> Result<()> {
    let mut command = Command::new("git");
    // Asks gh for the token when a repository is private.
    command.args(["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"]);
    command.args(arguments).env("GIT_TERMINAL_PROMPT", "0");
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(problem)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let status = child.wait().map_err(problem)?;
    if status.success() { Ok(()) } else { Err("Git stopped with a problem.".into()) }
}

fn download(repository: &Repository, to: &Path) -> Result<()> {
    let filter = if repository.size > LARGE { "blob:none" } else { LARGEST_FILE };
    let filter = format!("--filter={filter}");
    let address = format!("https://github.com/{}.git", repository.name);
    let to = to.to_string_lossy();
    git(&["clone", "--quiet", "--bare", "--single-branch", "--no-tags", &filter, &address, &to], "")
}

/// The commits of the main branch that somebody with these addresses wrote.
/// `partial` tells that the files are not there yet.
fn own(
    folder: &Path,
    addresses: &FxHashSet<u64>,
    exclude: &[String],
    partial: bool,
) -> Result<Vec<Commit>> {
    let repo = gix::open(folder).map_err(problem)?;
    let tip = repo.head_id().map_err(problem)?.detach();
    let objects = Objects(repo);
    let load = |ids: &mut dyn Iterator<Item = ObjectId>| {
        let ids: FxHashSet<_> = ids.collect();
        if !partial || ids.is_empty() {
            return Ok(());
        }
        let ids: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let place = folder.to_string_lossy();
        let quick = "fetch.negotiationAlgorithm=noop";
        let fetch = ["-c", quick, "-C", &place, "fetch", "--quiet", "--no-tags"];
        let rest = ["--no-write-fetch-head", "--filter=blob:none", "--stdin", "origin"];
        git(&[&fetch[..], &rest[..]].concat(), &ids)
    };
    let open = || {
        let mut packs = open_packs(&objects.0)?;
        packs.without_large_files = true;
        Ok::<_, String>(packs)
    };

    let packs = open()?;
    let mut reader = Reader::new(&packs, &objects);
    let tree = History(&mut reader).read(tip)?.tree;
    let known = FxHashMap::default();
    let (mut found, mut branch) = (Vec::new(), None);
    let mine = |found: &mut Vec<_>, raw: git_grow_core::model::Raw| {
        if !raw.commit.merge && addresses.contains(&raw.author) {
            found.push(raw);
        }
    };
    while !History(&mut reader).all(tip, branch.take(), &known, |raw| mine(&mut found, raw))? {
        // Only when clocks were wrong.
        found.clear();
        branch = Some(History(&mut reader).branch(tip)?);
    }
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let marks = Marks::find(&mut reader, tree)?;
    load(&mut marks.iter().map(|(_, id)| *id))?;
    let packs = open()?;
    let mut reader = Reader::new(&packs, &objects);
    let rules =
        Rules { exclude, marks: Marks::read(&mut reader, tree)?, counted: FxHashMap::default() };
    let mut worker = Worker::new(reader, &rules);
    let changes: Vec<_> =
        found.into_iter().map(|raw| worker.find_changes(raw)).collect::<Result<_>>()?;
    let files = |(_, tasks): &(Commit, Vec<Task>)| {
        let sides = tasks.iter().flat_map(|task| [task.old, task.new]);
        sides.flatten().map(|(id, _)| id).collect::<Vec<_>>()
    };
    load(&mut changes.iter().flat_map(files))?;
    drop(worker);

    let packs = open()?;
    // A file that gets too large would otherwise look as if somebody emptied it.
    let here = |id: ObjectId| packs.has(&id) || objects.0.has_object(id);
    let mut worker = Worker::new(Reader::new(&packs, &objects), &rules);
    let (mut commits, mut changes) = (Vec::with_capacity(changes.len()), changes.into_iter());
    for at in 0.. {
        let mut window = Window::default();
        for (commit, mut tasks) in changes.by_ref().take(window::size(at)) {
            tasks.retain(|task| [task.old, task.new].into_iter().flatten().all(|(id, _)| here(id)));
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
        commits.extend(window.finish());
    }
    Ok(commits)
}
