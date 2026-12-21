//! Port of OpenLP's `SongImport` helper (plugins/songs/lib/importers/songimport.py): importers
//! feed it titles, authors and verse texts, and `finish` produces the song the way OpenLP builds
//! it (verse numbering, repeated verses folded into the verse order, unknown verse types turned
//! into "Other", text normalised with `normalize_str`).

use std::collections::{HashMap, HashSet};

use super::{ImportedAuthor, ImportedSong, ImportedVerse};
use crate::model::SongbookEntry;

/// OpenLP's `VerseType.tags`.
pub const VERSE_TAGS: [char; 7] = ['v', 'c', 'b', 'p', 'i', 'e', 'o'];

/// OpenLP's `normalize_str` (openlp/core/common/__init__.py): typographic quotes and dashes to
/// plain ones, vertical tab / form feed to a blank line, control characters removed, one optional
/// space around each line break dropped, runs of spaces/tabs collapsed.
pub fn normalize_str(s: &str) -> String {
    let mut t = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{2018}' | '\u{2019}' => t.push('\''),
            '\u{201c}' | '\u{201d}' => t.push('"'),
            '\u{2026}' => t.push_str("..."),
            '\u{2013}' | '\u{2014}' => t.push('-'),
            '\u{0b}' | '\u{0c}' => t.push_str("\n\n"),
            // CONTROL_CHARS = [\x00-\x08\x0B\x0C\x0E-\x1F\x7F-\x9F]
            '\u{00}'..='\u{08}' | '\u{0e}'..='\u{1f}' | '\u{7f}'..='\u{9f}' => {}
            _ => t.push(c),
        }
    }
    // NEW_LINE_REGEX = ' ?(\r\n?|\n) ?' -> '\n'
    let chars: Vec<char> = t.chars().collect();
    let mut nl = String::with_capacity(t.len());
    let mut i = 0;
    let newline_at = |i: usize| -> Option<usize> {
        match chars.get(i) {
            Some('\r') => Some(if chars.get(i + 1) == Some(&'\n') { 2 } else { 1 }),
            Some('\n') => Some(1),
            _ => None,
        }
    };
    while i < chars.len() {
        let start = if chars[i] == ' ' && newline_at(i + 1).is_some() { i + 1 } else { i };
        if let Some(len) = newline_at(start) {
            i = start + len;
            if chars.get(i) == Some(&' ') {
                i += 1;
            }
            nl.push('\n');
        } else {
            nl.push(chars[i]);
            i += 1;
        }
    }
    // WHITESPACE_REGEX = '[ \t]+' -> ' '
    let mut out = String::with_capacity(nl.len());
    let mut in_ws = false;
    for c in nl.chars() {
        if c == ' ' || c == '\t' {
            if !in_ws {
                out.push(' ');
            }
            in_ws = true;
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    out
}

/// Find `needle` (already lower case) in `hay` (lowered by [`lower_chars`]), so the search is
/// case-insensitive. Returns the char index where it starts.
fn find_ci(hay: &[char], needle: &str) -> Option<usize> {
    let n: Vec<char> = needle.chars().collect();
    if n.is_empty() || n.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - n.len()).find(|&i| hay[i] == n[0] && hay[i..i + n.len()] == n[..])
}

/// Each character's first lower-case form, for [`find_ci`] (one char per char, so indexes
/// stay those of the original text).
fn lower_chars(s: &str) -> Vec<char> {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

#[derive(Debug, Default)]
pub struct SongBuilder {
    pub title: String,
    pub song_number: String,
    pub alternate_title: String,
    pub copyright: String,
    pub comments: String,
    pub theme_name: String,
    pub ccli_number: String,
    /// (display name, author type)
    pub authors: Vec<(String, String)>,
    pub topics: Vec<String>,
    pub song_book_name: String,
    pub verse_order_list: Vec<String>,
    verse_order_list_generated_useful: bool,
    verse_order_list_generated: Vec<String>,
    /// (verse def like "v1", text, lang)
    verses: Vec<(String, String, Option<String>)>,
    verse_counts: HashMap<char, u32>,
    // Indexes so a crafted file with hundreds of thousands of verses, authors or comment lines
    // is read in seconds, not hours (each was a scan of everything added before).
    /// Trimmed verse text -> the first verse def with that text.
    verse_by_text: HashMap<String, String>,
    in_generated_order: HashSet<String>,
    author_set: HashSet<(String, String)>,
    /// Highest number used per verse tag letter (`next_verse_number`).
    max_number: HashMap<char, u32>,
}

/// Longest copyright / comments text built from a file's lines; real ones are a few lines.
/// Each addition first searches what is there, so an unbounded one would make a file of a
/// million comment lines take hours.
const MAX_NOTE_TEXT: usize = 64 * 1024;
/// How many "Words by" / "Music:" prefixes in one credit line are split out (see
/// `check_for_author_prefix`).
const MAX_AUTHOR_PREFIX_DEPTH: usize = 6;

impl SongBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_verses(&self) -> bool {
        !self.verses.is_empty()
    }

    /// First verse's text (ChordPro uses it as the title when there's none).
    pub fn first_verse_text(&self) -> Option<&str> {
        self.verses.first().map(|v| v.1.as_str())
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn add_comment(&mut self, comment: &str) {
        if self.comments.len() > MAX_NOTE_TEXT || self.comments.contains(comment) {
            return;
        }
        if !comment.is_empty() {
            self.comments.push_str(comment.trim());
            self.comments.push('\n');
        }
    }

    pub fn add_copyright(&mut self, copyright: &str) {
        if self.copyright.len() > MAX_NOTE_TEXT || self.copyright.contains(copyright) {
            return;
        }
        if !self.copyright.is_empty() {
            self.copyright.push(' ');
        }
        self.copyright.push_str(copyright);
    }

    pub fn add_author(&mut self, name: &str, author_type: &str) {
        let entry = (name.to_string(), author_type.to_string());
        if self.author_set.insert(entry.clone()) {
            self.authors.push(entry);
        }
    }

    /// OpenLP's `_check_for_author_prefix`: "Words by X", "Music: Y", ... anywhere in the text.
    fn check_for_author_prefix(&mut self, author: &str, default_type: &str, depth: usize) -> bool {
        // Each prefix found splits the text and checks both halves again. A crafted line of
        // a million "Words: " would recurse a million levels (OpenLP stops with a
        // RecursionError; here the stack would overflow and take the server down), so only a
        // few levels are looked at: real credits have one or two prefixes.
        if depth >= MAX_AUTHOR_PREFIX_DEPTH {
            return false;
        }
        const MUSIC: &[&str] = &[
            "music by", "music:", "arranged by", "arranged:", "composed by", "composer:", "музика:", "музика от",
            "композитор:", "аранжимент:",
        ];
        const WORDS: &[&str] = &[
            "words by", "words:", "lyrics by", "lyrics:", "written by", "writer:", "authored by", "author:", "текст:",
            "текст от", "думи:", "автор:",
        ];
        const TRANSLATION: &[&str] = &["translated by", "translation:", "превод:", "превод от", "преведено от", "превел:"];
        let chars: Vec<char> = author.chars().collect();
        let lower = lower_chars(author);
        for (prefixes, ty) in [(MUSIC, "music"), (WORDS, "words"), (TRANSLATION, "translation")] {
            for prefix in prefixes {
                let Some(idx) = find_ci(&lower, prefix) else { continue };
                let plen = prefix.chars().count();
                let after: String = chars[idx + plen..].iter().collect();
                if idx == 0 {
                    self.parse_author_at(after.trim(), ty, depth + 1);
                } else {
                    let before: String = chars[..idx].iter().collect();
                    self.parse_author_at(before.trim(), default_type, depth + 1);
                    self.parse_author_at(after.trim(), ty, depth + 1);
                }
                return true;
            }
        }
        false
    }

    /// OpenLP's `parse_author`: split on commas, then on ';', '&', ' and ', '/', '|'
    /// ("John and Mary Smith" becomes "John Smith" + "Mary Smith").
    pub fn parse_author(&mut self, text: &str, author_type: &str) {
        self.parse_author_at(text, author_type, 0);
    }

    fn parse_author_at(&mut self, text: &str, author_type: &str, depth: usize) {
        if self.check_for_author_prefix(text, author_type, depth) {
            return;
        }
        for author in text.split(',') {
            let parts = split_author_separators(author);
            for i in 0..parts.len() {
                let mut a = parts[i].trim().to_string();
                if !a.contains(' ') && i < parts.len() - 1 {
                    let next_last = parts[i + 1].trim().rsplit(' ').next().unwrap_or("").to_string();
                    a = format!("{a} {next_last}");
                }
                if let Some(stripped) = a.strip_suffix('.') {
                    a = stripped.to_string();
                }
                if !a.is_empty() {
                    self.add_author(&a, author_type);
                }
            }
        }
    }

    /// OpenLP's `parse_song_book_name_and_number`: "Spring Harvest 1997 No. 34" → book + number.
    pub fn parse_song_book_name_and_number(&mut self, book_and_number: &str) {
        let s = book_and_number.trim();
        if s.is_empty() {
            return;
        }
        let s = s.replace("No.", " ");
        if s.contains(' ') {
            let parts: Vec<&str> = s.split(' ').collect();
            self.song_book_name = parts[..parts.len() - 1].join(" ");
            self.song_number = parts[parts.len() - 1].trim_matches(|c| c == '(' || c == ')').to_string();
        } else {
            // 'ABC123.' -> name 'ABC', number '123'
            let chars: Vec<char> = s.chars().collect();
            let last_non_digit_then_digits = (0..chars.len()).rev().find(|&i| {
                !chars[i].is_ascii_digit() && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit())
            });
            if let Some(i) = last_non_digit_then_digits {
                self.song_book_name = chars[..=i].iter().collect();
                self.song_number = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
            } else if chars.first().is_some_and(|c| c.is_ascii_digit()) {
                self.song_number = chars.iter().take_while(|c| c.is_ascii_digit()).collect();
            } else {
                self.song_book_name = s.to_string();
            }
        }
    }

    /// OpenLP's `add_verse`: a verse identical to an earlier one only adds to the verse order;
    /// `verse_def` "v"/"c" gets the next number, "v3" keeps its own.
    pub fn add_verse(&mut self, verse_text: &str, verse_def: &str, lang: Option<&str>) {
        if let Some(old_def) = self.verse_by_text.get(verse_text.trim()) {
            self.verse_order_list_generated.push(old_def.clone());
            self.verse_order_list_generated_useful = true;
            return;
        }
        let verse_def = if verse_def.is_empty() { "v" } else { verse_def };
        let first = verse_def.chars().next().unwrap();
        let count = self.verse_counts.entry(first).or_insert(0);
        *count += 1;
        let mut def = verse_def.to_string();
        if verse_def.chars().count() == 1 {
            def.push_str(&count.to_string());
        } else if let Ok(n) = verse_def[first.len_utf8()..].parse::<u32>() {
            if n > *count {
                *count = n;
            }
        }
        if let Some(n) = def.strip_prefix(first).and_then(|n| n.parse::<u32>().ok()) {
            let m = self.max_number.entry(first).or_insert(0);
            *m = (*m).max(n);
        }
        self.verse_by_text.entry(verse_text.trim().to_string()).or_insert_with(|| def.clone());
        self.verses.push((def.clone(), verse_text.trim_end().to_string(), lang.map(String::from)));
        if self.in_generated_order.insert(def.clone()) {
            self.verse_order_list_generated.push(def);
        }
    }

    /// The next free number for verses of this type ('v', 'c', ...): one more than the highest
    /// number used so far.
    pub fn next_verse_number(&self, tag: char) -> u32 {
        self.max_number.get(&tag).copied().unwrap_or(0).saturating_add(1)
    }

    /// OpenLP's `repeat_verse`.
    pub fn repeat_verse(&mut self, verse_def: Option<&str>) {
        if self.verse_order_list_generated.is_empty() {
            return;
        }
        match verse_def {
            Some(d) => {
                let d = if d.chars().count() == 1 { format!("{d}1") } else { d.to_string() };
                if self.in_generated_order.contains(&d) {
                    self.verse_order_list_generated.push(d);
                }
            }
            None => {
                let last = self.verse_order_list_generated.last().cloned().unwrap();
                self.verse_order_list_generated.push(last);
            }
        }
        self.verse_order_list_generated_useful = true;
    }

    pub fn check_complete(&self) -> bool {
        !self.title.is_empty() && !self.verses.is_empty()
    }

    /// OpenLP's `finish`: the finished song (and a clean builder), or None when the title or
    /// verses are missing.
    pub fn finish(&mut self) -> Option<ImportedSong> {
        if !self.check_complete() {
            self.reset();
            return None;
        }
        let mut changed_to_other: HashMap<String, String> = HashMap::new();
        let mut other_count = 1;
        let mut verses = Vec::new();
        for (def, text, lang) in &self.verses {
            let first = def.chars().next().unwrap_or('v').to_ascii_lowercase();
            let (tag, label) = if VERSE_TAGS.contains(&first) {
                (first, def.chars().skip(1).collect::<String>())
            } else {
                let new_def = format!("o{other_count}");
                changed_to_other.insert(def.clone(), new_def.clone());
                other_count += 1;
                ('o', new_def[1..].to_string())
            };
            verses.push(ImportedVerse { verse_type: tag.to_string(), label, text: normalize_str(text), lang: lang.clone() });
        }
        let mut order = self.verse_order_list.clone();
        if order.is_empty() && self.verse_order_list_generated_useful {
            order = self.verse_order_list_generated.clone();
        }
        let order: Vec<String> = order.iter().map(|v| changed_to_other.get(v).cloned().unwrap_or_else(|| v.clone())).collect();
        let song = ImportedSong {
            title: self.title.clone(),
            alternate_title: Some(self.alternate_title.clone()),
            authors: self.authors.iter().map(|(n, t)| ImportedAuthor { name: n.clone(), author_type: t.clone() }).collect(),
            topics: self.topics.iter().filter(|t| !t.is_empty()).cloned().collect(),
            songbooks: if self.song_book_name.is_empty() {
                Vec::new()
            } else {
                vec![SongbookEntry { name: self.song_book_name.clone(), entry: self.song_number.clone() }]
            },
            copyright: Some(self.copyright.clone()),
            comments: Some(self.comments.clone()),
            ccli_number: Some(self.ccli_number.clone()),
            theme_name: Some(self.theme_name.clone()),
            verses,
            verse_order: Some(order.join(" ")),
            raw_lyrics: None,
        };
        self.reset();
        Some(song)
    }
}

/// `re.split(r';|&| and |/|\|', s)`
fn split_author_separators(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if rest.starts_with(" and ") {
            parts.push(std::mem::take(&mut cur));
            rest = &rest[5..];
            continue;
        }
        let c = rest.chars().next().unwrap();
        if matches!(c, ';' | '&' | '/' | '|') {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    parts.push(cur);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_like_openlp() {
        assert_eq!(normalize_str("a  \r\n  b\t\tc\u{2019}s \u{2014} d\u{0c}e\u{07}"), "a \n b c's - d\n\ne");
        assert_eq!(normalize_str("line one \nline two"), "line one\nline two");
    }

    #[test]
    fn repeated_verses_fold_into_order_and_numbering() {
        let mut b = SongBuilder::new();
        b.title = "Song".into();
        b.add_verse("Verse one", "v", None);
        b.add_verse("Chorus", "c", None);
        b.add_verse("Verse two", "v", None);
        b.add_verse("Chorus", "c", None);
        b.add_verse("Tag line", "t", None);
        let s = b.finish().unwrap();
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "c1", "v2", "o1"]);
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1 o1"));
        assert!(!b.check_complete());
    }

    #[test]
    fn no_order_when_nothing_repeats() {
        let mut b = SongBuilder::new();
        b.title = "Song".into();
        b.add_verse("a", "v", None);
        b.add_verse("b", "c", None);
        assert_eq!(b.finish().unwrap().verse_order.as_deref(), Some(""));
    }

    #[test]
    fn parses_authors_like_openlp() {
        let mut b = SongBuilder::new();
        b.parse_author("John and Mary Smith", "");
        b.parse_author("Words by Иван Петров & Георги Иванов", "");
        b.parse_author("Пол Балош, Ленни Леблан.", "");
        b.parse_author("Ivan Ivanov Music: Stoyan Stoyanov", "");
        let names: Vec<(String, String)> = b.authors.clone();
        assert_eq!(
            names,
            vec![
                ("John Smith".into(), "".into()),
                ("Mary Smith".into(), "".into()),
                ("Иван Петров".into(), "words".into()),
                ("Георги Иванов".into(), "words".into()),
                ("Пол Балош".into(), "".into()),
                ("Ленни Леблан".into(), "".into()),
                ("Ivan Ivanov".into(), "".into()),
                ("Stoyan Stoyanov".into(), "music".into()),
            ]
        );
    }

    #[test]
    fn songbook_name_and_number() {
        let mut b = SongBuilder::new();
        b.parse_song_book_name_and_number("Spring Harvest 1997 No. 34");
        assert_eq!((b.song_book_name.as_str(), b.song_number.as_str()), ("Spring Harvest 1997  ", "34"));
        let mut b = SongBuilder::new();
        b.parse_song_book_name_and_number("NRH231");
        assert_eq!((b.song_book_name.as_str(), b.song_number.as_str()), ("NRH", "231"));
        let mut b = SongBuilder::new();
        b.parse_song_book_name_and_number("Песнарка (12)");
        assert_eq!((b.song_book_name.as_str(), b.song_number.as_str()), ("Песнарка", "12"));
    }
}
