//! Suggesting which library song a Planning Center song is, so the operator can link the two.
//!
//! Real Planning Center titles look like `248. ИЗГРЯВА ЗОРАТА`, `79.MРАЗЕН И СЪДЕН` (a Latin "M"
//! in a Cyrillic word) or `100.  С ЛЮБОВ И СИЛА`, while the library has `79-mrazen-i-syden` in
//! songbook "Песни" as entry 79, `ИЗГРЯВА ЗОРАТА` as "Песни 248", and an unrelated `248` in
//! another book ("Песнарка 248"). So a candidate is found by:
//!
//! * the same CCLI number (as before),
//! * the leading number of the Planning Center title as a songbook entry (any book), but only
//!   when the titles agree as well: different books number differently,
//! * a tolerant title comparison: both titles are folded to one Latin spelling (Cyrillic
//!   transliterated, Latin look-alikes inside Cyrillic words turned back into Cyrillic, the
//!   slug spellings `tz`/`ts`, `q`/`ya`, `j`/`y` and `ъ` as `a` or `y` made equal), compared by
//!   edit distance and by word containment (`215-shte-hvalq-svqtoto` is the start of
//!   `ЩЕ ХВАЛЯ СВЯТОТО ТИ ИМЕ`). The title, the alternate title and the first lyrics line are
//!   all tried (songs titled by slug usually start with a title slide in Cyrillic),
//! * the lyrics, when Planning Center has them: word overlap, plus OpenLP's own duplicate test
//!   (`compare::probably_equal`) for a Planning Center text that is only part of the song.
//!   They confirm a candidate, push down one whose words have nothing in common, and find a
//!   song by its lyrics alone when nothing else did.
//!
//! Bilingual copies (`en_185-…`, or in the "Английски текст" book) rank just below the plain
//! song, so they show as alternatives. Nothing here links anything: the operator confirms.

use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

use super::compare;

/// A Planning Center song to find in the library.
#[derive(Debug, Clone, Default)]
pub struct PcoQuery {
    pub title: String,
    pub ccli: Option<String>,
    /// The song's lyrics as OpenLP `search_lyrics` (see `xml::openlp_search_lyrics`); may be empty.
    pub lyrics: String,
}

/// One suggested library song.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LibraryCandidate {
    pub song_id: i64,
    pub title: String,
    /// The songbook entry that matched (or the song's first one), e.g. "Песни 79"; may be empty.
    pub songbook: String,
    /// 0..1
    pub score: f32,
    /// Good enough for "link all suggestions".
    pub strong: bool,
    /// What agreed: "ccli", "songbook", "title", "lyrics".
    pub reasons: Vec<String>,
}

/// Below this a candidate is not shown at all.
pub const MIN_SCORE: f32 = 0.5;
/// From this score a suggestion is "strong" (offered by "link all suggestions").
pub const STRONG_SCORE: f32 = 0.75;

struct LocalSong {
    id: i64,
    title: String,
    books: Vec<(String, String)>,
    /// Folded titles to compare with: title (number and `en_` removed), alternate title, first line.
    keys: Vec<String>,
    /// Leading number of the title, used only when the song has no songbook entry.
    title_number: Option<String>,
    ccli: String,
    bilingual: bool,
    lyrics_lc: String,
}

/// Library songs and their folded titles, read once for a batch of queries.
pub struct LibraryIndex {
    songs: Vec<LocalSong>,
    by_entry: HashMap<String, Vec<usize>>,
    /// Lyrics words per song, built on first use.
    words: Vec<Option<HashMap<String, u32>>>,
}

impl LibraryIndex {
    /// Reads `songs_meta` / `songs_books_idx` of the in-memory search index.
    pub fn load(fts: &Connection, with_lyrics: bool) -> rusqlite::Result<Self> {
        let mut books: HashMap<i64, Vec<(String, String)>> = HashMap::new();
        {
            let mut st = fts.prepare("SELECT song_id, book_name, entry FROM songs_books_idx ORDER BY rowid")?;
            let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            for (id, name, entry) in rows.flatten() {
                books.entry(id).or_default().push((name, entry));
            }
        }
        let sql = if with_lyrics {
            "SELECT song_id, title, COALESCE(alternate_title, ''), snippet, ccli, lyrics_lc FROM songs_meta ORDER BY song_id"
        } else {
            "SELECT song_id, title, COALESCE(alternate_title, ''), snippet, ccli, '' FROM songs_meta ORDER BY song_id"
        };
        let mut st = fts.prepare(sql)?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut songs = Vec::new();
        for (id, title, alt, snippet, ccli, lyrics_lc) in rows.flatten() {
            let b = books.remove(&id).unwrap_or_default();
            songs.push(LocalSong::new(id, title, &alt, &snippet, ccli, b, lyrics_lc));
        }
        Ok(Self::from_songs(songs))
    }

    fn from_songs(songs: Vec<LocalSong>) -> Self {
        let mut by_entry: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, s) in songs.iter().enumerate() {
            let mut nums: Vec<String> = s.books.iter().filter_map(|(_, e)| normalize_number(e)).collect();
            if nums.is_empty() {
                nums.extend(s.title_number.clone());
            }
            nums.dedup();
            for n in nums {
                by_entry.entry(n).or_default().push(i);
            }
        }
        let n = songs.len();
        Self { songs, by_entry, words: vec![None; n] }
    }

    fn words_of(&mut self, i: usize) -> &HashMap<String, u32> {
        if self.words[i].is_none() {
            let clean = local_search_lyrics(&self.songs[i].lyrics_lc);
            self.words[i] = Some(word_bag(&clean));
        }
        self.words[i].as_ref().unwrap()
    }

    /// Up to `max` candidates per query, best first.
    pub fn suggest(&mut self, queries: &[PcoQuery], max: usize) -> Vec<Vec<LibraryCandidate>> {
        queries.iter().map(|q| self.suggest_one(q, max)).collect()
    }

    fn suggest_one(&mut self, q: &PcoQuery, max: usize) -> Vec<LibraryCandidate> {
        let folded_title = fold_homoglyphs(&q.title);
        let (number, rest) = split_leading_number(&folded_title);
        let number = number.and_then(|n| normalize_number(&n));
        let key = fold_title(&rest);
        let ccli = q.ccli.as_deref().map(str::trim).filter(|c| !c.is_empty() && *c != "0").map(str::to_string);
        let q_words = if q.lyrics.trim().is_empty() { HashMap::new() } else { word_bag(&q.lyrics) };

        let numbered: HashSet<usize> = number
            .as_ref()
            .and_then(|n| self.by_entry.get(n))
            .map(|v| v.iter().copied().collect())
            .unwrap_or_default();

        struct Scored {
            idx: usize,
            score: f32,
            reasons: Vec<&'static str>,
            book_hit: bool,
        }
        let mut scored: Vec<Scored> = Vec::new();
        for i in 0..self.songs.len() {
            let s = &self.songs[i];
            let by_number = numbered.contains(&i);
            let same_ccli = ccli.as_deref().is_some_and(|c| s.ccli == c);
            // Cheap pruning: without a number or CCLI hit, a much shorter/longer title can't match.
            let tsim = if key.is_empty() {
                0.0
            } else if by_number || same_ccli {
                s.keys.iter().map(|k| title_similarity(&key, k)).fold(0.0, f32::max)
            } else {
                s.keys
                    .iter()
                    .filter(|k| length_ratio(&key, k) >= 0.5)
                    .map(|k| title_similarity(&key, k))
                    .fold(0.0, f32::max)
            };
            let mut reasons = Vec::new();
            let mut score: f32 = 0.0;
            let mut number_only = false;
            if same_ccli {
                score = 1.0;
                reasons.push("ccli");
            }
            if by_number {
                if tsim >= 0.6 {
                    score = score.max(0.8 + 0.2 * tsim);
                    reasons.extend(["songbook", "title"]);
                } else {
                    number_only = true;
                }
            } else if tsim >= 0.75 {
                score = score.max(0.85 * tsim);
                reasons.push("title");
            }
            if score == 0.0 && !number_only && q_words.is_empty() {
                continue;
            }
            scored.push(Scored { idx: i, score, reasons, book_hit: by_number });
        }

        // Lyrics: confirm, contradict, or (with nothing else found) find.
        if !q_words.is_empty() {
            let best_so_far = scored.iter().map(|c| c.score).fold(0.0, f32::max);
            for c in scored.iter_mut() {
                let (dice, total_words) = {
                    let words = self.words_of(c.idx);
                    (word_dice(&q_words, words), words.values().sum::<u32>())
                };
                if total_words == 0 {
                    continue;
                }
                let worth_difflib = c.score > 0.0 || c.book_hit || dice >= 0.3;
                let similar = dice >= 0.5
                    || (worth_difflib && probably_equal_texts(&q.lyrics, &local_search_lyrics(&self.songs[c.idx].lyrics_lc)));
                if similar {
                    if c.score > 0.0 {
                        c.score = (c.score + 0.1).min(1.0);
                    } else if c.book_hit {
                        c.score = 0.8;
                        c.reasons.push("songbook");
                    } else if dice >= 0.6 && best_so_far < STRONG_SCORE {
                        c.score = 0.5 + 0.3 * ((dice - 0.6) / 0.4).min(1.0);
                    }
                    if c.score > 0.0 {
                        c.reasons.push("lyrics");
                    }
                } else if c.score > 0.0 && !c.reasons.contains(&"ccli") && dice < 0.15 && total_words >= 6 {
                    // The words have nothing in common: a different song under a similar title.
                    c.score -= 0.3;
                }
            }
        }

        let mut out: Vec<LibraryCandidate> = scored
            .into_iter()
            .filter_map(|c| {
                let s = &self.songs[c.idx];
                let mut score = c.score;
                if score <= 0.0 {
                    return None;
                }
                if s.bilingual {
                    score -= 0.05;
                }
                let score = score.clamp(0.0, 1.0);
                if score < MIN_SCORE {
                    return None;
                }
                let songbook = number
                    .as_ref()
                    .filter(|_| c.book_hit)
                    .and_then(|n| {
                        let hit = |(b, e): &&(String, String)| normalize_number(e).as_ref() == Some(n) && !is_bilingual_book(b);
                        s.books.iter().find(hit).or_else(|| s.books.iter().find(|(_, e)| normalize_number(e).as_ref() == Some(n)))
                    })
                    .or_else(|| s.books.iter().find(|(b, _)| !is_bilingual_book(b)))
                    .or_else(|| s.books.first())
                    .map(|(b, e)| if e.trim().is_empty() { b.clone() } else { format!("{} {}", b, e.trim()) })
                    .unwrap_or_default();
                let mut reasons: Vec<String> = Vec::new();
                for r in c.reasons {
                    if !reasons.iter().any(|x| x == r) {
                        reasons.push(r.to_string());
                    }
                }
                Some(LibraryCandidate {
                    song_id: s.id,
                    title: s.title.clone(),
                    songbook,
                    score: (score * 100.0).round() / 100.0,
                    strong: score >= STRONG_SCORE,
                    reasons,
                })
            })
            .collect();
        out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal).then(a.song_id.cmp(&b.song_id)));
        out.truncate(max);
        out
    }
}

impl LocalSong {
    fn new(id: i64, title: String, alt: &str, snippet: &str, ccli: String, books: Vec<(String, String)>, lyrics_lc: String) -> Self {
        let (bilingual_title, bare) = strip_bilingual_prefix(&title);
        let folded = fold_homoglyphs(bare);
        let (title_number, rest) = split_leading_number(&folded);
        let mut keys = Vec::new();
        for k in [fold_title(&rest), fold_title(&split_leading_number(&fold_homoglyphs(alt)).1), first_line_key(snippet)] {
            if !k.is_empty() && !keys.contains(&k) {
                keys.push(k);
            }
        }
        let bilingual = bilingual_title || books.iter().any(|(b, _)| is_bilingual_book(b));
        Self {
            id,
            title,
            books,
            keys,
            title_number: title_number.and_then(|n| normalize_number(&n)),
            ccli: ccli.trim().to_string(),
            bilingual,
            lyrics_lc,
        }
    }
}

fn is_bilingual_book(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("англ") || n.contains("english")
}

fn strip_bilingual_prefix(title: &str) -> (bool, &str) {
    let t = title.trim_start();
    if t.len() > 3 && t.is_char_boundary(3) && t[..3].eq_ignore_ascii_case("en_") {
        (true, &t[3..])
    } else {
        (false, t)
    }
}

/// The first lyrics line as a title key: chords and a leading verse number ("1. ") removed.
fn first_line_key(snippet: &str) -> String {
    let line = crate::xml::strip_chords(snippet);
    let line = crate::xml::remove_format_tags(&line);
    fold_title(&split_leading_number(&fold_homoglyphs(&line)).1)
}

/// "079" -> "79"; None for anything that isn't a number.
fn normalize_number(s: &str) -> Option<String> {
    let t = s.trim().trim_start_matches('#').trim();
    if t.is_empty() || t.len() > 6 || !t.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = t.trim_start_matches('0');
    Some(if n.is_empty() { "0".to_string() } else { n.to_string() })
}

/// "79.MРАЗЕН" -> (Some("79"), "MРАЗЕН"); "248" -> (Some("248"), ""); "ЙЕШУА" -> (None, "ЙЕШУА").
pub fn split_leading_number(title: &str) -> (Option<String>, String) {
    let t = title.trim_start();
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 4 {
        return (None, t.to_string());
    }
    let after = &t[digits.len()..];
    // A number glued to a word ("3D", "1000x") is part of the title.
    if after.chars().next().is_some_and(|c| c.is_alphabetic()) {
        return (None, t.to_string());
    }
    let rest = after.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ')' | '-' | ':' | '#' | '_' | '–' | '—' | ','));
    (Some(digits), rest.trim().to_string())
}

/// Latin letters that look like Cyrillic ones, inside a word that has Cyrillic letters, become
/// those Cyrillic letters ("MРАЗЕН" with a Latin M -> "МРАЗЕН").
pub fn fold_homoglyphs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut word: Vec<char> = Vec::new();
    let flush = |word: &mut Vec<char>, out: &mut String| {
        if word.iter().any(|c| is_cyrillic(*c)) {
            out.extend(word.iter().map(|&c| latin_lookalike(c).unwrap_or(c)));
        } else {
            out.extend(word.iter());
        }
        word.clear();
    };
    for c in s.chars() {
        if c.is_alphabetic() {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn is_cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&c)
}

fn latin_lookalike(c: char) -> Option<char> {
    Some(match c {
        'A' => 'А',
        'B' => 'В',
        'C' => 'С',
        'E' => 'Е',
        'H' => 'Н',
        'K' => 'К',
        'M' => 'М',
        'O' => 'О',
        'P' => 'Р',
        'T' => 'Т',
        'X' => 'Х',
        'Y' => 'У',
        'a' => 'а',
        'c' => 'с',
        'e' => 'е',
        'o' => 'о',
        'p' => 'р',
        'x' => 'х',
        'y' => 'у',
        'k' => 'к',
        _ => return None,
    })
}

fn translit(c: char) -> Option<&'static str> {
    Some(match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "g",
        'д' => "d",
        'е' | 'э' => "e",
        'ж' => "zh",
        'з' => "z",
        'и' | 'ѝ' | 'і' => "i",
        'й' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "h",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "sht",
        'ъ' => "a",
        'ь' => "y",
        'ю' => "yu",
        'я' => "ya",
        'ё' => "yo",
        'ы' => "y",
        _ => return None,
    })
}

/// One Latin spelling for a title, so slugs and Cyrillic titles compare: lowercase, Cyrillic
/// transliterated, slug variants made equal, punctuation to single spaces.
pub fn fold_title(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut latin = String::with_capacity(lower.len() + 8);
    for c in lower.chars() {
        match translit(c) {
            Some(t) => latin.push_str(t),
            None => latin.push(c),
        }
    }
    // Slug spellings: "tzaruva"/"tsaruva", "hvalq"/"hvalya", "moj"/"moy", "iu"/"yu".
    let latin = latin
        .replace("tz", "ts")
        .replace('j', "y")
        .replace('q', "ya")
        .replace('w', "v")
        .replace('x', "h")
        .replace("ia", "ya")
        .replace("iu", "yu");
    let mut out = String::with_capacity(latin.len());
    let mut gap = true;
    for c in latin.chars() {
        if c.is_alphanumeric() {
            out.push(c);
            gap = false;
        } else if !gap {
            out.push(' ');
            gap = true;
        }
    }
    out.trim_end().to_string()
}

fn length_ratio(a: &str, b: &str) -> f32 {
    let (la, lb) = (a.chars().count() as f32, b.chars().count() as f32);
    if la == 0.0 || lb == 0.0 { 0.0 } else { la.min(lb) / la.max(lb) }
}

/// Edit distance where the letters slugs swap for "ъ"/"й"/"ь" (a, y, i) cost less.
fn weighted_levenshtein(a: &[char], b: &[char]) -> f32 {
    let mut prev: Vec<f32> = (0..=b.len()).map(|j| j as f32).collect();
    let mut cur = vec![0.0f32; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i as f32;
        for j in 1..=b.len() {
            let sub = if a[i - 1] == b[j - 1] {
                0.0
            } else if matches!((a[i - 1], b[j - 1]), ('a', 'y') | ('y', 'a') | ('i', 'y') | ('y', 'i')) {
                0.4
            } else {
                1.0
            };
            cur[j] = (prev[j - 1] + sub).min(prev[j] + 1.0).min(cur[j - 1] + 1.0);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn char_ratio(a: &str, b: &str) -> f32 {
    let (ac, bc): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = ac.len().max(bc.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - weighted_levenshtein(&ac, &bc) / longest as f32
}

/// 0..1 for two folded titles: edit-distance ratio, or (for a title that is a shortened form
/// of the other, all its words found in order-free fashion) a containment score.
pub fn title_similarity(a: &str, b: &str) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let ratio = char_ratio(a, b);
    let (short, long) = if a.chars().count() <= b.chars().count() { (a, b) } else { (b, a) };
    let short_words: Vec<&str> = short.split(' ').collect();
    let long_words: Vec<&str> = long.split(' ').collect();
    let mut contained = 0.0;
    if short_words.len() >= 2
        && short_words
            .iter()
            .all(|w| long_words.iter().any(|l| *l == *w || (w.chars().count() >= 4 && char_ratio(w, l) >= 0.75)))
    {
        contained = 0.6 + 0.3 * length_ratio(short, long);
    }
    ratio.max(contained)
}

/// `songs_meta.lyrics_lc` (plain lyrics, lower case) as OpenLP `search_lyrics`.
fn local_search_lyrics(lyrics_lc: &str) -> String {
    crate::xml::openlp_clean_string(&crate::xml::remove_format_tags(lyrics_lc)).trim().to_string()
}

fn word_bag(text: &str) -> HashMap<String, u32> {
    let mut m = HashMap::new();
    for w in text.split_whitespace() {
        if w.chars().count() < 2 || w.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        *m.entry(fold_homoglyphs(w).to_lowercase()).or_insert(0) += 1;
    }
    m
}

/// Dice coefficient of two word multisets.
fn word_dice(a: &HashMap<String, u32>, b: &HashMap<String, u32>) -> f32 {
    let (ta, tb): (u32, u32) = (a.values().sum(), b.values().sum());
    if ta == 0 || tb == 0 {
        return 0.0;
    }
    let common: u32 = a.iter().map(|(w, n)| (*n).min(*b.get(w).unwrap_or(&0))).sum();
    2.0 * common as f32 / (ta + tb) as f32
}

/// OpenLP's duplicate test between the Planning Center text and a library song.
fn probably_equal_texts(q: &str, local: &str) -> bool {
    if q.is_empty() || local.is_empty() {
        return false;
    }
    // Both must share one alphabet: prepare the pair together.
    let pair = compare::prepare_all(&[q.to_string(), local.to_string()]);
    let mut scratch = compare::Scratch::default();
    compare::probably_equal(&pair[0], &pair[1], &mut scratch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: i64, title: &str, books: &[(&str, &str)], snippet: &str, lyrics: &str) -> LocalSong {
        LocalSong::new(
            id,
            title.to_string(),
            "",
            snippet,
            String::new(),
            books.iter().map(|(b, e)| (b.to_string(), e.to_string())).collect(),
            lyrics.to_lowercase(),
        )
    }

    /// The church's library around the titles of two real plans (Dec 13 and Dec 20, 2026).
    fn library() -> LibraryIndex {
        LibraryIndex::from_songs(vec![
            song(9, "075", &[("Песнарка", "75")], "1. Дръж ме близ при кръста Свой:", "1. Дръж ме близ при кръста Свой: Извор е за мене"),
            song(11, "079", &[("Песнарка", "79")], "1. Той гдето води ще вървя,", "1. Той гдето води ще вървя, Аз уповавам на Христа"),
            song(19, "100-s-lyubov-i-sila", &[("Песни", "100")], "С ЛЮБОВ И СИЛА", "С ЛЮБОВ И СИЛА\nС ЛЮБОВ И СИЛА ПАЗИШ СВОЯ НАРОД"),
            song(67, "138-gospod-tzaruva", &[("Песни", "138")], "ГОСПОД ЦАРУВА", "ГОСПОД ЦАРУВА\nГОСПОД ЦАРУВА, ОБЛЕЧЕН Е С ВЕЛИЧИЕ!"),
            song(79, "149-idvame-pri-tebe-sys-pesen", &[("Песни", "149")], "ИДВАМЕ ПРИ ТЕБЕ С ПЕСЕН", "ИДВАМЕ ПРИ ТЕБЕ С ПЕСЕН"),
            song(124, "185-spasitel-moshten-e-bog", &[("Песни", "185")], "СПАСИТЕЛ МОЩЕН Е БОГ", "СПАСИТЕЛ МОЩЕН Е БОГ\nОТ МИЛОСТ ВСЕКИ СЕ НУЖДАЕ, ОТ ЛЮБОВ НЕПРОМЕНИМА"),
            song(156, "211-az-sam-sazdaden", &[("Песни", "211")], "АЗ СЪМ СЪЗДАДЕН", "АЗ СЪМ СЪЗДАДЕН"),
            song(162, "215-shte-hvalq-svqtoto", &[("Песни", "215")], "ЩЕ ХВАЛЯ СВЯТОТО ТИ ИМЕ", "ЩЕ ХВАЛЯ СВЯТОТО ТИ ИМЕ"),
            song(194, "248", &[("Песнарка", "248")], "1. [G]Милостта блещи от [C]горе,", "1. Милостта блещи от горе, От небесния престол"),
            song(332, "75-isus-naj-divno-ime", &[("Песни", "75")], "ИСУС – НАЙ-ДИВНО ИМЕ", "ИСУС – НАЙ-ДИВНО ИМЕ"),
            song(336, "79-mrazen-i-syden", &[("Песни", "79")], "МРАЗЕН И СЪДЕН", "МРАЗЕН И СЪДЕН\nМРАЗЕН И СЪДЕН /2 НЕСПРАВЕДЛИВО, /2 СТРАДАШЕ МНОГО"),
            song(348, "89-ot-nebeto-doyde", &[("Песни", "89")], "ОТ НЕБЕТО ДОЙДЕ", "ОТ НЕБЕТО ДОЙДЕ"),
            song(361, "en_211-az-sam-sazdaden", &[("Английски текст", "211"), ("Песни", "211")], "[A]АЗ СЪМ СЪЗДАДЕН", "АЗ СЪМ СЪЗДАДЕН Resound in praise"),
            song(464, "en_185-spasitel-moshten-e-bog", &[("Английски текст", "185"), ("Песни", "185")], "СПАСИТЕЛ [C]МОЩЕН Е [G]БОГ", "СПАСИТЕЛ МОЩЕН Е БОГ Mighty to Save"),
            song(469, "ЙЕШУА", &[], "Йешуа!", "Йешуа! Чакам те да дойдеш скоро"),
            song(483, "ЙЕШУА", &[("Песни", "250")], "ЙЕШУА", "ЙЕШУА Йешуа! Чакам те да дойдеш скоро"),
            song(484, "ИЗГРЯВА ЗОРАТА", &[("Песни", "248")], "[C]ИЗГРЯВА ЗОРАТА И [F]ПЕЕ", "ИЗГРЯВА ЗОРАТА И ПЕЕ ЗЕМЯТА ХВАЛА"),
        ])
    }

    fn q(title: &str) -> PcoQuery {
        PcoQuery { title: title.to_string(), ..Default::default() }
    }

    #[test]
    fn real_plan_titles_find_their_library_songs() {
        let mut lib = library();
        let cases: [(&str, i64); 11] = [
            ("248. ИЗГРЯВА ЗОРАТА", 484),
            ("79.MРАЗЕН И СЪДЕН", 336), // Latin "M"
            ("185. СПАСИТЕЛ МОЩЕН Е БОГ", 124),
            ("89. ОТ НЕБЕТО ДОЙДЕ", 348),
            ("138.ГОСПОД ЦАРУВА", 67),
            ("149. ИДВАМЕ ПРИ ТЕБЕ С ПЕСЕН", 79),
            ("211. АЗ СЪМ СЪЗДАДЕН", 156),
            ("100.  С ЛЮБОВ И СИЛА", 19),
            ("75. ИСУС НАЙ-ДИВНО ИМЕ", 332),
            ("250. ЙЕШУА", 483),
            ("215.ЩЕ ХВАЛЯ СВЯТОТО ТИ ИМЕ", 162),
        ];
        for (title, want) in cases {
            let got = lib.suggest(&[q(title)], 3).remove(0);
            let top = got.first().unwrap_or_else(|| panic!("{title}: nothing suggested"));
            assert_eq!(top.song_id, want, "{title}: {got:?}");
            assert!(top.strong, "{title}: {top:?}");
            // Another book's song with the same number is never offered on the number alone.
            assert!(!got.iter().any(|c| [9, 11, 194].contains(&c.song_id)), "{title}: {got:?}");
        }
    }

    #[test]
    fn bilingual_copy_and_same_title_are_alternatives() {
        let mut lib = library();
        let got = lib.suggest(&[q("185. СПАСИТЕЛ МОЩЕН Е БОГ")], 3).remove(0);
        assert_eq!(got.iter().map(|c| c.song_id).collect::<Vec<_>>(), vec![124, 464]);
        assert_eq!(got[0].songbook, "Песни 185");
        assert_eq!(got[1].songbook, "Песни 185", "the matching entry, not the English book");
        let got = lib.suggest(&[q("250. ЙЕШУА")], 3).remove(0);
        assert_eq!(got.iter().map(|c| c.song_id).collect::<Vec<_>>(), vec![483, 469]);
        // Without the number both are equally good: still both offered.
        let got = lib.suggest(&[q("ЙЕШУА")], 3).remove(0);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn lyrics_confirm_and_find() {
        let mut lib = library();
        let lyrics = crate::xml::openlp_clean_string("МРАЗЕН И СЪДЕН 2 НЕСПРАВЕДЛИВО 2 СТРАДАШЕ МНОГО 2 НО ТОЙ ПРОСТИ");
        // An unknown title: found by lyrics alone, but not "strong".
        let got = lib.suggest(&[PcoQuery { title: "Нещо друго".into(), ccli: None, lyrics: lyrics.clone() }], 3).remove(0);
        assert_eq!(got.first().map(|c| c.song_id), Some(336), "{got:?}");
        assert_eq!(got[0].reasons, vec!["lyrics"]);
        // A matching title whose lyrics have nothing in common is pushed down.
        let unrelated = crate::xml::openlp_clean_string("Слава на Бога във висините и на земята мир между човеците благоволение");
        let got = lib.suggest(&[PcoQuery { title: "79. МРАЗЕН И СЪДЕН".into(), ccli: None, lyrics: unrelated }], 3).remove(0);
        assert!(got.first().is_none_or(|c| !c.strong), "{got:?}");
    }

    #[test]
    fn ccli_wins() {
        let mut lib = LibraryIndex::from_songs(vec![LocalSong::new(5, "Other".into(), "", "", "123".into(), vec![], String::new())]);
        let got = lib.suggest(&[PcoQuery { title: "Something".into(), ccli: Some("123".into()), lyrics: String::new() }], 3).remove(0);
        assert_eq!(got[0].song_id, 5);
        assert_eq!(got[0].reasons, vec!["ccli"]);
    }

    #[test]
    fn folding() {
        assert_eq!(fold_homoglyphs("79.MРАЗЕН"), "79.МРАЗЕН");
        assert_eq!(fold_homoglyphs("Mighty МРАЗЕН"), "Mighty МРАЗЕН");
        assert_eq!(split_leading_number("100.  С ЛЮБОВ"), (Some("100".into()), "С ЛЮБОВ".into()));
        assert_eq!(split_leading_number("248"), (Some("248".into()), String::new()));
        assert_eq!(split_leading_number("3D Song"), (None, "3D Song".into()));
        assert_eq!(fold_title("МРАЗЕН И СЪДЕН"), "mrazen i saden");
        assert_eq!(fold_title("mrazen-i-syden"), "mrazen i syden");
        assert_eq!(fold_title("ГОСПОД ЦАРУВА"), fold_title("gospod-tzaruva"));
        assert_eq!(fold_title("ЩЕ ХВАЛЯ"), fold_title("shte-hvalq"));
        assert!(title_similarity("mrazen i saden", "mrazen i syden") > 0.9);
        assert!(title_similarity("shte hvalya svyatoto ti ime", "shte hvalya svyatoto") > 0.75);
        assert!(title_similarity("izgryava zorata", "milostta bleshti ot gore") < 0.5);
        assert_eq!(normalize_number("079"), Some("79".into()));
    }
}
