use quick_xml::events::Event;
use quick_xml::Reader;

use crate::model::{SectionType, Slide};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedVerse {
    pub verse_type: String,
    pub label: String,
    pub raw_text: String,
    /// OpenLP's optional `lang` attribute, kept so saving doesn't drop it.
    pub lang: Option<String>,
}

impl ParsedVerse {
    pub fn key(&self) -> String {
        format!("{}{}", self.verse_type.to_ascii_lowercase(), self.label)
    }

    pub fn display_tag(&self) -> String {
        let prefix = match self.verse_type.to_ascii_lowercase().as_str() {
            "v" => "V",
            "c" => "C",
            "b" => "B",
            "p" => "P",
            "i" => "I",
            "e" => "E",
            "custom" => "",
            _ => "O",
        };
        if prefix.is_empty() {
            self.label.clone()
        } else {
            format!("{}{}", prefix, self.label)
        }
    }
}

/// Strip inline ChordPro chords like `[G]`, `[Em7]`, `[C#m/G#]`, `[D7]` while leaving
/// ordinary bracketed text (like Cyrillic notes) intact.
/// OpenLP's `clean_string`: drop apostrophes, turn every run of non-word characters into one
/// space, lowercase. Used for `songs.search_title` / `songs.search_lyrics`, which OpenLP searches.
pub fn openlp_clean_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_gap = false;
    for c in s.chars() {
        if matches!(c, '\'' | '`' | '’' | 'ʻ' | '′') {
            continue;
        }
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            in_gap = false;
        } else if !in_gap {
            out.push(' ');
            in_gap = true;
        }
    }
    out
}

/// Remove OpenLP formatting tags like `{r}`, `{/r}`, `{br}` (OpenLP's `remove_tags`).
pub fn remove_format_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        match after.find('}') {
            Some(end) if end <= 24 && !after[1..end].contains(char::is_whitespace) => {
                if &after[1..end] == "br" {
                    out.push('\n');
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// OpenLP's `search_lyrics` value for a list of verses.
pub fn openlp_search_lyrics(verses: &[ParsedVerse]) -> String {
    verses
        .iter()
        .map(|v| openlp_clean_string(&remove_format_tags(&strip_chords(&v.raw_text))))
        .collect::<Vec<_>>()
        .join(" ")
}

/// OpenLP's `search_title` value.
pub fn openlp_search_title(title: &str, alternate_title: &str) -> String {
    format!("{}@{}", openlp_clean_string(title.trim()), openlp_clean_string(alternate_title.trim()))
}

pub fn strip_chords(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '[' {
            let mut buf = String::new();
            let mut closed = false;
            for nc in chars.by_ref() {
                if nc == ']' {
                    closed = true;
                    break;
                }
                buf.push(nc);
            }
            if closed && is_chord_token(&buf) {
                continue;
            }
            out.push('[');
            out.push_str(&buf);
            if closed {
                out.push(']');
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn is_chord_token(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.len() > 12 {
        return false;
    }
    // As in web/src/lib/chords.js, after OpenLP: "(C/D)", an optional chord, is one too.
    let mut chars = trimmed.trim_start_matches(['(', '=', '|']).chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !matches!(first, 'A'..='G' | 'H') {
        return false;
    }
    chars.all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '#' | 'b' | '/' | '+' | '-' | '°' | 'Δ' | '(' | ')')
    })
}

/// Parse OpenLP song or custom_slide XML into verses.
pub fn parse_openlp_xml(xml: &str) -> Vec<ParsedVerse> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut verses = Vec::new();
    let mut current_type = String::new();
    let mut current_label = String::new();
    let mut current_text = String::new();
    let mut in_verse = false;
    let mut current_lang: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == b"verse" => {
                in_verse = true;
                current_type.clear();
                current_label.clear();
                current_text.clear();
                current_lang = None;
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    let val = attr.unescape_value().unwrap_or_default().into_owned();
                    if key == b"type" {
                        current_type = val;
                    } else if key == b"label" {
                        current_label = val;
                    } else if key == b"lang" && !val.is_empty() {
                        current_lang = Some(val);
                    }
                }
                if current_type.is_empty() {
                    current_type = "v".to_string();
                }
                if current_label.is_empty() {
                    current_label = (verses.len() + 1).to_string();
                }
            }
            Ok(Event::CData(e)) if in_verse => {
                if let Ok(text) = std::str::from_utf8(e.as_ref()) {
                    current_text.push_str(text);
                }
            }
            Ok(Event::Text(e)) if in_verse => {
                if let Ok(text) = e.unescape() {
                    current_text.push_str(&text);
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == b"verse" => {
                in_verse = false;
                verses.push(ParsedVerse {
                    verse_type: current_type.clone(),
                    label: current_label.clone(),
                    // Kept exactly as stored so saving doesn't rewrite OpenLP's text.
                    raw_text: current_text.clone(),
                    lang: current_lang.clone(),
                });
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    // Fallback if XML was plain text or malformed
    if verses.is_empty() && !xml.trim().is_empty() && !xml.trim_start().starts_with('<') {
        for (idx, chunk) in xml.split("\n\n").enumerate() {
            let trimmed = chunk.trim();
            if !trimmed.is_empty() {
                verses.push(ParsedVerse {
                    verse_type: "v".to_string(),
                    label: (idx + 1).to_string(),
                    raw_text: trimmed.to_string(),
                    lang: None,
                });
            }
        }
    }

    verses
}

/// Most verses a verse order expands to. Real songs have a few dozen; a broken or crafted
/// order of a million entries (an imported file's `verseOrder`) must not build a million
/// slides and send them to every screen each time the song is shown.
pub const MAX_ORDER_SLIDES: usize = 2000;

/// Expand parsed verses according to OpenLP `verse_order` (e.g. "v1 c1 v2 c1").
pub fn build_song_slides(
    song_id: i64,
    xml: &str,
    verse_order: &str,
    footer: Option<String>,
) -> Vec<Slide> {
    let parsed = parse_openlp_xml(xml);

    let ordered: Vec<&ParsedVerse> = if !verse_order.trim().is_empty() {
        // As OpenLP's SongMediaItem.generate_slide_data: each verse-order entry adds every verse
        // of that type and label, in lyrics order (several verses may share a label, e.g. a
        // verse continued on a second slide), or every verse of that type when the entry has
        // no number ("v").
        let mut list = Vec::new();
        for tok in verse_order.split_whitespace() {
            if list.len() >= MAX_ORDER_SLIDES {
                break;
            }
            let tok = tok.to_lowercase();
            let mut chars = tok.chars();
            let Some(kind) = chars.next() else { continue };
            let label = chars.as_str();
            for v in &parsed {
                let same_kind = v.verse_type.chars().next().is_some_and(|c| c.to_lowercase().eq(std::iter::once(kind)));
                if same_kind && (label.is_empty() || v.label.to_lowercase() == label) {
                    list.push(v);
                }
            }
        }
        if list.is_empty() {
            parsed.iter().collect()
        } else {
            list
        }
    } else {
        parsed.iter().collect()
    };

    ordered
        .into_iter()
        .flat_map(|v| slide_pages(&v.raw_text).into_iter().map(move |page| (v, page)))
        .enumerate()
        .map(|(idx, (v, page))| Slide {
            id: format!("song-{}-{}", song_id, idx),
            tag: v.display_tag(),
            openlp_key: Some(v.key()),
            section_type: SectionType::from_openlp_type(&v.verse_type),
            text: strip_chords(&page),
            raw_text: page,
            footer: footer.clone(),
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        })
        .collect()
}

/// OpenLP's forced slide split (the song editor's "Split" button), and its optional split.
pub const FORCED_SPLIT: &str = "[--}{--]";
pub const OPTIONAL_SPLIT: &str = "[---]";
/// Lines one slide holds before an optional split is used. OpenLP measures the text against the
/// theme; OpenWorship has no renderer on the server, so it goes by line count.
const OPTIONAL_SPLIT_MAX_LINES: usize = 8;

/// The verse's forced-split pieces as stored (`SongMediaItem.generate_slide_data` splits at
/// `[--}{--]` + newline; a marker without one, e.g. at the very end, splits too). The newline
/// may be a Windows "\r\n".
fn forced_pieces(raw: &str) -> Vec<&str> {
    raw.split(FORCED_SPLIT).map(|p| p.strip_prefix("\r\n").or_else(|| p.strip_prefix('\n')).unwrap_or(p)).collect()
}

/// A forced piece's optional parts grouped into pages: parts are joined while the page stays
/// within `OPTIONAL_SPLIT_MAX_LINES` lines, like OpenLP joins them while they fit. Pages use
/// "\n" line breaks.
fn optional_pages(piece: &str) -> Vec<String> {
    let mut pages: Vec<String> = Vec::new();
    for part in piece.split(OPTIONAL_SPLIT) {
        let part = part.replace("\r\n", "\n");
        let part = part.trim_matches(['\n', '\r']).trim_end();
        if part.trim().is_empty() {
            continue;
        }
        match pages.last_mut() {
            Some(last) if last.lines().count() + part.lines().count() <= OPTIONAL_SPLIT_MAX_LINES => {
                last.push('\n');
                last.push_str(part);
            }
            _ => pages.push(part.to_string()),
        }
    }
    pages
}

/// The slides one verse shows, markers removed (an empty verse, or one with nothing but split
/// markers, still gives one empty slide).
pub fn slide_pages(raw: &str) -> Vec<String> {
    let pages: Vec<String> = forced_pieces(raw.trim()).into_iter().flat_map(optional_pages).collect();
    if pages.is_empty() { vec![String::new()] } else { pages }
}

/// `raw` with the slide page equal to `original` replaced by `new`. Everything else stays as
/// it was stored, byte for byte: the other pages, the split markers, line breaks (Windows or
/// not) and spaces. Only when the edited page was shown as several optional-split parts joined
/// together do the markers inside it go (the page was edited as one). `None` when no page of
/// `raw` is `original`.
fn replace_slide_page(raw: &str, original: &str, new: &str) -> Option<String> {
    let mut pieces: Vec<String> = raw.split(FORCED_SPLIT).map(String::from).collect();
    for piece in pieces.iter_mut() {
        // As in `forced_pieces`: the line break after a marker isn't part of the piece.
        let skip = if piece.starts_with("\r\n") { 2 } else if piece.starts_with('\n') { 1 } else { 0 };
        let (head, body) = piece.split_at(skip);
        if let Some(body) = replace_in_piece(body, original, new) {
            *piece = format!("{head}{body}");
            return Some(pieces.join(FORCED_SPLIT));
        }
    }
    None
}

/// One forced piece with its page `original` replaced (pages grouped as `optional_pages` does).
fn replace_in_piece(piece: &str, original: &str, new: &str) -> Option<String> {
    let parts: Vec<&str> = piece.split(OPTIONAL_SPLIT).collect();
    // (page text, first part, one past the last part)
    let mut pages: Vec<(String, usize, usize)> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let norm = part.replace("\r\n", "\n");
        let text = norm.trim_matches(['\n', '\r']).trim_end();
        if text.trim().is_empty() {
            continue;
        }
        match pages.last_mut() {
            Some(last) if last.0.lines().count() + text.lines().count() <= OPTIONAL_SPLIT_MAX_LINES => {
                last.0.push('\n');
                last.0.push_str(text);
                last.2 = i + 1;
            }
            _ => pages.push((text.to_string(), i, i + 1)),
        }
    }
    let (_, first, end) = pages.into_iter().find(|p| p.0.trim() == original)?;
    // Keep the line breaks before the page and the spaces / line breaks after it.
    let lead = &parts[first][..parts[first].len() - parts[first].trim_start_matches(['\n', '\r']).len()];
    let last = parts[end - 1];
    let tail = &last[last.trim_end().len()..];
    let edited = format!("{lead}{}{tail}", new.trim_end());
    let mut out: Vec<&str> = parts[..first].to_vec();
    out.push(&edited);
    out.extend_from_slice(&parts[end..]);
    Some(out.join(OPTIONAL_SPLIT))
}

/// Update a single verse (by `openlp_key` like `"v1"`) inside OpenLP XML and re-serialize.
/// Quick Edit: replace ONE verse. A song can hold several verses with the same key (two "c1"
/// sections); `original` (the edited slide's text before the edit) picks which one, else the
/// first with that key is changed. Never more than one verse is rewritten.
pub fn update_verse_in_xml(xml: &str, openlp_key: &str, new_raw_text: &str, original: Option<&str>) -> String {
    let mut verses = parse_openlp_xml(xml);
    let target = openlp_key.to_ascii_lowercase();
    let same_key: Vec<usize> = (0..verses.len()).filter(|&i| verses[i].key() == target).collect();
    let original = original.map(str::trim);
    // Saved without a change (Quick Edit opened and closed with OK): the song stays exactly as
    // stored, optional splits and spaces included.
    let unchanged = match original {
        Some(o) => o == new_raw_text.trim(),
        None => same_key.first().is_some_and(|&i| verses[i].raw_text.trim() == new_raw_text.trim()),
    };
    if unchanged && !same_key.is_empty() {
        return xml.to_string();
    }
    // One slide of a verse that is split into several: only that page changes.
    if let Some(o) = original.filter(|o| !o.is_empty()) {
        if !same_key.iter().any(|&i| verses[i].raw_text.trim() == o) {
            for &i in &same_key {
                if let Some(updated) = replace_slide_page(&verses[i].raw_text, o, new_raw_text) {
                    verses[i].raw_text = updated;
                    return serialize_openlp_xml(&verses);
                }
            }
        }
    }
    let pick = original
        .and_then(|o| same_key.iter().copied().find(|&i| verses[i].raw_text.trim() == o))
        .or_else(|| same_key.first().copied());
    if let Some(i) = pick {
        verses[i].raw_text = new_raw_text.to_string();
    } else {
        verses.push(ParsedVerse {
            verse_type: "v".to_string(),
            label: (verses.len() + 1).to_string(),
            raw_text: new_raw_text.to_string(),
            lang: None,
        });
    }
    serialize_openlp_xml(&verses)
}

/// Characters XML 1.0 allows (lxml refuses the rest, even inside CDATA).
fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..)
}

/// Text made storable in XML: Word's line/page break characters (vertical tab, form feed)
/// become line breaks, other characters XML can't hold are dropped.
pub fn xml_safe_text(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{0b}' | '\u{0c}' => Some('\n'),
            c if is_xml_char(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// Whether OpenLP can read this `songs.lyrics` value: its `SongXML.get_verses` drops the first
/// 38 characters when the text starts with `<?xml` (the length of the declaration lxml writes),
/// parses the rest with lxml, and `generate_slide_data` needs at least one `<verse>` and a
/// `type` and `label` on each.
pub fn openlp_lyrics_readable(xml: &str) -> bool {
    if !xml.chars().all(is_xml_char) {
        return false;
    }
    let body = if xml.starts_with("<?xml") {
        let decl: String = xml.chars().take(38).collect();
        if !decl.ends_with("?>") || decl[..decl.len() - 2].contains("?>") {
            return false;
        }
        &xml[decl.len()..]
    } else {
        xml
    };
    let mut reader = Reader::from_str(body);
    let mut depth = 0usize;
    let mut roots = 0;
    let mut verses = 0;
    let verse_ok = |e: &quick_xml::events::BytesStart| {
        let mut ty = false;
        let mut label = false;
        for a in e.attributes() {
            let Ok(a) = a else { return false };
            let Ok(v) = a.unescape_value() else { return false };
            match a.key.as_ref() {
                b"type" => ty = !v.is_empty(),
                b"label" => label = !v.is_empty(),
                _ => {}
            }
        }
        ty && label
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if depth == 0 {
                    roots += 1;
                    if e.local_name().as_ref() != b"song" {
                        return false;
                    }
                }
                if e.attributes().any(|a| a.is_err() || a.is_ok_and(|a| a.unescape_value().is_err())) {
                    return false;
                }
                if e.local_name().as_ref() == b"verse" {
                    if !verse_ok(&e) {
                        return false;
                    }
                    verses += 1;
                }
                depth += 1;
            }
            Ok(Event::Empty(e)) => {
                if depth == 0 {
                    return false;
                }
                if e.local_name().as_ref() == b"verse" {
                    if !verse_ok(&e) {
                        return false;
                    }
                    verses += 1;
                }
            }
            Ok(Event::End(_)) => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            Ok(Event::Text(t)) => {
                if t.unescape().is_err() || (depth == 0 && !t.iter().all(|b| b.is_ascii_whitespace())) {
                    return false;
                }
            }
            Ok(Event::CData(_)) if depth == 0 => return false,
            Ok(Event::Decl(_)) | Ok(Event::DocType(_)) => return false,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    depth == 0 && roots == 1 && verses > 0
}

/// Serialize verses back into canonical OpenLP `<song version="1.0"><lyrics>...</lyrics></song>` XML.
/// Write lyrics XML exactly the way OpenLP's lxml does: OpenLP's header (which OpenLP skips by
/// slicing off its first 38 characters), then `<song version="1.0"><lyrics><verse …><![CDATA[…]]>`.
/// Characters XML can't hold are left out (lxml would refuse the whole song).
pub fn serialize_openlp_xml(verses: &[ParsedVerse]) -> String {
    serialize_lyrics("<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics>", verses)
}

/// Custom slides the way OpenLP's CustomXML writes them (`custom_slide.text`): its own header
/// (encoding in lower case) and `<lyrics language="en">`, one `type="custom"` verse per slide.
pub fn serialize_custom_xml(slides: &[String]) -> String {
    let verses: Vec<ParsedVerse> = slides
        .iter()
        .enumerate()
        .map(|(i, t)| ParsedVerse { verse_type: "custom".into(), label: (i + 1).to_string(), raw_text: t.clone(), lang: None })
        .collect();
    serialize_lyrics("<?xml version='1.0' encoding='utf-8'?>\n<song version=\"1.0\"><lyrics language=\"en\">", &verses)
}

fn serialize_lyrics(head: &str, verses: &[ParsedVerse]) -> String {
    fn attr(s: &str) -> String {
        xml_safe_text(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }
    let mut out = String::from(head);
    for v in verses {
        out.push_str(&format!("<verse type=\"{}\" label=\"{}\"", attr(&v.verse_type), attr(&v.label)));
        if let Some(lang) = v.lang.as_deref().filter(|l| !l.is_empty()) {
            out.push_str(&format!(" lang=\"{}\"", attr(lang)));
        }
        out.push_str("><![CDATA[");
        // "]]>" can't appear inside CDATA: split it across two sections.
        out.push_str(&xml_safe_text(&v.raw_text).replace("]]>", "]]]]><![CDATA[>"));
        out.push_str("]]></verse>");
    }
    out.push_str("</lyrics></song>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song_xml(verses: &[(&str, &str, &str)]) -> String {
        let v: Vec<ParsedVerse> = verses
            .iter()
            .map(|(t, l, x)| ParsedVerse { verse_type: t.to_string(), label: l.to_string(), raw_text: x.to_string(), lang: None })
            .collect();
        serialize_openlp_xml(&v)
    }

    #[test]
    fn forced_split_makes_separate_slides_with_the_same_tag() {
        // As stored in the church's songs: the marker after a line, or on its own line.
        let xml = song_xml(&[
            ("v", "1", "ДОЙДЕ НА СВЕТА,\nТЪМНИНАТА[--}{--]\nНО ТОЙ\nПОБЕДИ"),
            ("c", "1", "Алилуя\n[--}{--]\nСлава\n[--}{--]\n"),
        ]);
        let slides = build_song_slides(7, &xml, "v1 c1 v1", None);
        let texts: Vec<&str> = slides.iter().map(|s| s.raw_text.as_str()).collect();
        assert_eq!(texts, vec!["ДОЙДЕ НА СВЕТА,\nТЪМНИНАТА", "НО ТОЙ\nПОБЕДИ", "Алилуя", "Слава", "ДОЙДЕ НА СВЕТА,\nТЪМНИНАТА", "НО ТОЙ\nПОБЕДИ"]);
        assert_eq!(slides[1].openlp_key.as_deref(), Some("v1"));
        let ids: std::collections::HashSet<_> = slides.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids.len(), slides.len(), "slide ids stay unique");
        assert!(slides.iter().all(|s| !s.text.contains("[--") && !s.raw_text.contains("[--")));
    }

    #[test]
    fn optional_split_joins_short_text_and_splits_long_text() {
        // Song 492's shape: 2 + 4 lines with an optional split fit on one slide.
        assert_eq!(slide_pages("a\nb\n[---]\nc\nd\ne\nf"), vec!["a\nb\nc\nd\ne\nf"]);
        let long = "1\n2\n3\n4\n5\n[---]\n6\n7\n8\n9";
        assert_eq!(slide_pages(long), vec!["1\n2\n3\n4\n5", "6\n7\n8\n9"]);
        assert_eq!(slide_pages("plain\ntext"), vec!["plain\ntext"]);
        assert_eq!(slide_pages(""), vec![""]);
    }

    #[test]
    fn split_markers_with_windows_line_breaks_and_marker_only_verses() {
        // "\r\n" after a marker is the marker's line break, not a blank first line.
        assert_eq!(slide_pages("one\r\ntwo[--}{--]\r\nthree\r\nfour"), vec!["one\ntwo", "three\nfour"]);
        assert_eq!(slide_pages("a\r\n[--}{--]\r\nb\r\n[---]\r\nc"), vec!["a", "b\nc"]);
        // Nothing but markers: one empty slide, never the marker text.
        assert_eq!(slide_pages("[--}{--]"), vec![""]);
        assert_eq!(slide_pages("[---]\n[--}{--]\r\n  "), vec![""]);
        let xml = song_xml(&[("v", "1", "[--}{--]\n[---]")]);
        let slides = build_song_slides(1, &xml, "", None);
        assert_eq!(slides.iter().map(|s| s.raw_text.as_str()).collect::<Vec<_>>(), vec![""]);
        // Quick Edit of the second piece of a "\r\n" verse finds it and keeps the first (and
        // the line break as stored).
        let raw = "first[--}{--]\r\nsecond";
        assert_eq!(replace_slide_page(raw, "second", "SECOND").as_deref(), Some("first[--}{--]\r\nSECOND"));
    }

    #[test]
    fn quick_edit_of_one_split_slide_changes_only_that_slide() {
        let xml = song_xml(&[("v", "1", "first\nslide[--}{--]\nsecond\nslide"), ("c", "1", "chorus")]);
        let out = update_verse_in_xml(&xml, "v1", "SECOND\nSLIDE", Some("second\nslide"));
        let v = parse_openlp_xml(&out);
        assert_eq!(v[0].raw_text, "first\nslide[--}{--]\nSECOND\nSLIDE");
        assert_eq!(v[1].raw_text, "chorus");
        // Editing the first piece keeps the marker and the second piece.
        let out = update_verse_in_xml(&xml, "v1", "FIRST", Some("first\nslide"));
        assert_eq!(parse_openlp_xml(&out)[0].raw_text, "FIRST[--}{--]\nsecond\nslide");
        // An unsplit verse is still replaced whole.
        let out = update_verse_in_xml(&xml, "c1", "new chorus", Some("chorus"));
        assert_eq!(parse_openlp_xml(&out)[1].raw_text, "new chorus");
    }

    #[test]
    fn quick_edit_keeps_everything_it_did_not_change() {
        // Found by the OpenLP compatibility run on the church's songs: Quick Edit saved with
        // the same text dropped an optional split, and a space before a forced split.
        let raw = "ДОБРО,\nСУЕТА.\n[---]\nИ КОГАТО\nСАМ[--}{--]\nдал. \n[--}{--]\nкрай";
        let xml = song_xml(&[("v", "1", raw), ("c", "1", "припев")]);
        for page in slide_pages(raw) {
            assert_eq!(update_verse_in_xml(&xml, "v1", &page, Some(&page)), xml, "unchanged save of {page:?}");
        }
        // Editing one page keeps the other pages, their markers and their spaces as stored.
        let out = update_verse_in_xml(&xml, "v1", "КРАЙ", Some("край"));
        assert_eq!(parse_openlp_xml(&out)[0].raw_text, "ДОБРО,\nСУЕТА.\n[---]\nИ КОГАТО\nСАМ[--}{--]\nдал. \n[--}{--]\nКРАЙ");
        let out = update_verse_in_xml(&xml, "v1", "дал!", Some("дал."));
        assert_eq!(parse_openlp_xml(&out)[0].raw_text, "ДОБРО,\nСУЕТА.\n[---]\nИ КОГАТО\nСАМ[--}{--]\nдал! \n[--}{--]\nкрай");
        // Pages of a long verse: editing the second keeps the first page's own split.
        let long = "1\n2\n[---]\n3\n4\n[---]\n5\n6\n7\n8\n9";
        assert_eq!(slide_pages(long), vec!["1\n2\n3\n4", "5\n6\n7\n8\n9"]);
        assert_eq!(replace_slide_page(long, "5\n6\n7\n8\n9", "x").as_deref(), Some("1\n2\n[---]\n3\n4\n[---]\nx"));
        // Without the slide's original text: the same text as the verse is no change either.
        let xml = song_xml(&[("v", "1", "a \nb")]);
        assert_eq!(update_verse_in_xml(&xml, "v1", "a \nb", None), xml);
    }

    #[test]
    fn strips_chordpro_preserves_cyrillic() {
        let raw = "[G]Хвалете с [Em]възторг не[Am]бесния [D7]Цар![(C/D)]\n[припев] остава";
        let clean = strip_chords(raw);
        assert_eq!(strip_chords("[(x2)] [(припев)] [()]"), "[(x2)] [(припев)] [()]");
        assert_eq!(clean, "Хвалете с възторг небесния Цар!\n[припев] остава");
    }

    #[test]
    fn serializes_like_openlp_and_keeps_lang_and_cdata_end() {
        let verses = vec![ParsedVerse {
            verse_type: "v".into(),
            label: "1".into(),
            raw_text: "a ]]> b".into(),
            lang: Some("bg".into()),
        }];
        let xml = serialize_openlp_xml(&verses);
        assert!(xml.starts_with("<?xml version='1.0' encoding='UTF-8'?>\n<song"));
        assert_eq!(&xml[38..39], "\n");
        let back = parse_openlp_xml(&xml);
        assert_eq!(back[0].raw_text, "a ]]> b");
        assert_eq!(back[0].lang.as_deref(), Some("bg"));
    }

    #[test]
    fn parses_and_orders_openlp_xml() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?>
<song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[[G]Line 1]]></verse><verse type="c" label="1"><![CDATA[Chorus line]]></verse></lyrics></song>"#;
        let slides = build_song_slides(1, xml, "v1 c1 v1", None);
        assert_eq!(slides.len(), 3);
        assert_eq!(slides[0].tag, "V1");
        assert_eq!(slides[0].text, "Line 1");
        assert_eq!(slides[0].raw_text, "[G]Line 1");
        assert_eq!(slides[1].tag, "C1");
        assert_eq!(slides[1].section_type, SectionType::Chorus);
        assert_eq!(slides[2].tag, "V1");
    }

    #[test]
    fn verse_order_shows_every_verse_with_that_label_like_openlp() {
        // Two verses labelled v1 (EasyWorship, or a verse continued on a second slide): OpenLP
        // shows both wherever the order says v1. "v" alone means every verse.
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?>
<song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[Първи]]></verse><verse type="c" label="1"><![CDATA[Припев]]></verse><verse type="v" label="1"><![CDATA[Втори]]></verse><verse type="v" label="2"><![CDATA[Трети]]></verse></lyrics></song>"#;
        let texts = |order: &str| build_song_slides(1, xml, order, None).into_iter().map(|s| s.text).collect::<Vec<_>>();
        assert_eq!(texts("v1 c1 c1"), ["Първи", "Втори", "Припев", "Припев"]);
        assert_eq!(texts("V1 C1"), ["Първи", "Втори", "Припев"]);
        assert_eq!(texts("c v"), ["Припев", "Първи", "Втори", "Трети"]);
        assert_eq!(texts(""), ["Първи", "Припев", "Втори", "Трети"]);
        assert_eq!(texts("x9"), ["Първи", "Припев", "Втори", "Трети"], "nothing matches: all verses");
        let slides = build_song_slides(7, xml, "v1 c1", None);
        let ids: std::collections::HashSet<_> = slides.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids.len(), slides.len(), "slide ids stay unique");
    }

    #[test]
    fn lyrics_are_checked_the_way_openlp_reads_them() {
        let good = serialize_openlp_xml(&[ParsedVerse { verse_type: "v".into(), label: "1".into(), raw_text: "Ред".into(), lang: None }]);
        assert!(openlp_lyrics_readable(&good));
        assert!(openlp_lyrics_readable(r#"<song version="1.0"><lyrics><verse type="c" label="1">a &amp; b</verse></lyrics></song>"#));
        assert!(openlp_lyrics_readable("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<song><lyrics><verse type=\"v\" label=\"1\"/></lyrics></song>"));
        for bad in [
            "",
            "plain text",
            r#"<song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[Ред]]></verse>"#,
            // OpenLP cuts 38 characters off anything starting with "<?xml".
            r#"<?xml version="1.0"?><song version="1.0"><lyrics><verse type="v" label="1">x</verse></lyrics></song>"#,
            "<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Зв\u{7}ънец]]></verse></lyrics></song>",
            r#"<song version="1.0"><lyrics/></song>"#,
            r#"<song version="1.0"><lyrics><verse type="" label="1">x</verse></lyrics></song>"#,
            r#"<song version="1.0"><lyrics><verse type="v">x</verse></lyrics></song>"#,
            r#"<song><lyrics><verse type="v" label="1">&nbsp;</verse></lyrics></song>"#,
            r#"<song><lyrics><verse type="v" label="1">x</verse></lyrics></song><song/>"#,
            r#"<custom><lyrics><verse type="v" label="1">x</verse></lyrics></custom>"#,
        ] {
            assert!(!openlp_lyrics_readable(bad), "{bad:?}");
        }
        // The serializer never writes characters XML can't hold.
        let x = serialize_openlp_xml(&[ParsedVerse { verse_type: "v".into(), label: "1".into(), raw_text: "Ред\u{b}две\u{1}\u{ffff}".into(), lang: None }]);
        assert!(openlp_lyrics_readable(&x));
        assert_eq!(parse_openlp_xml(&x)[0].raw_text, "Ред\nдве");
    }

    #[test]
    fn updates_verse_roundtrip() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?><song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[Old]]></verse></lyrics></song>"#;
        let updated = update_verse_in_xml(xml, "v1", "New [G]text", None);
        let parsed = parse_openlp_xml(&updated);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].raw_text, "New [G]text");
    }

    #[test]
    fn quick_edit_changes_only_the_edited_one_of_two_same_key_verses() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?><song version="1.0"><lyrics><verse type="c" label="1"><![CDATA[Първи припев]]></verse><verse type="v" label="1"><![CDATA[Куплет]]></verse><verse type="c" label="1"><![CDATA[Втори припев]]></verse></lyrics></song>"#;
        let p = parse_openlp_xml(&update_verse_in_xml(xml, "c1", "Нов текст", Some("Втори припев")));
        let texts: Vec<&str> = p.iter().map(|v| v.raw_text.as_str()).collect();
        assert_eq!(texts, ["Първи припев", "Куплет", "Нов текст"]);
        // Without the original text only the first one changes, never both.
        let p = parse_openlp_xml(&update_verse_in_xml(xml, "c1", "Нов текст", None));
        let texts: Vec<&str> = p.iter().map(|v| v.raw_text.as_str()).collect();
        assert_eq!(texts, ["Нов текст", "Куплет", "Втори припев"]);
    }
}
