//! Duplicate-song detection, ported from OpenLP's `plugins/songs/lib/songcompare.py`.
//!
//! OpenLP compares the `search_lyrics` of every pair of songs with Python's
//! `difflib.SequenceMatcher` (default `autojunk=True`), removes small "typo" differences between
//! larger equal blocks, and calls two songs equal when either
//!   1. the equal blocks of at least `MIN_BLOCK_SIZE` characters add up to `MIN_BLOCK_SIZE`, or
//!   2. the longest equal block is longer than two thirds of the shorter song.
//!
//! `SequenceMatcher` is reproduced here character for character (Python compares code points), so
//! the same pairs come out as in OpenLP. The per-song lookup table (`b2j`) only depends on the
//! shorter song of a pair, so it is built once per song and reused for every comparison.

use std::collections::HashMap;

const MIN_FRAGMENT_SIZE: usize = 5;
const MIN_BLOCK_SIZE: usize = 70;
const MAX_TYPO_SIZE: usize = 3;

/// One song prepared for comparison: its characters mapped to small ids, plus difflib's
/// `b2j` table (positions of each non-"popular" character) for when it is the `b` sequence.
pub struct Prepared {
    chars: Vec<u32>,
    /// b2j[char id] = ascending positions in `chars`; empty for popular characters.
    b2j: Vec<Vec<u32>>,
}

/// Maps characters to dense ids shared by all prepared songs.
#[derive(Default)]
pub struct Alphabet {
    ids: HashMap<char, u32>,
}

impl Alphabet {
    pub fn prepare(&mut self, text: &str) -> Vec<u32> {
        text.chars()
            .map(|c| {
                let next = self.ids.len() as u32;
                *self.ids.entry(c).or_insert(next)
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }
}

impl Prepared {
    /// `alphabet_len` must cover every id in `chars` (the final alphabet size is fine).
    pub fn new(chars: Vec<u32>, alphabet_len: usize) -> Self {
        let mut b2j: Vec<Vec<u32>> = vec![Vec::new(); alphabet_len];
        for (i, &c) in chars.iter().enumerate() {
            b2j[c as usize].push(i as u32);
        }
        // difflib autojunk: with 200+ elements, anything occurring more than 1% + 1 times is
        // "popular" and left out of b2j (it is not junk, so matches still extend over it).
        let n = chars.len();
        if n >= 200 {
            let ntest = n / 100 + 1;
            for idxs in b2j.iter_mut() {
                if idxs.len() > ntest {
                    *idxs = Vec::new();
                }
            }
        }
        // Drop the empty tail so the table stays small; lookups past the end mean "no match".
        while b2j.last().is_some_and(|v| v.is_empty()) {
            b2j.pop();
        }
        Self { chars, b2j }
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }
}

/// Reusable scratch space for `find_longest_match` (difflib's `j2len` dicts as stamped arrays).
#[derive(Default)]
pub struct Scratch {
    prev_len: Vec<u32>,
    prev_stamp: Vec<u64>,
    cur_len: Vec<u32>,
    cur_stamp: Vec<u64>,
    stamp: u64,
}

impl Scratch {
    fn ensure(&mut self, n: usize) {
        if self.prev_len.len() < n {
            self.prev_len.resize(n, 0);
            self.prev_stamp.resize(n, 0);
            self.cur_len.resize(n, 0);
            self.cur_stamp.resize(n, 0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Equal,
    Replace,
    Delete,
    Insert,
}

/// (tag, i1, i2, j1, j2), as `SequenceMatcher.get_opcodes()`.
pub type Opcode = (Tag, usize, usize, usize, usize);

/// difflib `find_longest_match` with no isjunk function: bjunk is empty, popular characters are
/// absent from b2j but matches are still extended over them.
fn find_longest_match(
    a: &[u32],
    b: &Prepared,
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
    s: &mut Scratch,
) -> (usize, usize, usize) {
    let bc = &b.chars;
    let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
    // j2len[j] lives at index j + 1 so that j - 1 == -1 is index 0 (never stamped).
    s.stamp += 1;
    let mut prev_stamp_val = s.stamp; // stamp of the (empty) previous row
    for i in alo..ahi {
        s.stamp += 1;
        let cur = s.stamp;
        if let Some(js) = b.b2j.get(a[i] as usize) {
            for &j in js {
                let j = j as usize;
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let before = if s.prev_stamp[j] == prev_stamp_val { s.prev_len[j] } else { 0 };
                let k = before + 1;
                s.cur_len[j + 1] = k;
                s.cur_stamp[j + 1] = cur;
                let k = k as usize;
                if k > bestsize {
                    besti = i + 1 - k;
                    bestj = j + 1 - k;
                    bestsize = k;
                }
            }
        }
        std::mem::swap(&mut s.prev_len, &mut s.cur_len);
        std::mem::swap(&mut s.prev_stamp, &mut s.cur_stamp);
        prev_stamp_val = cur;
    }
    // Extend over equal (non-junk; nothing is junk here) elements on both ends.
    while besti > alo && bestj > blo && a[besti - 1] == bc[bestj - 1] {
        besti -= 1;
        bestj -= 1;
        bestsize += 1;
    }
    while besti + bestsize < ahi && bestj + bestsize < bhi && a[besti + bestsize] == bc[bestj + bestsize] {
        bestsize += 1;
    }
    (besti, bestj, bestsize)
}

fn matching_blocks(a: &[u32], b: &Prepared, s: &mut Scratch) -> Vec<(usize, usize, usize)> {
    let (la, lb) = (a.len(), b.len());
    s.ensure(lb + 1);
    let mut queue = vec![(0usize, la, 0usize, lb)];
    let mut blocks = Vec::new();
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = find_longest_match(a, b, alo, ahi, blo, bhi, s);
        if k > 0 {
            blocks.push((i, j, k));
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    blocks.sort_unstable();
    let (mut i1, mut j1, mut k1) = (0, 0, 0);
    let mut out = Vec::with_capacity(blocks.len() + 1);
    for (i2, j2, k2) in blocks {
        if i1 + k1 == i2 && j1 + k1 == j2 {
            k1 += k2;
        } else {
            if k1 > 0 {
                out.push((i1, j1, k1));
            }
            (i1, j1, k1) = (i2, j2, k2);
        }
    }
    if k1 > 0 {
        out.push((i1, j1, k1));
    }
    out.push((la, lb, 0));
    out
}

/// `SequenceMatcher(a=a, b=b).get_opcodes()`.
pub fn opcodes(a: &[u32], b: &Prepared, s: &mut Scratch) -> Vec<Opcode> {
    let (mut i, mut j) = (0, 0);
    let mut answer = Vec::new();
    for (ai, bj, size) in matching_blocks(a, b, s) {
        let tag = if i < ai && j < bj {
            Some(Tag::Replace)
        } else if i < ai {
            Some(Tag::Delete)
        } else if j < bj {
            Some(Tag::Insert)
        } else {
            None
        };
        if let Some(tag) = tag {
            answer.push((tag, i, ai, j, bj));
        }
        i = ai + size;
        j = bj + size;
        if size > 0 {
            answer.push((Tag::Equal, ai, i, bj, j));
        }
    }
    answer
}

fn op_length(op: &Opcode) -> usize {
    (op.2 - op.1).max(op.4 - op.3)
}

/// OpenLP `_remove_typos`, step for step (including its index arithmetic).
fn remove_typos(mut diff: Vec<Opcode>) -> Vec<Opcode> {
    if diff.len() >= 2 && diff[0].0 != Tag::Equal && op_length(&diff[0]) <= MAX_TYPO_SIZE && op_length(&diff[1]) >= MIN_FRAGMENT_SIZE {
        diff.remove(0);
    }
    if diff.len() >= 3 {
        let start = diff.len() - 3;
        for index in (0..=start).rev() {
            if op_length(&diff[index]) >= MIN_FRAGMENT_SIZE
                && diff[index + 1].0 != Tag::Equal
                && op_length(&diff[index + 1]) <= MAX_TYPO_SIZE
                && op_length(&diff[index + 2]) >= MIN_FRAGMENT_SIZE
            {
                diff.remove(index + 1);
            }
        }
    }
    if diff.len() >= 2 {
        let n = diff.len();
        if op_length(&diff[n - 2]) >= MIN_FRAGMENT_SIZE && diff[n - 1].0 != Tag::Equal && op_length(&diff[n - 1]) <= MAX_TYPO_SIZE {
            diff.pop();
        }
    }
    if diff.len() >= 2 {
        for index in (0..=diff.len() - 2).rev() {
            if diff[index].0 == Tag::Equal
                && op_length(&diff[index]) >= MIN_FRAGMENT_SIZE
                && diff[index + 1].0 == Tag::Equal
                && op_length(&diff[index + 1]) >= MIN_FRAGMENT_SIZE
            {
                diff[index] = (Tag::Equal, diff[index].1, diff[index + 1].2, diff[index].3, diff[index + 1].4);
                diff.remove(index + 1);
            }
        }
    }
    diff
}

/// OpenLP `songs_probably_equal` for two prepared songs.
pub fn probably_equal(song1: &Prepared, song2: &Prepared, s: &mut Scratch) -> bool {
    // OpenLP: small = the shorter one (song2 on a tie), large = the other; SequenceMatcher(a=large, b=small).
    let (small, large) = if song1.len() < song2.len() { (song1, song2) } else { (song2, song1) };
    let diff = remove_typos(opcodes(&large.chars, small, s));
    let equal_total: usize = diff
        .iter()
        .filter(|op| op.0 == Tag::Equal && op_length(op) >= MIN_BLOCK_SIZE)
        .map(op_length)
        .sum();
    if equal_total >= MIN_BLOCK_SIZE {
        return true;
    }
    let longest = diff.iter().filter(|op| op.0 == Tag::Equal).map(op_length).max().unwrap_or(0);
    longest > small.len() * 2 / 3
}

/// Prepare every song's lyrics for comparison.
pub fn prepare_all(lyrics: &[String]) -> Vec<Prepared> {
    let mut alphabet = Alphabet::default();
    let ids: Vec<Vec<u32>> = lyrics.iter().map(|l| alphabet.prepare(l)).collect();
    let n = alphabet.len();
    ids.into_iter().map(|c| Prepared::new(c, n)).collect()
}

/// OpenLP's `add_duplicates_to_song_list`: put a found pair into an existing group when one of the
/// two songs is already in it, otherwise start a new group. Returns true if anything was added.
pub fn add_to_groups(groups: &mut Vec<Vec<usize>>, a: usize, b: usize) -> bool {
    for g in groups.iter_mut() {
        let (ha, hb) = (g.contains(&a), g.contains(&b));
        if ha && !hb {
            g.push(b);
            return true;
        } else if !ha && hb {
            g.push(a);
            return true;
        } else if ha && hb {
            return false;
        }
    }
    groups.push(vec![a, b]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ops(a: &str, b: &str) -> Vec<(&'static str, usize, usize, usize, usize)> {
        let all = prepare_all(&[a.to_string(), b.to_string()]);
        let mut s = Scratch::default();
        opcodes(&all[0].chars, &all[1], &mut s)
            .into_iter()
            .map(|(t, a1, a2, b1, b2)| {
                let t = match t {
                    Tag::Equal => "equal",
                    Tag::Replace => "replace",
                    Tag::Delete => "delete",
                    Tag::Insert => "insert",
                };
                (t, a1, a2, b1, b2)
            })
            .collect()
    }

    fn eq(a: &str, b: &str) -> bool {
        let all = prepare_all(&[a.to_string(), b.to_string()]);
        probably_equal(&all[0], &all[1], &mut Scratch::default())
    }

    #[test]
    fn opcodes_match_python_difflib() {
        // Expected values from Python 3: difflib.SequenceMatcher(a=..., b=...).get_opcodes()
        assert_eq!(
            ops("qabxcd", "abycdf"),
            vec![
                ("delete", 0, 1, 0, 0),
                ("equal", 1, 3, 0, 2),
                ("replace", 3, 4, 2, 3),
                ("equal", 4, 6, 3, 5),
                ("insert", 6, 6, 5, 6)
            ]
        );
        assert_eq!(
            ops("private Thread currentThread;", "private volatile Thread currentThread;"),
            vec![("equal", 0, 6, 0, 6), ("insert", 6, 6, 6, 15), ("equal", 6, 29, 15, 38)]
        );
        assert_eq!(ops("", "abc"), vec![("insert", 0, 0, 0, 3)]);
        assert_eq!(ops("abc", "abc"), vec![("equal", 0, 3, 0, 3)]);
    }

    #[test]
    fn opcodes_with_autojunk_match_python() {
        // b has 200+ chars, so popular characters drop out of b2j (difflib autojunk).
        let a = "Свят, свят, свят е Господ Бог Всемогъщ, който е бил, който е и който идва. ".repeat(4);
        let b = "Свят, свят, свят е Господ Бог Всемогъщи, който бе, който е и който ще дойде! ".repeat(3);
        // Python 3: difflib.SequenceMatcher(a=a, b=b).get_opcodes()
        let expected: Vec<(&str, usize, usize, usize, usize)> = serde_json::from_str(
            r#"[["equal", 0, 38, 0, 38], ["replace", 38, 47, 38, 46], ["equal", 47, 49, 46, 48], ["replace", 49, 74, 48, 76], ["equal", 74, 113, 76, 115], ["replace", 113, 122, 115, 123], ["equal", 122, 124, 123, 125], ["replace", 124, 149, 125, 153], ["equal", 149, 188, 153, 192], ["replace", 188, 197, 192, 200], ["equal", 197, 199, 200, 202], ["replace", 199, 300, 202, 231]]"#,
        )
        .unwrap();
        assert_eq!(ops(&a, &b), expected);
    }

    #[test]
    fn same_song_with_typo_is_duplicate() {
        let a = "Велик е Господ и достоен за хвала, в града на нашия Бог, на светия Му хълм. Красива височина, радост на цялата земя";
        let b = "Велик е Господ и достоен за хвала, в града на нашия Бог, на светия му хълм. Красива височина, радост на цялата земя";
        assert!(eq(a, b));
        assert!(!eq(a, "Аз ще пея за Твоята сила, сутрин ще възхвалявам Твоята милост, защото Ти си ми крепост"));
    }

    #[test]
    fn short_song_contained_in_longer_one() {
        let small = "Алилуя, алилуя, слава на Бога";
        let large = "Алилуя, алилуя, слава на Бога. Той е добър и милостта Му е вечна";
        assert!(eq(small, large));
    }

    #[test]
    fn groups_like_openlp() {
        let mut g = Vec::new();
        assert!(add_to_groups(&mut g, 1, 2));
        assert!(add_to_groups(&mut g, 2, 3));
        assert!(!add_to_groups(&mut g, 1, 3));
        assert!(add_to_groups(&mut g, 4, 5));
        assert_eq!(g, vec![vec![1, 2, 3], vec![4, 5]]);
    }
}
