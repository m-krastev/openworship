use anyhow::Result;
use chrono::Local;
use rusqlite::{Connection, OpenFlags, params};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::model::{EditableSong, EditableVerse, ServiceItem, ServiceItemKind, SongArrangement, SongSummary};
use crate::xml::{ParsedVerse, build_song_slides, parse_openlp_xml, serialize_openlp_xml, strip_chords, update_verse_in_xml};
use std::collections::HashMap;

pub struct SongStore {
    db_path: PathBuf,
    arrangements_path: PathBuf,
    fts: Mutex<Connection>,
}

impl SongStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        let arrangements_path = db_path
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new("."))
            .join("openworship_arrangements.json");
        let fts = Connection::open_in_memory()?;
        fts.execute_batch(
            "CREATE VIRTUAL TABLE songs_fts USING fts5(
                song_id UNINDEXED,
                title,
                alternate_title,
                authors,
                lyrics_plain,
                tokenize='unicode61 remove_diacritics 2'
            );
            CREATE TABLE songs_meta (
                song_id INTEGER PRIMARY KEY,
                title TEXT NOT NULL,
                alternate_title TEXT,
                authors TEXT NOT NULL,
                theme_name TEXT,
                verse_order TEXT NOT NULL,
                snippet TEXT NOT NULL,
                search_blob TEXT NOT NULL
            );",
        )?;

        let store = Self {
            db_path: db_path.to_path_buf(),
            arrangements_path,
            fts: Mutex::new(fts),
        };
        if db_path.exists() {
            store.rebuild_index()?;
        }
        Ok(store)
    }

    fn open_disk(&self, read_only: bool) -> Result<Connection> {
        let flags = if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        let conn = Connection::open_with_flags(&self.db_path, flags)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(conn)
    }

    pub fn rebuild_index(&self) -> Result<()> {
        if !self.db_path.exists() {
            return Ok(());
        }
        let disk = self.open_disk(true)?;
        let mut stmt = disk.prepare(
            "SELECT s.id, s.title, s.alternate_title, s.lyrics, COALESCE(s.verse_order, ''),
                    s.theme_name,
                    COALESCE((
                        SELECT GROUP_CONCAT(a.display_name, ', ')
                        FROM authors_songs asg
                        JOIN authors a ON a.id = asg.author_id
                        WHERE asg.song_id = s.id
                    ), '') AS authors
             FROM songs s
             ORDER BY s.title COLLATE NOCASE",
        )?;

        let mut fts = self.fts.lock().unwrap();
        let tx = fts.transaction()?;
        tx.execute("DELETE FROM songs_fts", [])?;
        tx.execute("DELETE FROM songs_meta", [])?;

        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let title: String = row.get(1)?;
            let alternate_title: Option<String> = row.get(2)?;
            let lyrics_xml: String = row.get(3)?;
            let verse_order: String = row.get(4)?;
            let theme_name: Option<String> = row.get(5)?;
            let authors: String = row.get(6)?;

            let verses = parse_openlp_xml(&lyrics_xml);
            let plain_lyrics: String = verses
                .iter()
                .map(|v| strip_chords(&v.raw_text))
                .collect::<Vec<_>>()
                .join("\n");
            let snippet = plain_lyrics
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .chars()
                .take(90)
                .collect::<String>();
            let alt_str = alternate_title.as_deref().unwrap_or("");
            let search_blob = format!(
                "{} {} {} {}",
                title.to_lowercase(),
                alt_str.to_lowercase(),
                authors.to_lowercase(),
                plain_lyrics.to_lowercase()
            );

            tx.execute(
                "INSERT INTO songs_fts (song_id, title, alternate_title, authors, lyrics_plain)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, title, alt_str, authors, plain_lyrics],
            )?;
            tx.execute(
                "INSERT INTO songs_meta (song_id, title, alternate_title, authors, theme_name, verse_order, snippet, search_blob)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![id, title, alternate_title, authors, theme_name, verse_order, snippet, search_blob],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SongSummary>> {
        let fts = self.fts.lock().unwrap();
        let q = query.trim();
        if q.is_empty() {
            let mut stmt = fts.prepare(
                "SELECT song_id, title, alternate_title, authors, theme_name, verse_order, snippet
                 FROM songs_meta
                 ORDER BY title COLLATE NOCASE
                 LIMIT ?1",
            )?;
            let list = stmt
                .query_map(params![limit as i64], map_summary)?
                .filter_map(|r| r.ok())
                .collect();
            return Ok(list);
        }

        // Build prefix FTS5 query ("term1"* "term2"*)
        let tokens: Vec<String> = q
            .split_whitespace()
            .filter_map(|t| {
                let cleaned: String = t
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '\'')
                    .collect();
                if cleaned.is_empty() {
                    None
                } else {
                    Some(format!("\"{}\"*", cleaned))
                }
            })
            .collect();

        let mut results: Vec<SongSummary> = Vec::new();
        if !tokens.is_empty() {
            let fts_query = tokens.join(" ");
            if let Ok(mut stmt) = fts.prepare(
                "SELECT m.song_id, m.title, m.alternate_title, m.authors, m.theme_name, m.verse_order, m.snippet
                 FROM songs_fts f
                 JOIN songs_meta m ON m.song_id = f.song_id
                 WHERE songs_fts MATCH ?1
                 ORDER BY bm25(songs_fts, 10.0, 5.0, 3.0, 1.0)
                 LIMIT ?2",
            ) {
                if let Ok(rows) = stmt.query_map(params![fts_query, limit as i64], map_summary) {
                    results.extend(rows.filter_map(|r| r.ok()));
                }
            }
        }

        // Substring fallback for partial Cyrillic or numeric queries
        if results.len() < limit {
            let needle = format!("%{}%", q.to_lowercase());
            let mut stmt = fts.prepare(
                "SELECT song_id, title, alternate_title, authors, theme_name, verse_order, snippet
                 FROM songs_meta
                 WHERE search_blob LIKE ?1
                 ORDER BY CASE WHEN LOWER(title) LIKE ?2 THEN 0 ELSE 1 END, title COLLATE NOCASE
                 LIMIT ?3",
            )?;
            let prefix = format!("{}%", q.to_lowercase());
            let fallback: Vec<SongSummary> = stmt
                .query_map(params![needle, prefix, limit as i64], map_summary)?
                .filter_map(|r| r.ok())
                .collect();
            for item in fallback {
                if results.len() >= limit {
                    break;
                }
                if !results.iter().any(|r| r.id == item.id) {
                    results.push(item);
                }
            }
        }

        Ok(results)
    }

    pub fn count(&self) -> usize {
        let fts = self.fts.lock().unwrap();
        fts.query_row("SELECT COUNT(*) FROM songs_meta", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    pub fn get_service_item(&self, song_id: i64) -> Result<Option<ServiceItem>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let disk = self.open_disk(true)?;
        let mut stmt = disk.prepare(
            "SELECT s.id, s.title, s.alternate_title, s.lyrics, COALESCE(s.verse_order, ''),
                    s.copyright, s.ccli_number, s.theme_name,
                    COALESCE((
                        SELECT GROUP_CONCAT(a.display_name, ', ')
                        FROM authors_songs asg
                        JOIN authors a ON a.id = asg.author_id
                        WHERE asg.song_id = s.id
                    ), '') AS authors
             FROM songs s
             WHERE s.id = ?1",
        )?;

        let mut rows = stmt.query(params![song_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };

        let id: i64 = row.get(0)?;
        let title: String = row.get(1)?;
        let alternate_title: Option<String> = row.get(2)?;
        let lyrics_xml: String = row.get(3)?;
        let verse_order: String = row.get(4)?;
        let copyright: Option<String> = row.get(5)?;
        let ccli_number: Option<String> = row.get(6)?;
        let theme_name: Option<String> = row.get(7)?;
        let authors: String = row.get(8)?;

        let mut footer_parts = Vec::new();
        if !authors.trim().is_empty() {
            footer_parts.push(authors.clone());
        }
        if let Some(ref c) = copyright {
            if !c.trim().is_empty() {
                footer_parts.push(c.clone());
            }
        }
        if let Some(ref ccli) = ccli_number {
            if !ccli.trim().is_empty() {
                footer_parts.push(format!("CCLI #{}", ccli));
            }
        }
        let footer = if footer_parts.is_empty() {
            None
        } else {
            Some(footer_parts.join(" · "))
        };

        let slides = build_song_slides(id, &lyrics_xml, &verse_order, footer);
        let subtitle = if !authors.trim().is_empty() {
            Some(authors.clone())
        } else {
            alternate_title.filter(|a| !a.trim().is_empty())
        };

        Ok(Some(ServiceItem {
            id: uuid::Uuid::new_v4().to_string(),
            kind: ServiceItemKind::Song,
            title,
            subtitle,
            slides,
            notes: String::new(),
            theme_name: theme_name.filter(|t| !t.trim().is_empty()),
            source_id: Some(id),
            authors: if authors.trim().is_empty() {
                None
            } else {
                Some(authors)
            },
            copyright: copyright.filter(|c| !c.trim().is_empty()),
            ccli_number: ccli_number.filter(|c| !c.trim().is_empty()),
            media_path: None,
            macro_id: None,
        }))
    }

    /// Quick Edit: update a single verse inside `songs.sqlite` and refresh the in-memory FTS5 index.
    pub fn quick_edit_verse(
        &self,
        song_id: i64,
        openlp_key: &str,
        new_raw_text: &str,
    ) -> Result<Option<ServiceItem>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        {
            let disk = self.open_disk(false)?;
            let current_xml: String = disk.query_row(
                "SELECT lyrics FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get(0),
            )?;
            let new_xml = update_verse_in_xml(&current_xml, openlp_key, new_raw_text);
            let verses = parse_openlp_xml(&new_xml);
            let search_lyrics: String = verses
                .iter()
                .map(|v| strip_chords(&v.raw_text).to_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            let now = Local::now().format("%Y-%m-%d %H:%M:%S%.6f").to_string();

            disk.execute(
                "UPDATE songs SET lyrics = ?1, search_lyrics = ?2, last_modified = ?3 WHERE id = ?4",
                params![new_xml, search_lyrics, now, song_id],
            )?;
        }
        self.rebuild_index()?;
        self.get_service_item(song_id)
    }

    fn load_all_arrangements(&self) -> HashMap<i64, Vec<SongArrangement>> {
        std::fs::read_to_string(&self.arrangements_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_arrangements(&self, song_id: i64, arrangements: Vec<SongArrangement>) -> Result<()> {
        let mut all = self.load_all_arrangements();
        if arrangements.is_empty() {
            all.remove(&song_id);
        } else {
            all.insert(song_id, arrangements);
        }
        if let Some(parent) = self.arrangements_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.arrangements_path, serde_json::to_string_pretty(&all)?)?;
        Ok(())
    }

    pub fn get_editable(&self, song_id: i64) -> Result<Option<EditableSong>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let disk = self.open_disk(true)?;
        let mut stmt = disk.prepare(
            "SELECT id, title, alternate_title, lyrics, COALESCE(verse_order, ''),
                    copyright, ccli_number, theme_name, comments
             FROM songs WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![song_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let id: i64 = row.get(0)?;
        let title: String = row.get(1)?;
        let alternate_title: Option<String> = row.get(2)?;
        let lyrics_xml: String = row.get(3)?;
        let verse_order: String = row.get(4)?;
        let copyright: Option<String> = row.get(5)?;
        let ccli_number: Option<String> = row.get(6)?;
        let theme_name: Option<String> = row.get(7)?;
        let comments: Option<String> = row.get(8)?;

        let mut a_stmt = disk.prepare(
            "SELECT a.display_name FROM authors a
             JOIN authors_songs asg ON a.id = asg.author_id
             WHERE asg.song_id = ?1 ORDER BY a.display_name",
        )?;
        let authors: Vec<String> = a_stmt
            .query_map(params![song_id], |r| r.get(0))?
            .filter_map(|r| r.ok())
            .collect();

        let verses = parse_openlp_xml(&lyrics_xml)
            .into_iter()
            .map(|v| EditableVerse {
                verse_type: v.verse_type,
                label: v.label,
                raw_text: v.raw_text,
            })
            .collect();

        let arrangements = self
            .load_all_arrangements()
            .remove(&song_id)
            .unwrap_or_default();

        Ok(Some(EditableSong {
            id: Some(id),
            title,
            alternate_title,
            authors,
            verse_order,
            copyright,
            ccli_number,
            theme_name,
            comments,
            verses,
            arrangements,
        }))
    }

    pub fn save_song(&self, song: &EditableSong) -> Result<i64> {
        let parsed_verses: Vec<ParsedVerse> = song
            .verses
            .iter()
            .enumerate()
            .map(|(i, v)| ParsedVerse {
                verse_type: if v.verse_type.trim().is_empty() {
                    "v".to_string()
                } else {
                    v.verse_type.trim().to_ascii_lowercase()
                },
                label: if v.label.trim().is_empty() {
                    (i + 1).to_string()
                } else {
                    v.label.trim().to_string()
                },
                raw_text: v.raw_text.trim().to_string(),
            })
            .collect();

        let xml = serialize_openlp_xml(&parsed_verses);
        let search_title = format!(
            "{}@{}",
            song.title.trim().to_lowercase(),
            song.alternate_title
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_lowercase()
        );
        let search_lyrics: String = parsed_verses
            .iter()
            .map(|v| strip_chords(&v.raw_text).to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        let now = Local::now().format("%Y-%m-%d %H:%M:%S%.6f").to_string();

        let song_id = {
            let mut disk = self.open_disk(false)?;
            let tx = disk.transaction()?;
            let id = if let Some(existing_id) = song.id {
                tx.execute(
                    "UPDATE songs SET title=?1, alternate_title=?2, lyrics=?3, verse_order=?4,
                            copyright=?5, comments=?6, ccli_number=?7, theme_name=?8,
                            search_title=?9, search_lyrics=?10, last_modified=?11
                     WHERE id=?12",
                    params![
                        song.title.trim(),
                        song.alternate_title.as_deref().unwrap_or(""),
                        xml,
                        song.verse_order.trim(),
                        song.copyright.as_deref().unwrap_or(""),
                        song.comments.as_deref().unwrap_or(""),
                        song.ccli_number.as_deref().unwrap_or(""),
                        song.theme_name.as_deref().unwrap_or(""),
                        search_title,
                        search_lyrics,
                        now,
                        existing_id
                    ],
                )?;
                tx.execute("DELETE FROM authors_songs WHERE song_id=?1", params![existing_id])?;
                existing_id
            } else {
                tx.execute(
                    "INSERT INTO songs (title, alternate_title, lyrics, verse_order, copyright,
                            comments, ccli_number, theme_name, search_title, search_lyrics,
                            create_date, last_modified, \"temporary\")
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, 0)",
                    params![
                        song.title.trim(),
                        song.alternate_title.as_deref().unwrap_or(""),
                        xml,
                        song.verse_order.trim(),
                        song.copyright.as_deref().unwrap_or(""),
                        song.comments.as_deref().unwrap_or(""),
                        song.ccli_number.as_deref().unwrap_or(""),
                        song.theme_name.as_deref().unwrap_or(""),
                        search_title,
                        search_lyrics,
                        now
                    ],
                )?;
                tx.last_insert_rowid()
            };

            // Link authors
            for raw_author in &song.authors {
                let name = raw_author.trim();
                if name.is_empty() {
                    continue;
                }
                let author_id: i64 = match tx.query_row(
                    "SELECT id FROM authors WHERE display_name = ?1 LIMIT 1",
                    params![name],
                    |r| r.get(0),
                ) {
                    Ok(aid) => aid,
                    Err(_) => {
                        let (first, last) = name.rsplit_once(' ').unwrap_or(("", name));
                        tx.execute(
                            "INSERT INTO authors (first_name, last_name, display_name) VALUES (?1, ?2, ?3)",
                            params![first, last, name],
                        )?;
                        tx.last_insert_rowid()
                    }
                };
                tx.execute(
                    "INSERT OR IGNORE INTO authors_songs (author_id, song_id, author_type) VALUES (?1, ?2, '')",
                    params![author_id, id],
                )?;
            }
            tx.commit()?;
            id
        };

        self.save_arrangements(song_id, song.arrangements.clone())?;
        self.rebuild_index()?;
        Ok(song_id)
    }

    pub fn delete_song(&self, song_id: i64) -> Result<()> {
        if !self.db_path.exists() {
            return Ok(());
        }
        {
            let mut disk = self.open_disk(false)?;
            let tx = disk.transaction()?;
            tx.execute("DELETE FROM authors_songs WHERE song_id=?1", params![song_id])?;
            tx.execute("DELETE FROM songs_songbooks WHERE song_id=?1", params![song_id])?;
            tx.execute("DELETE FROM songs_topics WHERE song_id=?1", params![song_id])?;
            tx.execute("DELETE FROM songs WHERE id=?1", params![song_id])?;
            tx.commit()?;
        }
        let _ = self.save_arrangements(song_id, Vec::new());
        self.rebuild_index()?;
        Ok(())
    }

    pub fn get_service_item_with_order(
        &self,
        song_id: i64,
        override_verse_order: Option<&str>,
    ) -> Result<Option<ServiceItem>> {
        let Some(mut item) = self.get_service_item(song_id)? else {
            return Ok(None);
        };
        if let Some(order) = override_verse_order {
            if !order.trim().is_empty() {
                if let Some(ed) = self.get_editable(song_id)? {
                    let parsed: Vec<ParsedVerse> = ed
                        .verses
                        .into_iter()
                        .map(|v| ParsedVerse {
                            verse_type: v.verse_type,
                            label: v.label,
                            raw_text: v.raw_text,
                        })
                        .collect();
                    let xml = serialize_openlp_xml(&parsed);
                    let footer = item.slides.first().and_then(|s| s.footer.clone());
                    item.slides = build_song_slides(song_id, &xml, order, footer);
                }
            }
        }
        Ok(Some(item))
    }
}

fn map_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<SongSummary> {
    Ok(SongSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        alternate_title: row.get(2)?,
        authors: row.get(3)?,
        theme_name: row.get(4)?,
        verse_order: row.get(5)?,
        snippet: row.get(6)?,
    })
}
