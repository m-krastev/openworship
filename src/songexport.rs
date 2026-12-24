//! Song export to OpenLyrics 0.9 XML (`.xml`), ChordPro (`.cho`), and `.zip` bundles.
//!
//! Exported files are designed to round-trip cleanly through OpenWorship's own importers
//! (`src/songimport/openlyrics.rs` and `src/songimport/chordpro.rs`) as well as OpenLP,
//! OnSong, BandHelper, and Planning Center.

use std::collections::HashSet;
use std::io::{Seek, Write};

use anyhow::Result;

use crate::db::songs::SongStore;
use crate::model::EditableSong;
use crate::xml::{FORCED_SPLIT, OPTIONAL_SPLIT, is_chord_token, remove_format_tags, xml_safe_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    OpenLyrics,
    ChordPro,
}

impl ExportFormat {
    pub fn parse(s: Option<&str>) -> Result<Self, &'static str> {
        match s.unwrap_or("openlyrics").trim().to_ascii_lowercase().as_str() {
            "" | "openlyrics" | "xml" => Ok(Self::OpenLyrics),
            "chordpro" | "cho" | "chopro" => Ok(Self::ChordPro),
            _ => Err("Unsupported export format (expected 'openlyrics' or 'chordpro')"),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::OpenLyrics => "xml",
            Self::ChordPro => "cho",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::OpenLyrics => "application/xml; charset=utf-8",
            Self::ChordPro => "text/plain; charset=utf-8",
        }
    }

    pub fn zip_filename(self) -> &'static str {
        match self {
            Self::OpenLyrics => "songs-openlyrics.zip",
            Self::ChordPro => "songs-chordpro.zip",
        }
    }
}

/// Export a single song in the requested format.
pub fn export_song(song: &EditableSong, format: ExportFormat) -> String {
    match format {
        ExportFormat::OpenLyrics => to_openlyrics(song),
        ExportFormat::ChordPro => to_chordpro(song),
    }
}

fn xml_escape(s: &str) -> String {
    xml_safe_text(s)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Render a single line of lyrics into OpenLyrics 0.9 XML, turning inline `[Chord]` tokens into
/// `<chord name="..."/>` elements while leaving ordinary bracketed text intact.
fn render_openlyrics_line(line: &str) -> String {
    let safe = xml_safe_text(line);
    let mut out = String::with_capacity(safe.len());
    let mut chars = safe.chars().peekable();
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
                out.push_str(&format!("<chord name=\"{}\"/>", xml_escape(buf.trim())));
            } else {
                out.push('[');
                out.push_str(&xml_escape(&buf));
                if closed {
                    out.push(']');
                }
            }
        } else {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(c),
            }
        }
    }
    out
}

/// Render a verse's raw text into one or more `<lines>` elements.
/// - `[---]` (optional split) splits into multiple `<lines>` with `break="optional"` on the preceding one.
/// - `[--}{--]` (forced split) becomes `<p style="page-break-after: always"/>` (which OpenLyrics importer reads back as `[--}{--]`).
/// - `\n` becomes `<br/>`.
fn render_openlyrics_verse_body(raw: &str, out: &mut String) {
    let normalized = raw.replace("\r\n", "\n");
    // Split on optional-split markers (`[---]`), keeping track of whether a break follows.
    let parts: Vec<&str> = normalized.split(OPTIONAL_SPLIT).collect();
    for (idx, part) in parts.iter().enumerate() {
        let has_break = idx + 1 < parts.len();
        let trimmed = part.trim_matches('\n');
        if has_break {
            out.push_str("      <lines break=\"optional\">");
        } else {
            out.push_str("      <lines>");
        }
        // Handle forced splits `[--}{--]` inside the part.
        let forced: Vec<&str> = trimmed.split(FORCED_SPLIT).collect();
        for (fi, fpart) in forced.iter().enumerate() {
            if fi > 0 {
                out.push_str("<p style=\"page-break-after: always\"/>");
            }
            let lines: Vec<String> = fpart.split('\n').map(render_openlyrics_line).collect();
            out.push_str(&lines.join("<br/>"));
        }
        out.push_str("</lines>\n");
    }
}

/// Export a song as valid **OpenLyrics 0.9 XML** (`.xml`).
pub fn to_openlyrics(song: &EditableSong) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str(&format!(
        "<song xmlns=\"http://openlyrics.info/namespace/2009/song\" version=\"0.9\" createdIn=\"OpenWorship {version}\" modifiedIn=\"OpenWorship {version}\">\n"
    ));
    x.push_str("  <properties>\n");

    // Titles
    x.push_str("    <titles>\n");
    x.push_str(&format!("      <title>{}</title>\n", xml_escape(song.title.trim())));
    if let Some(alt) = song.alternate_title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        x.push_str(&format!("      <title>{}</title>\n", xml_escape(alt)));
    }
    x.push_str("    </titles>\n");

    // Copyright
    if let Some(c) = song.copyright.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        x.push_str(&format!("    <copyright>{}</copyright>\n", xml_escape(c)));
    }

    // CCLI
    if let Some(ccli) = song.ccli_number.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        x.push_str(&format!("    <ccliNo>{}</ccliNo>\n", xml_escape(ccli)));
    }

    // Verse order
    let order = song.verse_order.trim();
    if !order.is_empty() {
        let normalized_order = order
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        x.push_str(&format!("    <verseOrder>{}</verseOrder>\n", xml_escape(&normalized_order)));
    }

    // Authors
    let authors: Vec<(&str, &str)> = song
        .authors
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            let n = name.trim();
            if n.is_empty() {
                return None;
            }
            let ty = song.author_types.get(i).map(|s| s.trim()).unwrap_or("");
            Some((n, ty))
        })
        .collect();
    if !authors.is_empty() {
        x.push_str("    <authors>\n");
        for (name, ty) in authors {
            match ty {
                "words" | "music" | "translation" => {
                    x.push_str(&format!(
                        "      <author type=\"{}\">{}</author>\n",
                        xml_escape(ty),
                        xml_escape(name)
                    ));
                }
                "words+music" => {
                    x.push_str(&format!("      <author type=\"words\">{}</author>\n", xml_escape(name)));
                    x.push_str(&format!("      <author type=\"music\">{}</author>\n", xml_escape(name)));
                }
                _ => {
                    x.push_str(&format!("      <author>{}</author>\n", xml_escape(name)));
                }
            }
        }
        x.push_str("    </authors>\n");
    }

    // Songbooks
    if let Some(books) = song.songbooks.as_deref() {
        let non_empty: Vec<_> = books.iter().filter(|b| !b.name.trim().is_empty()).collect();
        if !non_empty.is_empty() {
            x.push_str("    <songbooks>\n");
            for b in non_empty {
                let entry = b.entry.trim();
                if entry.is_empty() {
                    x.push_str(&format!("      <songbook name=\"{}\"/>\n", xml_escape(b.name.trim())));
                } else {
                    x.push_str(&format!(
                        "      <songbook name=\"{}\" entry=\"{}\"/>\n",
                        xml_escape(b.name.trim()),
                        xml_escape(entry)
                    ));
                }
            }
            x.push_str("    </songbooks>\n");
        }
    }

    // Topics -> <themes>
    if let Some(topics) = song.topics.as_deref() {
        let non_empty: Vec<&str> = topics.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
        if !non_empty.is_empty() {
            x.push_str("    <themes>\n");
            for t in non_empty {
                x.push_str(&format!("      <theme>{}</theme>\n", xml_escape(t)));
            }
            x.push_str("    </themes>\n");
        }
    }

    // Comments
    if let Some(comments) = song.comments.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        x.push_str("    <comments>\n");
        for line in comments.lines().filter(|l| !l.trim().is_empty()) {
            x.push_str(&format!("      <comment>{}</comment>\n", xml_escape(line.trim())));
        }
        x.push_str("    </comments>\n");
    }

    x.push_str("  </properties>\n");
    x.push_str("  <lyrics>\n");

    // Count occurrences of each (type, label) so duplicates get distinct part suffixes (a, b, ...)
    // and non-duplicates keep clean names like "v1", "c1".
    let mut totals: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let bases: Vec<String> = song
        .verses
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let kind = v.verse_type.trim().chars().next().unwrap_or('v').to_ascii_lowercase();
            let label = if v.label.trim().is_empty() {
                (i + 1).to_string()
            } else {
                v.label.trim().to_string()
            };
            let base = format!("{kind}{label}");
            *totals.entry(base.clone()).or_insert(0) += 1;
            base
        })
        .collect();

    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (v, base) in song.verses.iter().zip(bases) {
        let idx = *seen.entry(base.clone()).or_insert(0);
        *seen.get_mut(&base).unwrap() += 1;
        let name = if totals.get(&base).copied().unwrap_or(0) > 1 {
            format!("{}{}", base, (b'a' + (idx % 26) as u8) as char)
        } else {
            base
        };
        if let Some(lang) = v.lang.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            x.push_str(&format!(
                "    <verse name=\"{}\" lang=\"{}\">\n",
                xml_escape(&name),
                xml_escape(lang)
            ));
        } else {
            x.push_str(&format!("    <verse name=\"{}\">\n", xml_escape(&name)));
        }
        render_openlyrics_verse_body(&v.raw_text, &mut x);
        x.push_str("    </verse>\n");
    }

    x.push_str("  </lyrics>\n");
    x.push_str("</song>\n");
    x
}

fn chordpro_section_label(verse_type: &str, label: &str) -> String {
    let prefix = match verse_type.trim().to_ascii_lowercase().as_str() {
        "v" => "Verse",
        "c" => "Chorus",
        "b" => "Bridge",
        "p" => "Pre-Chorus",
        "i" => "Intro",
        "e" => "Ending",
        _ => "Other",
    };
    let lbl = label.trim();
    if lbl.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix} {lbl}")
    }
}

fn clean_chordpro_body(raw: &str) -> String {
    let no_splits = raw
        .replace("\r\n", "\n")
        .replace(FORCED_SPLIT, "\n")
        .replace(OPTIONAL_SPLIT, "\n");
    let stripped = remove_format_tags(&no_splits);
    // Collapse runs of more than 2 blank lines and trim outer whitespace
    let mut out = String::with_capacity(stripped.len());
    let mut prev_blank = false;
    for line in stripped.trim().lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(trimmed_end);
            prev_blank = false;
        }
    }
    out
}

/// Export a song in **ChordPro** (`.cho`) format, preserving metadata and inline `[Chord]` markers.
pub fn to_chordpro(song: &EditableSong) -> String {
    let mut out = String::new();
    out.push_str(&format!("{{title: {}}}\n", song.title.trim()));

    if let Some(alt) = song.alternate_title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("{{subtitle: {alt}}}\n"));
    }

    for (i, raw_author) in song.authors.iter().enumerate() {
        let name = raw_author.trim();
        if name.is_empty() {
            continue;
        }
        let ty = song.author_types.get(i).map(|s| s.trim()).unwrap_or("");
        match ty {
            "music" => out.push_str(&format!("{{composer: {name}}}\n")),
            "words" => out.push_str(&format!("{{lyricist: {name}}}\n")),
            "words+music" => {
                out.push_str(&format!("{{lyricist: {name}}}\n"));
                out.push_str(&format!("{{composer: {name}}}\n"));
            }
            _ => out.push_str(&format!("{{artist: {name}}}\n")),
        }
    }

    if let Some(ccli) = song.ccli_number.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("{{ccli: {ccli}}}\n"));
    }
    if let Some(copyright) = song.copyright.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("{{copyright: {copyright}}}\n"));
    }
    if let Some(topics) = song.topics.as_deref() {
        let list: Vec<&str> = topics.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
        if !list.is_empty() {
            out.push_str(&format!("{{meta: topic {}}}\n", list.join(", ")));
        }
    }
    if let Some(comments) = song.comments.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        for line in comments.lines().map(str::trim).filter(|l| !l.is_empty()) {
            out.push_str(&format!("{{comment: {line}}}\n"));
        }
    }

    for (idx, v) in song.verses.iter().enumerate() {
        let body = clean_chordpro_body(&v.raw_text);
        if body.is_empty() {
            continue;
        }
        out.push('\n');
        let label = if v.label.trim().is_empty() {
            (idx + 1).to_string()
        } else {
            v.label.trim().to_string()
        };
        let sec = chordpro_section_label(&v.verse_type, &label);
        out.push_str(&format!("{{comment: {sec}}}\n"));
        out.push_str(&body);
        out.push('\n');
    }

    out
}

/// Sanitize a song title into a safe filename stem (no path separators, control chars, or
/// Windows-forbidden characters).
pub fn sanitize_filename(title: &str, fallback_id: i64) -> String {
    let cleaned: String = title
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        return format!("song-{fallback_id}");
    }
    // Cap at 120 chars to keep paths short on Windows.
    let capped: String = trimmed.chars().take(120).collect();
    let capped = capped.trim().trim_matches('.').trim();
    if capped.is_empty() {
        format!("song-{fallback_id}")
    } else {
        capped.to_string()
    }
}

/// Build an RFC 6266 `Content-Disposition` attachment header with an ASCII fallback and UTF-8
/// `filename*` so Cyrillic / Unicode song titles download cleanly in every browser.
pub fn content_disposition(stem: &str, ext: &str) -> String {
    let full = format!("{stem}.{ext}");
    let ascii_stem: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' })
        .collect();
    let ascii_stem = ascii_stem.trim().trim_matches('_');
    let fallback = if ascii_stem.is_empty() {
        format!("song.{ext}")
    } else {
        format!("{ascii_stem}.{ext}")
    };
    let encoded = urlencoding::encode(&full);
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

/// Export the requested song IDs (or the entire library when `ids` is `None`) to a `.zip` archive
/// written into `out`. Returns `(out, exported_count)`.
pub fn export_zip_to<W: Write + Seek>(
    songs: &SongStore,
    ids: Option<&[i64]>,
    format: ExportFormat,
    out: W,
) -> Result<(W, usize)> {
    let target_ids = match ids {
        Some(list) if !list.is_empty() => list.to_vec(),
        _ => songs.all_song_ids()?,
    };
    let ext = format.extension();
    let mut zip = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut used_names: HashSet<String> = HashSet::new();
    let mut count = 0usize;

    for id in target_ids {
        let Some(song) = songs.get_editable(id)? else {
            continue;
        };
        let base = sanitize_filename(&song.title, id);
        let mut filename = format!("{base}.{ext}");
        let mut n = 2usize;
        while !used_names.insert(filename.to_lowercase()) {
            filename = format!("{base} ({n}).{ext}");
            n += 1;
        }
        let body = export_song(&song, format);
        zip.start_file(&filename, opts)?;
        zip.write_all(body.as_bytes())?;
        count += 1;
    }

    Ok((zip.finish()?, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EditableVerse, SongbookEntry};
    use crate::songimport::{chordpro, openlyrics};
    use std::io::Cursor;

    fn sample_song() -> EditableSong {
        EditableSong {
            id: Some(42),
            title: "Велик е Господ".into(),
            alternate_title: Some("Great Is the Lord".into()),
            authors: vec!["Иван Петров".into(), "Мария Георгиева".into(), "Anonymous".into()],
            author_types: vec!["words+music".into(), "translation".into(), "".into()],
            verse_order: "v1 c1 v2 c1".into(),
            copyright: Some("2001 Песни на хваление".into()),
            ccli_number: Some("1234567".into()),
            theme_name: Some("Default".into()),
            comments: Some("Бавно и тържествено".into()),
            verses: vec![
                EditableVerse {
                    verse_type: "v".into(),
                    label: "1".into(),
                    raw_text: "[G]Велик е Господ, [D]славен е Той,\n[Em7]в града на нашия [C]Бог".into(),
                    lang: Some("bg".into()),
                },
                EditableVerse {
                    verse_type: "c".into(),
                    label: "1".into(),
                    raw_text: "[C]Алилуя, [G/B]алилуя!\n[D]Слава на Бога!".into(),
                    lang: None,
                },
                EditableVerse {
                    verse_type: "v".into(),
                    label: "2".into(),
                    raw_text: "[G]Той е наш щит и [D]крепост".into(),
                    lang: None,
                },
            ],
            arrangements: vec![],
            songbooks: Some(vec![SongbookEntry {
                name: "Песнарка".into(),
                entry: "12".into(),
            }]),
            topics: Some(vec!["Хваление".into(), "Поклонение".into()]),
        }
    }

    #[test]
    fn openlyrics_09_round_trips_through_importer() {
        let song = sample_song();
        let xml = to_openlyrics(&song);
        assert!(xml.contains("version=\"0.9\""));
        assert!(xml.contains("<chord name=\"G\"/>"));
        assert!(xml.contains("<chord name=\"G/B\"/>"));

        let imported = openlyrics::parse_file(&xml).expect("valid OpenLyrics XML");
        assert_eq!(imported.title, "Велик е Господ");
        assert_eq!(imported.alternate_title.as_deref(), Some("Great Is the Lord"));
        assert_eq!(imported.copyright.as_deref(), Some("2001 Песни на хваление"));
        assert_eq!(imported.ccli_number.as_deref(), Some("1234567"));
        assert_eq!(imported.verse_order.as_deref(), Some("v1 c1 v2 c1"));
        assert_eq!(imported.comments.as_deref(), Some("Бавно и тържествено"));
        assert_eq!(imported.topics, vec!["Хваление", "Поклонение"]);
        assert_eq!(
            imported.songbooks,
            vec![SongbookEntry {
                name: "Песнарка".into(),
                entry: "12".into()
            }]
        );
        let authors: Vec<(&str, &str)> = imported
            .authors
            .iter()
            .map(|a| (a.name.as_str(), a.author_type.as_str()))
            .collect();
        assert_eq!(
            authors,
            vec![
                ("Иван Петров", "words+music"),
                ("Мария Георгиева", "translation"),
                ("Anonymous", ""),
            ]
        );
        assert_eq!(imported.verses.len(), 3);
        assert_eq!(imported.verses[0].verse_type, "v");
        assert_eq!(imported.verses[0].label, "1");
        assert_eq!(imported.verses[0].lang.as_deref(), Some("bg"));
        assert_eq!(
            imported.verses[0].text,
            "[G]Велик е Господ, [D]славен е Той,\n[Em7]в града на нашия [C]Бог"
        );
        assert_eq!(imported.verses[1].verse_type, "c");
        assert_eq!(imported.verses[1].text, "[C]Алилуя, [G/B]алилуя!\n[D]Слава на Бога!");
    }

    #[test]
    fn openlyrics_preserves_non_chord_brackets_and_xml_entities() {
        let mut song = sample_song();
        song.title = "Grace & Peace <2025>".into();
        song.verses = vec![EditableVerse {
            verse_type: "v".into(),
            label: "1".into(),
            raw_text: "[Am]Sing [x2] & rejoice\n[припев] остава".into(),
            lang: None,
        }];
        let xml = to_openlyrics(&song);
        let imported = openlyrics::parse_file(&xml).unwrap();
        assert_eq!(imported.title, "Grace & Peace <2025>");
        assert_eq!(imported.verses[0].text, "[Am]Sing [x2] & rejoice\n[припев] остава");
    }

    #[test]
    fn chordpro_round_trips_through_importer() {
        let song = sample_song();
        let cho = to_chordpro(&song);
        assert!(cho.contains("{title: Велик е Господ}"));
        assert!(cho.contains("{ccli: 1234567}"));
        assert!(cho.contains("{comment: Verse 1}"));
        assert!(cho.contains("{comment: Chorus 1}"));

        let parsed = chordpro::parse(&cho).expect("valid ChordPro");
        assert_eq!(parsed.len(), 1);
        let imp = &parsed[0];
        assert_eq!(imp.title, "Велик е Господ");
        assert_eq!(imp.alternate_title.as_deref(), Some("Great Is the Lord"));
        assert_eq!(imp.ccli_number.as_deref(), Some("1234567"));
        assert_eq!(imp.copyright.as_deref(), Some("2001 Песни на хваление"));
        assert_eq!(imp.topics, vec!["Хваление", "Поклонение"]);
        assert_eq!(imp.verses.len(), 3);
        assert_eq!(imp.verses[0].verse_type, "v");
        assert_eq!(
            imp.verses[0].text,
            "[G]Велик е Господ, [D]славен е Той,\n[Em7]в града на нашия [C]Бог"
        );
        assert_eq!(imp.verses[1].verse_type, "c");
        assert_eq!(imp.verses[1].text, "[C]Алилуя, [G/B]алилуя!\n[D]Слава на Бога!");
        assert_eq!(imp.verses[2].verse_type, "v");
    }

    #[test]
    fn sanitize_filename_handles_special_chars_and_empty() {
        assert_eq!(sanitize_filename("Song: A/B*C?", 1), "Song_ A_B_C_");
        assert_eq!(sanitize_filename("  ...  ", 7), "song-7");
        assert_eq!(sanitize_filename("Велик е Господ", 2), "Велик е Господ");
    }

    #[test]
    fn zip_export_writes_unique_valid_files_and_supports_id_filter() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("songs.sqlite");
        // Seed a minimal OpenLP-schema songs.sqlite
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE songs (
                id INTEGER PRIMARY KEY, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255),
                lyrics TEXT NOT NULL, verse_order VARCHAR(128), copyright VARCHAR(255),
                comments TEXT, ccli_number VARCHAR(64), theme_name VARCHAR(128),
                search_title VARCHAR(255) NOT NULL, search_lyrics TEXT NOT NULL,
                create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN DEFAULT 0
            );
            CREATE TABLE authors (id INTEGER PRIMARY KEY, first_name VARCHAR(128), last_name VARCHAR(128), display_name VARCHAR(255) NOT NULL);
            CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, author_type VARCHAR(255) NOT NULL DEFAULT '');
            CREATE TABLE song_books (id INTEGER PRIMARY KEY, name VARCHAR(128) NOT NULL, publisher VARCHAR(128));
            CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL, entry VARCHAR(255) NOT NULL);
            CREATE TABLE topics (id INTEGER PRIMARY KEY, name VARCHAR(128) NOT NULL);
            CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL);",
        )
        .unwrap();
        drop(conn);

        let store = SongStore::open(&db_path).unwrap();
        let mut s1 = sample_song();
        s1.id = None;
        let id1 = store.save_song(&s1).unwrap();

        let mut s2 = sample_song();
        s2.id = None; // Same title to test deduplication!
        let id2 = store.save_song(&s2).unwrap();

        // Export all as OpenLyrics zip
        let (buf, count) = export_zip_to(&store, None, ExportFormat::OpenLyrics, Cursor::new(Vec::new())).unwrap();
        assert_eq!(count, 2);
        let mut archive = zip::ZipArchive::new(buf).unwrap();
        assert_eq!(archive.len(), 2);
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            names.push(f.name().to_string());
            let mut text = String::new();
            std::io::Read::read_to_string(&mut f, &mut text).unwrap();
            let parsed = openlyrics::parse_file(&text).unwrap();
            assert_eq!(parsed.title, "Велик е Господ");
        }
        assert!(names.contains(&"Велик е Господ.xml".to_string()));
        assert!(names.contains(&"Велик е Господ (2).xml".to_string()));

        // Export subset by id as ChordPro zip
        let (buf2, count2) =
            export_zip_to(&store, Some(&[id1]), ExportFormat::ChordPro, Cursor::new(Vec::new())).unwrap();
        assert_eq!(count2, 1);
        let mut archive2 = zip::ZipArchive::new(buf2).unwrap();
        assert_eq!(archive2.len(), 1);
        assert_eq!(archive2.by_index(0).unwrap().name(), "Велик е Господ.cho");
        let _ = id2;
    }
}
