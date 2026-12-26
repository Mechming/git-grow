//! The repository on disk: which branch to read, what is already known from
//! earlier runs and what the server has.

use crate::model::{Progress, Result, Stats, problem};
use crate::scan::scan;
use gix::{ObjectId, ThreadSafeRepository};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Source {
    repo: ThreadSafeRepository,
    exclude: Vec<String>,
    /// What to look up: a branch, a commit or `HEAD`.
    revision: String,
    /// The branch of `origin` that is read, without `origin/`.
    remote_branch: Option<String>,
    saved: PathBuf,
    pub name: String,
    /// The branch for people.
    pub branch: String,
    /// The start of links to commits.
    pub web: Option<String>,
    pub shallow: bool,
}

/// What happens while the history is read.
pub enum News {
    /// A new version of the history starts.
    Start,
    Progress(Progress),
    /// The history is complete.
    Done(Duration),
    Fetching,
    /// Asking the server failed or is over.
    Fetched(Result<()>),
    Failed(String),
}

impl Source {
    pub fn open(folder: &Path, branch: Option<&str>, exclude: Vec<String>) -> Result<Self> {
        let repo = gix::discover(folder)
            .map_err(|_| format!("There is no Git repository in {}.", folder.display()))?;
        let remote = repo.config_snapshot().string("remote.origin.url");
        let remote = remote.map(|url| url.to_string()).unwrap_or_default();
        let has = |name: &str| {
            let full = format!("refs/remotes/origin/{name}");
            matches!(repo.try_find_reference(&full), Ok(Some(_)))
        };
        let remote_branch = match branch {
            Some(branch) => {
                branch.strip_prefix("origin/").filter(|name| has(name)).map(String::from)
            }
            None => default_branch(&repo).or_else(|| {
                ["main", "master"].into_iter().find(|name| has(name)).map(String::from)
            }),
        };
        let revision = match (branch, &remote_branch) {
            (_, Some(name)) => format!("refs/remotes/origin/{name}"),
            (Some(branch), None) => branch.to_owned(),
            (None, None) => "HEAD".into(),
        };
        let current = || Some(repo.head_name().ok()??.shorten().to_string());
        let shown = match (branch, &remote_branch) {
            (_, Some(name)) => format!("origin/{name}"),
            (Some(branch), None) => branch.to_owned(),
            (None, None) => current().unwrap_or_else(|| "HEAD".into()),
        };

        let common = repo.common_dir();
        let common = common.canonicalize().unwrap_or_else(|_| common.to_owned());
        let folder_name = |path: &Path| Some(path.file_name()?.to_string_lossy().into_owned());
        let name = match remote.trim_end_matches('/').rsplit(['/', ':']).next() {
            Some(name) if !name.is_empty() => name.to_owned(),
            _ if repo.is_bare() => folder_name(&common).unwrap_or_default(),
            _ => common.parent().and_then(folder_name).unwrap_or_default(),
        };
        let name = name.trim_end_matches(".git").to_owned();
        let choice = (common, &revision, &exclude);
        let key = foldhash::quality::FixedState::default().hash_one(choice);
        Ok(Self {
            saved: cache_folder().join(format!("{name}-{:016x}", key)),
            shallow: repo.is_shallow().unwrap_or(false),
            web: web_address(&remote),
            repo: repo.into_sync(),
            exclude,
            revision,
            remote_branch,
            name,
            branch: shown,
        })
    }

    /// Tests must not touch the files of the user.
    #[cfg(test)]
    pub fn saved_in(mut self, folder: &Path) -> Self {
        self.saved = folder.join("saved");
        self
    }

    /// With the owner, if the repository has a known website.
    pub fn full_name(&self) -> &str {
        let path = self.web.as_deref().and_then(|web| web.splitn(4, '/').nth(3));
        path.map_or(&self.name, |path| path.trim_end_matches("/commit/").trim_end_matches("/-"))
    }

    pub fn tip(&self) -> Result<ObjectId> {
        let repo = self.repo.to_thread_local();
        let unknown = |_| match self.revision.as_str() {
            "HEAD" => "This repository has no commits yet.".to_owned(),
            other => format!("There is no branch or commit {other}."),
        };
        let id = repo.rev_parse_single(self.revision.as_str()).map_err(unknown)?;
        let object = id.object().map_err(problem)?;
        Ok(object.peel_to_commit().map_err(problem)?.id)
    }

    /// Reads the history, first as it is here and then as it is on the server.
    pub fn read(&self, fetch: bool, tell: &(impl Fn(News) + Sync)) {
        if let Err(message) = self.try_read(fetch, tell) {
            tell(News::Failed(message));
        }
    }

    fn try_read(&self, fetch: bool, tell: &(impl Fn(News) + Sync)) -> Result<()> {
        let fetch = self.remote_branch.as_deref().filter(|_| fetch);
        let start = Instant::now();
        std::thread::scope(|scope| {
            // Both take their time, so the server is asked while reading.
            let fetched = fetch.map(|branch| {
                tell(News::Fetching);
                scope.spawn(|| self.fetch(branch))
            });
            let mut tip = self.tip()?;
            let mut stats = self.update(start, tip, self.load(), tell)?;
            if let Some(fetched) = fetched {
                let result = fetched.join().map_err(|_| "The fetch stopped too early.")?;
                let new = self.tip()?;
                if new != tip {
                    tip = new;
                    stats = self.update(Instant::now(), tip, stats, tell)?;
                }
                tell(News::Fetched(result));
            }
            drop(stats);
            Ok(())
        })
    }

    fn update(
        &self,
        start: Instant,
        tip: ObjectId,
        known: Stats,
        tell: &impl Fn(News),
    ) -> Result<Stats> {
        let before = known.version();
        tell(News::Start);
        let mut report = |progress| tell(News::Progress(progress));
        let stats = scan(&self.repo, tip, &self.exclude, known, &mut report)?;
        tell(News::Done(start.elapsed()));
        if stats.version() != before {
            // Without the file the next start only takes longer.
            let _ = self.save(&stats);
        }
        Ok(stats)
    }

    fn load(&self) -> Stats {
        let read = || postcard::from_bytes(&std::fs::read(&self.saved).ok()?).ok();
        read().unwrap_or_default()
    }

    fn save(&self, stats: &Stats) -> std::io::Result<()> {
        let bytes = postcard::to_stdvec(stats).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(self.saved.parent().unwrap_or(Path::new(".")))?;
        // Another run may read the file at this moment.
        let temporary = self.saved.with_extension(std::process::id().to_string());
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, &self.saved)
    }

    /// Lets Git do it, which knows how to sign in.
    fn fetch(&self, branch: &str) -> Result<()> {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.repo.to_thread_local().git_dir());
        command.args(["fetch", "--quiet", "origin", branch]);
        // Nobody can answer questions now.
        command.env("GIT_TERMINAL_PROMPT", "0");
        if std::env::var_os("GIT_SSH_COMMAND").is_none() {
            command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
        }
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let failed = || format!("Could not fetch {}, showing the local state", self.branch);
        let mut child = command.spawn().map_err(|_| failed())?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(None) if start.elapsed() < Duration::from_secs(30) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(failed());
                }
            }
        }
    }
}

fn default_branch(repo: &gix::Repository) -> Option<String> {
    let head = repo.try_find_reference("refs/remotes/origin/HEAD").ok()??;
    let target = head.target().try_name()?.as_bstr().to_string();
    let name = target.strip_prefix("refs/remotes/origin/")?;
    repo.try_find_reference(target.as_str()).ok()??;
    Some(name.to_owned())
}

pub fn cache_folder() -> PathBuf {
    let folder = |name| std::env::var_os(name).filter(|path| !path.is_empty()).map(PathBuf::from);
    folder("XDG_CACHE_HOME")
        .or_else(|| folder("LOCALAPPDATA"))
        .or_else(|| folder("HOME").map(|home| home.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("git-grow")
}

/// The start of links to commits for remotes with a known website. Leaves out
/// names and passwords in the address.
fn web_address(remote: &str) -> Option<String> {
    let address = remote.split_once("://").map_or(remote, |(_, rest)| rest);
    let end = address.find('/').unwrap_or(address.len());
    let address = address[..end].rfind('@').map_or(address, |at| &address[at + 1..]);
    let (host, path) = address.split_at(address.find([':', '/'])?);
    let middle = match host {
        "github.com" | "codeberg.org" => "/commit/",
        "gitlab.com" => "/-/commit/",
        _ => return None,
    };
    let mut path = path[1..].trim_matches('/');
    // A port, as in ssh://git@host:22/path.
    if let Some((port, rest)) = path.split_once('/')
        && remote.contains("://")
        && address[host.len()..].starts_with(':')
        && port.bytes().all(|byte| byte.is_ascii_digit())
    {
        path = rest;
    }
    let path = path.trim_end_matches(".git");
    (!path.is_empty()).then(|| format!("https://{host}/{path}{middle}"))
}

/// Opens a file or an address in the browser if there is a screen.
pub fn open_in_browser(target: &str) -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if set("DISPLAY") || set("WAYLAND_DISPLAY") {
        Command::new("xdg-open")
    } else {
        return false;
    };
    command.arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Example, lines};

    #[test]
    fn finds_the_repository_and_its_branch() {
        let mut example = Example::new();
        let open = |path: &Path, branch| Source::open(path, branch, Vec::new());
        assert_eq!(example.source(&[]).tip().unwrap_err(), "This repository has no commits yet.");
        example.write("deep/main.rs", &lines(3));
        example.commit("Start");
        let source = open(&example.path().join("deep"), None).unwrap();
        assert_eq!((&*source.name, &*source.branch), ("example", "main"));
        assert_eq!(example.read(&[]).total(), 3);
        let unknown = open(&example.path(), Some("nope")).unwrap().tip().unwrap_err();
        assert_eq!(unknown, "There is no branch or commit nope.");
        assert!(open(Path::new("/"), None).is_err());

        // A clone shows the main branch of the server, whatever is checked out.
        let clone = example.shallow_clone(1);
        clone.git(&["switch", "--quiet", "--create", "work"]);
        assert_eq!(clone.source(&[]).branch, "origin/main");
        let news = std::sync::Mutex::new(Vec::new());
        example.write("deep/more.rs", &lines(4));
        example.commit("More");
        clone.source(&[]).read(true, &|item| {
            if let News::Fetched(result) = item {
                news.lock().unwrap().push(result);
            }
        });
        assert_eq!(*news.lock().unwrap(), [Ok(())]);
        assert_eq!(clone.read(&[]).total(), 7);
    }

    #[test]
    fn links_never_contain_a_password() {
        for (remote, link) in [
            ("https://me:secret@github.com/me/thing.git", "https://github.com/me/thing/commit/"),
            ("git@github.com:me/thing.git", "https://github.com/me/thing/commit/"),
            ("ssh://git@codeberg.org:22/me/thing", "https://codeberg.org/me/thing/commit/"),
            ("https://gitlab.com/a/b/c.git", "https://gitlab.com/a/b/c/-/commit/"),
        ] {
            assert_eq!(web_address(remote).as_deref(), Some(link), "{remote}");
        }
        for remote in ["https://example.com/me/thing", "/srv/github.com/thing", "github.com", ""] {
            assert_eq!(web_address(remote), None, "{remote}");
        }
    }
}
