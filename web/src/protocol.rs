//! Version 2 of the protocol that Git uses to download a repository:
//! https://git-scm.com/docs/protocol-v2

use gix_hash::ObjectId;
use repo_stats_core::model::Result;

/// Files above this size are hardly ever written by hand.
const LARGEST_FILE: &str = "1m";

fn line(text: &str) -> String {
    format!("{:04x}{text}", text.len() + 4)
}

/// Asks for the main branch.
pub fn refs_request() -> Vec<u8> {
    let head = line("command=ls-refs\n") + &line("agent=repo-stats\n") + "0001";
    (head + &line("symrefs\n") + &line("ref-prefix HEAD\n") + "0000").into()
}

/// The newest commit and the name of the main branch.
pub fn read_refs(answer: &[u8]) -> Result<(ObjectId, String)> {
    let mut lines = Lines::default();
    lines.rest.extend_from_slice(answer);
    while let Some(line) = lines.next()? {
        let Line::Text(text) = line else { continue };
        let text = String::from_utf8_lossy(&text);
        let mut words = text.split_whitespace();
        if let (Some(id), Some("HEAD")) = (words.next(), words.next()) {
            let id = ObjectId::from_hex(id.as_bytes()).map_err(|_| "Unknown answer.")?;
            let target = words.find_map(|word| word.strip_prefix("symref-target:refs/heads/"));
            return Ok((id, target.unwrap_or("HEAD").to_owned()));
        }
    }
    Err("This repository has no commits yet.".into())
}

/// Asks for all objects of a commit and its history, or for a part of it.
pub fn fetch_request(tip: ObjectId, depth: u32) -> Vec<u8> {
    let mut request = line("command=fetch") + &line("agent=repo-stats") + "0001";
    request += &line("ofs-delta");
    request += &line(&format!("filter blob:limit={LARGEST_FILE}"));
    if depth > 0 {
        request += &line(&format!("deepen {depth}"));
    }
    request += &line(&format!("want {tip}\n"));
    (request + &line("done\n") + "0000").into()
}

enum Line {
    Text(Vec<u8>),
    /// The end of a section or of the answer.
    End,
}

/// Cuts the answer of a server into its lines.
#[derive(Default)]
struct Lines {
    rest: Vec<u8>,
    start: usize,
}

impl Lines {
    /// `None` when more data is needed.
    fn next(&mut self) -> Result<Option<Line>> {
        let rest = &self.rest[self.start..];
        let Some(size) = rest.get(..4) else { return Ok(None) };
        let size =
            std::str::from_utf8(size).ok().and_then(|hex| usize::from_str_radix(hex, 16).ok());
        let size = size.ok_or("The server did not answer like a Git server.")?;
        if size < 4 {
            self.start += 4;
            return Ok(Some(Line::End));
        }
        let Some(text) = rest.get(4..size) else { return Ok(None) };
        let text = text.to_vec();
        self.start += size;
        Ok(Some(Line::Text(text)))
    }

    fn add(&mut self, data: &[u8]) {
        self.rest.drain(..self.start);
        self.start = 0;
        self.rest.extend_from_slice(data);
    }
}

#[derive(Default, PartialEq)]
enum Section {
    #[default]
    Unknown,
    Shallow,
    Pack,
}

/// The answer to a fetch request, which arrives in pieces.
#[derive(Default)]
pub struct Download {
    lines: Lines,
    section: Section,
    pub pack: Vec<u8>,
    /// Commits where a limited history ends.
    pub ends: Vec<ObjectId>,
}

impl Download {
    pub fn add(&mut self, data: &[u8]) -> Result<()> {
        self.lines.add(data);
        while let Some(line) = self.lines.next()? {
            let Line::Text(text) = line else {
                self.section = Section::Unknown;
                continue;
            };
            let message = |text: &[u8]| {
                let text = String::from_utf8_lossy(text);
                format!("The server says: {}", text.trim())
            };
            match (&self.section, &text[..]) {
                (_, [b'E', b'R', b'R', b' ', text @ ..]) => return Err(message(text)),
                (Section::Pack, [1, data @ ..]) => self.pack.extend_from_slice(data),
                (Section::Pack, [3, text @ ..]) => return Err(message(text)),
                // How far the server is.
                (Section::Pack, _) => {}
                (Section::Shallow, [b's', b'h', b'a', b'l', b'l', b'o', b'w', b' ', id @ ..]) => {
                    self.ends.extend(ObjectId::from_hex(id.trim_ascii()));
                }
                (_, b"packfile\n") => self.section = Section::Pack,
                (_, b"shallow-info\n") => self.section = Section::Shallow,
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn finds_the_main_branch() {
        let answer = line(&format!("{ID} HEAD symref-target:refs/heads/trunk\n")) + "0000";
        let (id, branch) = read_refs(answer.as_bytes()).unwrap();
        assert_eq!((id.to_string().as_str(), branch.as_str()), (ID, "trunk"));
        assert!(read_refs(b"0000").unwrap_err().contains("no commits"));
        assert!(read_refs(b"<html>").is_err());
    }

    #[test]
    fn reads_an_answer_in_any_pieces() {
        let answer = line("shallow-info\n")
            + &line(&format!("shallow {ID}\n"))
            + "0001"
            + &line("packfile\n")
            + &line("\u{2}Counting objects\n")
            + &line("\u{1}PACK")
            + &line("\u{1}data")
            + "0000";
        for size in 1..answer.len() {
            let mut download = Download::default();
            answer.as_bytes().chunks(size).for_each(|part| download.add(part).unwrap());
            assert_eq!(download.pack, b"PACKdata");
            assert_eq!(download.ends.len(), 1);
        }
        let error = line("packfile\n") + &line("\u{3}out of memory\n");
        assert!(Download::default().add(error.as_bytes()).unwrap_err().ends_with("out of memory"));
    }
}
