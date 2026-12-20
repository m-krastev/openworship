use anyhow::Result;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::model::{BibleInfo, BibleLayoutStyle, BibleVerseRef, BookInfo, SectionType, ServiceItem, ServiceItemKind, Slide};

#[derive(Debug, Clone)]
struct LoadedBible {
    info: BibleInfo,
    path: PathBuf,
    books: Vec<BookInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRef {
    pub book_query: String,
    pub chapter: i64,
    pub start_verse: Option<i64>,
    pub end_verse: Option<i64>,
}

pub struct BibleStore {
    bibles: Vec<LoadedBible>,
    by_id: HashMap<String, usize>,
}

impl BibleStore {
    pub fn open(bibles_dir: &Path) -> Result<Self> {
        let mut bibles = Vec::new();
        let mut by_id = HashMap::new();

        if bibles_dir.exists() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(bibles_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.eq_ignore_ascii_case("sqlite"))
                        .unwrap_or(false)
                })
                .collect();
            entries.sort();

            for path in entries {
                let file_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string();
                if file_name.eq_ignore_ascii_case("alternative_book_names.sqlite") {
                    continue;
                }
                if let Ok(loaded) = load_bible(&path, &file_name) {
                    let idx = bibles.len();
                    by_id.insert(loaded.info.id.clone(), idx);
                    bibles.push(loaded);
                }
            }
        }

        // Prefer РИ ББД first if present
        bibles.sort_by(|a, b| {
            let a_pref = a.info.name.contains("ББД") || a.info.file_name.contains("ББД");
            let b_pref = b.info.name.contains("ББД") || b.info.file_name.contains("ББД");
            b_pref.cmp(&a_pref).then_with(|| a.info.name.cmp(&b.info.name))
        });
        by_id.clear();
        for (idx, b) in bibles.iter().enumerate() {
            by_id.insert(b.info.id.clone(), idx);
        }

        Ok(Self { bibles, by_id })
    }

    pub fn list(&self) -> Vec<BibleInfo> {
        self.bibles.iter().map(|b| b.info.clone()).collect()
    }

    pub fn default_bible_id(&self) -> Option<String> {
        self.bibles.first().map(|b| b.info.id.clone())
    }

    pub fn books(&self, bible_id: &str) -> Vec<BookInfo> {
        self.by_id
            .get(bible_id)
            .map(|&idx| self.bibles[idx].books.clone())
            .unwrap_or_default()
    }

    /// Lookup a passage by reference string (e.g. "Йоан 3:16-18", "1 Кор 13:4-7", "John 3:16").
    pub fn lookup_reference(&self, bible_id: &str, reference: &str) -> Result<Option<ServiceItem>> {
        self.lookup_reference_styled(bible_id, reference, BibleLayoutStyle::VersePerSlide, 220)
    }

    pub fn lookup_reference_styled(
        &self,
        bible_id: &str,
        reference: &str,
        layout: BibleLayoutStyle,
        max_chars: usize,
    ) -> Result<Option<ServiceItem>> {
        let Some(&idx) = self.by_id.get(bible_id) else {
            return Ok(None);
        };
        let bible = &self.bibles[idx];
        let Some(parsed) = parse_bible_reference(reference) else {
            return Ok(None);
        };
        let Some(book) = resolve_book(&bible.books, &parsed.book_query) else {
            return Ok(None);
        };
        self.fetch_verses(
            bible,
            book,
            parsed.chapter,
            parsed.start_verse,
            parsed.end_verse,
            layout,
            max_chars,
        )
    }

    /// Direct lookup by book_id, chapter, and optional verse range.
    pub fn lookup_by_ids(
        &self,
        bible_id: &str,
        book_id: i64,
        chapter: i64,
        start_verse: Option<i64>,
        end_verse: Option<i64>,
        layout: BibleLayoutStyle,
        max_chars: usize,
    ) -> Result<Option<ServiceItem>> {
        let Some(&idx) = self.by_id.get(bible_id) else {
            return Ok(None);
        };
        let bible = &self.bibles[idx];
        let Some(book) = bible.books.iter().find(|b| b.id == book_id) else {
            return Ok(None);
        };
        self.fetch_verses(bible, book, chapter, start_verse, end_verse, layout, max_chars)
    }

    /// Seamless verse stepping: fetch the verse immediately after (`delta = 1`) or before (`delta = -1`).
    pub fn step_verse(
        &self,
        meta: &BibleVerseRef,
        delta: i64,
    ) -> Result<Option<Slide>> {
        let Some(&idx) = self.by_id.get(&meta.bible_id) else {
            return Ok(None);
        };
        let bible = &self.bibles[idx];
        let conn = open_ro(&bible.path)?;

        // Try same book, same chapter first
        let target_verse = meta.verse + delta;
        if target_verse >= 1 {
            if let Ok(text) = conn.query_row(
                "SELECT text FROM verse WHERE book_id = ?1 AND chapter = ?2 AND verse = ?3 LIMIT 1",
                params![meta.book_id, meta.chapter, target_verse],
                |r| r.get::<_, String>(0),
            ) {
                return Ok(Some(make_verse_slide(
                    &bible.info,
                    meta.book_id,
                    &meta.book_name,
                    meta.chapter,
                    target_verse,
                    text,
                )));
            }
        }

        // Cross chapter boundary
        let next_chapter = meta.chapter + delta;
        if next_chapter >= 1 {
            let query = if delta > 0 {
                "SELECT verse, text FROM verse WHERE book_id = ?1 AND chapter = ?2 ORDER BY verse ASC LIMIT 1"
            } else {
                "SELECT verse, text FROM verse WHERE book_id = ?1 AND chapter = ?2 ORDER BY verse DESC LIMIT 1"
            };
            if let Ok((v_num, text)) = conn.query_row(query, params![meta.book_id, next_chapter], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            }) {
                return Ok(Some(make_verse_slide(
                    &bible.info,
                    meta.book_id,
                    &meta.book_name,
                    next_chapter,
                    v_num,
                    text,
                )));
            }
        }

        // Cross book boundary
        if let Some(book_pos) = bible.books.iter().position(|b| b.id == meta.book_id) {
            let next_pos = book_pos as isize + delta as isize;
            if next_pos >= 0 && (next_pos as usize) < bible.books.len() {
                let next_book = &bible.books[next_pos as usize];
                let query = if delta > 0 {
                    "SELECT chapter, verse, text FROM verse WHERE book_id = ?1 ORDER BY chapter ASC, verse ASC LIMIT 1"
                } else {
                    "SELECT chapter, verse, text FROM verse WHERE book_id = ?1 ORDER BY chapter DESC, verse DESC LIMIT 1"
                };
                if let Ok((ch, v_num, text)) = conn.query_row(query, params![next_book.id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
                }) {
                    return Ok(Some(make_verse_slide(
                        &bible.info,
                        next_book.id,
                        &next_book.name,
                        ch,
                        v_num,
                        text,
                    )));
                }
            }
        }

        Ok(None)
    }

    /// Full-text search inside a Bible translation.
    pub fn search_text(&self, bible_id: &str, query: &str, limit: usize) -> Result<Vec<Slide>> {
        let Some(&idx) = self.by_id.get(bible_id) else {
            return Ok(Vec::new());
        };
        let bible = &self.bibles[idx];
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let conn = open_ro(&bible.path)?;
        let pattern = format!("%{}%", q);
        let mut stmt = conn.prepare(
            "SELECT v.book_id, b.name, v.chapter, v.verse, v.text
             FROM verse v
             JOIN book b ON b.id = v.book_id
             WHERE v.text LIKE ?1
             ORDER BY v.book_id, v.chapter, v.verse
             LIMIT ?2",
        )?;
        let slides = stmt
            .query_map(params![pattern, limit as i64], |r| {
                let book_id: i64 = r.get(0)?;
                let book_name: String = r.get(1)?;
                let chapter: i64 = r.get(2)?;
                let verse: i64 = r.get(3)?;
                let text: String = r.get(4)?;
                Ok(make_verse_slide(
                    &bible.info,
                    book_id,
                    &book_name,
                    chapter,
                    verse,
                    text,
                ))
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(slides)
    }

    fn fetch_verses(
        &self,
        bible: &LoadedBible,
        book: &BookInfo,
        chapter: i64,
        start_verse: Option<i64>,
        end_verse: Option<i64>,
        layout: BibleLayoutStyle,
        max_chars: usize,
    ) -> Result<Option<ServiceItem>> {
        let conn = open_ro(&bible.path)?;
        let rows: Vec<(i64, String)> = match (start_verse, end_verse) {
            (Some(s), Some(e)) => {
                let (lo, hi) = if s <= e { (s, e) } else { (e, s) };
                let mut stmt = conn.prepare(
                    "SELECT verse, text FROM verse
                     WHERE book_id = ?1 AND chapter = ?2 AND verse BETWEEN ?3 AND ?4
                     ORDER BY verse ASC",
                )?;
                let res: Vec<(i64, String)> = stmt
                    .query_map(params![book.id, chapter, lo, hi], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?
                    .filter_map(|r| r.ok())
                    .collect();
                res
            }
            (Some(s), None) => {
                let mut stmt = conn.prepare(
                    "SELECT verse, text FROM verse
                     WHERE book_id = ?1 AND chapter = ?2 AND verse = ?3
                     ORDER BY verse ASC",
                )?;
                let res: Vec<(i64, String)> = stmt
                    .query_map(params![book.id, chapter, s], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .filter_map(|r| r.ok())
                    .collect();
                res
            }
            _ => {
                let mut stmt = conn.prepare(
                    "SELECT verse, text FROM verse
                     WHERE book_id = ?1 AND chapter = ?2
                     ORDER BY verse ASC",
                )?;
                let res: Vec<(i64, String)> = stmt
                    .query_map(params![book.id, chapter], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .filter_map(|r| r.ok())
                    .collect();
                res
            }
        };

        if rows.is_empty() {
            return Ok(None);
        }

        let first_v = rows.first().unwrap().0;
        let last_v = rows.last().unwrap().0;
        let title = if first_v == last_v {
            format!("{} {}:{}", book.name, chapter, first_v)
        } else {
            format!("{} {}:{}-{}", book.name, chapter, first_v, last_v)
        };

        let limit = max_chars.clamp(80, 600);
        let slides = build_bible_slides(&bible.info, book, chapter, &rows, layout, limit);

        Ok(Some(ServiceItem {
            id: uuid::Uuid::new_v4().to_string(),
            kind: ServiceItemKind::Bible,
            title,
            subtitle: Some(bible.info.name.clone()),
            slides,
            notes: String::new(),
            theme_name: None,
            source_id: None,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
        }))
    }
}

fn build_bible_slides(
    bible: &BibleInfo,
    book: &BookInfo,
    chapter: i64,
    rows: &[(i64, String)],
    layout: BibleLayoutStyle,
    max_chars: usize,
) -> Vec<Slide> {
    let mut slides = Vec::new();
    match layout {
        BibleLayoutStyle::VersePerSlide => {
            for (v, raw_text) in rows {
                let chunks = split_text_cleanly(raw_text.trim(), max_chars);
                let total = chunks.len();
                for (ci, chunk) in chunks.into_iter().enumerate() {
                    let mut sl = make_verse_slide(bible, book.id, &book.name, chapter, *v, chunk);
                    if total > 1 {
                        sl.id = format!("{}-p{}", sl.id, ci + 1);
                        sl.tag = format!("{}:{} ({}/{})", chapter, v, ci + 1, total);
                    }
                    slides.push(sl);
                }
            }
        }
        BibleLayoutStyle::VersePerLine | BibleLayoutStyle::Continuous => {
            let sep = if layout == BibleLayoutStyle::VersePerLine { "\n" } else { " " };
            let mut buf = String::new();
            let mut buf_plain_len = 0usize;
            let mut start_v = rows[0].0;
            let mut last_v = rows[0].0;
            let mut slide_idx = 0usize;

            let flush = |slides: &mut Vec<Slide>,
                         buf: &mut String,
                         buf_plain_len: &mut usize,
                         s_v: i64,
                         e_v: i64,
                         idx: &mut usize| {
                if buf.trim().is_empty() {
                    return;
                }
                let reference = if s_v == e_v {
                    format!("{} {}:{}", book.name, chapter, s_v)
                } else {
                    format!("{} {}:{}-{}", book.name, chapter, s_v, e_v)
                };
                let tag = if s_v == e_v {
                    format!("{}:{}", chapter, s_v)
                } else {
                    format!("{}:{}-{}", chapter, s_v, e_v)
                };
                let text = buf.trim().to_string();
                slides.push(Slide {
                    id: format!("bible-{}-{}-{}-{}-{}", bible.id, book.id, chapter, s_v, *idx),
                    tag,
                    openlp_key: None,
                    section_type: SectionType::Bible,
                    text: text.clone(),
                    raw_text: text,
                    footer: Some(format!("{} ({})", reference, bible.name)),
                    verse_ref: Some(reference),
                    bible_meta: Some(BibleVerseRef {
                        bible_id: bible.id.clone(),
                        bible_name: bible.name.clone(),
                        book_id: book.id,
                        book_name: book.name.clone(),
                        chapter,
                        verse: e_v,
                    }),
                });
                buf.clear();
                *buf_plain_len = 0;
                *idx += 1;
            };

            for (v, raw_text) in rows {
                let chunks = split_text_cleanly(raw_text.trim(), max_chars);
                for (ci, chunk) in chunks.into_iter().enumerate() {
                    let prefix = if ci == 0 {
                        format!("{{su}}{}{{/su}} ", v)
                    } else {
                        String::new()
                    };
                    let chunk_len = chunk.chars().count() + if ci == 0 { 3 } else { 0 };
                    if !buf.is_empty() && buf_plain_len + chunk_len > max_chars {
                        flush(&mut slides, &mut buf, &mut buf_plain_len, start_v, last_v, &mut slide_idx);
                        start_v = *v;
                    }
                    if !buf.is_empty() {
                        buf.push_str(sep);
                    } else {
                        start_v = *v;
                    }
                    buf.push_str(&prefix);
                    buf.push_str(&chunk);
                    buf_plain_len += chunk_len;
                    last_v = *v;
                }
            }
            flush(&mut slides, &mut buf, &mut buf_plain_len, start_v, last_v, &mut slide_idx);
        }
    }
    slides
}

/// Split long verse text cleanly into chunks of at most `max_chars` at sentence/clause/word boundaries.
fn split_text_cleanly(text: &str, max_chars: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let remaining = chars.len() - start;
        if remaining <= max_chars {
            out.push(chars[start..].iter().collect::<String>().trim().to_string());
            break;
        }
        let end_limit = start + max_chars;
        // Prefer splitting on sentence punctuation, then clause punctuation, then space
        let min_split = start + (max_chars / 2);
        let split_at = (min_split..end_limit)
            .rev()
            .find(|&i| matches!(chars[i], '.' | '!' | '?' | ';'))
            .map(|i| i + 1)
            .or_else(|| {
                (min_split..end_limit)
                    .rev()
                    .find(|&i| matches!(chars[i], ',' | ':' | '—' | '–'))
                    .map(|i| i + 1)
            })
            .or_else(|| (min_split..end_limit).rev().find(|&i| chars[i].is_whitespace()))
            .unwrap_or(end_limit);

        let piece: String = chars[start..split_at].iter().collect::<String>().trim().to_string();
        if !piece.is_empty() {
            out.push(piece);
        }
        start = split_at;
        while start < chars.len() && chars[start].is_whitespace() {
            start += 1;
        }
    }
    out
}

fn make_verse_slide(
    bible: &BibleInfo,
    book_id: i64,
    book_name: &str,
    chapter: i64,
    verse: i64,
    text: String,
) -> Slide {
    let reference = format!("{} {}:{}", book_name, chapter, verse);
    let clean = text.trim().to_string();
    Slide {
        id: format!("bible-{}-{}-{}-{}", bible.id, book_id, chapter, verse),
        tag: format!("{}:{}", chapter, verse),
        openlp_key: None,
        section_type: SectionType::Bible,
        text: clean.clone(),
        raw_text: clean,
        footer: Some(format!("{} ({})", reference, bible.name)),
        verse_ref: Some(reference),
        bible_meta: Some(BibleVerseRef {
            bible_id: bible.id.clone(),
            bible_name: bible.name.clone(),
            book_id,
            book_name: book_name.to_string(),
            chapter,
            verse,
        }),
    }
}

fn open_ro(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

fn load_bible(path: &Path, file_name: &str) -> Result<LoadedBible> {
    let conn = open_ro(path)?;
    // Verify it's an actual Bible DB with book and verse tables
    let has_tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('book', 'verse')",
        [],
        |r| r.get(0),
    )?;
    if has_tables < 2 {
        anyhow::bail!("Not a Bible database");
    }

    let name = conn
        .query_row(
            "SELECT value FROM metadata WHERE key = 'name' LIMIT 1",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_else(|_| file_name.trim_end_matches(".sqlite").to_string());

    let verse_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM verse", [], |r| r.get(0))
        .unwrap_or(0);

    let mut book_stmt = conn.prepare(
        "SELECT id, COALESCE(book_reference_id, id), name FROM book ORDER BY COALESCE(book_reference_id, id), id",
    )?;
    let mut books: Vec<BookInfo> = book_stmt
        .query_map([], |r| {
            Ok(BookInfo {
                id: r.get(0)?,
                book_reference_id: r.get(1)?,
                name: r.get(2)?,
                chapters: Vec::new(),
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    let mut ch_stmt = conn.prepare("SELECT DISTINCT book_id, chapter FROM verse ORDER BY book_id, chapter")?;
    let mut chapters_by_book: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut rows = ch_stmt.query([])?;
    while let Some(row) = rows.next()? {
        let bid: i64 = row.get(0)?;
        let ch: i64 = row.get(1)?;
        chapters_by_book.entry(bid).or_default().push(ch);
    }
    for b in &mut books {
        if let Some(chs) = chapters_by_book.remove(&b.id) {
            b.chapters = chs;
        }
    }

    let id = file_name.trim_end_matches(".sqlite").to_string();
    Ok(LoadedBible {
        info: BibleInfo {
            id,
            name,
            file_name: file_name.to_string(),
            book_count: books.len(),
            verse_count: verse_count as usize,
        },
        path: path.to_path_buf(),
        books,
    })
}

/// Parse Bulgarian or English Bible references:
/// - "Йоан 3:16"
/// - "1 Кор 13:4-7"
/// - "Псалм 23"
/// - "1Коринтяни 13:4"
/// - "John 3:16-18"
pub fn parse_bible_reference(input: &str) -> Option<ParsedRef> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }

    // Find where the chapter/verse numbers start from the right.
    // A leading book number like "1 Кор 13:4" stays with the book name.
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut num_start = None;

    // Scan from left after skipping any leading digit(s) + optional space/dot (e.g. "1 ", "2.", "3")
    let mut i = 0;
    while i < chars.len() && chars[i].1.is_ascii_digit() {
        i += 1;
    }
    while i < chars.len() && matches!(chars[i].1, ' ' | '.' | '-') {
        i += 1;
    }
    // Now skip book letters until we hit a digit
    while i < chars.len() {
        if chars[i].1.is_ascii_digit() {
            num_start = Some(chars[i].0);
            break;
        }
        i += 1;
    }

    let idx = num_start?;
    let book_query = s[..idx].trim().trim_end_matches('.').trim().to_string();
    if book_query.is_empty() {
        return None;
    }
    let rest = s[idx..].trim();

    // Parse "chapter[:|,| ]start[-|–|—end]"
    let mut parts = rest.split(|c: char| matches!(c, ':' | ',' | ';' | ' ')).filter(|p| !p.is_empty());
    let chapter: i64 = parts.next()?.parse().ok()?;
    let verse_part = parts.next();
    let (start_verse, end_verse) = match verse_part {
        None => (None, None),
        Some(vp) => {
            if let Some((a, b)) = vp.split_once(|c: char| matches!(c, '-' | '–' | '—')) {
                let s_v: i64 = a.trim().parse().ok()?;
                let e_v: i64 = b.trim().parse().ok()?;
                (Some(s_v), Some(e_v))
            } else {
                let s_v: i64 = vp.trim().parse().ok()?;
                (Some(s_v), None)
            }
        }
    };

    Some(ParsedRef {
        book_query,
        chapter,
        start_verse,
        end_verse,
    })
}

fn normalize_book_key(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn resolve_book<'a>(books: &'a [BookInfo], query: &str) -> Option<&'a BookInfo> {
    let q = normalize_book_key(query);
    if q.is_empty() {
        return None;
    }
    // 1. Exact match against book names in this Bible
    if let Some(b) = books.iter().find(|b| normalize_book_key(&b.name) == q) {
        return Some(b);
    }
    // 2. Prefix match against book names in this Bible
    if let Some(b) = books.iter().find(|b| normalize_book_key(&b.name).starts_with(&q)) {
        return Some(b);
    }
    // 3. Bilingual Bulgarian + English canonical alias table -> book_reference_id (1..=66)
    if let Some(ref_id) = alias_to_book_ref_id(&q) {
        if let Some(b) = books.iter().find(|b| b.book_reference_id == ref_id) {
            return Some(b);
        }
    }
    // 4. Contains fallback
    books.iter().find(|b| normalize_book_key(&b.name).contains(&q))
}

fn alias_to_book_ref_id(norm: &str) -> Option<i64> {
    const ALIASES: &[(i64, &[&str])] = &[
        (1, &["бит", "битие", "gen", "genesis"]),
        (2, &["изх", "изход", "ex", "exod", "exodus"]),
        (3, &["лев", "левит", "lev", "leviticus"]),
        (4, &["чис", "числа", "num", "numbers"]),
        (5, &["вт", "втор", "второзаконие", "deut", "deuteronomy"]),
        (6, &["исн", "исуснавин", "josh", "joshua"]),
        (7, &["съд", "съдии", "judg", "judges"]),
        (8, &["рут", "ruth"]),
        (9, &["1цар", "1царе", "1сам", "1sam", "1samuel"]),
        (10, &["2цар", "2царе", "2сам", "2sam", "2samuel"]),
        (11, &["3цар", "1кнц", "1kgs", "1kings"]),
        (12, &["4цар", "2кнц", "2kgs", "2kings"]),
        (13, &["1лет", "1летописи", "1chr", "1chronicles"]),
        (14, &["2лет", "2летописи", "2chr", "2chronicles"]),
        (15, &["езд", "ездра", "ezra"]),
        (16, &["неем", "неемия", "neh", "nehemiah"]),
        (17, &["ест", "естир", "esth", "esther"]),
        (18, &["йов", "job"]),
        (19, &["пс", "псалм", "псалми", "ps", "psa", "psalm", "psalms"]),
        (20, &["пр", "прит", "притчи", "prov", "proverbs"]),
        (21, &["екл", "еклисиаст", "eccl", "ecclesiastes"]),
        (22, &["песен", "пп", "song", "sos"]),
        (23, &["ис", "исая", "isa", "isaiah"]),
        (24, &["ер", "еремия", "jer", "jeremiah"]),
        (25, &["пл", "плач", "lam", "lamentations"]),
        (26, &["ез", "езекиил", "ezek", "ezekiel"]),
        (27, &["дан", "даниил", "dan", "daniel"]),
        (28, &["ос", "осия", "hos", "hosea"]),
        (29, &["йоил", "joel"]),
        (30, &["ам", "амос", "amos"]),
        (31, &["авд", "авдий", "obad", "obadiah"]),
        (32, &["йон", "йона", "jonah"]),
        (33, &["мих", "михей", "mic", "micah"]),
        (34, &["наум", "nah", "nahum"]),
        (35, &["авак", "авакум", "hab", "habakkuk"]),
        (36, &["соф", "софония", "zeph", "zephaniah"]),
        (37, &["аг", "агей", "hag", "haggai"]),
        (38, &["зах", "захария", "zech", "zechariah"]),
        (39, &["мал", "малахия", "mal", "malachi"]),
        (40, &["мат", "матей", "мт", "matt", "matthew"]),
        (41, &["марк", "мк", "mark"]),
        (42, &["лук", "лука", "лк", "luke"]),
        (43, &["йоан", "йн", "john", "jn"]),
        (44, &["деян", "деяния", "acts"]),
        (45, &["рим", "римляни", "rom", "romans"]),
        (46, &["1кор", "1коринтяни", "1cor", "1corinthians"]),
        (47, &["2кор", "2коринтяни", "2cor", "2corinthians"]),
        (48, &["гал", "галатяни", "gal", "galatians"]),
        (49, &["еф", "ефесяни", "eph", "ephesians"]),
        (50, &["фил", "филипяни", "phil", "philippians"]),
        (51, &["кол", "колосяни", "col", "colossians"]),
        (52, &["1сол", "1солунци", "1thess", "1thessalonians"]),
        (53, &["2сол", "2солунци", "2thess", "2thessalonians"]),
        (54, &["1тим", "1тимотей", "1tim", "1timothy"]),
        (55, &["2тим", "2тимотей", "2tim", "2timothy"]),
        (56, &["тит", "titus"]),
        (57, &["филм", "филимон", "phlm", "philemon"]),
        (58, &["евр", "евреи", "heb", "hebrews"]),
        (59, &["як", "яков", "jas", "james"]),
        (60, &["1пет", "1петър", "1pet", "1peter"]),
        (61, &["2пет", "2петър", "2pet", "2peter"]),
        (62, &["1йоан", "1йн", "1john", "1jn"]),
        (63, &["2йоан", "2йн", "2john", "2jn"]),
        (64, &["3йоан", "3йн", "3john", "3jn"]),
        (65, &["юда", "jude"]),
        (66, &["откр", "откровение", "rev", "revelation"]),
    ];

    for (id, list) in ALIASES {
        if list.iter().any(|a| *a == norm) {
            return Some(*id);
        }
    }
    for (id, list) in ALIASES {
        if list.iter().any(|a| a.starts_with(norm)) {
            return Some(*id);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bg_and_en_references() {
        assert_eq!(
            parse_bible_reference("Йоан 3:16"),
            Some(ParsedRef {
                book_query: "Йоан".into(),
                chapter: 3,
                start_verse: Some(16),
                end_verse: None,
            })
        );
        assert_eq!(
            parse_bible_reference("1 Кор 13:4-7"),
            Some(ParsedRef {
                book_query: "1 Кор".into(),
                chapter: 13,
                start_verse: Some(4),
                end_verse: Some(7),
            })
        );
        assert_eq!(
            parse_bible_reference("Псалм 23"),
            Some(ParsedRef {
                book_query: "Псалм".into(),
                chapter: 23,
                start_verse: None,
                end_verse: None,
            })
        );
        assert_eq!(
            parse_bible_reference("John 3:16-18"),
            Some(ParsedRef {
                book_query: "John".into(),
                chapter: 3,
                start_verse: Some(16),
                end_verse: Some(18),
            })
        );
    }
}
