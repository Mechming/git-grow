//! What is known about files and commits.

use crate::languages::Language;
use gix_hash::{ObjectId, oid};
use serde::{Deserialize, Serialize};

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
    pub tip: Option<Id>,
    /// Changes with the rules that choose the files.
    pub rules: u64,
}

impl Stats {
    /// Changes when there is something new to save.
    pub fn version(&self) -> impl PartialEq + use<> {
        (self.tip, self.rules)
    }
}

/// What the scan reports while it runs.
pub enum Progress {
    /// All files of the newest commit. Always comes first. When it comes again,
    /// the scan starts from the beginning.
    Files(Vec<File>),
    /// The next commits, from new to old.
    Commits(Vec<Commit>),
}

pub struct Raw {
    pub tree: ObjectId,
    /// The tree of the first parent.
    pub before: Option<ObjectId>,
    pub commit: Commit,
    /// Who wrote it, see `history::person`.
    pub author: u64,
    /// Already compared at an earlier time.
    pub done: bool,
}
