//! Small repositories for tests.

use crate::data::Data;
use crate::source::Source;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Example {
    folder: PathBuf,
    /// Every commit is an hour after the previous one.
    hours: i64,
}

pub fn lines(count: usize) -> String {
    (0..count).map(|line| format!("line {line}\n")).collect()
}

impl Example {
    pub fn new() -> Self {
        let example = Self::empty();
        example.git(&["init", "--quiet", "--initial-branch=main"]);
        example
    }

    fn empty() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("git-grow-test-{}-{count}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(folder.join("example")).unwrap();
        Self { folder, hours: 0 }
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join("example")
    }

    pub fn git(&self, arguments: &[&str]) {
        let date = format!("{} +0000", 1_767_268_800 + self.hours * 3600);
        let mut command = Command::new("git");
        for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("GIT_")) {
            command.env_remove(name);
        }
        for role in ["AUTHOR", "COMMITTER"] {
            command.env(format!("GIT_{role}_NAME"), "Test");
            command.env(format!("GIT_{role}_EMAIL"), "test@example.com");
            command.env(format!("GIT_{role}_DATE"), &date);
        }
        command.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
        let status = command.current_dir(self.path()).args(arguments).status().unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Sets the clock to this many hours after the start.
    pub fn at(&mut self, hour: i64) {
        self.hours = hour;
    }

    pub fn commit_at(&mut self, hour: i64, subject: &str) {
        self.at(hour - 1);
        self.commit(subject);
    }

    pub fn commit(&mut self, subject: &str) {
        self.hours += 1;
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message", subject]);
    }

    pub fn source(&self, exclude: &[&str]) -> Source {
        self.source_at(&self.path(), exclude)
    }

    pub fn source_at(&self, path: &Path, exclude: &[&str]) -> Source {
        let exclude = exclude.iter().map(|&pattern| pattern.to_owned()).collect();
        Source::open(path, None, exclude).unwrap().saved_in(&self.folder.join("cache"))
    }

    pub fn read(&self, exclude: &[&str]) -> Data {
        crate::read(&self.source(exclude), false).unwrap()
    }

    /// Removes the saved results.
    pub fn forget(&self) {
        let _ = std::fs::remove_dir_all(self.folder.join("cache"));
    }

    pub fn shallow_clone(&self, depth: u32) -> Self {
        let clone = Self::empty();
        let from = format!("file://{}", self.path().display());
        clone.git(&["clone", "--quiet", "--depth", &depth.to_string(), &from, "."]);
        clone
    }
}

impl Drop for Example {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
