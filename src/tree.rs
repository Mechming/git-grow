//! The entries of a folder in Git.

use gix::{Repository, oid};
use std::cmp::Ordering;

/// The entries of a folder, straight from the bytes of the object.
pub struct Entries<'a> {
    rest: &'a [u8],
    id_length: usize,
}

pub struct Entry<'a> {
    pub mode: &'a [u8],
    pub name: &'a [u8],
    pub id: &'a oid,
}

impl<'a> Entries<'a> {
    pub fn new(data: &'a [u8], repo: &Repository) -> Self {
        Self { rest: data, id_length: repo.object_hash().len_in_bytes() }
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = Entry<'a>;

    fn next(&mut self) -> Option<Entry<'a>> {
        let space = memchr::memchr(b' ', self.rest)?;
        let end = space + memchr::memchr(0, &self.rest[space..])?;
        let id = self.rest.get(end + 1..end + 1 + self.id_length)?;
        let entry = Entry {
            mode: &self.rest[..space],
            name: &self.rest[space + 1..end],
            id: oid::from_bytes_unchecked(id),
        };
        self.rest = &self.rest[end + 1 + self.id_length..];
        Some(entry)
    }
}

impl Entry<'_> {
    pub fn is_folder(&self) -> bool {
        self.mode == b"40000" || self.mode == b"040000"
    }

    /// Neither a folder nor a link nor a submodule.
    pub fn is_file(&self) -> bool {
        self.mode.starts_with(b"100")
    }

    /// Git sorts folders as if their name ended with a slash.
    pub fn order(&self, other: &Self) -> Ordering {
        let length = self.name.len().min(other.name.len());
        let end = |entry: &Self| {
            let slash = entry.is_folder().then_some(b'/');
            entry.name.get(length).copied().or(slash)
        };
        self.name[..length]
            .cmp(&other.name[..length])
            .then_with(|| end(self).cmp(&end(other)).then(self.name.len().cmp(&other.name.len())))
    }
}
