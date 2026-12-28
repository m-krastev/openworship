use anyhow::Result;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::book_names;
use crate::model::{
    AppSettings, BibleInfo, BibleLayoutStyle, BibleVerseDisplayStyle, BibleVerseRef, BookInfo,
    OpenLpTheme, SectionType, ServiceItem, ServiceItemKind, Slide, WebBibleMode,
};

/// Exact 1920×1080 virtual-stage metrics derived from the active OpenLP theme & display settings.
/// Used to dynamically measure line wrapping and split overflowing text across slides without
/// any hardcoded character limit.
#[derive(Debug, Clone)]
pub struct SlideBoxMetrics {
    pub width_px: f64,
    pub height_px: f64,
    pub font_size_px: f64,
    pub line_height_px: f64,
    pub letter_spacing_px: f64,
    pub bold: bool,
    pub all_caps: bool,
    pub header_height_px: f64,
    pub show_verse_numbers: bool,
    pub only_new_chapters: bool,
    pub verse_display_style: BibleVerseDisplayStyle,
}

impl SlideBoxMetrics {
    pub fn default_metrics() -> Self {
        Self::from_theme(None, false)
    }

    pub fn from_theme_and_settings(theme: Option<&OpenLpTheme>, settings: &AppSettings) -> Self {
        let mut m = Self::from_theme(theme, settings.all_caps);
        m.show_verse_numbers = settings.bible_show_verse_numbers;
        m.only_new_chapters = settings.bible_only_new_chapters;
        m.verse_display_style = settings.bible_verse_display_style;
        m
    }

    pub fn from_theme(theme: Option<&OpenLpTheme>, all_caps: bool) -> Self {
        let width_px = theme
            .filter(|t| t.font_main_width > 0)
            .map(|t| t.font_main_width as f64)
            .unwrap_or(1760.0);
        let height_px = theme
            .filter(|t| t.font_main_height > 0)
            .map(|t| t.font_main_height as f64)
            .unwrap_or(920.0);
        let font_size_pt = theme
            .filter(|t| t.font_main_size > 0)
            .map(|t| t.font_main_size as f64)
            .unwrap_or(54.0);
        // CSS exact conversion: 1pt = 96/72 px
        let font_size_px = font_size_pt * (96.0 / 72.0);
        let line_height_pct = theme
            .map(|t| (100 + t.font_main_line_adjustment).max(80) as f64)
            .unwrap_or(120.0);
        let line_height_px = font_size_px * (line_height_pct / 100.0);
        let letter_spacing_px = theme
            .map(|t| t.font_main_letter_adjustment as f64)
            .unwrap_or(0.0);
        let bold = theme.map(|t| t.font_main_bold).unwrap_or(true);
        // OpenLP shows the reference in the footer, never above the verse text.
        let header_height_px = 0.0;

        Self {
            width_px,
            height_px,
            font_size_px,
            line_height_px,
            letter_spacing_px,
            bold,
            all_caps,
            header_height_px,
            show_verse_numbers: true,
            only_new_chapters: false,
            verse_display_style: BibleVerseDisplayStyle::NoBrackets,
        }
    }

    /// Metrics for one of `n` side-by-side columns (dual-Bible layout), 40px apart.
    pub fn column(&self, n: usize) -> Self {
        let n = n.max(1) as f64;
        let mut m = self.clone();
        m.width_px = ((self.width_px - 40.0 * (n - 1.0)) / n).max(100.0);
        m
    }

    pub fn max_lines(&self) -> usize {
        let usable_h = (self.height_px - self.header_height_px).max(self.line_height_px);
        // 6% vertical safety margin for font ascent/descent & outline/shadow overhang
        ((usable_h * 0.94) / self.line_height_px).floor().max(1.0) as usize
    }

    fn char_width_px(&self, ch: char, superscript: bool) -> f64 {
        let c = if self.all_caps {
            ch.to_uppercase().next().unwrap_or(ch)
        } else {
            ch
        };
        let factor = match c {
            ' ' => 0.30,
            'i' | 'l' | 'I' | 'j' | 't' | 'f' | 'r' | '1'
            | '.' | ',' | ':' | ';' | '!' | '\'' | '"' | '|' | '(' | ')' | '[' | ']' | '-' => 0.35,
            'm' | 'w' | 'M' | 'W'
            | 'Ж' | 'Ш' | 'Щ' | 'Ю' | 'Ф' | 'Ы' | 'М'
            | 'ж' | 'ш' | 'щ' | 'ю' | 'ф' | 'ы' | 'м' => 0.86,
            c if c.is_uppercase() => 0.68,
            _ => 0.56,
        };
        let bold_mul = if self.bold { 1.06 } else { 1.0 };
        let sup_mul = if superscript { 0.72 } else { 1.0 };
        (self.font_size_px * factor * bold_mul * sup_mul + self.letter_spacing_px).max(1.0)
    }

    /// Count how many wrapped visual lines `text` occupies inside this theme's main text box.
    pub fn count_lines(&self, text: &str) -> usize {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return 0;
        }
        // 5% horizontal safety margin for font variance & outline stroke
        let effective_w = (self.width_px * 0.95).max(self.font_size_px);
        let space_w = self.char_width_px(' ', false);

        // Normalize {br} to newline and strip OpenLP formatting tags while tracking {su}
        let normalized = trimmed.replace("{br}", "\n");
        let mut total_lines = 0usize;

        for para in normalized.split('\n') {
            let mut line_w = 0.0f64;
            let mut lines_in_para = 1usize;
            let mut in_sup = false;

            let mut cur_word_w = 0.0f64;
            let mut has_word = false;
            let chars: Vec<char> = para.chars().collect();
            let mut i = 0;

            let flush_word = |word_w: f64, line_w: &mut f64, lines: &mut usize| {
                if word_w <= 0.0 {
                    return;
                }
                if *line_w == 0.0 {
                    if word_w > effective_w {
                        let extra = (word_w / effective_w).ceil() as usize;
                        *lines += extra.saturating_sub(1);
                        *line_w = word_w % effective_w;
                        if *line_w == 0.0 {
                            *line_w = effective_w;
                        }
                    } else {
                        *line_w = word_w;
                    }
                } else if *line_w + space_w + word_w <= effective_w {
                    *line_w += space_w + word_w;
                } else {
                    *lines += 1;
                    if word_w > effective_w {
                        let extra = (word_w / effective_w).ceil() as usize;
                        *lines += extra.saturating_sub(1);
                        *line_w = word_w % effective_w;
                        if *line_w == 0.0 {
                            *line_w = effective_w;
                        }
                    } else {
                        *line_w = word_w;
                    }
                }
            };

            while i < chars.len() {
                if chars[i] == '{' {
                    if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '}') {
                        let tag: String = chars[i + 1..i + 1 + rel_end].iter().collect();
                        if tag == "su" {
                            in_sup = true;
                        } else if tag == "/su" {
                            in_sup = false;
                        }
                        i += rel_end + 2;
                        continue;
                    }
                }
                if chars[i].is_whitespace() {
                    if has_word {
                        flush_word(cur_word_w, &mut line_w, &mut lines_in_para);
                        cur_word_w = 0.0;
                        has_word = false;
                    }
                } else {
                    cur_word_w += self.char_width_px(chars[i], in_sup);
                    has_word = true;
                }
                i += 1;
            }
            if has_word {
                flush_word(cur_word_w, &mut line_w, &mut lines_in_para);
            }
            total_lines += lines_in_para;
        }
        total_lines
    }

    pub fn text_fits(&self, text: &str) -> bool {
        self.count_lines(text) <= self.max_lines()
    }
}

#[derive(Debug, Clone)]
struct LoadedBible {
    info: BibleInfo,
    path: PathBuf,
    books: Vec<BookInfo>,
    /// The language of the books' names, when it is one of those in book_names.rs.
    language: Option<&'static str>,
    /// `(download_source, download_name)` for OpenLP web Bibles, e.g. ("BibleServer", "CBT").
    web: Option<(String, String)>,
}

/// One chapter of an OpenLP web Bible to download from its website and store in the Bible
/// database, the way OpenLP's HTTPBible caches chapters.
#[derive(Debug, Clone)]
pub struct ChapterFetch {
    pub bible_id: String,
    pub source: String,
    pub download_name: String,
    pub book_id: i64,
    pub book_reference_id: i64,
    pub book_name: String,
    pub chapter: i64,
}

/// Most verses one typed reference shows: more than the longest book (Psalms, 2461 verses), so
/// only a reference repeating whole books ("Пс 1-150; 1-150; ...", from a phone or anyone on
/// the network) is cut short instead of building an item of millions of slides.
pub const MAX_REFERENCE_VERSES: usize = 5000;

/// At most this many chapters are downloaded for one reference ("Псалми 1-150" stays cheap).
const MAX_WEB_CHAPTERS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRef {
    pub book_query: String,
    pub ranges: Vec<RefRange>,
}

/// One range of a reference. A `None` start verse means "from verse 1"; a `None` end verse
/// means "to the end of the chapter".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefRange {
    pub start_chapter: i64,
    pub start_verse: Option<i64>,
    pub end_chapter: i64,
    pub end_verse: Option<i64>,
}

struct BibleIndex {
    bibles: Vec<LoadedBible>,
    by_id: HashMap<String, usize>,
}

pub struct BibleStore {
    bibles_dir: PathBuf,
    index: crate::sync::RwLock<BibleIndex>,
    /// Web Bible chapters already downloaded (or tried) since start-up: `(bible_id, book_id, chapter)`.
    web_tried: crate::sync::Mutex<std::collections::HashSet<(String, i64, i64)>>,
    /// The Default Bible chosen in Settings (used by Planning Center import and the like).
    preferred: crate::sync::RwLock<Option<String>>,
    /// The console's language: a reference may be typed in it, whatever the Bible's language is.
    ui_language: crate::sync::RwLock<String>,
}

fn scan_bibles_dir(bibles_dir: &Path) -> Result<BibleIndex> {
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
    for (idx, b) in bibles.iter().enumerate() {
        by_id.insert(b.info.id.clone(), idx);
    }

    Ok(BibleIndex { bibles, by_id })
}

impl BibleStore {
    pub fn open(bibles_dir: &Path) -> Result<Self> {
        let index = scan_bibles_dir(bibles_dir)?;
        Ok(Self {
            bibles_dir: bibles_dir.to_path_buf(),
            index: crate::sync::RwLock::new(index),
            web_tried: Default::default(),
            preferred: crate::sync::RwLock::new(None),
            ui_language: Default::default(),
        })
    }

    pub fn bibles_dir(&self) -> &Path {
        &self.bibles_dir
    }

    /// Rescan `Data/bibles/` so newly imported Bibles appear immediately without restarting.
    pub fn reload(&self) -> Result<()> {
        let fresh = scan_bibles_dir(&self.bibles_dir)?;
        *self.index.write().unwrap() = fresh;
        self.web_tried.lock().unwrap().clear();
        Ok(())
    }

    /// Web Bible chapters that `reference` needs and that should be downloaded now.
    pub fn web_chapters_for_reference(&self, bible_id: &str, reference: &str, mode: WebBibleMode) -> Vec<ChapterFetch> {
        let idx = self.index.read().unwrap();
        let Some(bible) = self.web_bible(&idx, bible_id, mode) else { return Vec::new() };
        let Some(parsed) = parse_bible_reference(reference) else { return Vec::new() };
        let Some(book) = self.find_book(bible, &parsed.book_query) else { return Vec::new() };
        let mut chapters: Vec<i64> = Vec::new();
        for r in &parsed.ranges {
            let (lo, hi) = (r.start_chapter.min(r.end_chapter), r.start_chapter.max(r.end_chapter));
            for ch in lo..=hi {
                if !chapters.contains(&ch) {
                    chapters.push(ch);
                }
                if chapters.len() >= MAX_WEB_CHAPTERS {
                    break;
                }
            }
        }
        self.web_chapters_needed(bible, book, &chapters, mode)
    }

    /// Web Bible chapters for a lookup by `book_id` + chapter.
    pub fn web_chapters_for_ids(&self, bible_id: &str, book_id: i64, chapter: i64, mode: WebBibleMode) -> Vec<ChapterFetch> {
        let idx = self.index.read().unwrap();
        let Some(bible) = self.web_bible(&idx, bible_id, mode) else { return Vec::new() };
        let Some(book) = bible.books.iter().find(|b| b.id == book_id) else { return Vec::new() };
        self.web_chapters_needed(bible, book, &[chapter], mode)
    }

    /// Chapters of a web Bible used as the Second version, matching `[book_id, chapter, verse]`
    /// keys of the first Bible by OpenLP's book_reference_id.
    pub fn web_chapters_parallel(&self, first_id: &str, second_id: &str, keys: &[[i64; 3]], mode: WebBibleMode) -> Vec<ChapterFetch> {
        let idx = self.index.read().unwrap();
        let Some(first) = idx.by_id.get(first_id).map(|&i| &idx.bibles[i]) else { return Vec::new() };
        let Some(second) = self.web_bible(&idx, second_id, mode) else { return Vec::new() };
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for k in keys {
            if seen.contains(&(k[0], k[1])) || seen.len() >= MAX_WEB_CHAPTERS {
                continue;
            }
            seen.push((k[0], k[1]));
            let Some(ref_id) = first.books.iter().find(|b| b.id == k[0]).map(|b| b.book_reference_id) else { continue };
            let Some(book) = second.books.iter().find(|b| b.book_reference_id == ref_id) else { continue };
            out.extend(self.web_chapters_needed(second, book, &[k[1]], mode));
        }
        out
    }

    fn web_bible<'a>(&self, idx: &'a BibleIndex, bible_id: &str, mode: WebBibleMode) -> Option<&'a LoadedBible> {
        if mode == WebBibleMode::Off {
            return None;
        }
        let bible = &idx.bibles[*idx.by_id.get(bible_id)?];
        bible.web.as_ref()?;
        Some(bible)
    }

    fn web_chapters_needed(&self, bible: &LoadedBible, book: &BookInfo, chapters: &[i64], mode: WebBibleMode) -> Vec<ChapterFetch> {
        let Some((source, download_name)) = bible.web.clone() else { return Vec::new() };
        let Ok(conn) = open_ro(&bible.path) else { return Vec::new() };
        let tried = self.web_tried.lock().unwrap();
        chapters
            .iter()
            .filter(|&&ch| ch >= 1 && !tried.contains(&(bible.info.id.clone(), book.id, ch)))
            .filter(|&&ch| {
                mode == WebBibleMode::Refresh
                    || conn
                        .query_row(
                            "SELECT COUNT(*) FROM verse WHERE book_id = ?1 AND chapter = ?2",
                            params![book.id, ch],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap_or(0)
                        == 0
            })
            .map(|&ch| ChapterFetch {
                bible_id: bible.info.id.clone(),
                source: source.clone(),
                download_name: download_name.clone(),
                book_id: book.id,
                book_reference_id: book.book_reference_id,
                book_name: book.name.clone(),
                chapter: ch,
            })
            .collect()
    }

    /// True once `f` was downloaded or tried since start-up (another request may have done it).
    pub fn web_chapter_tried(&self, f: &ChapterFetch) -> bool {
        self.web_tried.lock().unwrap().contains(&(f.bible_id.clone(), f.book_id, f.chapter))
    }

    /// Remember that `f` was tried, so a missing chapter or a dead connection isn't retried
    /// on every keystroke. A failed download is retried after a restart.
    pub fn mark_web_chapter_tried(&self, f: &ChapterFetch) {
        self.web_tried.lock().unwrap().insert((f.bible_id.clone(), f.book_id, f.chapter));
    }

    /// Save a downloaded chapter into the web Bible's own database (OpenLP's cache), replacing
    /// the stored copy when the text changed. Returns true when something was written.
    pub fn store_web_chapter(&self, f: &ChapterFetch, verses: &[(i64, String)]) -> Result<bool> {
        let path = {
            let idx = self.index.read().unwrap();
            let Some(&i) = idx.by_id.get(&f.bible_id) else { return Ok(false) };
            idx.bibles[i].path.clone()
        };
        if verses.is_empty() {
            return Ok(false);
        }
        let mut conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let tx = conn.transaction()?;
        let existing: Vec<(i64, String)> = {
            let mut st = tx.prepare("SELECT verse, text FROM verse WHERE book_id = ?1 AND chapter = ?2 ORDER BY verse")?;
            st.query_map(params![f.book_id, f.chapter], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect()
        };
        if existing.as_slice() == verses {
            return Ok(false);
        }
        tx.execute("DELETE FROM verse WHERE book_id = ?1 AND chapter = ?2", params![f.book_id, f.chapter])?;
        {
            let mut ins = tx.prepare("INSERT INTO verse (book_id, chapter, verse, text) VALUES (?1, ?2, ?3, ?4)")?;
            for (v, text) in verses {
                ins.execute(params![f.book_id, f.chapter, v, text])?;
            }
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn list(&self) -> Vec<BibleInfo> {
        let idx = self.index.read().unwrap();
        idx.bibles.iter().map(|b| b.info.clone()).collect()
    }

    /// The Default Bible from Settings when it's installed, otherwise the first Bible.
    pub fn default_bible_id(&self) -> Option<String> {
        let idx = self.index.read().unwrap();
        if let Some(p) = self.preferred.read().unwrap().clone() {
            if idx.by_id.contains_key(&p) {
                return Some(p);
            }
        }
        idx.bibles.first().map(|b| b.info.id.clone())
    }

    pub fn set_preferred(&self, bible_id: Option<String>) {
        *self.preferred.write().unwrap() = bible_id;
    }

    pub fn set_ui_language(&self, language: &str) {
        *self.ui_language.write().unwrap() = language.to_string();
    }

    fn find_book<'a>(&self, bible: &'a LoadedBible, query: &str) -> Option<&'a BookInfo> {
        resolve_book(&bible.books, query, bible.language.unwrap_or(""), &self.ui_language.read().unwrap())
    }

    pub fn books(&self, bible_id: &str) -> Vec<BookInfo> {
        let idx = self.index.read().unwrap();
        idx.by_id
            .get(bible_id)
            .map(|&i| idx.bibles[i].books.clone())
            .unwrap_or_default()
    }

    /// Lookup a passage by reference string, OpenLP style:
    /// "Йоан 3:16", "Йоан 3:16-18,20", "Йоан 3:36-4:2", "Псалм 23", "Псалм 23-24", "1 Кор 13:4-7; 14:1".
    pub fn lookup_reference(&self, bible_id: &str, reference: &str) -> Result<Option<ServiceItem>> {
        self.lookup_reference_styled(
            bible_id,
            reference,
            BibleLayoutStyle::VersePerSlide,
            &SlideBoxMetrics::default_metrics(),
        )
    }

    pub fn lookup_reference_styled(
        &self,
        bible_id: &str,
        reference: &str,
        layout: BibleLayoutStyle,
        metrics: &SlideBoxMetrics,
    ) -> Result<Option<ServiceItem>> {
        let idx = self.index.read().unwrap();
        let Some(&i) = idx.by_id.get(bible_id) else {
            return Ok(None);
        };
        let bible = &idx.bibles[i];
        let Some(rows) = self.rows_for_reference(bible, reference)? else {
            return Ok(None);
        };
        Ok(build_item(&bible.info, &rows, layout, metrics))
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
        metrics: &SlideBoxMetrics,
    ) -> Result<Option<ServiceItem>> {
        let idx = self.index.read().unwrap();
        let Some(&i) = idx.by_id.get(bible_id) else {
            return Ok(None);
        };
        let bible = &idx.bibles[i];
        let Some(book) = bible.books.iter().find(|b| b.id == book_id) else {
            return Ok(None);
        };
        let range = RefRange {
            start_chapter: chapter,
            start_verse,
            end_chapter: chapter,
            end_verse: if start_verse.is_some() { end_verse.or(start_verse) } else { None },
        };
        let conn = open_ro(&bible.path)?;
        let rows = fetch_range(&conn, book, &range)?;
        Ok(build_item(&bible.info, &rows, layout, metrics))
    }

    /// Build a passage from an exact list of `[book_id, chapter, verse]` keys (in display order),
    /// optionally with a second Bible version side by side. Used for non-contiguous selections
    /// and to re-flow an existing item without losing verses.
    pub fn passage_from_keys_dual(
        &self,
        bible_id: &str,
        second_id: Option<&str>,
        keys: &[[i64; 3]],
        layout: BibleLayoutStyle,
        metrics: &SlideBoxMetrics,
    ) -> Result<Option<ServiceItem>> {
        let idx = self.index.read().unwrap();
        let Some(&i) = idx.by_id.get(bible_id) else {
            return Ok(None);
        };
        let bible = &idx.bibles[i];
        let conn = open_ro(&bible.path)?;
        let mut stmt = conn.prepare(
            "SELECT text FROM verse WHERE book_id = ?1 AND chapter = ?2 AND verse = ?3 LIMIT 1",
        )?;
        let mut rows = Vec::with_capacity(keys.len());
        let mut seen = std::collections::HashSet::new();
        for k in keys {
            if !seen.insert(*k) {
                continue;
            }
            let Some(book) = bible.books.iter().find(|b| b.id == k[0]) else {
                continue;
            };
            if let Ok(text) = stmt.query_row(params![k[0], k[1], k[2]], |r| r.get::<_, String>(0)) {
                rows.push(VerseRow {
                    book_id: book.id,
                    book_name: book.name.clone(),
                    chapter: k[1],
                    verse: k[2],
                    text,
                });
            }
        }
        match second_id.filter(|s| *s != bible_id).and_then(|s| idx.by_id.get(s).map(|&j| &idx.bibles[j])) {
            Some(second) => self.build_dual_item(bible, second, &rows, metrics),
            None => Ok(build_item(&bible.info, &rows, layout, metrics)),
        }
    }

    /// The same verse in another Bible, matched by OpenLP's canonical book_reference_id.
    fn parallel_verse(&self, primary: &LoadedBible, second: &LoadedBible, conn2: &Connection, book_id: i64, chapter: i64, verse: i64) -> Option<String> {
        let ref_id = primary.books.iter().find(|b| b.id == book_id)?.book_reference_id;
        let book2 = second.books.iter().find(|b| b.book_reference_id == ref_id)?;
        conn2
            .query_row(
                "SELECT text FROM verse WHERE book_id = ?1 AND chapter = ?2 AND verse = ?3 LIMIT 1",
                params![book2.id, chapter, verse],
                |r| r.get::<_, String>(0),
            )
            .ok()
    }

    /// OpenLP's dual-Bible layout: one verse per slide, the two versions in side-by-side columns.
    /// A verse too long for its column is split, and the two columns are paired chunk by chunk.
    fn build_dual_item(
        &self,
        primary: &LoadedBible,
        second: &LoadedBible,
        rows: &[VerseRow],
        metrics: &SlideBoxMetrics,
    ) -> Result<Option<ServiceItem>> {
        if rows.is_empty() {
            return Ok(None);
        }
        let conn2 = open_ro(&second.path)?;
        let col = metrics.column(2);
        let mut slides = Vec::new();
        for r in rows {
            let second_text = self
                .parallel_verse(primary, second, &conn2, r.book_id, r.chapter, r.verse)
                .unwrap_or_default();
            let a = split_text_to_fit(r.text.trim(), &col);
            let b = if second_text.trim().is_empty() { vec![String::new()] } else { split_text_to_fit(second_text.trim(), &col) };
            let total = a.len().max(b.len());
            for ci in 0..total {
                let mut sl = make_verse_slide(&primary.info, r.book_id, &r.book_name, r.chapter, r.verse, a.get(ci).cloned().unwrap_or_default());
                sl.second_text = Some(b.get(ci).cloned().unwrap_or_default());
                sl.footer = Some(format!("{} {}:{} ({}, {})", r.book_name, r.chapter, r.verse, primary.info.name, second.info.name));
                if let Some(m) = sl.bible_meta.as_mut() {
                    m.second_bible_id = Some(second.info.id.clone());
                }
                if total > 1 {
                    sl.id = format!("{}-p{}", sl.id, ci + 1);
                    sl.tag = format!("{}:{} ({}/{})", r.chapter, r.verse, ci + 1, total);
                }
                slides.push(sl);
            }
        }
        let mut item = build_item(&primary.info, rows, BibleLayoutStyle::VersePerSlide, metrics).unwrap();
        item.slides = slides;
        item.subtitle = Some(format!("{} + {}", primary.info.name, second.info.name));
        Ok(Some(item))
    }

    /// Text of one verse in a second Bible, for seamless stepping in dual mode.
    pub fn second_text_for(&self, meta: &BibleVerseRef) -> Option<String> {
        let second_id = meta.second_bible_id.as_deref()?;
        let idx = self.index.read().unwrap();
        let primary = idx.by_id.get(&meta.bible_id).map(|&i| &idx.bibles[i])?;
        let second = idx.by_id.get(second_id).map(|&i| &idx.bibles[i])?;
        let conn2 = open_ro(&second.path).ok()?;
        self.parallel_verse(primary, second, &conn2, meta.book_id, meta.chapter, meta.verse)
    }

    fn rows_for_reference(&self, bible: &LoadedBible, reference: &str) -> Result<Option<Vec<VerseRow>>> {
        let Some(parsed) = parse_bible_reference(reference) else {
            return Ok(None);
        };
        let Some(book) = self.find_book(bible, &parsed.book_query) else {
            return Ok(None);
        };
        let conn = open_ro(&bible.path)?;
        let mut rows = Vec::new();
        for range in &parsed.ranges {
            rows.extend(fetch_range(&conn, book, range)?);
            if rows.len() >= MAX_REFERENCE_VERSES {
                rows.truncate(MAX_REFERENCE_VERSES);
                break;
            }
        }
        Ok(if rows.is_empty() { None } else { Some(rows) })
    }
    /// Seamless verse stepping: fetch the verse immediately after (`delta = 1`) or before (`delta = -1`).
    pub fn step_verse(
        &self,
        meta: &BibleVerseRef,
        delta: i64,
    ) -> Result<Option<Slide>> {
        let idx = self.index.read().unwrap();
        let Some(&i) = idx.by_id.get(&meta.bible_id) else {
            return Ok(None);
        };
        let bible = &idx.bibles[i];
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

    /// Search by reference first (returning each individual verse for the OpenLP selectable list),
    /// falling back to full-text search if `query` is not a Bible reference.
    pub fn search_verses(&self, bible_id: &str, query: &str, limit: usize) -> Result<Vec<Slide>> {
        let idx = self.index.read().unwrap();
        let Some(&i) = idx.by_id.get(bible_id) else {
            return Ok(Vec::new());
        };
        let bible = &idx.bibles[i];
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(rows) = self.rows_for_reference(bible, q)? {
            return Ok(rows
                .into_iter()
                .map(|r| make_verse_slide(&bible.info, r.book_id, &r.book_name, r.chapter, r.verse, r.text))
                .collect());
        }
        drop(idx);
        self.search_text(bible_id, q, limit)
    }
    /// Full-text search inside a Bible translation.
    pub fn search_text(&self, bible_id: &str, query: &str, limit: usize) -> Result<Vec<Slide>> {
        let idx = self.index.read().unwrap();
        let Some(&i) = idx.by_id.get(bible_id) else {
            return Ok(Vec::new());
        };
        let bible = &idx.bibles[i];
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

}

/// One verse row fetched from an OpenLP Bible database.
#[derive(Debug, Clone)]
struct VerseRow {
    book_id: i64,
    book_name: String,
    chapter: i64,
    verse: i64,
    text: String,
}

fn fetch_range(conn: &Connection, book: &BookInfo, range: &RefRange) -> Result<Vec<VerseRow>> {
    let mut start = (range.start_chapter, range.start_verse.unwrap_or(0));
    let mut end = (range.end_chapter, range.end_verse.unwrap_or(i64::MAX));
    if (end.0, end.1) < (start.0, start.1) {
        // Reversed input like "3:18-16": show it forwards.
        std::mem::swap(&mut start, &mut end);
        if start.1 == i64::MAX {
            start.1 = 0;
        }
        if end.1 == 0 {
            end.1 = i64::MAX;
        }
    }
    let mut stmt = conn.prepare(
        "SELECT chapter, verse, text FROM verse
         WHERE book_id = ?1
           AND (chapter > ?2 OR (chapter = ?2 AND verse >= ?3))
           AND (chapter < ?4 OR (chapter = ?4 AND verse <= ?5))
         ORDER BY chapter ASC, verse ASC",
    )?;
    let rows = stmt
        .query_map(params![book.id, start.0, start.1, end.0, end.1], |r| {
            Ok(VerseRow {
                book_id: book.id,
                book_name: book.name.clone(),
                chapter: r.get(0)?,
                verse: r.get(1)?,
                text: r.get(2)?,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

/// Compact OpenLP-style title for a list of verses: "Йоан 3:16-18, 20", "Йоан 3:36; 4:1-2".
pub fn format_passage_title<'a>(verses: impl IntoIterator<Item = (i64, &'a str, i64, i64)>) -> String {
    let mut out = String::new();
    let mut cur_book: Option<i64> = None;
    let mut cur_chapter: Option<i64> = None;
    let mut run: Option<(i64, i64)> = None; // (start, end) verse of the open run
    let flush_run = |out: &mut String, run: &mut Option<(i64, i64)>| {
        if let Some((a, b)) = run.take() {
            if a == b {
                out.push_str(&a.to_string());
            } else {
                out.push_str(&format!("{}-{}", a, b));
            }
        }
    };
    for (book_id, book_name, chapter, verse) in verses {
        if cur_book == Some(book_id) && cur_chapter == Some(chapter) {
            if let Some((_, ref mut e)) = run {
                if verse == *e + 1 {
                    *e = verse;
                    continue;
                }
            }
            flush_run(&mut out, &mut run);
            out.push_str(", ");
            run = Some((verse, verse));
            continue;
        }
        flush_run(&mut out, &mut run);
        if cur_book == Some(book_id) {
            out.push_str(&format!("; {}:", chapter));
        } else {
            if cur_book.is_some() {
                out.push_str("; ");
            }
            out.push_str(&format!("{} {}:", book_name, chapter));
        }
        cur_book = Some(book_id);
        cur_chapter = Some(chapter);
        run = Some((verse, verse));
    }
    flush_run(&mut out, &mut run);
    out
}

/// The exact verses an item shows, as `[book_id, chapter, verse]` in display order.
pub fn item_verse_keys(item: &ServiceItem) -> Vec<[i64; 3]> {
    let mut keys: Vec<[i64; 3]> = Vec::new();
    for s in &item.slides {
        if let Some(m) = &s.bible_meta {
            for v in slide_verses(m, &s.raw_text) {
                let k = [m.book_id, m.chapter, v];
                if keys.last() != Some(&k) && !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
    }
    keys
}

/// The verses on one Bible slide. A Continuous slide can hold verses with a gap between them
/// (14 and 16 of "13-14, 16"): its verse numbers ({su}16{/su}) say which, plus the verse it
/// starts in. Without numbers, every verse from the first to the last.
fn slide_verses(m: &BibleVerseRef, text: &str) -> Vec<i64> {
    let first = m.start_verse.unwrap_or(m.verse).min(m.verse);
    let mut marked: Vec<i64> = text
        .split("{su}")
        .skip(1)
        .filter_map(|p| {
            let raw = p.split("{/su}").next()?.trim();
            let stripped = raw.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '{' | '}'));
            let num_part = stripped.rsplit(':').next().unwrap_or(stripped);
            num_part.trim().parse::<i64>().ok()
        })
        .filter(|v| (first..=m.verse).contains(v))
        .collect();
    if marked.is_empty() {
        return (first..=m.verse).collect();
    }
    marked.push(first);
    marked.sort_unstable();
    marked.dedup();
    marked
}

fn format_verse_prefix(chapter: i64, verse: i64, is_new_chapter: bool, metrics: &SlideBoxMetrics) -> String {
    if !metrics.show_verse_numbers {
        return String::new();
    }
    let num = if metrics.only_new_chapters && is_new_chapter {
        format!("{}:{}", chapter, verse)
    } else {
        verse.to_string()
    };
    let wrapped = match metrics.verse_display_style {
        BibleVerseDisplayStyle::NoBrackets => num,
        BibleVerseDisplayStyle::Round => format!("({})", num),
        BibleVerseDisplayStyle::Curly => format!("{{{}}}", num),
        BibleVerseDisplayStyle::Square => format!("[{}]", num),
    };
    format!("{{su}}{}{{/su}}", wrapped)
}

/// Title for an existing item, rebuilt from its slides' verse metadata.
pub fn item_passage_title(item: &ServiceItem) -> Option<String> {
    let mut named: Vec<(i64, String, i64, i64)> = Vec::new();
    for s in &item.slides {
        if let Some(m) = &s.bible_meta {
            let first = m.start_verse.unwrap_or(m.verse).min(m.verse);
            for v in first..=m.verse {
                if !named.iter().any(|n| n.0 == m.book_id && n.2 == m.chapter && n.3 == v) {
                    named.push((m.book_id, m.book_name.clone(), m.chapter, v));
                }
            }
        }
    }
    if named.is_empty() {
        return None;
    }
    Some(format_passage_title(named.iter().map(|n| (n.0, n.1.as_str(), n.2, n.3))))
}

fn build_item(
    bible: &BibleInfo,
    rows: &[VerseRow],
    layout: BibleLayoutStyle,
    metrics: &SlideBoxMetrics,
) -> Option<ServiceItem> {
    if rows.is_empty() {
        return None;
    }
    let title = format_passage_title(rows.iter().map(|r| (r.book_id, r.book_name.as_str(), r.chapter, r.verse)));
    let slides = build_bible_slides(bible, rows, layout, metrics);
    Some(ServiceItem {
        id: uuid::Uuid::new_v4().to_string(),
        kind: ServiceItemKind::Bible,
        title,
        subtitle: Some(bible.name.clone()),
        slides,
        notes: String::new(),
        theme_name: None,
        source_id: None,
        authors: None,
        copyright: None,
        ccli_number: None,
        media_path: None,
        macro_id: None,
        background_audio: Vec::new(),
        auto_play: Default::default(),
        play: Default::default(),
        web: None,
        own_words: false,
    })
}

/// Lay out a passage, splitting it into runs of consecutive verses in one chapter so that a
/// slide never joins verses across a gap ("3:16-18, 20") or a chapter boundary.
fn build_bible_slides(
    bible: &BibleInfo,
    rows: &[VerseRow],
    layout: BibleLayoutStyle,
    metrics: &SlideBoxMetrics,
) -> Vec<Slide> {
    let mut slides = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        // A run is one chapter's consecutive verses. Continuous flows the whole chapter part of
        // the passage as one stream, also across verses the reference leaves out (2-3, 6, 8-9),
        // so slides break only where the theme's box is full.
        let continuous = matches!(
            layout,
            BibleLayoutStyle::Continuous | BibleLayoutStyle::ContinuousWholeVerses
        );
        let mut j = i + 1;
        while j < rows.len()
            && rows[j].book_id == rows[i].book_id
            && rows[j].chapter == rows[i].chapter
            && (continuous || rows[j].verse == rows[j - 1].verse + 1)
        {
            j += 1;
        }
        let run: Vec<(i64, String)> = rows[i..j].iter().map(|r| (r.verse, r.text.clone())).collect();
        slides.extend(build_run_slides(
            bible,
            rows[i].book_id,
            &rows[i].book_name,
            rows[i].chapter,
            &run,
            layout,
            metrics,
        ));
        i = j;
    }
    slides
}

fn build_run_slides(
    bible: &BibleInfo,
    book_id: i64,
    book_name: &str,
    chapter: i64,
    rows: &[(i64, String)],
    layout: BibleLayoutStyle,
    metrics: &SlideBoxMetrics,
) -> Vec<Slide> {
    let mut slides = Vec::new();
    match layout {
        BibleLayoutStyle::VersePerSlide => {
            for (idx, (v, raw_text)) in rows.iter().enumerate() {
                let prefix = if metrics.only_new_chapters || metrics.verse_display_style != BibleVerseDisplayStyle::NoBrackets {
                    format_verse_prefix(chapter, *v, idx == 0, metrics)
                } else {
                    String::new()
                };
                let full_text = if prefix.is_empty() {
                    raw_text.trim().to_string()
                } else {
                    format!("{}\u{00A0}{}", prefix, raw_text.trim())
                };
                let chunks = split_text_to_fit(&full_text, metrics);
                let total = chunks.len();
                for (ci, chunk) in chunks.into_iter().enumerate() {
                    let mut sl = make_verse_slide(bible, book_id, &book_name, chapter, *v, chunk);
                    if total > 1 {
                        sl.id = format!("{}-p{}", sl.id, ci + 1);
                        sl.tag = format!("{}:{} ({}/{})", chapter, v, ci + 1, total);
                    }
                    slides.push(sl);
                }
            }
        }
        BibleLayoutStyle::VersePerLine => {
            let mut buf = String::new();
            let mut start_v = rows[0].0;
            let mut last_v = rows[0].0;
            let mut slide_idx = 0usize;

            let flush = |slides: &mut Vec<Slide>,
                         buf: &mut String,
                         s_v: i64,
                         e_v: i64,
                         idx: &mut usize| {
                if buf.trim().is_empty() {
                    return;
                }
                let reference = if s_v == e_v {
                    format!("{} {}:{}", book_name, chapter, s_v)
                } else {
                    format!("{} {}:{}-{}", book_name, chapter, s_v, e_v)
                };
                let tag = if s_v == e_v {
                    format!("{}:{}", chapter, s_v)
                } else {
                    format!("{}:{}-{}", chapter, s_v, e_v)
                };
                let text = buf.trim().to_string();
                slides.push(Slide {
                    id: format!("bible-{}-{}-{}-{}-{}", bible.id, book_id, chapter, s_v, *idx),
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
                        book_id: book_id,
                        book_name: book_name.to_string(),
                        chapter,
                        verse: e_v,
                        start_verse: Some(s_v),
                        second_bible_id: None,
                    }),
                    second_text: None,
                    image: None,
                });
                buf.clear();
                *idx += 1;
            };

            for (idx, (v, raw_text)) in rows.iter().enumerate() {
                let prefix = format_verse_prefix(chapter, *v, idx == 0, metrics);
                let formatted_verse = if prefix.is_empty() {
                    raw_text.trim().to_string()
                } else {
                    format!("{} {}", prefix, raw_text.trim())
                };
                let candidate = if buf.is_empty() {
                    formatted_verse.clone()
                } else {
                    format!("{}\n{}", buf, formatted_verse)
                };

                if metrics.text_fits(&candidate) {
                    if buf.is_empty() {
                        start_v = *v;
                    }
                    buf = candidate;
                    last_v = *v;
                    continue;
                }

                if !buf.is_empty() {
                    flush(&mut slides, &mut buf, start_v, last_v, &mut slide_idx);
                }

                if metrics.text_fits(&formatted_verse) {
                    start_v = *v;
                    last_v = *v;
                    buf = formatted_verse;
                } else {
                    let chunks = split_text_to_fit(&formatted_verse, metrics);
                    let total = chunks.len();
                    for (ci, chunk) in chunks.into_iter().enumerate() {
                        if ci + 1 < total {
                            buf = chunk;
                            flush(&mut slides, &mut buf, *v, *v, &mut slide_idx);
                        } else {
                            start_v = *v;
                            last_v = *v;
                            buf = chunk;
                        }
                    }
                }
            }
            flush(&mut slides, &mut buf, start_v, last_v, &mut slide_idx);
        }
        BibleLayoutStyle::Continuous => {
            // True continuous flow: join the entire passage into one stream of word tokens
            // (attaching each superscript verse number to its first word so it is never orphaned)
            // and dynamically break right where text fills the active theme's box.
            let mut tokens: Vec<(i64, String)> = Vec::new();
            for (idx, (v, raw_text)) in rows.iter().enumerate() {
                let prefix = format_verse_prefix(chapter, *v, idx == 0, metrics);
                let mut words = raw_text.split_whitespace();
                if let Some(first_word) = words.next() {
                    let first_tok = if prefix.is_empty() {
                        first_word.to_string()
                    } else {
                        format!("{}\u{00A0}{}", prefix, first_word)
                    };
                    tokens.push((*v, first_tok));
                    for w in words {
                        tokens.push((*v, w.to_string()));
                    }
                }
            }
            let words: Vec<&str> = tokens.iter().map(|(_, w)| w.as_str()).collect();
            for (idx, (s, e)) in fill_ranges(&words, |t| metrics.text_fits(t)).into_iter().enumerate() {
                let (s_v, e_v, text) = (tokens[s].0, tokens[e - 1].0, words[s..e].join(" "));
                let mut verses: Vec<i64> = tokens[s..e].iter().map(|(v, _)| *v).collect();
                verses.dedup();
                let list = verse_list(&verses);
                let reference = format!("{} {}:{}", book_name, chapter, list);
                let tag = format!("{}:{}", chapter, list);
                slides.push(Slide {
                    id: format!("bible-{}-{}-{}-{}-{}", bible.id, book_id, chapter, s_v, idx),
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
                        book_id: book_id,
                        book_name: book_name.to_string(),
                        chapter,
                        verse: e_v,
                        start_verse: Some(s_v),
                        second_bible_id: None,
                    }),
                    second_text: None,
                    image: None,
                });
            }
        }
        BibleLayoutStyle::ContinuousWholeVerses => {
            // OpenLP's "Continuous (whole verses)": pack whole verses onto one slide separated
            // by spaces, moving to a new slide whenever the next verse wouldn't fit whole.
            let mut buf = String::new();
            let mut verses_in_buf: Vec<i64> = Vec::new();
            let mut slide_idx = 0usize;

            let flush = |slides: &mut Vec<Slide>,
                         buf: &mut String,
                         verses: &mut Vec<i64>,
                         idx: &mut usize| {
                if buf.trim().is_empty() || verses.is_empty() {
                    return;
                }
                verses.dedup();
                let s_v = verses[0];
                let e_v = *verses.last().unwrap();
                let list = verse_list(verses);
                let reference = format!("{} {}:{}", book_name, chapter, list);
                let tag = format!("{}:{}", chapter, list);
                let text = buf.trim().to_string();
                slides.push(Slide {
                    id: format!("bible-{}-{}-{}-{}-{}", bible.id, book_id, chapter, s_v, *idx),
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
                        book_id,
                        book_name: book_name.to_string(),
                        chapter,
                        verse: e_v,
                        start_verse: Some(s_v),
                        second_bible_id: None,
                    }),
                    second_text: None,
                    image: None,
                });
                buf.clear();
                verses.clear();
                *idx += 1;
            };

            for (idx, (v, raw_text)) in rows.iter().enumerate() {
                let prefix = format_verse_prefix(chapter, *v, idx == 0, metrics);
                let formatted_verse = if prefix.is_empty() {
                    raw_text.trim().to_string()
                } else {
                    format!("{}\u{00A0}{}", prefix, raw_text.trim())
                };
                let candidate = if buf.is_empty() {
                    formatted_verse.clone()
                } else {
                    format!("{} {}", buf, formatted_verse)
                };
                if metrics.text_fits(&candidate) {
                    buf = candidate;
                    verses_in_buf.push(*v);
                    continue;
                }
                if !buf.is_empty() {
                    flush(&mut slides, &mut buf, &mut verses_in_buf, &mut slide_idx);
                }
                if metrics.text_fits(&formatted_verse) {
                    buf = formatted_verse;
                    verses_in_buf.push(*v);
                } else {
                    let chunks = split_text_to_fit(&formatted_verse, metrics);
                    let total = chunks.len();
                    for (ci, chunk) in chunks.into_iter().enumerate() {
                        if ci + 1 < total {
                            buf = chunk;
                            verses_in_buf.push(*v);
                            flush(&mut slides, &mut buf, &mut verses_in_buf, &mut slide_idx);
                        } else {
                            buf = chunk;
                            verses_in_buf.push(*v);
                        }
                    }
                }
            }
            flush(&mut slides, &mut buf, &mut verses_in_buf, &mut slide_idx);
        }
    }
    slides
}

/// Split overflowing text into as few slides as fit `metrics`, breaking between words, with the
/// words spread evenly over those slides.
fn split_text_to_fit(text: &str, metrics: &SlideBoxMetrics) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || metrics.text_fits(trimmed) {
        return vec![trimmed.to_string()];
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    even_ranges(&words, |t| metrics.text_fits(t)).into_iter().map(|(s, e)| words[s..e].join(" ")).collect()
}

/// Word ranges `[start, end)` covering `words`, each slide as full as `fits` allows (a word too
/// long to fit alone still gets a slide of its own). Continuous Bible text flows like this.
fn fill_ranges(words: &[&str], fits: impl Fn(&str) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < words.len() {
        let (mut lo, mut hi, mut best) = (start + 1, words.len(), start + 1);
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            if fits(&words[start..mid].join(" ")) {
                best = mid;
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        out.push((start, best));
        start = best;
    }
    out
}

/// "13-14, 16" for verses 13, 14 and 16 (ascending, no repeats).
fn verse_list(verses: &[i64]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < verses.len() {
        let mut j = i;
        while j + 1 < verses.len() && verses[j + 1] == verses[j] + 1 {
            j += 1;
        }
        parts.push(if i == j { verses[i].to_string() } else { format!("{}-{}", verses[i], verses[j]) });
        i = j + 1;
    }
    parts.join(", ")
}

/// Word ranges `[start, end)` covering `words`, each fitting by `fits` (a word too long to fit
/// alone still gets a slide of its own). It uses the fewest slides a word-by-word fill needs,
/// then shortens the slides as far as that count allows, so a passage that runs over by a word
/// or two is shared between its slides instead of leaving those words alone on the last one.
fn even_ranges(words: &[&str], fits: impl Fn(&str) -> bool) -> Vec<(usize, usize)> {
    let n = words.len();
    if n == 0 {
        return Vec::new();
    }
    // prefix[i] = characters of words[..i], each followed by one space.
    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0usize);
    for w in words {
        prefix.push(prefix.last().unwrap() + w.chars().count() + 1);
    }
    let chars = |s: usize, e: usize| prefix[e] - prefix[s] - 1;
    // Word-by-word fill where a slide also holds at most `cap` characters.
    let fill = |cap: usize| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut start = 0;
        while start < n {
            let (mut lo, mut hi, mut best) = (start + 1, n, start + 1);
            while lo <= hi {
                let mid = lo + (hi - lo) / 2;
                if chars(start, mid) <= cap && fits(&words[start..mid].join(" ")) {
                    best = mid;
                    lo = mid + 1;
                } else {
                    hi = mid - 1;
                }
            }
            out.push((start, best));
            start = best;
        }
        out
    };
    let full = fill(usize::MAX);
    if full.len() < 2 {
        return full;
    }
    let count = full.len();
    // The smallest character cap that still needs no more slides than the plain fill.
    let (mut lo, mut hi) = (chars(0, n) / count, full.iter().map(|&(s, e)| chars(s, e)).max().unwrap_or(0));
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if fill(mid).len() <= count {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    fill(hi)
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
            start_verse: None,
            second_bible_id: None,
        }),
        second_text: None,
        image: None,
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

    let download_name = conn
        .query_row(
            "SELECT value FROM metadata WHERE key = 'download_name' LIMIT 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let download_source = conn
        .query_row(
            "SELECT value FROM metadata WHERE key = 'download_source' LIMIT 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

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
            download_source: download_source.clone(),
        },
        path: path.to_path_buf(),
        language: book_names::language_of(&books, normalize_book_key),
        books,
        web: download_source.zip(download_name),
    })
}

/// Parse Bible references, OpenLP style:
/// - "Йоан 3:16", "Йоан 3,16" (comma as chapter/verse separator when there is no colon)
/// - "1 Кор 13:4-7", "1Коринтяни 13:4"
/// - "Йоан 3:16-18,20" (verse list), "Йоан 3:16-18; 4:1" (chapter list)
/// - "Joh 3,16.18", "Joh 3,16-4,2", "Joh 3,16; 4,1" (the same with the comma)
/// - "Йоан 3:36-4:2" (across chapters), "Псалм 23", "Псалм 23-24"
pub fn parse_bible_reference(input: &str) -> Option<ParsedRef> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }

    // A leading book number like "1 Кор 13:4" stays with the book name.
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut num_start = None;
    let mut i = 0;
    while i < chars.len() && chars[i].1.is_ascii_digit() {
        i += 1;
    }
    while i < chars.len() && matches!(chars[i].1, ' ' | '.' | '-') {
        i += 1;
    }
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

    // Normalise the numeric part: dashes to '-', drop spaces, "3,16" -> "3:16" when no colon is used.
    let mut rest: String = s[idx..]
        .chars()
        .map(|c| if matches!(c, '–' | '—' | '‒') { '-' } else { c })
        .filter(|c| !c.is_whitespace())
        .collect();
    // "3:16--18": two dashes are one, not a verse below zero.
    while rest.contains("--") {
        rest = rest.replace("--", "-");
    }
    if !rest.contains(':') {
        rest = rest.split(';').map(colon_between_chapter_and_verse).collect::<Vec<_>>().join(";");
    }
    if rest.chars().any(|c| !(c.is_ascii_digit() || matches!(c, ':' | '-' | ',' | ';' | '.'))) {
        return None;
    }

    let mut ranges = Vec::new();
    let mut cur_chapter: Option<i64> = None;
    let mut verse_mode = false;
    let mut sep = ';';
    let mut part = String::new();
    let mut parts: Vec<(char, String)> = Vec::new();
    for c in rest.chars() {
        if matches!(c, ',' | ';' | '.') {
            parts.push((sep, std::mem::take(&mut part)));
            sep = if c == ';' { ';' } else { ',' };
        } else {
            part.push(c);
        }
    }
    parts.push((sep, part));

    for (sep, part) in parts {
        if part.is_empty() {
            continue;
        }
        if sep == ';' {
            verse_mode = false;
        }
        let (lhs, rhs) = match part.split_once('-') {
            Some((a, b)) => (a, Some(b).filter(|b| !b.is_empty())),
            None => (part.as_str(), None),
        };
        // Start point
        let (start_chapter, start_verse) = if let Some((c, v)) = lhs.split_once(':') {
            (c.parse::<i64>().ok()?, Some(v.parse::<i64>().ok()?))
        } else {
            let n: i64 = lhs.parse().ok()?;
            if verse_mode {
                (cur_chapter?, Some(n))
            } else {
                (n, None)
            }
        };
        // End point
        let (end_chapter, end_verse) = match rhs {
            None => (start_chapter, start_verse),
            Some(r) => {
                if let Some((c, v)) = r.split_once(':') {
                    (c.parse::<i64>().ok()?, Some(v.parse::<i64>().ok()?))
                } else {
                    let n: i64 = r.parse().ok()?;
                    if start_verse.is_some() { (start_chapter, Some(n)) } else { (n, None) }
                }
            }
        };
        if start_chapter < 1 || end_chapter < 1 {
            return None;
        }
        cur_chapter = Some(end_chapter);
        verse_mode = end_verse.is_some();
        ranges.push(RefRange {
            start_chapter,
            start_verse,
            end_chapter,
            end_verse,
        });
    }

    if ranges.is_empty() {
        return None;
    }
    Some(ParsedRef { book_query, ranges })
}

/// "3,16" -> "3:16", "3,16-4,2" -> "3:16-4:2"; the commas of a list stay: "3,16,18", "3,16-18,20".
fn colon_between_chapter_and_verse(part: &str) -> String {
    let Some(at) = part.find(['.', ',']) else { return part.to_string() };
    let (chapter, verses) = (&part[..at], &part[at + 1..]);
    // After the end of a range the same sign starts either a list or that end's verse. It is a verse
    // when the list would run backwards.
    if let Some((from, to)) = verses.split_once('-') {
        if let Some((end, next)) = to.split_once(part.as_bytes()[at] as char) {
            let number = |s: &str| s.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<i64>().ok());
            let start = from.rsplit(['.', ',']).next().and_then(number);
            if let (Some(ch), Some(start), Some(e), Some(n)) = (number(chapter), start, number(end), number(next)) {
                if e > ch && (e <= start || n <= e) {
                    return format!("{chapter}:{from}-{end}:{next}");
                }
            }
        }
    }
    format!("{chapter}:{verses}")
}

fn normalize_book_key(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The book a typed name means. `bible` and `ui` are the languages of the Bible and of the console: an
/// abbreviation that is a different book in each ("Jn" is John, but Jonas in Portuguese) is read in the
/// Bible's language first, then as Bulgarian or English, then in the console's language.
fn resolve_book<'a>(books: &'a [BookInfo], query: &str, bible: &str, ui: &str) -> Option<&'a BookInfo> {
    let by_ref = |id: i64| books.iter().find(|b| b.book_reference_id == id);
    let q = normalize_book_key(query);
    if q.is_empty() {
        return None;
    }
    // 1. Exact match against book names in this Bible
    if let Some(b) = books.iter().find(|b| normalize_book_key(&b.name) == q) {
        return Some(b);
    }
    if let Some(b) = book_names::in_language(bible, &q).and_then(by_ref) {
        return Some(b);
    }
    // 2. Exact standard abbreviation ("Ис" = Isaiah, "Ез" = Ezekiel, "Jn" = John). This must come
    //    before prefix matching, or "Ис" would pick Исус Навин and "Ез" Ездра.
    if let Some(ref_id) = alias_exact(&q) {
        if let Some(b) = books.iter().find(|b| b.book_reference_id == ref_id) {
            return Some(b);
        }
    }
    if let Some(b) = book_names::in_language(ui, &q).and_then(by_ref) {
        return Some(b);
    }
    // 3. Prefix match against book names in this Bible
    if let Some(b) = books.iter().find(|b| normalize_book_key(&b.name).starts_with(&q)) {
        return Some(b);
    }
    // 4. Prefix of a standard name or abbreviation
    if let Some(ref_id) = alias_to_book_ref_id(&q) {
        if let Some(b) = books.iter().find(|b| b.book_reference_id == ref_id) {
            return Some(b);
        }
    }
    // 5. A name in any other language ("Ин" is Иоанна, not Исус Навин)
    if let Some(b) = book_names::in_any(&q).and_then(by_ref) {
        return Some(b);
    }
    // 6. Part of a name in this Bible
    if let Some(b) = books.iter().find(|b| normalize_book_key(&b.name).contains(&q)) {
        return Some(b);
    }
    // 7. The names without their accents, and "II Kor" for "2 Kor"
    let plain = book_names::fold(&q);
    if let Some(b) = books.iter().find(|b| book_names::fold(&normalize_book_key(&b.name)).starts_with(&plain)) {
        return Some(b);
    }
    let (count, name) = query.trim().split_once([' ', '.'])?;
    let count = ["I", "II", "III", "IV"].iter().position(|r| r.eq_ignore_ascii_case(count))? + 1;
    resolve_book(books, &format!("{count} {name}"), bible, ui)
}

fn alias_exact(norm: &str) -> Option<i64> {
    BOOK_ALIASES
        .iter()
        .find(|(_, list)| list.iter().any(|a| *a == norm))
        .map(|(id, _)| *id)
}
const BOOK_ALIASES: &[(i64, &[&str])] = &[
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

fn alias_to_book_ref_id(norm: &str) -> Option<i64> {
    if let Some(id) = alias_exact(norm) {
        return Some(id);
    }
    for (id, list) in BOOK_ALIASES {
        if list.iter().any(|a| a.starts_with(norm)) {
            return Some(*id);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(sc: i64, sv: Option<i64>, ec: i64, ev: Option<i64>) -> RefRange {
        RefRange { start_chapter: sc, start_verse: sv, end_chapter: ec, end_verse: ev }
    }

    fn ranges(s: &str) -> Vec<RefRange> {
        parse_bible_reference(s).unwrap_or_else(|| panic!("failed to parse {s}")).ranges
    }

    #[test]
    fn parses_simple_references() {
        let p = parse_bible_reference("Йоан 3:16").unwrap();
        assert_eq!(p.book_query, "Йоан");
        assert_eq!(p.ranges, vec![r(3, Some(16), 3, Some(16))]);
        let p = parse_bible_reference("1 Кор 13:4-7").unwrap();
        assert_eq!(p.book_query, "1 Кор");
        assert_eq!(p.ranges, vec![r(13, Some(4), 13, Some(7))]);
        assert_eq!(ranges("Псалм 23"), vec![r(23, None, 23, None)]);
        assert_eq!(ranges("John 3:16–18"), vec![r(3, Some(16), 3, Some(18))]);
        assert_eq!(ranges("Йоан 3,16"), vec![r(3, Some(16), 3, Some(16))]);
    }

    #[test]
    fn parses_lists_and_cross_chapter_ranges() {
        assert_eq!(
            ranges("Йоан 3:16-18,20"),
            vec![r(3, Some(16), 3, Some(18)), r(3, Some(20), 3, Some(20))]
        );
        assert_eq!(ranges("Йоан 3:36-4:2"), vec![r(3, Some(36), 4, Some(2))]);
        assert_eq!(
            ranges("Йоан 3:16; 4:1-3"),
            vec![r(3, Some(16), 3, Some(16)), r(4, Some(1), 4, Some(3))]
        );
        assert_eq!(ranges("Псалм 23-24"), vec![r(23, None, 24, None)]);
        assert_eq!(ranges("John 3:16--18"), ranges("John 3:16-18"));
        assert_eq!(ranges("John 3:16 – -5"), ranges("John 3:16-5"));
        assert!(parse_bible_reference("Йоан").is_none());
        assert!(parse_bible_reference("Йоан 3:x").is_none());
    }

    fn book(id: i64, name: &str) -> BookInfo {
        BookInfo { id, book_reference_id: id, name: name.into(), chapters: vec![] }
    }

    fn find<'a>(books: &'a [BookInfo], query: &str) -> Option<&'a BookInfo> {
        resolve_book(books, query, "", "bg")
    }

    #[test]
    fn a_comma_between_chapter_and_verse() {
        assert_eq!(ranges("Joh 3,16"), vec![r(3, Some(16), 3, Some(16))]);
        assert_eq!(parse_bible_reference("1-е Коринфянам 13:4").unwrap().book_query, "1-е Коринфянам");
        assert_eq!(ranges("1. Kor 13, 4-7"), vec![r(13, Some(4), 13, Some(7))]);
        assert_eq!(ranges("Joh 3,16.18"), ranges("John 3:16,18"));
        assert_eq!(ranges("Mt 5,3.5.7-9"), ranges("Mt 5:3,5,7-9"));
        assert_eq!(ranges("Joh 3,16-4,2"), ranges("John 3:16-4:2"));
        assert_eq!(ranges("Joh 3,5-6,2.4"), ranges("John 3:5-6:2,4"));
        assert_eq!(ranges("Joh 3,16; 4,1-3"), ranges("John 3:16; 4:1-3"));
        assert_eq!(ranges("Joh 3.16; 4.1"), ranges("John 3:16; 4:1"));
        // Lists stay lists.
        let list = vec![r(3, Some(16), 3, Some(16)), r(3, Some(18), 3, Some(18))];
        assert_eq!(ranges("John 3:16,18"), list);
        assert_eq!(ranges("Joh 3,16,18"), list);
        assert_eq!(ranges("Joh 3,16-18,20"), ranges("John 3:16-18,20"));
        assert_eq!(ranges("John 3:16-18,20"), vec![r(3, Some(16), 3, Some(18)), r(3, Some(20), 3, Some(20))]);
        assert_eq!(ranges("John 3:16; 4,1"), vec![r(3, Some(16), 3, Some(16)), r(4, None, 4, None), r(1, None, 1, None)]);
    }

    /// resolve_book as it was when it knew only Bulgarian and English.
    fn before<'a>(books: &'a [BookInfo], query: &str) -> Option<&'a BookInfo> {
        let q = normalize_book_key(query);
        if q.is_empty() {
            return None;
        }
        let by_ref = |id: Option<i64>| books.iter().find(|b| Some(b.book_reference_id) == id);
        books
            .iter()
            .find(|b| normalize_book_key(&b.name) == q)
            .or_else(|| by_ref(alias_exact(&q)))
            .or_else(|| books.iter().find(|b| normalize_book_key(&b.name).starts_with(&q)))
            .or_else(|| by_ref(alias_to_book_ref_id(&q)))
            .or_else(|| books.iter().find(|b| normalize_book_key(&b.name).contains(&q)))
    }

    /// A Bible whose books are named by the n-th name we know for each.
    fn bible_of(name: impl Fn(&[&str]) -> String) -> Vec<BookInfo> {
        BOOK_ALIASES.iter().map(|(id, names)| book(*id, &name(names))).collect()
    }

    #[test]
    fn bulgarian_and_english_names_mean_what_they_always_did() {
        let cyrillic = |n: &&&str| n.chars().any(|c| c > '\u{400}');
        let longest = |names: Vec<&&str>| names.into_iter().max_by_key(|n| n.chars().count()).unwrap().to_string();
        let bulgarian = bible_of(|n| longest(n.iter().filter(cyrillic).collect()));
        let english = bible_of(|n| longest(n.iter().filter(|n| !cyrillic(n)).collect()));
        // Every name, and everything typed on the way to it.
        let mut typed: std::collections::BTreeSet<String> = Default::default();
        let known = BOOK_ALIASES.iter().flat_map(|(_, n)| n.iter().copied());
        for name in known.chain(crate::bibleimport::books::CANONICAL_BOOKS.iter().flat_map(|b| b.aliases.iter().copied())) {
            let chars: Vec<char> = name.chars().collect();
            typed.extend((1..=chars.len()).map(|n| chars[..n].iter().collect()));
        }
        assert!(typed.len() > 900, "{}", typed.len());
        for books in [&bulgarian, &english] {
            assert_eq!(book_names::language_of(books, normalize_book_key), None);
            for ui in ["bg", "en"] {
                for q in &typed {
                    if let Some(was) = before(books, q) {
                        assert_eq!(resolve_book(books, q, "", ui).unwrap().name, was.name, "{q} ({ui})");
                    }
                }
            }
        }
        // In a Bible of another language too, unless the word means another book in that language.
        for lang in ["de", "es", "fr", "pl", "pt-BR", "ro", "ru"] {
            for (id, names) in BOOK_ALIASES {
                for n in *names {
                    let own = book_names::in_language(lang, n).unwrap_or(*id);
                    assert_eq!(resolve_book(&bulgarian, n, lang, lang).unwrap().book_reference_id, own, "{n} in {lang}");
                    assert_eq!(own != *id, (lang, *n) == ("pt-BR", "jn"), "{n} in {lang}: {own}");
                }
            }
        }
    }

    #[test]
    fn abbreviations_of_the_bibles_own_language() {
        let bible = |names: &[(i64, &str)]| names.iter().map(|(id, n)| book(*id, n)).collect::<Vec<_>>();
        let of = |books: &[BookInfo]| book_names::language_of(books, normalize_book_key).unwrap_or("");
        let named = |books: &[BookInfo], q: &str, ui: &str| resolve_book(books, q, of(books), ui).map(|b| b.book_reference_id);

        let de = bible(&[(1, "1. Mose"), (7, "Richter"), (18, "Hiob"), (26, "Hesekiel"), (43, "Johannes"), (46, "1. Korinther"), (65, "Judas"), (66, "Offenbarung")]);
        assert_eq!(of(&de), "de");
        for (q, id) in [("Joh", 43), ("1 Mo", 1), ("1. Mose", 1), ("Ri", 7), ("Hes", 26), ("1 Kor", 46), ("1.Kor", 46), ("I Kor", 46), ("Jud", 65), ("Offb", 66), ("Jn", 43), ("Йоан", 43)] {
            assert_eq!(named(&de, q, "en"), Some(id), "{q}");
        }
        let ru = bible(&[(9, "1-я Царств"), (23, "Исаия"), (24, "Иеремия"), (40, "От Матфея"), (43, "От Иоанна"), (46, "1-е Коринфянам"), (50, "Филиппийцам"), (57, "Филимону")]);
        assert_eq!(of(&ru), "ru");
        for (q, id) in [("Ин", 43), ("Мф", 40), ("1 Кор", 46), ("Иоанна", 43), ("Ис", 23), ("Иер", 24), ("1 Цар", 9), ("Флп", 50), ("Флм", 57), ("John", 43), ("1-е Коринфянам", 46)] {
            assert_eq!(named(&ru, q, "bg"), Some(id), "{q}");
        }
        let pt = bible(&[(2, "Êxodo"), (18, "Jó"), (19, "Salmos"), (32, "Jonas"), (43, "João"), (58, "Hebreus")]);
        for (q, id) in [("Jó", 18), ("Jo", 43), ("Joao", 43), ("Jn", 32), ("Sal", 19), ("Sl", 19), ("Ex", 2), ("Exodo", 2), ("Hb", 58)] {
            assert_eq!(named(&pt, q, "pt-BR"), Some(id), "{q}");
        }
        let pl = bible(&[(1, "Rodzaju"), (42, "Łukasza"), (43, "Jana"), (46, "1 Koryntian"), (62, "1 Jana")]);
        for (q, id) in [("Rdz", 1), ("Łk", 42), ("Lk", 42), ("J", 43), ("1 J", 62), ("1 Kor", 46), ("I Kor", 46)] {
            assert_eq!(named(&pl, q, "pl"), Some(id), "{q}");
        }
        // In an English Bible the console's language decides, and without it any language that is sure.
        let en = bible(&[(1, "Genesis"), (7, "Judges"), (43, "John"), (44, "Acts"), (65, "Jude")]);
        assert_eq!(named(&en, "Jud", "en"), Some(7));
        assert_eq!(named(&en, "Jud", "de"), Some(65));
        assert_eq!(named(&en, "Ин", "ru"), Some(43));
        assert_eq!(named(&en, "Apg", "en"), Some(44));
        assert_eq!(named(&en, "xyz", "de"), None);
    }

    /// A name in another language goes before a piece from the middle of a name in this Bible.
    #[test]
    fn a_piece_of_a_name_comes_last() {
        let named = |books: &[BookInfo], q: &str| resolve_book(books, q, "", "bg").map(|b| b.book_reference_id);
        let english = crate::bibleimport::books::CANONICAL_BOOKS.iter().filter(|b| b.ref_id <= 66).map(|b| book(b.ref_id, b.name)).collect::<Vec<_>>();
        for (q, id) in [
            ("ab", 31), ("at", 44), ("cl", 51), ("ct", 22), ("et", 17), ("Hes", 26), ("hi", 18), ("in", 43), ("ion", 32), ("Jó", 18),
            ("lm", 25), ("Os", 28), ("Ri", 7), ("st", 59), ("tt", 56),
        ] {
            assert_eq!(named(&english, q), Some(id), "{q}");
        }
        let bulgarian = [book(6, "Исус Навиев"), book(13, "1 Летописи"), book(18, "Йов"), book(43, "Йоан"), book(46, "1 Коринтяни"), book(52, "1 Солунци"), book(54, "1 Тимотей"), book(60, "1 Петрово")];
        for (q, id) in [
            ("Ин", 43), ("Jó", 18),
            ("Навиев", 6), ("Летописи", 13), ("Кор", 46), ("Сол", 52), ("Тим", 54), ("Пет", 60), // pieces, as before
            ("I Кор", 46), ("i кор", 46), ("i. Kor", 46), ("i Tim", 54),
        ] {
            assert_eq!(named(&bulgarian, q), Some(id), "{q}");
        }
        assert_eq!(book_names::in_any("jo"), None, "João or Joël");
        assert_eq!(book_names::in_any("jn"), None, "John or Jonas");
    }

    #[test]
    fn abbreviations_win_over_name_prefixes() {
        let books = vec![
            book(6, "Исус Навин"),
            book(15, "Ездра"),
            book(23, "Исая"),
            book(26, "Езекиил"),
            book(43, "Йоан"),
        ];
        assert_eq!(find(&books, "Ис").unwrap().name, "Исая");
        assert_eq!(find(&books, "Ез").unwrap().name, "Езекиил");
        assert_eq!(find(&books, "Исус Навин").unwrap().name, "Исус Навин");
        assert_eq!(find(&books, "Езд").unwrap().name, "Ездра");
        assert_eq!(find(&books, "Йоан").unwrap().name, "Йоан");
        assert_eq!(find(&books, "Jn").unwrap().name, "Йоан");
    }

    #[test]
    fn formats_titles() {
        let v = |c, n| (43i64, "Йоан", c, n);
        assert_eq!(format_passage_title([v(3, 16), v(3, 17), v(3, 18), v(3, 20)]), "Йоан 3:16-18, 20");
        assert_eq!(format_passage_title([v(3, 36), v(4, 1), v(4, 2)]), "Йоан 3:36; 4:1-2");
        assert_eq!(format_passage_title([v(3, 16)]), "Йоан 3:16");
    }

    #[test]
    fn continuous_fills_each_slide_and_lists_its_verses() {
        // Continuous fills word by word: the last slide holds what is left, however little.
        let words = ["aaaa", "bbbb", "cccc", "dddd", "eeee", "ff"];
        assert_eq!(fill_ranges(&words, |t| t.chars().count() <= 24), vec![(0, 5), (5, 6)]);
        assert_eq!(verse_list(&[13, 14, 16]), "13-14, 16");
        assert_eq!(verse_list(&[9]), "9");
        // The verses of a slide that runs on from 14 into 16 (15 is not in the passage).
        let m = BibleVerseRef {
            bible_id: "b".into(),
            bible_name: "B".into(),
            book_id: 1,
            book_name: "Битие".into(),
            chapter: 19,
            verse: 16,
            start_verse: Some(14),
            second_bible_id: None,
        };
        assert_eq!(slide_verses(&m, "шегува. {su}16{/su}\u{00A0}Но той се бавеше"), vec![14, 16]);
        // Without verse numbers: first to last.
        assert_eq!(slide_verses(&m, "plain"), vec![14, 15, 16]);
    }

    #[test]
    fn overflow_is_shared_between_slides() {
        // A fill word by word would leave "ff" alone on a second slide.
        let words = ["aaaa", "bbbb", "cccc", "dddd", "eeee", "ff"];
        let fits = |t: &str| t.chars().count() <= 24;
        let r = even_ranges(&words, fits);
        assert_eq!(r, vec![(0, 3), (3, 6)]);
        // Fewest slides still: text that fits stays one slide, and every slide fits.
        assert_eq!(even_ranges(&words, |t| t.len() <= 100), vec![(0, 6)]);
        let long: Vec<String> = (0..50).map(|i| format!("w{i}")).collect();
        let long: Vec<&str> = long.iter().map(|s| s.as_str()).collect();
        let r = even_ranges(&long, |t| t.chars().count() <= 40);
        let plain = (long.join(" ").chars().count() + 40) / 41;
        assert!(r.len() <= plain + 1, "{r:?}");
        let sizes: Vec<usize> = r.iter().map(|&(s, e)| long[s..e].join(" ").chars().count()).collect();
        assert!(sizes.iter().all(|&c| c <= 40));
        assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 12, "{sizes:?}");
        // A word too long for any slide still gets one.
        assert_eq!(even_ranges(&["toolongword", "x"], |t| t.len() <= 5), vec![(0, 1), (1, 2)]);
    }

    #[test]
    fn verse_keys_survive_reflow() {
        let meta = |s: Option<i64>, e: i64| BibleVerseRef {
            bible_id: "b".into(),
            bible_name: "B".into(),
            book_id: 43,
            book_name: "Йоан".into(),
            chapter: 3,
            verse: e,
            start_verse: s,
            second_bible_id: None,
        };
        let slide = |m: BibleVerseRef| Slide {
            id: "x".into(),
            tag: String::new(),
            openlp_key: None,
            section_type: SectionType::Bible,
            text: String::new(),
            raw_text: String::new(),
            footer: None,
            verse_ref: None,
            bible_meta: Some(m),
            second_text: None,
            image: None,
        };
        let item = ServiceItem {
            id: "i".into(),
            kind: ServiceItemKind::Bible,
            title: String::new(),
            subtitle: None,
            slides: vec![slide(meta(Some(16), 18)), slide(meta(None, 20))],
            notes: String::new(),
            theme_name: None,
            source_id: None,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            play: Default::default(),
            web: None,
            own_words: false,
        };
        assert_eq!(item_verse_keys(&item), vec![[43, 3, 16], [43, 3, 17], [43, 3, 18], [43, 3, 20]]);
        assert_eq!(item_passage_title(&item).unwrap(), "Йоан 3:16-18, 20");
    }

    #[test]
    fn verse_number_styles_and_continuous_whole_verses() {
        let mut m = SlideBoxMetrics::default_metrics();
        assert_eq!(format_verse_prefix(3, 16, true, &m), "{su}16{/su}");
        m.only_new_chapters = true;
        assert_eq!(format_verse_prefix(3, 16, true, &m), "{su}3:16{/su}");
        assert_eq!(format_verse_prefix(3, 17, false, &m), "{su}17{/su}");
        m.verse_display_style = BibleVerseDisplayStyle::Round;
        assert_eq!(format_verse_prefix(3, 16, true, &m), "{su}(3:16){/su}");
        m.verse_display_style = BibleVerseDisplayStyle::Square;
        assert_eq!(format_verse_prefix(3, 17, false, &m), "{su}[17]{/su}");
        m.show_verse_numbers = false;
        assert_eq!(format_verse_prefix(3, 16, true, &m), "");

        // slide_verses extracts verse numbers from bracketed & chapter-prefixed styles
        let meta = BibleVerseRef {
            bible_id: "b".into(),
            bible_name: "B".into(),
            book_id: 43,
            book_name: "Йоан".into(),
            chapter: 3,
            verse: 18,
            start_verse: Some(16),
            second_bible_id: None,
        };
        assert_eq!(slide_verses(&meta, "{su}(3:16){/su} a {su}(18){/su} b"), vec![16, 18]);

        // ContinuousWholeVerses keeps whole verses intact when they fit on a fresh slide
        let bible = BibleInfo {
            id: "b".into(),
            name: "B".into(),
            file_name: "b.sqlite".into(),
            book_count: 1,
            verse_count: 3,
            download_source: None,
        };
        let mut tight = SlideBoxMetrics::default_metrics();
        tight.height_px = tight.line_height_px * 2.2; // fits ~2 lines
        let v1 = "word ".repeat(12);
        let v2 = "next ".repeat(12);
        let slides = build_run_slides(
            &bible,
            43,
            "Йоан",
            3,
            &[(1, v1.trim().into()), (2, v2.trim().into())],
            BibleLayoutStyle::ContinuousWholeVerses,
            &tight,
        );
        assert_eq!(slides.len(), 2);
        assert!(slides[0].text.contains("word") && !slides[0].text.contains("next"));
        assert!(slides[1].text.contains("next"));
    }
}
