//! Writing imported songs into OpenLP's `songs.sqlite` the way OpenLP's `SongImport.finish` /
//! `OpenLyrics.xml_to_song` + `clean_song` (plugins/songs/lib/__init__.py) do, so OpenLP reads
//! them as its own: lyrics XML as lxml writes it, search_title/search_lyrics from `clean_string`,
//! "Author Unknown" when a song has no author, authors/topics/songbooks reused by name.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{Connection, params};

use super::{AUTHOR_UNKNOWN, SongStore, normalize_author_type, openlp_now, table_exists};
use crate::songimport::ImportedSong;
use crate::xml::{openlp_clean_string, openlp_lyrics_readable, openlp_search_lyrics, parse_openlp_xml, serialize_openlp_xml};

/// OpenLP's `CONTROL_CHARS` = [\x00-\x08\x0B\x0C\x0E-\x1F\x7F-\x9F].
fn strip_control(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{00}'..='\u{08}' | '\u{0b}' | '\u{0c}' | '\u{0e}'..='\u{1f}' | '\u{7f}'..='\u{9f}'))
        .collect()
}

/// OpenLP's `clean_title`.
fn clean_title(s: &str) -> String {
    strip_control(s).trim_end().to_string()
}

/// A library song as duplicate detection sees it.
#[derive(Debug, Clone)]
pub struct LibrarySongKey {
    pub id: i64,
    pub title: String,
    pub alternate_title: String,
    pub search_lyrics: String,
}

/// The lyrics and search values OpenLP would store for this song. Lyrics XML from another
/// OpenLP database is kept as it is only when OpenLP can read it; otherwise (and for every
/// other source) the lyrics are written from the verses, as OpenLP's SongXML writes them.
pub fn song_lyrics_and_search(song: &ImportedSong) -> (String, String) {
    let lyrics = match &song.raw_lyrics {
        Some(x) if openlp_lyrics_readable(x) => x.clone(),
        _ => {
            let mut verses = song.parsed_verses();
            for (i, v) in verses.iter_mut().enumerate() {
                if v.verse_type.trim().is_empty() {
                    v.verse_type = "v".into();
                }
                if v.label.trim().is_empty() {
                    v.label = (i + 1).to_string();
                }
            }
            serialize_openlp_xml(&verses)
        }
    };
    let search_lyrics = openlp_search_lyrics(&parse_openlp_xml(&lyrics));
    (lyrics, search_lyrics)
}

/// The search_title OpenLP's clean_song computes for this song.
pub fn song_search_title(song: &ImportedSong) -> String {
    let title = clean_title(&song.title);
    let alternate_title = clean_title(song.alternate_title.as_deref().unwrap_or(""));
    format!("{}@{}", openlp_clean_string(&title), openlp_clean_string(&alternate_title))
}

impl SongStore {
    /// Title and lyrics of every song in the library, for the import wizard's duplicate check.
    pub fn import_keys(&self) -> Result<Vec<LibrarySongKey>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let disk = self.open_disk(true)?;
        let mut st = disk.prepare(
            "SELECT id, title, COALESCE(alternate_title, ''), COALESCE(search_lyrics, '') FROM songs
             WHERE COALESCE(\"temporary\", 0) = 0",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(LibrarySongKey { id: r.get(0)?, title: r.get(1)?, alternate_title: r.get(2)?, search_lyrics: r.get(3)? })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    /// Write songs in one transaction (one bad song doesn't stop the rest) and refresh the
    /// search index once. Returns the new song id, or the error, per song.
    pub fn import_songs(&self, songs: &[ImportedSong]) -> Result<Vec<Result<i64, String>>> {
        if !self.db_path.exists() {
            anyhow::bail!("songs.sqlite not found at {}", self.db_path.display());
        }
        let mut results = Vec::with_capacity(songs.len());
        {
            let mut disk = self.open_disk(false)?;
            let mut tx = disk.transaction()?;
            for song in songs {
                let mut sp = tx.savepoint()?;
                match write_song(&sp, song) {
                    Ok(id) => {
                        sp.commit()?;
                        results.push(Ok(id));
                    }
                    Err(e) => {
                        sp.rollback()?;
                        results.push(Err(e.to_string()));
                    }
                }
            }
            tx.commit()?;
        }
        if results.iter().any(|r| r.is_ok()) {
            self.rebuild_index()?;
        }
        Ok(results)
    }
}

fn find_or_insert_author(tx: &Connection, display_name: &str, first: &str, last: &str) -> rusqlite::Result<i64> {
    match tx.query_row("SELECT id FROM authors WHERE display_name = ?1 ORDER BY id LIMIT 1", params![display_name], |r| r.get(0)) {
        Ok(id) => Ok(id),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            tx.execute("INSERT INTO authors (first_name, last_name, display_name) VALUES (?1, ?2, ?3)", params![first, last, display_name])?;
            Ok(tx.last_insert_rowid())
        }
        Err(e) => Err(e),
    }
}

fn write_song(tx: &Connection, song: &ImportedSong) -> Result<i64> {
    // clean_song
    let title = clean_title(&song.title);
    if title.trim().is_empty() {
        anyhow::bail!("err:incomplete");
    }
    let alternate_title = clean_title(song.alternate_title.as_deref().unwrap_or(""));
    let search_title = song_search_title(song);
    let (lyrics, search_lyrics) = song_lyrics_and_search(song);
    // OpenLP's check_complete: a song needs a title and at least one verse.
    if !openlp_lyrics_readable(&lyrics) {
        anyhow::bail!("err:incomplete");
    }
    let copyright = song.copyright.as_ref().map(|c| if c.is_empty() { c.clone() } else { strip_control(c).trim().to_string() });
    let now = openlp_now();
    tx.execute(
        "INSERT INTO songs (title, alternate_title, lyrics, verse_order, copyright, comments, ccli_number,
                            theme_name, search_title, search_lyrics, create_date, last_modified, \"temporary\")
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, 0)",
        params![
            title,
            alternate_title,
            lyrics,
            song.verse_order,
            copyright,
            song.comments,
            song.ccli_number,
            song.theme_name,
            search_title,
            search_lyrics,
            now
        ],
    )?;
    let song_id = tx.last_insert_rowid();

    let mut links: HashSet<(i64, String)> = HashSet::new();
    for a in &song.authors {
        let name = a.name.as_str();
        if name.is_empty() {
            continue;
        }
        // Author(display_name, last_name=last word, first_name=the rest)
        let (first, last) = match name.rsplit_once(' ') {
            Some((f, l)) => (f, l),
            None => ("", name),
        };
        let id = find_or_insert_author(tx, name, first, last)?;
        let ty = normalize_author_type(&a.author_type);
        if links.insert((id, ty.clone())) {
            tx.execute("INSERT OR IGNORE INTO authors_songs (author_id, song_id, author_type) VALUES (?1, ?2, ?3)", params![id, song_id, ty])?;
        }
    }
    if links.is_empty() {
        let id = find_or_insert_author(tx, AUTHOR_UNKNOWN, "", "")?;
        tx.execute("INSERT OR IGNORE INTO authors_songs (author_id, song_id, author_type) VALUES (?1, ?2, '')", params![id, song_id])?;
    }

    if table_exists(tx, "songs_songbooks") {
        for b in &song.songbooks {
            let name = b.name.trim();
            if name.is_empty() {
                continue;
            }
            let book_id: i64 = match tx.query_row("SELECT id FROM song_books WHERE name = ?1 ORDER BY id LIMIT 1", params![name], |r| r.get(0)) {
                Ok(id) => id,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    tx.execute("INSERT INTO song_books (name, publisher) VALUES (?1, '')", params![name])?;
                    tx.last_insert_rowid()
                }
                Err(e) => return Err(e.into()),
            };
            tx.execute(
                "INSERT OR IGNORE INTO songs_songbooks (songbook_id, song_id, entry) VALUES (?1, ?2, ?3)",
                params![book_id, song_id, b.entry.trim()],
            )?;
        }
    }
    if table_exists(tx, "songs_topics") {
        for t in &song.topics {
            let name = t.as_str();
            if name.is_empty() {
                continue;
            }
            let topic_id: i64 = match tx.query_row("SELECT id FROM topics WHERE name = ?1 ORDER BY id LIMIT 1", params![name], |r| r.get(0)) {
                Ok(id) => id,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    tx.execute("INSERT INTO topics (name) VALUES (?1)", params![name])?;
                    tx.last_insert_rowid()
                }
                Err(e) => return Err(e.into()),
            };
            tx.execute("INSERT OR IGNORE INTO songs_topics (song_id, topic_id) VALUES (?1, ?2)", params![song_id, topic_id])?;
        }
    }
    Ok(song_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::songimport::{ImportedAuthor, ImportedVerse};

    const SCHEMA: &str = "CREATE TABLE authors (id INTEGER NOT NULL, first_name VARCHAR(128), last_name VARCHAR(128), display_name VARCHAR(255) NOT NULL, PRIMARY KEY (id));
CREATE TABLE song_books (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, publisher VARCHAR(128), PRIMARY KEY (id));
CREATE TABLE songs (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255), lyrics TEXT NOT NULL, verse_order VARCHAR(128), copyright VARCHAR(255), comments TEXT, ccli_number VARCHAR(64), theme_name VARCHAR(128), search_title VARCHAR(255) NOT NULL, search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN, PRIMARY KEY (id));
CREATE TABLE topics (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, PRIMARY KEY (id));
CREATE TABLE media_files (id INTEGER NOT NULL, song_id INTEGER, file_path VARCHAR NOT NULL, type VARCHAR(64) NOT NULL, weight INTEGER, file_hash VARCHAR(128), PRIMARY KEY (id));
CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, author_type VARCHAR(255) DEFAULT \"\" NOT NULL, PRIMARY KEY (author_id, song_id, author_type));
CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL, entry VARCHAR(255) NOT NULL, PRIMARY KEY (songbook_id, song_id, entry));
CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, PRIMARY KEY (song_id, topic_id));
INSERT INTO authors VALUES (1, '', '', 'Author Unknown');
INSERT INTO authors VALUES (2, 'Гина', 'Чипилска', 'Гина Чипилска');
INSERT INTO topics VALUES (1, 'Хваление');";

    fn store() -> (tempfile::TempDir, SongStore) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("songs").join("songs.sqlite");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        rusqlite::Connection::open(&p).unwrap().execute_batch(SCHEMA).unwrap();
        let s = SongStore::open(&p).unwrap();
        (dir, s)
    }

    #[test]
    fn writes_songs_like_openlp() {
        let (_d, store) = store();
        let song = ImportedSong {
            title: "Велик е Господ\u{07} ".into(),
            alternate_title: Some("Great Is the Lord".into()),
            authors: vec![
                ImportedAuthor { name: "Гина Чипилска".into(), author_type: "words".into() },
                ImportedAuthor { name: "Иван Петров Иванов".into(), author_type: "music".into() },
            ],
            topics: vec!["Хваление".into(), "Нова тема".into(), "Нова тема".into()],
            songbooks: vec![crate::model::SongbookEntry { name: "Песнарка".into(), entry: "12".into() }],
            copyright: Some(" © 2001\u{01} ".into()),
            comments: None,
            ccli_number: Some("".into()),
            theme_name: None,
            verses: vec![
                ImportedVerse { verse_type: "v".into(), label: "1".into(), text: "[G]Велик е Господ,\nславен е Той".into(), lang: None },
                ImportedVerse { verse_type: "c".into(), label: "1".into(), text: "Алилуя!".into(), lang: Some("bg".into()) },
            ],
            verse_order: Some("v1 c1 v1".into()),
            raw_lyrics: None,
        };
        let nameless = ImportedSong {
            title: "Без автор".into(),
            verses: vec![ImportedVerse { verse_type: "v".into(), label: "1".into(), text: "ред".into(), lang: None }],
            ..Default::default()
        };
        let res = store.import_songs(&[song, nameless, ImportedSong::default()]).unwrap();
        assert!(res[0].is_ok() && res[1].is_ok() && res[2].is_err());
        let id = *res[0].as_ref().unwrap();
        let c = rusqlite::Connection::open(&store.db_path).unwrap();
        let (title, alt, lyrics, order, copyright, comments, ccli, theme, st, sl, temp): (String, String, String, String, String, Option<String>, String, Option<String>, String, String, i64) = c
            .query_row(
                "SELECT title, alternate_title, lyrics, verse_order, copyright, comments, ccli_number, theme_name, search_title, search_lyrics, \"temporary\" FROM songs WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?)),
            )
            .unwrap();
        assert_eq!(title, "Велик е Господ");
        assert_eq!(alt, "Great Is the Lord");
        assert_eq!(
            lyrics,
            "<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[[G]Велик е Господ,\nславен е Той]]></verse><verse type=\"c\" label=\"1\" lang=\"bg\"><![CDATA[Алилуя!]]></verse></lyrics></song>"
        );
        assert_eq!(order, "v1 c1 v1");
        assert_eq!(copyright, "© 2001");
        assert_eq!(comments, None);
        assert_eq!(ccli, "");
        assert_eq!(theme, None);
        assert_eq!(st, "велик е господ@great is the lord");
        assert_eq!(sl, "велик е господ славен е той алилуя ");
        assert_eq!(temp, 0);
        let authors: Vec<(String, String, String, String)> = c
            .prepare("SELECT a.first_name, a.last_name, a.display_name, s.author_type FROM authors_songs s JOIN authors a ON a.id = s.author_id WHERE s.song_id = ?1 ORDER BY a.id")
            .unwrap()
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(
            authors,
            vec![
                ("Гина".into(), "Чипилска".into(), "Гина Чипилска".into(), "words".into()),
                ("Иван Петров".into(), "Иванов".into(), "Иван Петров Иванов".into(), "music".into()),
            ]
        );
        let topics: i64 = c.query_row("SELECT COUNT(*) FROM songs_topics WHERE song_id=?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(topics, 2);
        let all_topics: i64 = c.query_row("SELECT COUNT(*) FROM topics", [], |r| r.get(0)).unwrap();
        assert_eq!(all_topics, 2, "existing topic reused");
        let (book, entry): (String, String) = c
            .query_row("SELECT b.name, s.entry FROM songs_songbooks s JOIN song_books b ON b.id=s.songbook_id WHERE s.song_id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((book.as_str(), entry.as_str()), ("Песнарка", "12"));
        // A song without authors gets OpenLP's existing "Author Unknown".
        let unknown: i64 = c.query_row("SELECT author_id FROM authors_songs WHERE song_id=?1", [*res[1].as_ref().unwrap()], |r| r.get(0)).unwrap();
        assert_eq!(unknown, 1);
        // Lyrics OpenLP can't read are never stored: broken XML from another database is
        // rewritten from the verses, a song without verses is refused (OpenLP's check_complete).
        let v = |t: &str| ImportedVerse { verse_type: "v".into(), label: "1".into(), text: t.into(), lang: None };
        let broken = ImportedSong {
            title: "Счупен".into(),
            verses: vec![v("Ред")],
            raw_lyrics: Some("<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Ред]]>".into()),
            ..Default::default()
        };
        let control = ImportedSong { title: "Word".into(), verses: vec![v("едно\u{b}две\u{1}")], ..Default::default() };
        let no_verses = ImportedSong { title: "Без стихове".into(), ..Default::default() };
        let empty_xml = ImportedSong {
            title: "Празен".into(),
            raw_lyrics: Some("<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics/></song>".into()),
            ..Default::default()
        };
        let r = store.import_songs(&[broken, control, no_verses, empty_xml]).unwrap();
        assert!(r[2].as_ref().is_err_and(|e| e == "err:incomplete"));
        assert!(r[3].as_ref().is_err_and(|e| e == "err:incomplete"));
        for id in [r[0].as_ref().unwrap(), r[1].as_ref().unwrap()] {
            let lyrics: String = c.query_row("SELECT lyrics FROM songs WHERE id=?1", [id], |r| r.get(0)).unwrap();
            assert!(crate::xml::openlp_lyrics_readable(&lyrics), "{lyrics}");
        }
        let lyrics: String = c.query_row("SELECT lyrics FROM songs WHERE id=?1", [r[1].as_ref().unwrap()], |r| r.get(0)).unwrap();
        assert!(lyrics.contains("<![CDATA[едно\nдве]]>"));

        // The new songs are searchable right away.
        assert_eq!(store.search("Велик", 10).unwrap()[0].id, id);
        assert_eq!(store.import_keys().unwrap().len(), 4);
    }
}
