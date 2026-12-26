//! Finds all objects in a downloaded pack file, which comes without an index.

use crate::model::{Result, problem};
use crate::packs::{apply, broken};
use gix_hash::{Kind, ObjectId};
use gix_pack::data::Entry;
use gix_pack::data::entry::Header;
use rustc_hash::FxHashMap;
use sha1::{Digest, Sha1};
use sirocco::{Format, inflate::Decoder};

/// An object as it is stored: where it is and what it builds on.
struct Stored {
    offset: u64,
    /// Start and size of its data.
    data: (usize, usize),
    base: Base,
}

enum Base {
    /// The object is complete. This is its type.
    None(&'static str),
    At(u64),
    Id(ObjectId),
}

/// Offsets of all objects by their id. `progress` gets the number of finished
/// objects and of all.
pub fn index(
    pack: &[u8],
    mut progress: impl FnMut(usize, usize),
) -> Result<FxHashMap<ObjectId, u64>> {
    let number = |at: usize| Some(u32::from_be_bytes(pack.get(at..at + 4)?.try_into().ok()?));
    if !pack.starts_with(b"PACK") || number(4) != Some(2) {
        return Err("The server did not send a pack file.".into());
    }
    let count = number(8).ok_or_else(broken)? as usize;
    let mut unpacker = Unpacker { pack, decoder: Decoder::new(Format::Zlib) };
    let mut ids = FxHashMap::default();
    ids.reserve(count);
    let mut stored = Vec::with_capacity(count);
    let mut text = Vec::new();
    let mut offset = 12;
    for at in 0..count {
        let rest = pack.get(offset..).ok_or_else(broken)?;
        let entry = Entry::from_bytes(rest, offset as u64, Kind::Sha1).map_err(problem)?;
        let data = (entry.data_offset as usize, entry.decompressed_size as usize);
        let end = data.0 + unpacker.inflate(data, &mut text)?;
        let base = match entry.header {
            Header::Commit => Base::None("commit"),
            Header::Tree => Base::None("tree"),
            Header::Blob => Base::None("blob"),
            Header::Tag => Base::None("tag"),
            Header::OfsDelta { base_distance } => {
                Base::At((offset as u64).checked_sub(base_distance).ok_or_else(broken)?)
            }
            Header::RefDelta { base_id } => Base::Id(base_id),
        };
        if let Base::None(kind) = base {
            ids.insert(id_of(kind, &text), offset as u64);
        }
        stored.push(Stored { offset: offset as u64, data, base });
        offset = end;
        if at % 1000 == 0 {
            progress(ids.len(), count);
        }
    }

    // Everything that builds on an object, by the offset of that object.
    let mut children: FxHashMap<u64, Vec<u32>> = FxHashMap::default();
    let mut by_id: FxHashMap<ObjectId, Vec<u32>> = FxHashMap::default();
    for (at, object) in stored.iter().enumerate() {
        match object.base {
            Base::At(base) => children.entry(base).or_default().push(at as u32),
            Base::Id(base) => by_id.entry(base).or_default().push(at as u32),
            Base::None(_) => {}
        }
    }
    for (id, waiting) in &mut by_id {
        if let Some(offset) = ids.get(id) {
            children.entry(*offset).or_default().append(waiting);
        }
    }
    // From a complete object to all that builds on it, directly or not. A base
    // stays in memory until the last object that needs it is done.
    let mut delta = Vec::new();
    let mut shown = 0;
    for object in &stored {
        let Base::None(kind) = object.base else { continue };
        let Some(next) = children.remove(&object.offset) else { continue };
        let mut text = Vec::new();
        unpacker.inflate(object.data, &mut text)?;
        let mut open = vec![(text, next)];
        while let Some((base, waiting)) = open.last_mut() {
            let Some(child) = waiting.pop() else {
                open.pop();
                continue;
            };
            let child = &stored[child as usize];
            unpacker.inflate(child.data, &mut delta)?;
            let text = apply(base, &delta).ok_or_else(broken)?;
            let id = id_of(kind, &text);
            ids.insert(id, child.offset);
            let mut next = children.remove(&child.offset).unwrap_or_default();
            next.extend(by_id.remove(&id).unwrap_or_default());
            if !next.is_empty() {
                open.push((text, next));
            }
            if ids.len() >= shown + 1000 {
                shown = ids.len();
                progress(shown, count);
            }
        }
    }
    progress(count, count);
    Ok(ids)
}

struct Unpacker<'a> {
    pack: &'a [u8],
    decoder: Decoder,
}

impl Unpacker<'_> {
    /// Returns the size of the compressed data.
    fn inflate(&mut self, (start, size): (usize, usize), out: &mut Vec<u8>) -> Result<usize> {
        // One byte more than needed, so that the decoder reaches the end.
        out.resize(size + 1, 0);
        self.decoder.reset();
        let input = self.pack.get(start..).ok_or_else(broken)?;
        let progress = self.decoder.decompress(input, out, true).map_err(|_| broken())?;
        if !progress.done || progress.output.len() != size {
            return Err(broken());
        }
        let consumed = progress.consumed;
        out.truncate(size);
        Ok(consumed)
    }
}

fn id_of(kind: &str, text: &[u8]) -> ObjectId {
    let mut hash = Sha1::new();
    hash.update(format!("{kind} {}\0", text.len()));
    hash.update(text);
    ObjectId::Sha1(hash.finalize().into())
}

/// The content of an object that has its own file.
pub fn loose(file: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0; file.len() * 4 + 256];
    let mut decoder = Decoder::new(Format::Zlib);
    let mut done = 0;
    loop {
        let progress = decoder.decompress(&file[done..], &mut out, true).map_err(|_| broken())?;
        done += progress.consumed;
        if progress.done {
            break;
        }
        let size = out.len();
        out.resize(size * 2, 0);
    }
    out.truncate(decoder.total_out() as usize);
    let start = memchr::memchr(0, &out).ok_or_else(broken)?;
    out.drain(..=start);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_object_file_that_is_much_larger_than_its_data() {
        let text = [b"blob 100000\0".as_slice(), &vec![b'a'; 100_000]].concat();
        let file = sirocco::compress(Format::Zlib, sirocco::deflate::Level::DEFAULT, &text);
        assert!(file.len() < 2000);
        assert_eq!(loose(&file).unwrap(), vec![b'a'; 100_000]);
        assert!(loose(b"nothing").is_err());
    }

    #[test]
    fn refuses_what_is_no_pack() {
        assert!(index(b"<html>", |_, _| {}).is_err());
        assert!(index(b"PACK\0\0\0\x02\0\0\0\x05", |_, _| {}).is_err());
    }
}
