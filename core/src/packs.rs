//! Reads objects straight from the pack files of a repository.
//!
//! Git stores most versions as changes to another one. A reader keeps every
//! version that it unpacks, so that the next one is only a single step away.

use crate::model::{Result, problem};
use gix_hash::{Kind, ObjectId, oid};
use gix_pack::data::Entry;
use gix_pack::data::entry::Header;
use gix_pack::{data, index};
use rustc_hash::{FxHashMap, FxHashSet};
use sirocco::{Format, inflate::Decoder};
use std::hash::Hash;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::Rc;

pub type Object = Rc<Vec<u8>>;

/// The content of a file, from the disk or in memory.
pub enum Bytes {
    Mapped(gix_pack::MMap),
    Memory(Vec<u8>),
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Mapped(bytes) => bytes,
            Self::Memory(bytes) => bytes,
        }
    }
}

enum Index {
    File(Box<index::File<Bytes>>),
    Memory(FxHashMap<ObjectId, u64>),
}

/// The pack files of a repository, shared by all threads.
pub struct Packs {
    hash: Kind,
    packs: Vec<(Index, data::File<Bytes>)>,
    /// Commits where a clone with a limited depth ends.
    pub ends: FxHashSet<ObjectId>,
    /// Large files were left out on purpose. They count as empty.
    pub without_large_files: bool,
}

impl Packs {
    pub fn new(hash: Kind) -> Self {
        Self { hash, packs: Vec::new(), ends: FxHashSet::default(), without_large_files: false }
    }

    /// Most objects should be in the first one.
    pub fn add(&mut self, index: Bytes, pack: Bytes) -> Result<()> {
        let index = index::File::from_data(index, PathBuf::new(), self.hash).map_err(problem)?;
        self.push(Index::File(Box::new(index)), pack)
    }

    pub fn add_indexed(&mut self, index: FxHashMap<ObjectId, u64>, pack: Bytes) -> Result<()> {
        self.push(Index::Memory(index), pack)
    }

    fn push(&mut self, index: Index, pack: Bytes) -> Result<()> {
        let pack = data::File::from_data(pack, PathBuf::new(), self.hash).map_err(problem)?;
        self.packs.push((index, pack));
        Ok(())
    }

    pub fn has(&self, id: &oid) -> bool {
        self.find(id).is_some()
    }

    fn find(&self, id: &oid) -> Option<Place> {
        let mut packs = self.packs.iter().enumerate();
        packs.find_map(|(pack, (index, _))| {
            let offset = match index {
                Index::File(index) => index.pack_offset_at_index(index.lookup(id)?),
                Index::Memory(index) => *index.get(id)?,
            };
            Some((pack as u32, offset))
        })
    }
}

/// Finds objects that are not in one of the pack files.
pub trait Loose {
    fn read(&self, id: &oid) -> Result<Option<Vec<u8>>>;
}

/// Pack file and position in it.
type Place = (u32, u64);

/// Reads objects for one thread.
pub struct Reader<'r> {
    packs: &'r Packs,
    others: &'r dyn Loose,
    packed: Cache<Place>,
    /// Objects that are not in one of the pack files.
    loose: Cache<ObjectId>,
    decoder: Decoder,
    delta: Vec<u8>,
    steps: Vec<(Place, usize, usize)>,
}

const MEMORY: usize = 64 << 20;

impl<'r> Reader<'r> {
    pub fn new(packs: &'r Packs, others: &'r dyn Loose) -> Self {
        Self {
            packs,
            others,
            packed: Cache::new(MEMORY),
            loose: Cache::new(MEMORY / 8),
            decoder: Decoder::new(Format::Zlib),
            delta: Vec::new(),
            steps: Vec::new(),
        }
    }

    pub fn hash(&self) -> Kind {
        self.packs.hash
    }

    /// Whether a clone with a limited depth ends at this commit.
    pub fn is_end(&self, commit: &oid) -> bool {
        self.packs.ends.contains(commit)
    }

    pub fn read(&mut self, id: &oid) -> Result<Object> {
        self.find(id)?.ok_or_else(|| {
            format!("Object {id} is missing. Partial clones do not have the whole history.")
        })
    }

    /// The content of a file.
    pub fn read_text(&mut self, id: &oid) -> Result<Object> {
        match self.find(id)? {
            None if self.packs.without_large_files => Ok(Object::default()),
            None => self.read(id),
            Some(text) => Ok(text),
        }
    }

    fn find(&mut self, id: &oid) -> Result<Option<Object>> {
        if let Some(place) = self.packs.find(id) {
            return self.unpack(place).map(Some);
        }
        let id = id.to_owned();
        if let Some(object) = self.loose.get(&id) {
            return Ok(Some(object));
        }
        let object = self.others.read(&id)?.map(Rc::new);
        if let Some(object) = &object {
            self.loose.put(id, object);
        }
        Ok(object)
    }

    fn unpack(&mut self, place: Place) -> Result<Object> {
        // Go down to a version that is complete or already unpacked.
        self.steps.clear();
        let mut here = place;
        let mut object = loop {
            if let Some(object) = self.packed.get(&here) {
                break object;
            }
            let entry = self.entry(here)?;
            let (start, size) = (entry.data_offset as usize, entry.decompressed_size as usize);
            let base = match entry.header {
                Header::OfsDelta { base_distance } => {
                    (here.0, here.1.checked_sub(base_distance).ok_or_else(broken)?)
                }
                Header::RefDelta { base_id } => match self.packs.find(&base_id) {
                    Some(base) => base,
                    None => {
                        self.steps.push((here, start, size));
                        // Reading an object outside of the packs keeps the steps.
                        let base = self.others.read(&base_id)?;
                        break Rc::new(base.ok_or_else(broken)?);
                    }
                },
                _ => {
                    let mut text = vec![0; size];
                    self.inflate(here.0, start, &mut text)?;
                    let object = Rc::new(text);
                    self.packed.put(here, &object);
                    break object;
                }
            };
            self.steps.push((here, start, size));
            if base == here || self.steps.len() > 10_000 {
                return Err(broken());
            }
            here = base;
        };
        // And back up again, one change after the other.
        while let Some((here, start, size)) = self.steps.pop() {
            let mut delta = std::mem::take(&mut self.delta);
            delta.clear();
            delta.resize(size, 0);
            self.inflate(here.0, start, &mut delta)?;
            object = Rc::new(apply(&object, &delta).ok_or_else(broken)?);
            self.delta = delta;
            self.packed.put(here, &object);
        }
        Ok(object)
    }

    fn entry(&self, (pack, offset): Place) -> Result<Entry> {
        self.packs.packs[pack as usize].1.entry(offset).map_err(problem)
    }

    fn inflate(&mut self, pack: u32, start: usize, out: &mut [u8]) -> Result<()> {
        let data = &self.packs.packs[pack as usize].1;
        // The compressed size is unknown but hardly larger than the result.
        let end = (start + out.len() + out.len() / 8 + 1024).min(data.data_len());
        let input = data.entry_slice(start as u64..end as u64).ok_or_else(broken)?;
        self.decoder.reset();
        let size = out.len();
        let progress = self.decoder.decompress(input, out, true).map_err(|_| broken())?;
        if progress.output.len() == size { Ok(()) } else { Err(broken()) }
    }
}

pub(crate) fn broken() -> String {
    "A pack file of this repository is damaged. `git fsck` tells more.".into()
}

/// Builds a version from its base: https://git-scm.com/docs/pack-format
pub(crate) fn apply(base: &[u8], delta: &[u8]) -> Option<Vec<u8>> {
    let mut delta = delta.iter();
    let mut size = || {
        let (mut size, mut shift) = (0usize, 0);
        loop {
            let byte = *delta.next()?;
            size |= usize::from(byte & 0x7f).checked_shl(shift)?;
            shift += 7;
            if byte & 0x80 == 0 {
                return Some(size);
            }
        }
    };
    let (base_size, result_size) = (size()?, size()?);
    if base_size != base.len() {
        return None;
    }
    let mut result = Vec::with_capacity(result_size);
    while let Some(&command) = delta.next() {
        if command & 0x80 != 0 {
            let mut number = |bits: std::ops::Range<u32>| {
                let mut number = 0;
                for (at, bit) in bits.enumerate() {
                    if command & (1 << bit) != 0 {
                        number |= usize::from(*delta.next()?) << (8 * at);
                    }
                }
                Some(number)
            };
            let (start, length) = (number(0..4)?, number(4..7)?);
            let length = if length == 0 { 0x10000 } else { length };
            result.extend_from_slice(base.get(start..start.checked_add(length)?)?);
        } else {
            let (new, rest) = delta.as_slice().split_at_checked(command.into())?;
            if new.is_empty() {
                return None;
            }
            result.extend_from_slice(new);
            delta = rest.iter();
        }
    }
    (result.len() == result_size).then_some(result)
}

/// Keeps what was used lately. When the newer half is full, it replaces the
/// older one, which costs nothing per access.
struct Cache<K> {
    newer: FxHashMap<K, Object>,
    older: FxHashMap<K, Object>,
    size: usize,
    limit: usize,
}

impl<K: Hash + Eq + Clone> Cache<K> {
    fn new(memory: usize) -> Self {
        let (newer, older) = Default::default();
        Self { newer, older, size: 0, limit: memory / 2 }
    }

    fn get(&mut self, key: &K) -> Option<Object> {
        if let Some(object) = self.newer.get(key) {
            return Some(object.clone());
        }
        let object = self.older.remove(key)?;
        self.put(key.clone(), &object);
        Some(object)
    }

    fn put(&mut self, key: K, object: &Object) {
        if self.size > self.limit {
            self.older = std::mem::take(&mut self.newer);
            self.size = 0;
        }
        // Small objects need some memory as well.
        self.size += object.len() + 100;
        self.newer.insert(key, object.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_version_from_its_base() {
        // Sizes 5 and 8, copy 3 bytes from 1, insert "xyz", copy 2 bytes from 0.
        let delta = [5, 8, 0x91, 1, 3, 3, b'x', b'y', b'z', 0x90, 2];
        assert_eq!(apply(b"abcde", &delta).as_deref(), Some(&b"bcdxyzab"[..]));
        assert_eq!(apply(b"abcd", &delta), None);
        assert_eq!(apply(b"abcde", &delta[..6]), None);
    }

    #[test]
    fn cache_forgets_what_was_not_used() {
        let mut cache = Cache::new(2000);
        let object = Rc::new(vec![0; 400]);
        (0..10).for_each(|key| {
            cache.put(key, &object);
            cache.get(&0);
        });
        assert!(cache.get(&0).is_some());
        assert!(cache.get(&1).is_none());
        assert!(cache.get(&9).is_some());
    }
}
