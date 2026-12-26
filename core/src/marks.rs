//! Marks in .gitattributes for generated and foreign files, which GitHub reads
//! as well.

use crate::model::Result;
use crate::packs::Reader;
use crate::tree::Entries;
use bstr::ByteSlice;
use gix_glob::{Pattern, pattern::Case, wildmatch::Mode};
use gix_hash::ObjectId;

/// From weak to strong: later marks replace earlier ones.
#[derive(Default)]
pub struct Marks(Vec<Mark>);

struct Mark {
    /// The folder with a slash at the end, or nothing for the main folder.
    folder: Vec<u8>,
    pattern: Pattern,
    generated: Option<Value>,
    vendored: Option<Value>,
}

/// `None` takes back what another line said.
type Value = Option<bool>;

impl Marks {
    pub fn read(reader: &mut Reader, tree: ObjectId) -> Result<Self> {
        let mut marks = Self::default();
        for (folder, id) in Self::find(reader, tree)? {
            marks.add(&folder, &reader.read(&id)?);
        }
        Ok(marks)
    }

    /// The .gitattributes of a commit with their folders. Such a file in a deep
    /// folder is rare, so the search ends at this depth.
    pub fn find(reader: &mut Reader, tree: ObjectId) -> Result<Vec<(Vec<u8>, ObjectId)>> {
        const DEPTH: usize = 3;
        let mut files = Vec::new();
        let mut level = vec![(tree, Vec::new())];
        for depth in 0..=DEPTH {
            for (id, folder) in std::mem::take(&mut level) {
                let object = reader.read(&id)?;
                for entry in Entries::new(&object, reader.hash()) {
                    if entry.is_folder() && depth < DEPTH {
                        level.push((entry.id.to_owned(), [&folder, entry.name, b"/"].concat()));
                    } else if entry.name == b".gitattributes" {
                        files.push((folder.clone(), entry.id.to_owned()));
                    }
                }
            }
        }
        Ok(files)
    }

    fn add(&mut self, folder: &[u8], text: &[u8]) {
        for line in text.lines() {
            let mut words = line.fields();
            let Some(pattern) = words.next().filter(|word| !word.starts_with(b"#")) else {
                continue;
            };
            let (mut generated, mut vendored) = (None, None);
            for word in words {
                let (word, value) = match word {
                    [b'-', word @ ..] => (word, Some(false)),
                    [b'!', word @ ..] => (word, None),
                    _ => match word.split_once_str("=") {
                        Some((word, value)) => (word, Some(value != b"false")),
                        None => (word, Some(true)),
                    },
                };
                match word {
                    b"linguist-generated" => generated = Some(value),
                    b"linguist-vendored" => vendored = Some(value),
                    _ => {}
                }
            }
            if (generated.is_some() || vendored.is_some())
                && let Some(pattern) = gix_glob::parse(pattern).filter(|p| !p.is_negative())
            {
                self.0.push(Mark { folder: folder.to_vec(), pattern, generated, vendored });
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `None` if the marks say nothing about this file.
    pub fn is_foreign(&self, path: &[u8]) -> Option<bool> {
        let (mut generated, mut vendored) = (None, None);
        for mark in &self.0 {
            let Some(rest) = path.strip_prefix(&*mark.folder) else { continue };
            let name = rest.rfind_byte(b'/').map(|at| at + 1);
            let mode = Mode::NO_MATCH_SLASH_LITERAL;
            let rest = rest.as_bstr();
            if mark.pattern.matches_repo_relative_path(
                rest,
                name,
                Some(false),
                Case::Sensitive,
                mode,
            ) {
                generated = mark.generated.unwrap_or(generated);
                vendored = mark.vendored.unwrap_or(vendored);
            }
        }
        match (generated, vendored) {
            (None, None) => None,
            _ => Some(generated == Some(true) || vendored == Some(true)),
        }
    }

    /// Different for different marks.
    pub fn describe(&self) -> Vec<String> {
        let line = |mark: &Mark| {
            let folder = mark.folder.as_bstr();
            format!("{folder} {} {:?} {:?}", mark.pattern, mark.generated, mark.vendored)
        };
        self.0.iter().map(line).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_and_deeper_lines_win() {
        let mut marks = Marks::default();
        marks
            .add(b"", b"# all\n*.gen.rs linguist-generated=true text\nlibs/** linguist-vendored\n");
        marks.add(b"", b"libs/ours/* -linguist-vendored\n*.md text\n/top.rs linguist-generated\n");
        marks.add(b"deep/", b"*.gen.rs !linguist-generated\nmade.rs linguist-generated\n");
        for (path, foreign) in [
            ("a/b.gen.rs", Some(true)),
            ("libs/x/y.c", Some(true)),
            ("libs/ours/y.c", Some(false)),
            ("top.rs", Some(true)),
            ("a/top.rs", None),
            ("deep/b.gen.rs", None),
            ("deep/a/made.rs", Some(true)),
            ("made.rs", None),
            ("a.md", None),
        ] {
            assert_eq!(marks.is_foreign(path.as_bytes()), foreign, "{path}");
        }
    }
}
