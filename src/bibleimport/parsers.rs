//! Parsers for OSIS XML, Zefania XML, OpenSong XML, and CSV Bibles.

use std::collections::BTreeMap;

use anyhow::{Context, Result, anyhow, bail};
use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, BytesText, Event};

use super::books::{FIRST_UNKNOWN_REF_ID, canonical_by_ref_id, resolve_book_ref_id};
use super::{BibleFormat, ParsedBible, ParsedBook, ParsedVerse};

/// Auto-detect the Bible format from the file's leading bytes and extension.
pub fn detect_format(bytes: &[u8], file_name: &str) -> Result<BibleFormat> {
    if bytes.starts_with(b"SQLite format 3\0") {
        return Ok(BibleFormat::OpenLpSqlite);
    }
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "sqlite" || ext == "db" {
        return Ok(BibleFormat::OpenLpSqlite);
    }
    if ext == "csv" {
        return Ok(BibleFormat::Csv);
    }

    // Inspect the beginning of the text for XML root tags.
    let head = std::str::from_utf8(&bytes[..bytes.len().min(8192)])
        .unwrap_or_else(|e| std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or(""));
    let lower = head.to_ascii_lowercase();
    if lower.contains("<osis") {
        return Ok(BibleFormat::Osis);
    }
    if lower.contains("<xmlbible") {
        return Ok(BibleFormat::Zefania);
    }
    if lower.contains("<bible") || ext == "xmm" {
        return Ok(BibleFormat::OpenSong);
    }
    if ext == "xml" {
        bail!("Unrecognised XML Bible format (expected OSIS <osis>, Zefania <XMLBIBLE>, or OpenSong <bible>)");
    }
    // Fall back to CSV if it looks like comma/semicolon separated text
    if head.lines().any(|l| l.contains(',') || l.contains(';')) {
        return Ok(BibleFormat::Csv);
    }
    bail!("Could not detect Bible file format; please choose the format explicitly")
}

fn attr_val(e: &BytesStart<'_>, name: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        let key = std::str::from_utf8(a.key.as_ref()).ok()?;
        let local = key.rsplit(':').next().unwrap_or(key);
        if local.eq_ignore_ascii_case(name) {
            return a.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

/// The text of an XML piece, with the HTML entities some Bibles use. One that nobody knows stays as
/// it is written: a verse must not lose its words over it.
fn text_of(e: &BytesText<'_>) -> String {
    e.unescape_with(|name| {
        Some(match name {
            "nbsp" => " ",
            "ndash" => "\u{2013}",
            "mdash" => "\u{2014}",
            "hellip" => "\u{2026}",
            "laquo" => "\u{ab}",
            "raquo" => "\u{bb}",
            "bdquo" => "\u{201e}",
            "ldquo" => "\u{201c}",
            "rdquo" => "\u{201d}",
            "lsquo" => "\u{2018}",
            "rsquo" => "\u{2019}",
            _ => return resolve_predefined_entity(name),
        })
    })
    .map(|t| t.into_owned())
    .unwrap_or_else(|_| String::from_utf8_lossy(e.as_ref()).into_owned())
}

/// A new line or paragraph inside a verse: a space goes there, or two words become one.
fn is_break(tag: &str) -> bool {
    ["br", "lb", "l", "lg", "p"].iter().any(|b| tag.eq_ignore_ascii_case(b))
}

fn clean_verse_text(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_osis_ref(osis_id: &str) -> Option<(String, i64, i64)> {
    // Handles "Gen.1.1" or space-separated "Gen.1.1 Gen.1.2" (take the first)
    let first = osis_id.split_whitespace().next()?;
    let mut parts = first.split('.');
    let book = parts.next()?.trim().to_string();
    let ch: i64 = parts.next()?.trim().parse().ok()?;
    let v: i64 = parts.next()?.trim().parse().ok()?;
    if ch < 1 || v < 1 {
        return None;
    }
    Some((book, ch, v))
}

fn parse_osis_chapter(osis_id: &str) -> Option<(String, i64)> {
    let first = osis_id.split_whitespace().next()?;
    let mut parts = first.split('.');
    let book = parts.next()?.trim().to_string();
    let ch: i64 = parts.next()?.trim().parse().ok()?;
    if ch < 1 {
        return None;
    }
    Some((book, ch))
}

struct BookAccumulator {
    /// Ordered by book_reference_id (1..=66) (the rest: books OpenLP has no number for)
    books: BTreeMap<i64, (String, BTreeMap<(i64, i64), String>)>,
    next_fallback_id: i64,
}

impl BookAccumulator {
    fn new() -> Self {
        Self {
            books: BTreeMap::new(),
            next_fallback_id: FIRST_UNKNOWN_REF_ID,
        }
    }

    fn resolve_or_alloc(&mut self, raw_name: &str, explicit_ref_id: Option<i64>) -> (i64, String) {
        let ref_id = explicit_ref_id
            .filter(|id| (1..=66).contains(id))
            .or_else(|| resolve_book_ref_id(raw_name));
        if let Some(rid) = ref_id {
            let display_name = if raw_name.trim().is_empty()
                || raw_name.trim().parse::<i64>().is_ok()
                || canonical_by_ref_id(rid)
                    .map(|c| c.osis.eq_ignore_ascii_case(raw_name.trim()))
                    .unwrap_or(false)
            {
                canonical_by_ref_id(rid)
                    .map(|c| c.name.to_string())
                    .unwrap_or_else(|| raw_name.trim().to_string())
            } else {
                raw_name.trim().to_string()
            };
            (rid, display_name)
        } else {
            // Check if we already allocated a fallback id for this exact name
            if let Some((&id, _)) = self
                .books
                .iter()
                .find(|(id, (n, _))| **id >= FIRST_UNKNOWN_REF_ID && n.eq_ignore_ascii_case(raw_name.trim()))
            {
                return (id, raw_name.trim().to_string());
            }
            let id = self.next_fallback_id;
            self.next_fallback_id += 1;
            let name = if raw_name.trim().is_empty() {
                format!("Book {id}")
            } else {
                raw_name.trim().to_string()
            };
            (id, name)
        }
    }

    fn push_verse(&mut self, ref_id: i64, book_name: &str, chapter: i64, verse: i64, text: &str) {
        let cleaned = clean_verse_text(text);
        if cleaned.is_empty() || chapter < 1 || verse < 1 {
            return;
        }
        let entry = self
            .books
            .entry(ref_id)
            .or_insert_with(|| (book_name.to_string(), BTreeMap::new()));
        if entry.0.is_empty() && !book_name.is_empty() {
            entry.0 = book_name.to_string();
        }
        entry
            .1
            .entry((chapter, verse))
            .and_modify(|existing| {
                existing.push(' ');
                existing.push_str(&cleaned);
            })
            .or_insert(cleaned);
    }

    fn finish(self, name: Option<String>) -> Result<ParsedBible> {
        let mut books = Vec::new();
        let mut total = 0usize;
        for (ref_id, (book_name, verses_map)) in self.books {
            if verses_map.is_empty() {
                continue;
            }
            let testament_id = match ref_id {
                ..=39 => 1,
                40..=66 => 2,
                _ => 3,
            };
            let verses: Vec<ParsedVerse> = verses_map
                .into_iter()
                .map(|((chapter, verse), text)| ParsedVerse { chapter, verse, text })
                .collect();
            total += verses.len();
            books.push(ParsedBook {
                ref_id,
                testament_id,
                name: book_name,
                verses,
            });
        }
        if total == 0 {
            bail!("No verses found in the file");
        }
        Ok(ParsedBible { name, books })
    }
}

/// Parse an OSIS XML Bible (`.xml`).
/// Supports both container `<verse osisID="Gen.1.1">…</verse>` and milestone
/// `<verse sID="Gen.1.1" osisID="Gen.1.1"/>…<verse eID="Gen.1.1"/>` encodings.
pub fn parse_osis(xml: &str) -> Result<ParsedBible> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut acc = BookAccumulator::new();
    let mut bible_name: Option<String> = None;
    let mut saw_osis = false;

    let mut in_header = false;
    let mut in_header_title = false;
    let mut header_title_buf = String::new();

    let mut skip_depth: usize = 0;

    let mut cur_book: Option<(i64, String)> = None;
    let mut cur_chapter: i64 = 0;

    // Active verse: (book_ref_id, book_name, chapter, verse, is_milestone, text_buf)
    let mut active_verse: Option<(i64, String, i64, i64, bool, String)> = None;

    let flush_verse = |active: &mut Option<(i64, String, i64, i64, bool, String)>, acc: &mut BookAccumulator| {
        if let Some((rid, bname, ch, v, _, text)) = active.take() {
            acc.push_verse(rid, &bname, ch, v, &text);
        }
    };

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("osis") || tag.eq_ignore_ascii_case("osisText") {
                    saw_osis = true;
                }
                if tag.eq_ignore_ascii_case("header") {
                    in_header = true;
                } else if in_header && tag.eq_ignore_ascii_case("title") && bible_name.is_none() {
                    in_header_title = true;
                    header_title_buf.clear();
                } else if !in_header {
                    if skip_depth > 0 {
                        skip_depth += 1;
                    } else if tag.eq_ignore_ascii_case("note")
                        || tag.eq_ignore_ascii_case("title")
                        || tag.eq_ignore_ascii_case("rdg")
                    {
                        skip_depth = 1;
                    } else if tag.eq_ignore_ascii_case("div") {
                        let div_type = attr_val(e, "type").unwrap_or_default();
                        if div_type.eq_ignore_ascii_case("book") {
                            flush_verse(&mut active_verse, &mut acc);
                            if let Some(osis_id) = attr_val(e, "osisID") {
                                cur_book = Some(acc.resolve_or_alloc(&osis_id, None));
                                cur_chapter = 0;
                            }
                        }
                    } else if tag.eq_ignore_ascii_case("chapter") {
                        flush_verse(&mut active_verse, &mut acc);
                        if let Some(osis_id) = attr_val(e, "osisID") {
                            if let Some((bk, ch)) = parse_osis_chapter(&osis_id) {
                                if cur_book.is_none() {
                                    cur_book = Some(acc.resolve_or_alloc(&bk, None));
                                }
                                cur_chapter = ch;
                            }
                        } else if let Some(n) = attr_val(e, "n").and_then(|s| s.parse::<i64>().ok()) {
                            cur_chapter = n;
                        }
                    } else if tag.eq_ignore_ascii_case("verse") {
                        flush_verse(&mut active_verse, &mut acc);
                        if let Some(osis_id) = attr_val(e, "osisID") {
                            if let Some((bk, ch, v)) = parse_osis_ref(&osis_id) {
                                let (rid, bname) = acc.resolve_or_alloc(&bk, None);
                                cur_book = Some((rid, bname.clone()));
                                cur_chapter = ch;
                                active_verse = Some((rid, bname, ch, v, false, String::new()));
                            }
                        } else if let (Some((rid, bname)), Some(v)) = (
                            cur_book.clone(),
                            attr_val(e, "n").and_then(|s| s.parse::<i64>().ok()),
                        ) {
                            if cur_chapter >= 1 && v >= 1 {
                                active_verse = Some((rid, bname, cur_chapter, v, false, String::new()));
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if in_header || skip_depth > 0 {
                    // ignore
                } else if is_break(tag) {
                    if let Some(v) = active_verse.as_mut() {
                        v.5.push(' ');
                    }
                } else if tag.eq_ignore_ascii_case("chapter") {
                    flush_verse(&mut active_verse, &mut acc);
                    if let Some(osis_id) = attr_val(e, "osisID").or_else(|| attr_val(e, "sID")) {
                        if let Some((bk, ch)) = parse_osis_chapter(&osis_id) {
                            cur_book = Some(acc.resolve_or_alloc(&bk, None));
                            cur_chapter = ch;
                        }
                    }
                } else if tag.eq_ignore_ascii_case("verse") {
                    if attr_val(e, "eID").is_some() {
                        flush_verse(&mut active_verse, &mut acc);
                    } else if let Some(osis_id) = attr_val(e, "osisID").or_else(|| attr_val(e, "sID")) {
                        flush_verse(&mut active_verse, &mut acc);
                        if let Some((bk, ch, v)) = parse_osis_ref(&osis_id) {
                            let (rid, bname) = acc.resolve_or_alloc(&bk, None);
                            cur_book = Some((rid, bname.clone()));
                            cur_chapter = ch;
                            active_verse = Some((rid, bname, ch, v, true, String::new()));
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("header") {
                    in_header = false;
                    in_header_title = false;
                } else if in_header_title && tag.eq_ignore_ascii_case("title") {
                    in_header_title = false;
                    let t = clean_verse_text(&header_title_buf);
                    if !t.is_empty() && bible_name.is_none() {
                        bible_name = Some(t);
                    }
                } else if skip_depth > 0 {
                    skip_depth -= 1;
                } else if tag.eq_ignore_ascii_case("verse") {
                    if active_verse.as_ref().is_some_and(|v| !v.4) {
                        flush_verse(&mut active_verse, &mut acc);
                    }
                } else if tag.eq_ignore_ascii_case("chapter") {
                    flush_verse(&mut active_verse, &mut acc);
                } else if is_break(tag) {
                    if let Some(v) = active_verse.as_mut() {
                        v.5.push(' ');
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                let text = text_of(e);
                if in_header_title {
                    header_title_buf.push_str(&text);
                } else if !in_header && skip_depth == 0 {
                    if let Some((_, _, _, _, _, ref mut vbuf)) = active_verse {
                        vbuf.push_str(&text);
                    }
                }
            }
            Ok(Event::CData(ref e)) => {
                let text = std::str::from_utf8(e.as_ref()).unwrap_or("");
                if in_header_title {
                    header_title_buf.push_str(text);
                } else if !in_header && skip_depth == 0 {
                    if let Some((_, _, _, _, _, ref mut vbuf)) = active_verse {
                        vbuf.push_str(text);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("Invalid OSIS XML: {e}")),
            _ => {}
        }
        buf.clear();
    }
    flush_verse(&mut active_verse, &mut acc);
    if !saw_osis {
        bail!("Not an OSIS XML file (missing <osis> root element)");
    }
    acc.finish(bible_name)
}

/// Parse a Zefania XML Bible (`.xml`).
pub fn parse_zefania(xml: &str) -> Result<ParsedBible> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut acc = BookAccumulator::new();
    let mut bible_name: Option<String> = None;
    let mut saw_root = false;

    let mut in_info = false;
    let mut in_info_title = false;
    let mut info_title_buf = String::new();
    let mut skip_depth: usize = 0;

    let mut cur_book: Option<(i64, String)> = None;
    let mut cur_chapter: i64 = 0;
    let mut cur_verse: Option<(i64, String)> = None;

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("xmlbible") {
                    saw_root = true;
                    if let Some(bn) = attr_val(e, "biblename").filter(|s| !s.trim().is_empty()) {
                        bible_name = Some(bn.trim().to_string());
                    }
                } else if tag.eq_ignore_ascii_case("information") {
                    in_info = true;
                } else if in_info && tag.eq_ignore_ascii_case("title") {
                    in_info_title = true;
                    info_title_buf.clear();
                } else if !in_info {
                    if skip_depth > 0 {
                        skip_depth += 1;
                    } else if tag.eq_ignore_ascii_case("note")
                        || tag.eq_ignore_ascii_case("prolog")
                        || tag.eq_ignore_ascii_case("caption")
                        || tag.eq_ignore_ascii_case("remark")
                    {
                        skip_depth = 1;
                    } else if tag.eq_ignore_ascii_case("biblebook") {
                        let bnum = attr_val(e, "bnumber").and_then(|s| s.trim().parse::<i64>().ok());
                        let bname = attr_val(e, "bname")
                            .or_else(|| attr_val(e, "bsname"))
                            .unwrap_or_default();
                        cur_book = Some(acc.resolve_or_alloc(&bname, bnum));
                        cur_chapter = 0;
                    } else if tag.eq_ignore_ascii_case("chapter") {
                        cur_chapter = attr_val(e, "cnumber")
                            .and_then(|s| s.trim().parse::<i64>().ok())
                            .unwrap_or(0);
                    } else if tag.eq_ignore_ascii_case("vers") {
                        if let Some(vnum) = attr_val(e, "vnumber").and_then(|s| s.trim().parse::<i64>().ok()) {
                            cur_verse = Some((vnum, String::new()));
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("information") {
                    in_info = false;
                    in_info_title = false;
                } else if in_info_title && tag.eq_ignore_ascii_case("title") {
                    in_info_title = false;
                    let t = clean_verse_text(&info_title_buf);
                    if !t.is_empty() {
                        bible_name = Some(t);
                    }
                } else if skip_depth > 0 {
                    skip_depth -= 1;
                } else if tag.eq_ignore_ascii_case("vers") {
                    if let (Some((rid, bname)), Some((vnum, text))) = (cur_book.as_ref(), cur_verse.take()) {
                        acc.push_verse(*rid, bname, cur_chapter, vnum, &text);
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                let text = text_of(e);
                if in_info_title {
                    info_title_buf.push_str(&text);
                } else if !in_info && skip_depth == 0 {
                    if let Some((_, ref mut vbuf)) = cur_verse {
                        vbuf.push_str(&text);
                    }
                }
            }
            Ok(Event::Empty(ref e)) if is_break(std::str::from_utf8(e.local_name().as_ref()).unwrap_or("")) => {
                if let Some((_, ref mut vbuf)) = cur_verse {
                    vbuf.push(' ');
                }
            }
            Ok(Event::CData(ref e)) => {
                let text = std::str::from_utf8(e.as_ref()).unwrap_or("");
                if in_info_title {
                    info_title_buf.push_str(text);
                } else if !in_info && skip_depth == 0 {
                    if let Some((_, ref mut vbuf)) = cur_verse {
                        vbuf.push_str(text);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("Invalid Zefania XML: {e}")),
            _ => {}
        }
        buf.clear();
    }
    if !saw_root {
        bail!("Not a Zefania XML file (missing <XMLBIBLE> root element)");
    }
    acc.finish(bible_name)
}

/// Parse an OpenSong XML Bible (`.xmm` / `.xml`):
/// `<bible><b n="Genesis"><c n="1"><v n="1">In the beginning…</v></c></b></bible>`.
pub fn parse_opensong(xml: &str) -> Result<ParsedBible> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut acc = BookAccumulator::new();
    let mut bible_name: Option<String> = None;
    let mut saw_root = false;

    let mut cur_book: Option<(i64, String)> = None;
    let mut cur_chapter: i64 = 0;
    let mut cur_verse: Option<(i64, String)> = None;

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("bible") {
                    saw_root = true;
                    if let Some(n) = attr_val(e, "name")
                        .or_else(|| attr_val(e, "title"))
                        .filter(|s| !s.trim().is_empty())
                    {
                        bible_name = Some(n.trim().to_string());
                    }
                } else if tag.eq_ignore_ascii_case("b") {
                    let bname = attr_val(e, "n")
                        .or_else(|| attr_val(e, "name"))
                        .unwrap_or_default();
                    cur_book = Some(acc.resolve_or_alloc(&bname, None));
                    cur_chapter = 0;
                } else if tag.eq_ignore_ascii_case("c") {
                    cur_chapter = attr_val(e, "n")
                        .and_then(|s| s.trim().parse::<i64>().ok())
                        .unwrap_or(0);
                } else if tag.eq_ignore_ascii_case("v") {
                    if let Some(vnum) = attr_val(e, "n").and_then(|s| s.trim().parse::<i64>().ok()) {
                        cur_verse = Some((vnum, String::new()));
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("v") {
                    if let (Some((rid, bname)), Some((vnum, text))) = (cur_book.as_ref(), cur_verse.take()) {
                        acc.push_verse(*rid, bname, cur_chapter, vnum, &text);
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                if let Some((_, ref mut vbuf)) = cur_verse {
                    vbuf.push_str(&text_of(e));
                }
            }
            Ok(Event::Empty(ref e)) if is_break(std::str::from_utf8(e.local_name().as_ref()).unwrap_or("")) => {
                if let Some((_, ref mut vbuf)) = cur_verse {
                    vbuf.push(' ');
                }
            }
            Ok(Event::CData(ref e)) => {
                if let Some((_, ref mut vbuf)) = cur_verse {
                    vbuf.push_str(std::str::from_utf8(e.as_ref()).unwrap_or(""));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("Invalid OpenSong XML: {e}")),
            _ => {}
        }
        buf.clear();
    }
    if !saw_root {
        bail!("Not an OpenSong XML file (missing <bible> root element)");
    }
    acc.finish(bible_name)
}

/// Split one RFC-4180 CSV line using `delim` (`,` or `;`), handling quoted fields and `""`.
fn parse_csv_row(line: &str, delim: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && cur.is_empty() {
            in_quotes = true;
        } else if c == delim {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

/// Parse a CSV Bible (`book,chapter,verse,text`, header optional, quoted fields supported,
/// book column may be a 1..66 number or a book name/abbreviation).
pub fn parse_csv(csv: &str) -> Result<ParsedBible> {
    let csv = csv.strip_prefix('\u{feff}').unwrap_or(csv);
    let mut acc = BookAccumulator::new();

    // Detect delimiter from the first non-empty line
    let first_line = csv
        .lines()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| anyhow!("CSV file is empty"))?;
    let comma_cols = parse_csv_row(first_line, ',').len();
    let semi_cols = parse_csv_row(first_line, ';').len();
    let delim = if comma_cols >= 4 {
        ','
    } else if semi_cols >= 4 {
        ';'
    } else {
        ','
    };

    for (line_idx, raw_line) in csv.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let cols = parse_csv_row(line, delim);
        if cols.len() < 4 {
            if line_idx == 0 {
                continue;
            }
            bail!("CSV line {}: expected 4 columns (book,chapter,verse,text), got {}", line_idx + 1, cols.len());
        }
        let ch = match cols[1].trim().parse::<i64>() {
            Ok(n) if n >= 1 => n,
            _ if line_idx == 0 => continue, // header row
            _ => bail!("CSV line {}: invalid chapter number '{}'", line_idx + 1, cols[1].trim()),
        };
        let v = match cols[2].trim().parse::<i64>() {
            Ok(n) if n >= 1 => n,
            _ if line_idx == 0 => continue,
            _ => bail!("CSV line {}: invalid verse number '{}'", line_idx + 1, cols[2].trim()),
        };
        // If unquoted commas existed in the text column, rejoin cols[3..]
        let text = if cols.len() == 4 {
            cols[3].clone()
        } else {
            cols[3..].join(&delim.to_string())
        };
        let raw_book = cols[0].trim();
        let (rid, bname) = acc.resolve_or_alloc(raw_book, None);
        acc.push_verse(rid, &bname, ch, v, &text);
    }

    acc.finish(None).context("CSV Bible import failed")
}
