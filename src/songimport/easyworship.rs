//! EasyWorship 6/7, ported from OpenLP's `EasyWorshipSongImport` (importers/easyworship.py):
//! the song data folder (`Songs.db` + `SongWords.db`, SQLite with RTF lyrics) and service files
//! (`.ewsx`, a zip holding `main.db`). The old EasyWorship 2007/2009 Paradox databases are not
//! supported.

use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, types::Value};

use super::rtf::strip_rtf;
use super::{ImportedSong, SongBuilder, err};

const TAG_NAMES: [&str; 10] = ["verse", "chorus", "bridge", "pre-chorus", "intro", "ending", "other", "tag", "slide", "end"];

fn value_opt(v: Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::Integer(i) => Some(i.to_string()),
        Value::Real(f) => Some(f.to_string()),
        Value::Text(s) => Some(s),
        Value::Blob(b) => Some(String::from_utf8_lossy(&b).into_owned()),
    }
}

fn value_text(v: Value) -> String {
    value_opt(v).unwrap_or_default()
}

/// OpenLP's `set_song_import_object`: authors split on '/', ';' or ',', lyrics from RTF with
/// EasyWorship's "Verse 1" / "Chorus" lines turned into verse types.
fn add_words(b: &mut SongBuilder, authors: &str, words: Option<&str>, codepage: &str) {
    if !authors.is_empty() {
        let mut list: Vec<&str> = authors.split('/').collect();
        if list.len() < 2 {
            list = authors.split(';').collect();
        }
        if list.len() < 2 {
            list = authors.split(',').collect();
        }
        for a in list {
            let a = a.trim();
            b.add_author(a, "");
        }
    }
    let Some(words) = words.filter(|w| !w.is_empty()) else { return };
    let text = strip_rtf(words, codepage);
    let mut verse_type = "v".to_string();
    for verse in split_slides(&text) {
        let verse = verse.trim();
        if verse.is_empty() {
            continue;
        }
        let (first, rest) = match verse.split_once('\n') {
            Some((f, r)) => (f, Some(r)),
            None => (verse, None),
        };
        let ew_tag = first.trim().to_lowercase();
        let mut first_line_is_tag = false;
        for tag in TAG_NAMES {
            if ew_tag.starts_with(tag) {
                verse_type = if tag == "tag" || tag == "slide" { "o".into() } else { tag[..1].to_string() };
                first_line_is_tag = true;
                let mut number_found = false;
                if ew_tag.chars().count() > tag.chars().count() {
                    if let Some(start) = ew_tag.find(|c: char| c.is_ascii_digit()) {
                        let n: String = ew_tag[start..].chars().take_while(|c| c.is_ascii_digit()).collect();
                        verse_type.push_str(&n);
                        number_found = true;
                    }
                    if let (Some(o), Some(c)) = (ew_tag.find('('), ew_tag.find(')')) {
                        if o < c {
                            b.comments.push_str(&ew_tag);
                            b.comments.push('\n');
                        }
                    }
                }
                if !number_found {
                    // OpenLP appends "1" here, so every unnumbered "Verse"/"Chorus" becomes v1/c1
                    // and the song shows them in the wrong places (all v1 verses together
                    // wherever the order says v1). Number them instead: the next free number.
                    let tag_char = verse_type.chars().next().unwrap_or('v');
                    verse_type.push_str(&b.next_verse_number(tag_char).to_string());
                }
                break;
            }
        }
        let body = if first_line_is_tag { rest.unwrap_or("").trim().to_string() } else { verse.to_string() };
        b.add_verse(&body, &verse_type, None);
    }
    if b.comments.chars().count() > 5 && !b.comments.contains("[above are Song Tags") {
        b.comments.push_str("\n[above are Song Tags with notes imported from EasyWorship]");
    }
}

/// `SLIDE_BREAK_REGEX = \n *?\n[\n ]*`: slides are separated by lines that hold only spaces.
fn split_slides(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if line.chars().all(|c| c == ' ') && !cur.is_empty() {
            out.push(cur.join("\n"));
            cur.clear();
        } else if !(cur.is_empty() && line.chars().all(|c| c == ' ')) {
            cur.push(line);
        }
    }
    if !cur.is_empty() {
        out.push(cur.join("\n"));
    }
    out
}

/// Finish one song. `copyright`/`ccli` are the database values: OpenLP stores NULL where
/// EasyWorship has NULL.
fn finish(b: &mut SongBuilder, title: &str, copyright: &Option<String>, ccli: &Option<String>, songs: &mut Vec<ImportedSong>, errors: &mut Vec<String>) {
    match b.finish() {
        Some(mut s) => {
            if copyright.is_none() {
                s.copyright = None;
            }
            if ccli.is_none() {
                s.ccli_number = None;
            }
            songs.push(s)
        }
        None => errors.push(err("song_incomplete", title)),
    }
}

fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            subdirs.push(p);
        } else if p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)) {
            return Some(p);
        }
    }
    if depth == 0 {
        return None;
    }
    subdirs.sort();
    subdirs.into_iter().find_map(|d| find_file(&d, name, depth - 1))
}

fn open_ro(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| err("ew_invalid_db", e))
}

/// An EasyWorship 6/7 data folder (or the `Songs.db` in it).
pub fn read_folder(path: &Path, codepage: &str) -> Result<(Vec<ImportedSong>, Vec<String>), String> {
    let dir = if path.is_file() { path.parent().unwrap_or(path).to_path_buf() } else { path.to_path_buf() };
    let songs_db = find_file(&dir, "Songs.db", 4).ok_or_else(|| err("ew_invalid_dir", ""))?;
    let words_db = songs_db
        .parent()
        .and_then(|d| find_file(d, "SongWords.db", 0))
        .or_else(|| find_file(&dir, "SongWords.db", 4))
        .ok_or_else(|| err("ew_invalid_dir", ""))?;
    let songs_conn = open_ro(&songs_db)?;
    let words_conn = open_ro(&words_db)?;
    let mut st = songs_conn
        .prepare("SELECT rowid, title, author, copyright, vendor_id FROM song")
        .map_err(|e| err("ew_invalid_db", e))?;
    let rows: Vec<(i64, String, String, Option<String>, Option<String>)> = st
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                value_text(r.get(1)?),
                value_text(r.get(2)?),
                value_opt(r.get(3)?),
                value_opt(r.get(4)?),
            ))
        })
        .map_err(|e| err("ew_invalid_db", e))?
        .filter_map(|r| r.ok())
        .collect();
    let mut wst = words_conn.prepare("SELECT words FROM word WHERE song_id = ?1").map_err(|e| err("ew_invalid_db", e))?;
    let mut songs = Vec::new();
    let mut errors = Vec::new();
    for (id, title, author, copyright, ccli) in rows {
        let mut b = SongBuilder::new();
        b.title = title.clone();
        b.copyright = copyright.clone().unwrap_or_default();
        b.ccli_number = ccli.clone().unwrap_or_default();
        let words: Option<String> = wst.query_row([id], |r| r.get::<_, Value>(0)).ok().map(value_text);
        add_words(&mut b, &author, words.as_deref(), codepage);
        finish(&mut b, &title, &copyright, &ccli, &mut songs, &mut errors);
    }
    Ok((songs, errors))
}

/// Read a zip member even when its CRC is wrong (EasyWorship writes `.ewsx` files with a bad
/// CRC for main.db; OpenLP skips the check too).
fn read_member_ignoring_crc(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| err("ew_invalid_service", e))?;
    let mut f = zip.by_name(name).map_err(|e| err("ew_invalid_service", e))?;
    let size = f.size() as usize;
    let mut out = Vec::with_capacity(size);
    let mut buf = [0u8; 64 * 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if out.len() >= size => {
                tracing::debug!("ewsx: ignoring zip error after full read: {e}");
                break;
            }
            Err(e) => return Err(err("ew_invalid_service", e)),
        }
    }
    Ok(out)
}

/// An EasyWorship 6/7 service file: its songs (presentation_type 6).
pub fn read_ewsx(bytes: &[u8], codepage: &str) -> Result<Vec<ImportedSong>, String> {
    let db = read_member_ignoring_crc(bytes, "main.db")?;
    let tmp = std::env::temp_dir().join(format!("openworship-ewsx-{}-{}.db", std::process::id(), uuid::Uuid::new_v4()));
    std::fs::write(&tmp, &db).map_err(|e| err("ew_invalid_service", e))?;
    let result = (|| -> Result<Vec<ImportedSong>, String> {
        let conn = open_ro(&tmp)?;
        let mut st = conn
            .prepare("SELECT rowid, title, author, copyright, reference_number FROM presentation WHERE presentation_type=6")
            .map_err(|e| err("ew_invalid_service", e))?;
        let rows: Vec<(i64, String, String, Option<String>, Option<String>)> = st
            .query_map([], |r| {
                Ok((r.get(0)?, value_text(r.get(1)?), value_text(r.get(2)?), value_opt(r.get(3)?), value_opt(r.get(4)?)))
            })
            .map_err(|e| err("ew_invalid_service", e))?
            .filter_map(|r| r.ok())
            .collect();
        let mut slides = conn
            .prepare(
                "SELECT rt.rtf FROM element AS e
                 JOIN slide AS s ON e.slide_id = s.rowid
                 JOIN resource_text AS rt ON rt.resource_id = e.foreground_resource_id
                 WHERE e.element_type=6 AND e.element_style_type=4 AND s.presentation_id = ?1
                 ORDER BY s.order_index",
            )
            .map_err(|e| err("ew_invalid_service", e))?;
        let mut songs = Vec::new();
        let mut errors = Vec::new();
        for (id, title, author, copyright, ccli) in rows {
            let mut b = SongBuilder::new();
            b.title = title.clone();
            b.copyright = copyright.clone().unwrap_or_default();
            b.ccli_number = ccli.clone().unwrap_or_default();
            let rtfs: Vec<String> = slides
                .query_map([id], |r| r.get::<_, Value>(0))
                .map(|it| it.filter_map(|v| v.ok()).map(value_text).collect())
                .unwrap_or_default();
            for rtf in &rtfs {
                add_words(&mut b, &author, Some(rtf), codepage);
            }
            finish(&mut b, &title, &copyright, &ccli, &mut songs, &mut errors);
        }
        if songs.is_empty() && !errors.is_empty() {
            return Err(errors.join("; "));
        }
        Ok(songs)
    })();
    let _ = std::fs::remove_file(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rtf(lines: &[&str]) -> String {
        let mut s = String::from("{\\rtf1\\ansi\\deff0\\sdeasyworship2\n{\\fonttbl{\\f0 Tahoma;}}\n{\\colortbl ;}\n");
        for l in lines {
            let mut enc = String::new();
            for c in l.chars() {
                if c.is_ascii() { enc.push(c) } else { enc.push_str(&format!("\\u{}?", c as u32)) }
            }
            s.push_str(&format!("{{\\pard\\ltrpar\\sa0\\sb0 {enc}\\par}}\n"));
        }
        s.push('}');
        s
    }

    #[test]
    fn reads_easyworship6_folder() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Databases").join("Data");
        std::fs::create_dir_all(&data).unwrap();
        let songs = Connection::open(data.join("Songs.db")).unwrap();
        songs.execute_batch("CREATE TABLE song (title TEXT, author TEXT, copyright TEXT, vendor_id INTEGER);").unwrap();
        songs.execute("INSERT INTO song VALUES ('Велик Бог', 'Иван Петров; Мария Иванова', '© 2010', 998877)", []).unwrap();
        songs.execute("INSERT INTO song VALUES ('Празна', '', '', NULL)", []).unwrap();
        let words = Connection::open(data.join("SongWords.db")).unwrap();
        words.execute_batch("CREATE TABLE word (song_id INTEGER, words TEXT);").unwrap();
        let w = rtf(&["Verse 1", "Велик е Бог", "в небесата", "", "Chorus", "Алилуя", "", "Verse 2 (тихо)", "Втори", "", "Chorus", "Алилуя"]);
        words.execute("INSERT INTO word VALUES (1, ?1)", [w]).unwrap();
        drop((songs, words));

        let (list, errors) = read_folder(dir.path(), "cp1252").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(errors.len(), 1, "the empty song is reported");
        let s = &list[0];
        assert_eq!(s.title, "Велик Бог");
        assert_eq!(s.ccli_number.as_deref(), Some("998877"));
        let authors: Vec<&str> = s.authors.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(authors, ["Иван Петров", "Мария Иванова"]);
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "c1", "v2"]);
        assert_eq!(s.verses[0].text, "Велик е Бог\nв небесата");
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1"));
        assert!(s.comments.as_deref().unwrap().starts_with("verse 2 (тихо)\n"));
    }

    #[test]
    fn numbers_unnumbered_sections() {
        // EasyWorship's plain "Verse" / "Chorus" lines. OpenLP makes every one v1/c1; here they
        // get the next free number, a repeated identical chorus stays c1, and a slide without
        // a tag line continues the section before it.
        let mut b = SongBuilder::new();
        b.title = "Песен".into();
        let w = rtf(&[
            "Verse", "Първи куплет", "", "Chorus", "Алилуя", "", "Verse", "Втори куплет", "", "Продължение", "", "Chorus",
            "Алилуя", "", "Verse 5", "Пети", "", "Verse", "Шести",
        ]);
        add_words(&mut b, "", Some(&w), "cp1252");
        let s = b.finish().unwrap();
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "c1", "v2", "v2", "v5", "v6"]);
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1 v5 v6"));
        let xml = crate::xml::serialize_openlp_xml(&s.parsed_verses());
        let shown: Vec<String> = crate::xml::build_song_slides(1, &xml, s.verse_order.as_deref().unwrap(), None)
            .into_iter()
            .map(|sl| sl.text)
            .collect();
        assert_eq!(shown, ["Първи куплет", "Алилуя", "Втори куплет", "Продължение", "Алилуя", "Пети", "Шести"]);
    }

    #[test]
    fn reads_ewsx_service() {
        let dir = tempfile::tempdir().unwrap();
        let dbp = dir.path().join("main.db");
        let c = Connection::open(&dbp).unwrap();
        c.execute_batch(
            "CREATE TABLE presentation (title TEXT, author TEXT, copyright TEXT, reference_number TEXT, presentation_type INTEGER);
             CREATE TABLE slide (presentation_id INTEGER, order_index INTEGER);
             CREATE TABLE element (slide_id INTEGER, foreground_resource_id INTEGER, element_type INTEGER, element_style_type INTEGER);
             CREATE TABLE resource_text (resource_id INTEGER, rtf TEXT);
             INSERT INTO presentation VALUES ('Песен', 'Автор Един', '', '', 6);
             INSERT INTO presentation VALUES ('Видео', '', '', '', 3);
             INSERT INTO slide VALUES (1, 2); INSERT INTO slide VALUES (1, 1);
             INSERT INTO element VALUES (1, 10, 6, 4); INSERT INTO element VALUES (2, 11, 6, 4);",
        )
        .unwrap();
        c.execute("INSERT INTO resource_text VALUES (10, ?1)", [rtf(&["Втори слайд"])]).unwrap();
        c.execute("INSERT INTO resource_text VALUES (11, ?1)", [rtf(&["Първи слайд", "ред"])]).unwrap();
        drop(c);
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("main.db", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, &std::fs::read(&dbp).unwrap()).unwrap();
            z.finish().unwrap();
        }
        let songs = read_ewsx(&buf.into_inner(), "cp1252").unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Песен");
        assert_eq!(songs[0].verses[0].text, "Първи слайд\nред");
        assert_eq!(songs[0].verses[1].text, "Втори слайд");
    }
}
