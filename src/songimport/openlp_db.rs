//! Another OpenLP 2.x/3.x song database (`songs.sqlite`), ported from OpenLP's
//! `OpenLPSongImport` (importers/openlp.py): lyrics XML copied unchanged, authors with their
//! roles, topics and songbook entries. Linked audio files are not copied (their paths belong to
//! the other computer), and songs OpenLP marked temporary are skipped.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, params};

use super::{ImportedAuthor, ImportedSong, ImportedVerse, err};
use crate::model::SongbookEntry;
use crate::xml::parse_openlp_xml;

fn has_table(c: &Connection, name: &str) -> bool {
    c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1", [name], |r| r.get::<_, i64>(0))
        .map(|n| n > 0)
        .unwrap_or(false)
}

fn has_column(c: &Connection, table: &str, col: &str) -> bool {
    c.prepare(&format!("SELECT * FROM {table} LIMIT 0"))
        .map(|st| st.column_names().iter().any(|n| *n == col))
        .unwrap_or(false)
}

pub fn read(path: &Path) -> Result<Vec<ImportedSong>, String> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| err("openlp_invalid", e))?;
    if !has_table(&c, "songs") || !has_table(&c, "authors") {
        return Err(err("openlp_invalid", ""));
    }
    let has_alt = has_column(&c, "songs", "alternate_title");
    let has_temp = has_column(&c, "songs", "temporary");
    let has_author_type = has_column(&c, "authors_songs", "author_type");
    let has_songbooks = has_table(&c, "songs_songbooks");
    let has_book_id = has_column(&c, "songs", "song_book_id");
    let has_song_number = has_column(&c, "songs", "song_number");
    let sql = format!(
        "SELECT id, title, {}, search_title, lyrics, verse_order, copyright, comments, theme_name, ccli_number, {}, {}, {}
         FROM songs ORDER BY id",
        if has_alt { "alternate_title" } else { "NULL" },
        if has_temp { "COALESCE(\"temporary\", 0)" } else { "0" },
        if has_book_id { "song_book_id" } else { "NULL" },
        if has_song_number { "song_number" } else { "NULL" },
    );
    let mut st = c.prepare(&sql).map_err(|e| err("openlp_invalid", e))?;
    type Row = (i64, String, Option<String>, String, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, bool, Option<i64>, Option<String>);
    let rows: Vec<Row> = st
        .query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                r.get::<_, rusqlite::types::Value>(9).map(|v| match v {
                    rusqlite::types::Value::Text(s) => Some(s),
                    rusqlite::types::Value::Integer(i) => Some(i.to_string()),
                    _ => None,
                })?,
                r.get::<_, i64>(10).map(|t| t != 0).unwrap_or(false), r.get(11)?,
                r.get::<_, rusqlite::types::Value>(12).map(|v| match v {
                    rusqlite::types::Value::Text(s) => Some(s),
                    rusqlite::types::Value::Integer(i) => Some(i.to_string()),
                    _ => None,
                })?,
            ))
        })
        .map_err(|e| err("openlp_invalid", e))?
        .filter_map(|r| r.ok())
        .collect();
    let author_sql = if has_author_type {
        "SELECT a.display_name, COALESCE(s.author_type, '') FROM authors a JOIN authors_songs s ON s.author_id = a.id WHERE s.song_id = ?1"
    } else {
        "SELECT a.display_name, '' FROM authors a JOIN authors_songs s ON s.author_id = a.id WHERE s.song_id = ?1"
    };
    let mut out = Vec::new();
    for (id, title, alt, search_title, lyrics, verse_order, copyright, comments, theme, ccli, temporary, book_id, song_number) in rows {
        if temporary {
            continue;
        }
        let alternate_title = alt.or_else(|| search_title.split_once('@').map(|(_, a)| a.to_string()));
        let mut song = ImportedSong {
            title,
            alternate_title,
            copyright,
            comments,
            theme_name: theme,
            ccli_number: ccli,
            verse_order,
            verses: parse_openlp_xml(&lyrics)
                .into_iter()
                .map(|v| ImportedVerse { verse_type: v.verse_type, label: v.label, text: v.raw_text, lang: v.lang })
                .collect(),
            raw_lyrics: Some(lyrics),
            ..Default::default()
        };
        if let Ok(mut a) = c.prepare(author_sql) {
            if let Ok(rows) = a.query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                for (name, ty) in rows.flatten() {
                    let author = ImportedAuthor { name, author_type: ty };
                    if !song.authors.contains(&author) {
                        song.authors.push(author);
                    }
                }
            }
        }
        if has_table(&c, "songs_topics") {
            if let Ok(mut t) = c.prepare("SELECT t.name FROM topics t JOIN songs_topics s ON s.topic_id = t.id WHERE s.song_id = ?1") {
                if let Ok(rows) = t.query_map(params![id], |r| r.get::<_, String>(0)) {
                    song.topics.extend(rows.flatten());
                }
            }
        }
        if has_songbooks {
            if let Ok(mut b) = c.prepare("SELECT b.name, COALESCE(s.entry, '') FROM song_books b JOIN songs_songbooks s ON s.songbook_id = b.id WHERE s.song_id = ?1") {
                if let Ok(rows) = b.query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    song.songbooks.extend(rows.flatten().map(|(name, entry)| SongbookEntry { name, entry }));
                }
            }
        } else if let Some(bid) = book_id {
            if let Ok(name) = c.query_row("SELECT name FROM song_books WHERE id = ?1", [bid], |r| r.get::<_, String>(0)) {
                song.songbooks.push(SongbookEntry { name, entry: song_number.clone().unwrap_or_default() });
            }
        }
        out.push(song);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_another_openlp_database() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("songs.sqlite");
        let c = Connection::open(&p).unwrap();
        c.execute_batch(
            "CREATE TABLE authors (id INTEGER PRIMARY KEY, first_name TEXT, last_name TEXT, display_name TEXT NOT NULL);
             CREATE TABLE song_books (id INTEGER PRIMARY KEY, name TEXT NOT NULL, publisher TEXT);
             CREATE TABLE songs (id INTEGER PRIMARY KEY, title TEXT NOT NULL, alternate_title TEXT, lyrics TEXT NOT NULL, verse_order TEXT, copyright TEXT, comments TEXT, ccli_number TEXT, theme_name TEXT, search_title TEXT NOT NULL, search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN);
             CREATE TABLE topics (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE authors_songs (author_id INTEGER, song_id INTEGER, author_type TEXT NOT NULL DEFAULT '');
             CREATE TABLE songs_songbooks (songbook_id INTEGER, song_id INTEGER, entry TEXT NOT NULL);
             CREATE TABLE songs_topics (song_id INTEGER, topic_id INTEGER);
             INSERT INTO authors VALUES (1, 'Гина', 'Чипилска', 'Гина Чипилска');
             INSERT INTO song_books VALUES (1, 'Песнарка', '');
             INSERT INTO topics VALUES (1, 'Хваление');
             INSERT INTO songs VALUES (1, 'Песен', '', '<?xml version=''1.0'' encoding=''UTF-8''?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[[G]Ред]]></verse></lyrics></song>', 'v1', '', NULL, '', NULL, 'песен@', 'ред', NULL, NULL, 0);
             INSERT INTO songs VALUES (2, 'Временна', '', '<song/>', '', '', '', '', '', 'временна@', '', NULL, NULL, 1);
             INSERT INTO authors_songs VALUES (1, 1, 'words');
             INSERT INTO songs_songbooks VALUES (1, 1, '7');
             INSERT INTO songs_topics VALUES (1, 1);",
        )
        .unwrap();
        drop(c);
        let songs = read(&p).unwrap();
        assert_eq!(songs.len(), 1);
        let s = &songs[0];
        assert_eq!(s.title, "Песен");
        assert_eq!(s.verses[0].text, "[G]Ред");
        assert!(s.raw_lyrics.as_deref().unwrap().contains("CDATA[[G]Ред]]"));
        assert_eq!(s.authors[0], ImportedAuthor { name: "Гина Чипилска".into(), author_type: "words".into() });
        assert_eq!(s.songbooks[0].entry, "7");
        assert_eq!(s.topics, ["Хваление"]);
        assert_eq!(s.comments, None);
    }
}
