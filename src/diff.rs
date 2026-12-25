//! Counts added and removed lines. Only the numbers matter here, not the lines
//! themselves, so this is much less work than a real diff.

use foldhash::quality::FixedState;
use rustc_hash::FxHashMap;
use std::hash::BuildHasher;

/// Lines including a last one without a line break. Binary files have none.
pub fn count_lines(text: &[u8]) -> u32 {
    if is_binary(text) { 0 } else { lines_in(text) }
}

fn lines_in(text: &[u8]) -> u32 {
    let open = text.last().is_some_and(|&byte| byte != b'\n');
    memchr::memchr_iter(b'\n', text).count() as u32 + u32::from(open)
}

/// The same rule as in Git.
fn is_binary(text: &[u8]) -> bool {
    memchr::memchr(0, &text[..text.len().min(8000)]).is_some()
}

fn hash(line: &[u8]) -> u64 {
    FixedState::default().hash_one(line)
}

const NONE: u32 = u32::MAX;

/// Buffers that are reused for every file.
#[derive(Default)]
pub struct Differ {
    old: Vec<u64>,
    new: Vec<u64>,
    reach: Vec<u32>,
    first: FxHashMap<u64, u32>,
    next: Vec<u32>,
    bits: Vec<u64>,
}

impl Differ {
    /// The smallest possible numbers of added and removed lines.
    pub fn changes(&mut self, old: &[u8], new: &[u8]) -> (u32, u32) {
        if is_binary(old) || is_binary(new) {
            return (count_lines(new), count_lines(old));
        }
        let (old, new) = different_part(old, new);
        if old.is_empty() || new.is_empty() {
            return (lines_in(new), lines_in(old));
        }
        self.old.clear();
        self.old.extend(split(old).map(hash));
        self.new.clear();
        self.new.extend(split(new).map(hash));
        let (removed, added) = (self.old.len() as u32, self.new.len() as u32);
        let common = match self.few_changes() {
            Some(changes) => (removed + added - changes) / 2,
            None => self.many_changes(),
        };
        (added - common, removed - common)
    }

    /// The algorithm of Myers, which is fast for small changes and gives up on
    /// large ones. Returns the number of added and removed lines together.
    fn few_changes(&mut self) -> Option<u32> {
        let (old, new) = (&self.old[..], &self.new[..]);
        let limit = (16 * (old.len() + new.len())).isqrt().min(old.len() + new.len());
        // How far into the old file one gets, for each difference between the
        // position there and in the new file. The zero is in the middle.
        let middle = limit + 1;
        let reach = &mut self.reach;
        reach.clear();
        reach.resize(2 * limit + 3, 0);
        for changes in 0..=limit {
            for diagonal in (middle - changes..=middle + changes).step_by(2) {
                let (below, above) = (reach[diagonal - 1], reach[diagonal + 1]);
                let down =
                    diagonal == middle - changes || (diagonal != middle + changes && below < above);
                let mut x = if down { above as usize } else { below as usize + 1 };
                if changes == 0 {
                    x = 0;
                }
                // Positions outside of the files lead nowhere.
                let mut y = x + middle - diagonal.min(x + middle);
                if x <= old.len() && y <= new.len() && x + middle >= diagonal {
                    let (rest_old, rest_new) = (&old[x..], &new[y..]);
                    let same = rest_old.iter().zip(rest_new).take_while(|(a, b)| a == b).count();
                    x += same;
                    y += same;
                    if x == old.len() && y == new.len() {
                        return Some(changes as u32);
                    }
                }
                reach[diagonal] = x as u32;
            }
        }
        None
    }

    /// Length of the longest common subsequence: the bit-parallel algorithm of
    /// Hyyrö. It touches only words that contain a matching line, because most
    /// lines occur once or not at all.
    fn many_changes(&mut self) -> u32 {
        // The bits stand for the shorter side.
        let (short, long) = if self.old.len() <= self.new.len() {
            (&self.old, &self.new)
        } else {
            (&self.new, &self.old)
        };
        let count = short.len();
        self.first.clear();
        self.next.clear();
        self.next.resize(count, NONE);
        for (at, &line) in short.iter().enumerate().rev() {
            if let Some(after) = self.first.insert(line, at as u32) {
                self.next[at] = after;
            }
        }
        let bits = &mut self.bits;
        bits.clear();
        bits.resize(count.div_ceil(64), u64::MAX);

        for line in long {
            let Some(&first) = self.first.get(line) else { continue };
            let (mut at, mut carry, mut word) = (first, false, 0);
            while at != NONE {
                let here = at as usize / 64;
                let mut matches = 0;
                while at != NONE && at as usize / 64 == here {
                    matches |= 1 << (at % 64);
                    at = self.next[at as usize];
                }
                if carry {
                    carry = pass_on(&mut bits[word..here]);
                }
                let old = bits[here];
                let (sum, over) = old.overflowing_add(old & matches);
                let (sum, over_again) = sum.overflowing_add(u64::from(carry));
                bits[here] = sum | (old & !matches);
                carry = over | over_again;
                word = here + 1;
            }
            if carry {
                pass_on(&mut bits[word..]);
            }
        }
        // Bits without a line stay set, because they never match.
        bits.iter().map(|word| word.count_zeros()).sum()
    }
}

/// Adds a carry to words without matches. Returns whether it leaves them.
fn pass_on(words: &mut [u64]) -> bool {
    for word in words {
        if *word != u64::MAX {
            *word |= *word + 1;
            return false;
        }
    }
    true
}

fn split(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut start = 0;
    std::iter::from_fn(move || {
        if start == text.len() {
            return None;
        }
        let end = memchr::memchr(b'\n', &text[start..]).map_or(text.len(), |at| start + at + 1);
        let line = &text[start..end];
        start = end;
        Some(line)
    })
}

/// Cuts off the lines that both files have in common at the start and the end.
fn different_part<'a>(mut old: &'a [u8], mut new: &'a [u8]) -> (&'a [u8], &'a [u8]) {
    let same = common_prefix(old, new);
    let start = if same == old.len() && same == new.len() {
        same
    } else {
        memchr::memrchr(b'\n', &old[..same]).map_or(0, |at| at + 1)
    };
    (old, new) = (&old[start..], &new[start..]);

    let same = common_suffix(old, new);
    let (old_end, new_end) = (old.len() - same, new.len() - same);
    let at_line_start = |text: &[u8], at: usize| at == 0 || text[at - 1] == b'\n';
    let skip = if at_line_start(old, old_end) && at_line_start(new, new_end) {
        0
    } else {
        memchr::memchr(b'\n', &old[old_end..]).map_or(same, |at| at + 1)
    };
    (&old[..old_end + skip], &new[..new_end + skip])
}

/// Blocks of a fixed size are compared without a call.
type Block = [u8; 32];

fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let (blocks_a, _): (&[Block], _) = a.as_chunks();
    let (blocks_b, _): (&[Block], _) = b.as_chunks();
    let same = blocks_a.iter().zip(blocks_b).take_while(|(a, b)| a == b).count();
    let start = same * size_of::<Block>();
    start + a[start..].iter().zip(&b[start..]).take_while(|(a, b)| a == b).count()
}

fn common_suffix(a: &[u8], b: &[u8]) -> usize {
    let (_, blocks_a): (_, &[Block]) = a.as_rchunks();
    let (_, blocks_b): (_, &[Block]) = b.as_rchunks();
    let same = blocks_a.iter().rev().zip(blocks_b.iter().rev()).take_while(|(a, b)| a == b).count();
    let end = same * size_of::<Block>();
    let (a, b) = (&a[..a.len() - end], &b[..b.len() - end]);
    end + a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count()
}

/// Sorted lines of a file, to compare it with many others.
pub struct Sketch {
    lines: Vec<(u64, u32)>,
    size: usize,
}

impl Sketch {
    pub fn new(text: &[u8]) -> Self {
        let mut lines: Vec<_> = split(text).map(|line| (hash(line), line.len() as u32)).collect();
        lines.sort_unstable();
        Self { lines, size: text.len() }
    }

    /// Part of the larger file that is also in the other one, from 0 to 1.
    pub fn similarity(&self, other: &Self) -> f32 {
        let (small, large) = (self.size.min(other.size), self.size.max(other.size));
        // Not worth a look when the sizes alone rule it out.
        if small * 2 < large || large == 0 {
            return 0.0;
        }
        let (mut a, mut b, mut shared) = (0, 0, 0);
        while let (Some(x), Some(y)) = (self.lines.get(a), other.lines.get(b)) {
            match x.cmp(y) {
                std::cmp::Ordering::Less => a += 1,
                std::cmp::Ordering::Greater => b += 1,
                std::cmp::Ordering::Equal => {
                    shared += x.1 as usize;
                    a += 1;
                    b += 1;
                }
            }
        }
        shared as f32 / large as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(old: &str, new: &str) -> (u32, u32) {
        Differ::default().changes(old.as_bytes(), new.as_bytes())
    }

    #[test]
    fn counts_lines_like_git() {
        assert_eq!(count_lines(b""), 0);
        assert_eq!(count_lines(b"a\nb\n"), 2);
        assert_eq!(count_lines(b"a\nb"), 2);
        assert_eq!(count_lines(b"a\0\n"), 0);
    }

    #[test]
    fn small_changes() {
        assert_eq!(changes("", ""), (0, 0));
        assert_eq!(changes("a\nb\n", "a\nb\n"), (0, 0));
        assert_eq!(changes("", "a\nb\n"), (2, 0));
        assert_eq!(changes("a\nb\nc\n", "a\nx\nc\n"), (1, 1));
        assert_eq!(changes("a\nb", "a\nb\n"), (1, 1));
        assert_eq!(changes("ab\n", "b\n"), (1, 1));
        assert_eq!(changes("x\na\na\n", "x\na\na\na\n"), (1, 0));
    }

    /// Compares with the textbook algorithm on many small and large files.
    #[test]
    fn finds_the_smallest_change() {
        let mut state = 1u64;
        let mut random = |below: u64| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) % below
        };
        let mut differ = Differ::default();
        for round in 0..400 {
            let (length, words) = (random(300), 1 + random(if round % 2 == 0 { 6 } else { 400 }));
            let old: Vec<u64> = (0..length).map(|_| random(words)).collect();
            let mut new = old.clone();
            for _ in 0..random(60) {
                let at = random(new.len() as u64 + 1) as usize;
                if random(2) == 0 {
                    new.insert(at, random(words));
                } else if at < new.len() {
                    new.remove(at);
                }
            }
            let mut table = vec![vec![0u32; new.len() + 1]; old.len() + 1];
            for (i, a) in old.iter().enumerate() {
                for (j, b) in new.iter().enumerate() {
                    table[i + 1][j + 1] =
                        if a == b { table[i][j] + 1 } else { table[i][j + 1].max(table[i + 1][j]) };
                }
            }
            let common = table[old.len()][new.len()];
            let text = |lines: &[u64]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
            assert_eq!(
                differ.changes(text(&old).as_bytes(), text(&new).as_bytes()),
                (new.len() as u32 - common, old.len() as u32 - common)
            );
        }
    }

    #[test]
    fn similarity_finds_moved_files() {
        let sketch = |text: &str| Sketch::new(text.as_bytes());
        let old = sketch("one\ntwo\nthree\nfour\n");
        assert_eq!(old.similarity(&sketch("four\nthree\ntwo\none\n")), 1.0);
        assert!(old.similarity(&sketch("one\ntwo\nthree\nfive\n")) > 0.7);
        assert_eq!(old.similarity(&sketch("other\nlines\nin\nhere\n")), 0.0);
    }
}
