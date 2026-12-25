use anyhow::Result;
use rusqlite::{Connection, OpenFlags, params};
use std::path::{Path, PathBuf};
use crate::sync::Mutex;

use crate::model::{
    EditableSong, EditableVerse, SectionType, ServiceItem, ServiceItemKind, Slide,
    SongArrangement, SongFirstSlide, SongLibraryMeta, SongSummary, SongbookEntry,
};
use crate::xml::{ParsedVerse, build_song_slides, openlp_clean_string, openlp_search_lyrics, openlp_search_title, parse_openlp_xml, serialize_openlp_xml, strip_chords, update_verse_in_xml};
use std::collections::HashMap;

mod compare;
pub mod maintenance;
mod pco_match;
pub use pco_match::{LibraryCandidate, PcoQuery};
mod import_write;
pub use import_write::{song_lyrics_and_search, song_search_title};

pub struct SongStore {
    db_path: PathBuf,
    arrangements_path: PathBuf,
    fts: Mutex<Connection>,
    /// Bumped by every `rebuild_index` (the only way the search index changes).
    index_generation: std::sync::atomic::AtomicU64,
    /// The Planning Center matcher's view of the library (folded titles, lyrics words), kept
    /// until the index changes: building it tokenizes every song.
    pco_index: Mutex<Option<(u64, pco_match::LibraryIndex)>>,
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
                search_blob TEXT NOT NULL,
                title_lc TEXT NOT NULL DEFAULT '',
                lyrics_lc TEXT NOT NULL DEFAULT '',
                authors_lc TEXT NOT NULL DEFAULT '',
                topics_lc TEXT NOT NULL DEFAULT '',
                ccli TEXT NOT NULL DEFAULT '',
                copyright_lc TEXT NOT NULL DEFAULT '',
                theme_lc TEXT NOT NULL DEFAULT '',
                songbooks TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE songs_books_idx (
                song_id INTEGER NOT NULL,
                book_lc TEXT NOT NULL,
                book_name TEXT NOT NULL,
                entry TEXT NOT NULL
            );",
        )?;

        let store = Self {
            db_path: db_path.to_path_buf(),
            arrangements_path,
            fts: Mutex::new(fts),
            index_generation: Default::default(),
            pco_index: Mutex::new(None),
        };
        if db_path.exists() {
            store.rebuild_index()?;
        }
        Ok(store)
    }

    fn open_disk(&self, read_only: bool) -> Result<Connection> {
        if !read_only {
            // The day's first change to the library waits for today's backup.
            crate::backup::before_write();
        }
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
                    ), '') AS authors,
                    COALESCE((
                        SELECT GROUP_CONCAT(t.name, ', ')
                        FROM songs_topics st
                        JOIN topics t ON t.id = st.topic_id
                        WHERE st.song_id = s.id
                    ), '') AS topics,
                    COALESCE(s.ccli_number, ''),
                    COALESCE(s.copyright, '')
             FROM songs s
             WHERE COALESCE(s.\"temporary\", 0) = 0
             ORDER BY s.title COLLATE NOCASE",
        )?;
        // Songbook entries (OpenLP 2.4+ schema). Older databases have song_book_id/song_number
        // on the songs table instead; fall back to that when songs_songbooks is missing.
        let mut books_by_song: HashMap<i64, Vec<(String, String)>> = HashMap::new();
        let book_sql = if table_exists(&disk, "songs_songbooks") {
            "SELECT ss.song_id, b.name, COALESCE(ss.entry, '') FROM songs_songbooks ss JOIN song_books b ON b.id = ss.songbook_id"
        } else {
            "SELECT s.id, b.name, COALESCE(s.song_number, '') FROM songs s JOIN song_books b ON b.id = s.song_book_id"
        };
        if let Ok(mut bstmt) = disk.prepare(book_sql) {
            if let Ok(rows) = bstmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))) {
                for (sid, name, entry) in rows.filter_map(|r| r.ok()) {
                    books_by_song.entry(sid).or_default().push((name, entry));
                }
            }
        }

        let mut fts = self.fts.lock().unwrap();
        let tx = fts.transaction()?;
        tx.execute("DELETE FROM songs_fts", [])?;
        tx.execute("DELETE FROM songs_meta", [])?;
        tx.execute("DELETE FROM songs_books_idx", [])?;

        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let title: String = row.get(1)?;
            let alternate_title: Option<String> = row.get(2)?;
            let lyrics_xml: String = row.get(3)?;
            let verse_order: String = row.get(4)?;
            let theme_name: Option<String> = row.get(5)?;
            let authors: String = row.get(6)?;
            let topics: String = row.get(7)?;
            let ccli: String = row.get(8)?;
            let copyright: String = row.get(9)?;
            let books = books_by_song.remove(&id).unwrap_or_default();
            let songbooks = books
                .iter()
                .map(|(n, e)| if e.trim().is_empty() { n.clone() } else { format!("{} #{}", n, e.trim()) })
                .collect::<Vec<_>>()
                .join(", ");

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
                "INSERT INTO songs_meta (song_id, title, alternate_title, authors, theme_name, verse_order, snippet, search_blob,
                                         title_lc, lyrics_lc, authors_lc, topics_lc, ccli, copyright_lc, theme_lc, songbooks)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                params![
                    id,
                    title,
                    alternate_title,
                    authors,
                    theme_name,
                    verse_order,
                    snippet,
                    search_blob,
                    format!("{} {}", title.to_lowercase(), alt_str.to_lowercase()),
                    plain_lyrics.to_lowercase(),
                    authors.to_lowercase(),
                    topics.to_lowercase(),
                    ccli.trim(),
                    copyright.to_lowercase(),
                    theme_name.as_deref().unwrap_or("").to_lowercase(),
                    songbooks
                ],
            )?;
            for (name, entry) in &books {
                tx.execute(
                    "INSERT INTO songs_books_idx (song_id, book_lc, book_name, entry) VALUES (?1, ?2, ?3, ?4)",
                    params![id, name.to_lowercase(), name, entry.trim()],
                )?;
            }
        }
        tx.commit()?;
        self.index_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    /// Search by one OpenLP search type: "all" (entire song), "title", "lyrics", "author",
    /// "topic", "songbook" ("Песнарка 12" or just "12"), "ccli", "copyright", "theme".
    pub fn search_mode(&self, query: &str, mode: &str, limit: usize) -> Result<Vec<SongSummary>> {
        let q = query.trim();
        if q.is_empty() || mode.is_empty() || mode == "all" {
            return self.search(q, limit);
        }
        let fts = self.fts.lock().unwrap();
        const COLS: &str = "m.song_id, m.title, m.alternate_title, m.authors, m.theme_name, m.verse_order, m.snippet, m.songbooks";
        if mode == "songbook" {
            // Trailing number = entry; the rest narrows the book name.
            let (name_part, entry_part) = match q.rsplit_once(|c: char| c.is_whitespace() || c == '#') {
                Some((n, e)) if e.chars().all(|c| c.is_ascii_digit()) && !e.is_empty() => (n.trim(), e),
                _ if q.chars().all(|c| c.is_ascii_digit()) => ("", q),
                _ => (q, ""),
            };
            let sql = format!(
                "SELECT DISTINCT {COLS}, b.book_name, b.entry FROM songs_books_idx b JOIN songs_meta m ON m.song_id = b.song_id
                 WHERE b.book_lc LIKE ?1 AND (?2 = '' OR b.entry = ?2 OR b.entry LIKE ?2 || '%')
                 ORDER BY CASE WHEN b.entry = ?2 THEN 0 ELSE 1 END, b.book_name, CAST(b.entry AS INTEGER), b.entry, m.title COLLATE NOCASE
                 LIMIT ?3"
            );
            let mut stmt = fts.prepare(&sql)?;
            let rows = stmt
                .query_map(params![format!("%{}%", name_part.to_lowercase()), entry_part, limit as i64], |r| {
                    let mut sm = map_summary(r)?;
                    let book: String = r.get(8)?;
                    let entry: String = r.get(9)?;
                    sm.songbooks = if entry.is_empty() { book } else { format!("{} #{}", book, entry) };
                    Ok(sm)
                })?
                .filter_map(|r| r.ok())
                .collect();
            return Ok(rows);
        }
        let col = match mode {
            "title" => "m.title_lc",
            "lyrics" => "m.lyrics_lc",
            "author" => "m.authors_lc",
            "topic" => "m.topics_lc",
            "ccli" => "m.ccli",
            "copyright" => "m.copyright_lc",
            "theme" => "m.theme_lc",
            _ => return {
                drop(fts);
                self.search(q, limit)
            },
        };
        let sql = format!(
            "SELECT {COLS} FROM songs_meta m WHERE {col} LIKE ?1
             ORDER BY CASE WHEN {col} LIKE ?2 THEN 0 ELSE 1 END, m.title COLLATE NOCASE LIMIT ?3"
        );
        let mut stmt = fts.prepare(&sql)?;
        let lc = q.to_lowercase();
        let rows = stmt
            .query_map(params![format!("%{}%", lc), format!("{}%", lc), limit as i64], map_summary)?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SongSummary>> {
        let fts = self.fts.lock().unwrap();
        let q = query.trim();
        if q.is_empty() {
            let mut stmt = fts.prepare(
                "SELECT song_id, title, alternate_title, authors, theme_name, verse_order, snippet, songbooks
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
                "SELECT m.song_id, m.title, m.alternate_title, m.authors, m.theme_name, m.verse_order, m.snippet, m.songbooks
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
                "SELECT song_id, title, alternate_title, authors, theme_name, verse_order, snippet, songbooks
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

    /// All non-temporary song IDs ordered by title, for library-wide export.
    pub fn all_song_ids(&self) -> Result<Vec<i64>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let disk = self.open_disk(true)?;
        let mut stmt = disk.prepare(
            "SELECT id FROM songs WHERE COALESCE(\"temporary\", 0) = 0 ORDER BY title COLLATE NOCASE, id",
        )?;
        let ids = stmt
            .query_map([], |r| r.get::<_, i64>(0))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(ids)
    }

    /// OpenLP's linked audio for a song (`media_files`, type "audio"), in play order, as paths
    /// on this computer. Files that aren't here (a library copied without them) are left out.
    fn song_audio(&self, disk: &Connection, song_id: i64) -> Vec<String> {
        let Ok(mut stmt) = disk.prepare(
            "SELECT file_path FROM media_files WHERE song_id = ?1 AND type = 'audio' ORDER BY weight, id",
        ) else {
            return Vec::new(); // older databases without the table
        };
        let data_dir = self.db_path.parent().and_then(|p| p.parent()).map(Path::to_path_buf);
        let rows: Vec<String> = stmt
            .query_map(params![song_id], |r| r.get::<_, String>(0))
            .map(|it| it.flatten().collect())
            .unwrap_or_default();
        rows.iter()
            .filter_map(|raw| resolve_openlp_path(raw, data_dir.as_deref()))
            .filter(|p| {
                let ok = p.exists();
                if !ok {
                    tracing::debug!("Song {song_id}: audio file missing: {}", p.display());
                }
                ok
            })
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    pub fn get_service_item_with_opts(
        &self,
        song_id: i64,
        first_slide: SongFirstSlide,
        church_ccli: &str,
    ) -> Result<Option<ServiceItem>> {
        let Some(mut item) = self.get_service_item(song_id)? else {
            return Ok(None);
        };
        apply_song_opts(&mut item, first_slide, church_ccli);
        Ok(Some(item))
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

        let background_audio = self.song_audio(&disk, id);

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
            background_audio,
            auto_play: Default::default(),
        }))
    }

    /// Quick Edit: update a single verse inside `songs.sqlite` and refresh the in-memory FTS5 index.
    pub fn quick_edit_verse(
        &self,
        song_id: i64,
        openlp_key: &str,
        new_raw_text: &str,
        original_raw_text: Option<&str>,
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
            let new_xml = update_verse_in_xml(&current_xml, openlp_key, new_raw_text, original_raw_text);
            if new_xml == current_xml {
                // Nothing changed: leave the row (and its last_modified) alone.
                drop(disk);
                return self.get_service_item(song_id);
            }
            let verses = parse_openlp_xml(&new_xml);
            let search_lyrics = openlp_search_lyrics(&verses);
            let now = openlp_now();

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
            "SELECT a.display_name, COALESCE(asg.author_type, '') FROM authors a
             JOIN authors_songs asg ON a.id = asg.author_id
             WHERE asg.song_id = ?1 ORDER BY a.display_name",
        )?;
        let author_rows: Vec<(String, String)> = a_stmt
            .query_map(params![song_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        let authors: Vec<String> = author_rows.iter().map(|a| a.0.clone()).collect();
        let author_types: Vec<String> = author_rows.iter().map(|a| a.1.clone()).collect();

        let songbooks: Vec<SongbookEntry> = if table_exists(&disk, "songs_songbooks") {
            let mut st = disk.prepare(
                "SELECT b.name, COALESCE(ss.entry, '') FROM songs_songbooks ss
                 JOIN song_books b ON b.id = ss.songbook_id WHERE ss.song_id = ?1 ORDER BY b.name",
            )?;
            st.query_map(params![song_id], |r| Ok(SongbookEntry { name: r.get(0)?, entry: r.get(1)? }))?
                .filter_map(|r| r.ok())
                .collect()
        } else {
            Vec::new()
        };
        let topics: Vec<String> = if table_exists(&disk, "songs_topics") {
            let mut st = disk.prepare(
                "SELECT t.name FROM songs_topics st JOIN topics t ON t.id = st.topic_id
                 WHERE st.song_id = ?1 ORDER BY t.name",
            )?;
            st.query_map(params![song_id], |r| r.get(0))?.filter_map(|r| r.ok()).collect()
        } else {
            Vec::new()
        };

        let verses = parse_openlp_xml(&lyrics_xml)
            .into_iter()
            .map(|v| EditableVerse {
                verse_type: v.verse_type,
                label: v.label,
                raw_text: v.raw_text,
                lang: v.lang,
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
            author_types,
            songbooks: Some(songbooks),
            topics: Some(topics),
        }))
    }

    /// All authors, topics and songbooks in the library (for the editor's pickers).
    pub fn library_meta(&self) -> Result<SongLibraryMeta> {
        if !self.db_path.exists() {
            return Ok(SongLibraryMeta::default());
        }
        let disk = self.open_disk(true)?;
        let list = |sql: &str| -> Vec<String> {
            disk.prepare(sql)
                .and_then(|mut st| {
                    st.query_map([], |r| r.get::<_, String>(0))
                        .map(|rows| rows.filter_map(|r| r.ok()).collect())
                })
                .unwrap_or_default()
        };
        Ok(SongLibraryMeta {
            authors: list("SELECT display_name FROM authors ORDER BY display_name COLLATE NOCASE"),
            topics: list("SELECT name FROM topics ORDER BY name COLLATE NOCASE"),
            songbooks: list("SELECT name FROM song_books ORDER BY name COLLATE NOCASE"),
        })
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
                // Only trim text the editor actually changed; unchanged verses keep OpenLP's exact text.
                raw_text: v.raw_text.clone(),
                lang: v.lang.clone(),
            })
            .collect();

        let xml = serialize_openlp_xml(&parsed_verses);
        let search_title = openlp_search_title(&song.title, song.alternate_title.as_deref().unwrap_or(""));
        let search_lyrics = openlp_search_lyrics(&parsed_verses);
        let now = openlp_now();

        let mut previous_roles: HashMap<i64, Vec<String>> = HashMap::new();
        let song_id = {
            let mut disk = self.open_disk(false)?;
            let tx = disk.transaction()?;
            let id = if let Some(existing_id) = song.id {
                // The row as it would be written (empty optional fields that were NULL stay
                // NULL). Saved without a change, it isn't written at all, so last_modified keeps
                // telling when the song really changed (OpenLP's editor doesn't touch it either).
                let current: Option<[Option<String>; 10]> = tx
                    .query_row(
                        "SELECT title, alternate_title, lyrics, verse_order, copyright, comments, ccli_number, theme_name,
                                search_title, search_lyrics FROM songs WHERE id=?1",
                        params![existing_id],
                        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?]),
                    )
                    .ok();
                let keep_null = |new: &str, old: &Option<String>| if new.is_empty() && old.is_none() { None } else { Some(new.to_string()) };
                let unchanged = current.as_ref().is_some_and(|c| {
                    *c == [
                        Some(song.title.trim().to_string()),
                        keep_null(song.alternate_title.as_deref().unwrap_or(""), &c[1]),
                        Some(xml.clone()),
                        keep_null(song.verse_order.trim(), &c[3]),
                        keep_null(song.copyright.as_deref().unwrap_or(""), &c[4]),
                        keep_null(song.comments.as_deref().unwrap_or(""), &c[5]),
                        keep_null(song.ccli_number.as_deref().unwrap_or(""), &c[6]),
                        keep_null(song.theme_name.as_deref().unwrap_or(""), &c[7]),
                        Some(search_title.clone()),
                        Some(search_lyrics.clone()),
                    ]
                });
                if !unchanged {
                    tx.execute(
                        // Empty optional fields that were NULL stay NULL, like OpenLP leaves them.
                        "UPDATE songs SET title=?1,
                                alternate_title = CASE WHEN ?2 = '' AND alternate_title IS NULL THEN NULL ELSE ?2 END,
                                lyrics=?3,
                                verse_order = CASE WHEN ?4 = '' AND verse_order IS NULL THEN NULL ELSE ?4 END,
                                copyright = CASE WHEN ?5 = '' AND copyright IS NULL THEN NULL ELSE ?5 END,
                                comments = CASE WHEN ?6 = '' AND comments IS NULL THEN NULL ELSE ?6 END,
                                ccli_number = CASE WHEN ?7 = '' AND ccli_number IS NULL THEN NULL ELSE ?7 END,
                                theme_name = CASE WHEN ?8 = '' AND theme_name IS NULL THEN NULL ELSE ?8 END,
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
                }
                // Remember each author's existing role(s) so a client that doesn't send roles
                // doesn't wipe OpenLP's Words/Music/Translation information.
                {
                    let mut st = tx.prepare(
                        "SELECT author_id, COALESCE(author_type, '') FROM authors_songs WHERE song_id=?1",
                    )?;
                    let rows = st.query_map(params![existing_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
                    for (aid, ty) in rows.filter_map(|r| r.ok()) {
                        previous_roles.entry(aid).or_default().push(ty);
                    }
                }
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
            for (ai, raw_author) in song.authors.iter().enumerate() {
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
                        // Author(last_name=last word, first_name=the rest), except clean_song's
                        // "Author Unknown", which OpenLP creates with empty names.
                        let (first, last) = if name == AUTHOR_UNKNOWN { ("", "") } else { name.rsplit_once(' ').unwrap_or(("", name)) };
                        tx.execute(
                            "INSERT INTO authors (first_name, last_name, display_name) VALUES (?1, ?2, ?3)",
                            params![first, last, name],
                        )?;
                        tx.last_insert_rowid()
                    }
                };
                let roles: Vec<String> = match song.author_types.get(ai) {
                    Some(t) => vec![normalize_author_type(t)],
                    None => previous_roles.get(&author_id).cloned().unwrap_or_else(|| vec![String::new()]),
                };
                for role in roles {
                    tx.execute(
                        "INSERT OR IGNORE INTO authors_songs (author_id, song_id, author_type) VALUES (?1, ?2, ?3)",
                        params![author_id, id, role],
                    )?;
                }
            }

            if let Some(books) = &song.songbooks {
                if table_exists(&tx, "songs_songbooks") {
                    tx.execute("DELETE FROM songs_songbooks WHERE song_id=?1", params![id])?;
                    for b in books {
                        let name = b.name.trim();
                        if name.is_empty() {
                            continue;
                        }
                        let book_id: i64 = match tx.query_row(
                            "SELECT id FROM song_books WHERE name = ?1 LIMIT 1",
                            params![name],
                            |r| r.get(0),
                        ) {
                            Ok(bid) => bid,
                            Err(_) => {
                                tx.execute(
                                    "INSERT INTO song_books (name, publisher) VALUES (?1, '')",
                                    params![name],
                                )?;
                                tx.last_insert_rowid()
                            }
                        };
                        tx.execute(
                            "INSERT OR IGNORE INTO songs_songbooks (songbook_id, song_id, entry) VALUES (?1, ?2, ?3)",
                            params![book_id, id, b.entry.trim()],
                        )?;
                    }
                }
            }

            if let Some(topics) = &song.topics {
                if table_exists(&tx, "songs_topics") {
                    tx.execute("DELETE FROM songs_topics WHERE song_id=?1", params![id])?;
                    for t in topics {
                        let name = t.trim();
                        if name.is_empty() {
                            continue;
                        }
                        let topic_id: i64 = match tx.query_row(
                            "SELECT id FROM topics WHERE name = ?1 LIMIT 1",
                            params![name],
                            |r| r.get(0),
                        ) {
                            Ok(tid) => tid,
                            Err(_) => {
                                tx.execute("INSERT INTO topics (name) VALUES (?1)", params![name])?;
                                tx.last_insert_rowid()
                            }
                        };
                        tx.execute(
                            "INSERT OR IGNORE INTO songs_topics (topic_id, song_id) VALUES (?1, ?2)",
                            params![topic_id, id],
                        )?;
                    }
                }
            }
            tx.commit()?;
            id
        };

        self.save_arrangements(song_id, song.arrangements.clone())?;
        self.rebuild_index()?;
        Ok(song_id)
    }

    /// What OpenLP writes for a song in a service file: (search_title, authors, raw lyrics XML,
    /// alternate_title, verse_order, comments, last_modified, [(author, type)], [(book, entry)], topics).
    pub fn service_file_info(&self, song_id: i64) -> Result<Option<SongServiceInfo>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let disk = self.open_disk(true)?;
        let row = disk.query_row(
            "SELECT search_title, lyrics, COALESCE(alternate_title, ''), COALESCE(verse_order, ''),
                    COALESCE(comments, ''), COALESCE(last_modified, ''), title,
                    COALESCE(copyright, ''), COALESCE(ccli_number, '')
             FROM songs WHERE id = ?1",
            params![song_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                ))
            },
        );
        let Ok((search_title, lyrics, alternate_title, verse_order, comments, last_modified, title, copyright, ccli)) = row else {
            return Ok(None);
        };
        let ed = self.get_editable(song_id)?.unwrap_or_else(|| EditableSong {
            id: Some(song_id),
            title,
            alternate_title: None,
            authors: vec![],
            verse_order: String::new(),
            copyright: None,
            ccli_number: None,
            theme_name: None,
            comments: None,
            verses: vec![],
            arrangements: vec![],
            author_types: vec![],
            songbooks: None,
            topics: None,
        });
        // OpenLP keeps one display name per author link; de-duplicate for the "authors" string.
        let mut author_names: Vec<String> = Vec::new();
        for a in &ed.authors {
            if !author_names.contains(a) {
                author_names.push(a.clone());
            }
        }
        Ok(Some(SongServiceInfo {
            search_title,
            lyrics_xml: lyrics,
            alternate_title,
            verse_order,
            comments,
            last_modified,
            copyright,
            ccli_number: ccli,
            authors: ed.authors.iter().cloned().zip(ed.author_types.iter().cloned()).collect(),
            author_names,
            songbooks: ed.songbooks.unwrap_or_default().into_iter().map(|b| (b.name, b.entry)).collect(),
            topics: ed.topics.unwrap_or_default(),
        }))
    }

    /// OpenLP's service-load match (SongMediaItem.service_load / _authors_match): same
    /// search_title and the same authors. `authors` is the service file's ", "-joined list.
    /// The names are compared as sets of ", "-separated parts, so these still match (OpenLP
    /// itself adds the song again every time for them): an author with two roles (OpenLP lists
    /// the name twice, the song stores it once as words+music), a name that contains ", "
    /// ("Wesley, Charles"), and a song without authors, which clean_song links to "Author Unknown".
    pub fn find_for_service(&self, search_title: &str, authors: &str) -> Result<Vec<i64>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let disk = self.open_disk(true)?;
        let mut st = disk.prepare("SELECT id FROM songs WHERE search_title = ?1 ORDER BY id")?;
        let ids: Vec<i64> = st.query_map(params![search_title], |r| r.get(0))?.filter_map(|r| r.ok()).collect();
        let wanted = service_author_set([authors]);
        let mut a = disk.prepare(
            "SELECT a.display_name FROM authors_songs s JOIN authors a ON a.id = s.author_id WHERE s.song_id = ?1",
        )?;
        let mut found = Vec::new();
        for id in ids {
            let have: Vec<String> = a.query_map(params![id], |r| r.get(0))?.filter_map(|r| r.ok()).collect();
            if service_author_set(have.iter().map(String::as_str)) == wanted {
                found.push(id);
            }
        }
        Ok(found)
    }

    /// A library song with this search_title and exactly these search_lyrics: the song a service
    /// file carries is already here (e.g. added from that service before), whatever its authors.
    pub fn find_identical(&self, search_title: &str, search_lyrics: &str) -> Result<Option<i64>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let disk = self.open_disk(true)?;
        let id = disk
            .query_row(
                "SELECT id FROM songs WHERE search_title = ?1 AND search_lyrics = ?2 ORDER BY id LIMIT 1",
                params![search_title, search_lyrics],
                |r| r.get(0),
            )
            .ok();
        Ok(id)
    }

    /// Library songs for Planning Center songs, given as (CCLI number, title): a song with the
    /// same CCLI number, else one whose title or alternate title matches once cleaned the way
    /// OpenLP cleans `search_title`. Returns (song id, title, "ccli" | "title") per input.
    pub fn find_pco_matches(&self, wanted: &[(Option<String>, String)]) -> Vec<Option<(i64, String, &'static str)>> {
        let none = || wanted.iter().map(|_| None).collect();
        if !self.db_path.exists() {
            return none();
        }
        let Ok(disk) = self.open_disk(true) else { return none() };
        let (Ok(mut by_ccli), Ok(mut by_title)) = (
            disk.prepare(
                "SELECT id, title FROM songs WHERE TRIM(COALESCE(ccli_number, '')) = ?1
                 AND COALESCE(\"temporary\", 0) = 0 ORDER BY id LIMIT 1",
            ),
            disk.prepare(
                "SELECT id, title, TRIM(substr(search_title, 1, instr(search_title, '@') - 1)) AS t,
                        TRIM(substr(search_title, instr(search_title, '@') + 1)) AS alt
                 FROM songs WHERE instr(search_title, '@') > 0 AND (t = ?1 OR alt = ?1)
                 AND COALESCE(\"temporary\", 0) = 0
                 ORDER BY CASE WHEN t = ?1 THEN 0 ELSE 1 END, id LIMIT 1",
            ),
        ) else {
            return none();
        };
        wanted
            .iter()
            .map(|(ccli, title)| {
                if let Some(c) = ccli.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                    if let Ok(hit) = by_ccli.query_row(params![c], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                        return Some((hit.0, hit.1, "ccli"));
                    }
                }
                let clean = openlp_clean_string(title.trim());
                let clean = clean.trim();
                if clean.is_empty() {
                    return None;
                }
                by_title
                    .query_row(params![clean], |r| {
                        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                    })
                    .ok()
                    .map(|(id, t)| (id, t, "title"))
            })
            .collect()
    }

    /// Library songs that may be these Planning Center songs, best first (see `pco_match`).
    pub fn suggest_pco_links(&self, queries: &[PcoQuery], max: usize) -> Vec<Vec<LibraryCandidate>> {
        if queries.is_empty() {
            return Vec::new();
        }
        let mut cache = self.pco_index.lock().unwrap_or_else(|e| e.into_inner());
        let current = self.index_generation.load(std::sync::atomic::Ordering::SeqCst);
        if cache.as_ref().is_none_or(|(generation, _)| *generation != current) {
            let fts = self.fts.lock().unwrap();
            // Read under the index lock: a rebuild bumps the generation before letting go of it.
            let generation = self.index_generation.load(std::sync::atomic::Ordering::SeqCst);
            match pco_match::LibraryIndex::load(&fts) {
                Ok(idx) => *cache = Some((generation, idx)),
                Err(e) => {
                    tracing::warn!("Planning Center suggestions: {e}");
                    return queries.iter().map(|_| Vec::new()).collect();
                }
            }
        }
        cache.as_mut().map(|(_, idx)| idx.suggest(queries, max)).unwrap_or_default()
    }

    /// Title and songbook entry ("Песни 79"; another book than an English-text one first) of
    /// library songs, by id. Songs that aren't in the library (deleted) are left out.
    pub fn song_briefs(&self, ids: &[i64]) -> HashMap<i64, (String, String)> {
        let mut out = HashMap::new();
        if ids.is_empty() {
            return out;
        }
        let fts = self.fts.lock().unwrap();
        let (Ok(mut title), Ok(mut books)) = (
            fts.prepare("SELECT title FROM songs_meta WHERE song_id = ?1"),
            fts.prepare("SELECT book_name, entry FROM songs_books_idx WHERE song_id = ?1 ORDER BY rowid"),
        ) else {
            return out;
        };
        for &id in ids {
            let Ok(t) = title.query_row(params![id], |r| r.get::<_, String>(0)) else { continue };
            let list: Vec<(String, String)> = books
                .query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default();
            let pick = list
                .iter()
                .find(|(b, _)| {
                    let b = b.to_lowercase();
                    !b.contains("англ") && !b.contains("english")
                })
                .or(list.first())
                .map(|(b, e)| if e.trim().is_empty() { b.clone() } else { format!("{} {}", b, e.trim()) })
                .unwrap_or_default();
            out.insert(id, (t, pick));
        }
        out
    }

    /// How many songs use theme `name` (OpenLP won't delete a theme that songs use).
    pub fn theme_ref_count(&self, name: &str) -> Result<usize> {
        if !self.db_path.exists() {
            return Ok(0);
        }
        let n: i64 = self
            .open_disk(true)?
            .query_row("SELECT COUNT(*) FROM songs WHERE theme_name = ?1", params![name], |r| r.get(0))?;
        Ok(n as usize)
    }

    /// Point songs that used theme `old` at `new` (OpenLP does this when a theme is renamed).
    pub fn rename_theme_refs(&self, old: &str, new: &str) -> Result<usize> {
        if !self.db_path.exists() {
            return Ok(0);
        }
        let n = self
            .open_disk(false)?
            .execute("UPDATE songs SET theme_name = ?1 WHERE theme_name = ?2", params![new, old])?;
        if n > 0 {
            self.rebuild_index()?;
        }
        Ok(n)
    }

    pub fn delete_song(&self, song_id: i64) -> Result<()> {
        if !self.db_path.exists() {
            return Ok(());
        }
        {
            let mut disk = self.open_disk(false)?;
            let tx = disk.transaction()?;
            tx.execute("DELETE FROM authors_songs WHERE song_id=?1", params![song_id])?;
            // Only the tables this database has: songs_songbooks exists from OpenLP's schema
            // version 6 (OpenLP 2.4; older ones keep the songbook in songs.song_book_id), and
            // before version 1 media files were linked through media_files_songs.
            for table in ["songs_songbooks", "songs_topics", "media_files", "media_files_songs"] {
                if table_has_column(&tx, table, "song_id") {
                    tx.execute(&format!("DELETE FROM {table} WHERE song_id=?1"), params![song_id])?;
                }
            }
            tx.execute("DELETE FROM songs WHERE id=?1", params![song_id])?;
            tx.commit()?;
        }
        let _ = self.save_arrangements(song_id, Vec::new());
        self.rebuild_index()?;
        Ok(())
    }

    pub fn get_service_item_with_order_opts(
        &self,
        song_id: i64,
        verse_order_override: Option<&str>,
        first_slide: SongFirstSlide,
        church_ccli: &str,
    ) -> Result<Option<ServiceItem>> {
        let Some(mut item) = self.get_service_item_with_order(song_id, verse_order_override)? else {
            return Ok(None);
        };
        apply_song_opts(&mut item, first_slide, church_ccli);
        Ok(Some(item))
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
                            lang: v.lang,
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
        songbooks: row.get(7)?,
    })
}

/// Apply OpenLP Song settings (title first slide and church CCLI licence number in footer).
fn apply_song_opts(item: &mut ServiceItem, first_slide: SongFirstSlide, church_ccli: &str) {
    let licence = church_ccli.trim();
    if !licence.is_empty() {
        let tag = format!("CCLI Licence #{}", licence);
        for slide in &mut item.slides {
            match &mut slide.footer {
                Some(f) if !f.contains(&tag) => {
                    f.push_str(" · ");
                    f.push_str(&tag);
                }
                None => slide.footer = Some(tag.clone()),
                _ => {}
            }
        }
    }
    if first_slide == SongFirstSlide::Title {
        let mut text = item.title.clone();
        if let Some(ref authors) = item.authors {
            if !authors.trim().is_empty() {
                text.push('\n');
                text.push_str(authors.trim());
            }
        }
        let footer = item.slides.first().and_then(|s| s.footer.clone());
        let id = format!("song-{}-title", item.source_id.unwrap_or(0));
        item.slides.insert(
            0,
            Slide {
                id,
                tag: "T".to_string(),
                openlp_key: None,
                section_type: SectionType::Intro,
                text: text.clone(),
                raw_text: text,
                footer,
                verse_ref: None,
                bible_meta: None,
                second_text: None,
                image: None,
            },
        );
    }
}

/// Song details needed to write an OpenLP service file entry.
#[derive(Debug, Clone)]
pub struct SongServiceInfo {
    pub search_title: String,
    pub lyrics_xml: String,
    pub alternate_title: String,
    pub verse_order: String,
    pub comments: String,
    pub last_modified: String,
    pub copyright: String,
    pub ccli_number: String,
    /// (display name, author_type)
    pub authors: Vec<(String, String)>,
    pub author_names: Vec<String>,
    pub songbooks: Vec<(String, String)>,
    pub topics: Vec<String>,
}

/// OpenLP's AuthorType values.
fn normalize_author_type(t: &str) -> String {
    match t.trim().to_ascii_lowercase().as_str() {
        "words" => "words",
        "music" => "music",
        "words+music" | "words and music" => "words+music",
        "translation" => "translation",
        _ => "",
    }
    .to_string()
}

/// What OpenLP's Song model writes to create_date / last_modified: SQLAlchemy's `func.now()`,
/// i.e. SQLite's CURRENT_TIMESTAMP, in UTC with whole seconds.
fn openlp_now() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// OpenLP's `SongStrings().AuthorUnknown` (an English OpenLP writes this name).
const AUTHOR_UNKNOWN: &str = "Author Unknown";

/// Author names as one set of their ", "-separated parts, without "Author Unknown".
fn service_author_set<'a>(names: impl IntoIterator<Item = &'a str>) -> std::collections::BTreeSet<String> {
    names
        .into_iter()
        .flat_map(|n| n.split(", "))
        .map(str::trim)
        .filter(|n| !n.is_empty() && *n != AUTHOR_UNKNOWN)
        .map(String::from)
        .collect()
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        params![table, column],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        params![name],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

/// OpenLP 3 stores paths as JSON (`{"parts": ["songs", "audio", "449", "x.mp3"], ...}`), relative
/// to its Data folder unless the first part is a root; OpenLP 2 stored a plain path string.
pub fn resolve_openlp_path(raw: &str, data_dir: Option<&Path>) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let path = match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(v) if v.get("parts").is_some() => {
            let parts: Vec<String> = v["parts"]
                .as_array()?
                .iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect();
            let mut p = PathBuf::new();
            for part in &parts {
                p.push(part);
            }
            p
        }
        _ => PathBuf::from(raw),
    };
    let windows_abs = raw.len() > 2 && raw.as_bytes()[1] == b':'
        || path.to_string_lossy().chars().nth(1) == Some(':');
    if path.is_absolute() || windows_abs {
        Some(path)
    } else {
        data_dir.map(|d| d.join(path))
    }
}

#[cfg(test)]
mod audio_path_tests {
    use super::*;

    #[test]
    fn resolves_openlp_paths() {
        let d = Path::new("/data");
        let rel = r#"{"parts": ["songs", "audio", "449", "\u0426.mp3"], "json_meta": {"class": "Path", "version": 1}}"#;
        assert_eq!(resolve_openlp_path(rel, Some(d)), Some(PathBuf::from("/data/songs/audio/449/Ц.mp3")));
        let abs = r#"{"parts": ["/", "music", "a.mp3"], "json_meta": {"class": "Path", "version": 1}}"#;
        assert_eq!(resolve_openlp_path(abs, Some(d)), Some(PathBuf::from("/music/a.mp3")));
        assert_eq!(resolve_openlp_path("songs/audio/1/b.mp3", Some(d)), Some(PathBuf::from("/data/songs/audio/1/b.mp3")));
        let win = r#"{"parts": ["C:\\", "Users", "x.mp3"], "json_meta": {"class": "Path", "version": 1}}"#;
        assert!(resolve_openlp_path(win, Some(d)).unwrap().to_string_lossy().starts_with("C:"));
    }
}

#[cfg(test)]
pub(crate) mod store_tests {
    use super::*;
    use crate::songimport::{ImportedAuthor, ImportedSong, ImportedVerse};

    /// OpenLP 3 (schema version 8) songs.sqlite.
    pub(crate) const SCHEMA_V8: &str = "CREATE TABLE authors (id INTEGER NOT NULL, first_name VARCHAR(128), last_name VARCHAR(128), display_name VARCHAR(255) NOT NULL, PRIMARY KEY (id));
CREATE TABLE song_books (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, publisher VARCHAR(128), PRIMARY KEY (id));
CREATE TABLE songs (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255), lyrics TEXT NOT NULL, verse_order VARCHAR(128), copyright VARCHAR(255), comments TEXT, ccli_number VARCHAR(64), theme_name VARCHAR(128), search_title VARCHAR(255) NOT NULL, search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN, PRIMARY KEY (id));
CREATE TABLE topics (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, PRIMARY KEY (id));
CREATE TABLE media_files (id INTEGER NOT NULL, song_id INTEGER, file_path VARCHAR NOT NULL, type VARCHAR(64) NOT NULL, weight INTEGER, file_hash VARCHAR(128), PRIMARY KEY (id));
CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, author_type VARCHAR(255) DEFAULT \"\" NOT NULL, PRIMARY KEY (author_id, song_id, author_type));
CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL, entry VARCHAR(255) NOT NULL, PRIMARY KEY (songbook_id, song_id, entry));
CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, PRIMARY KEY (song_id, topic_id));
CREATE TABLE metadata (key VARCHAR(64) NOT NULL, value TEXT, PRIMARY KEY (key));
INSERT INTO metadata VALUES ('version', '8');";

    /// An OpenLP 2.2-era songs.sqlite (schema version 3, before upgrade_6): no songs_songbooks,
    /// songbook in songs.song_book_id/song_number, authors_songs without author_type, and
    /// media_files with file_name.
    const SCHEMA_V3: &str = "CREATE TABLE authors (id INTEGER NOT NULL, first_name VARCHAR(128), last_name VARCHAR(128), display_name VARCHAR(255) NOT NULL, PRIMARY KEY (id));
CREATE TABLE song_books (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, publisher VARCHAR(128), PRIMARY KEY (id));
CREATE TABLE songs (id INTEGER NOT NULL, song_book_id INTEGER, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255), lyrics TEXT NOT NULL, verse_order VARCHAR(128), copyright VARCHAR(255), comments TEXT, ccli_number VARCHAR(64), song_number VARCHAR(64), theme_name VARCHAR(128), search_title VARCHAR(255) NOT NULL, search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN DEFAULT 0, PRIMARY KEY (id), FOREIGN KEY(song_book_id) REFERENCES song_books (id));
CREATE TABLE topics (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, PRIMARY KEY (id));
CREATE TABLE media_files (id INTEGER NOT NULL, file_name VARCHAR(255) NOT NULL, type VARCHAR(64) NOT NULL, song_id INTEGER, weight INTEGER DEFAULT 0, PRIMARY KEY (id));
CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, PRIMARY KEY (author_id, song_id));
CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, PRIMARY KEY (song_id, topic_id));
CREATE TABLE metadata (key VARCHAR(64) NOT NULL, value TEXT, PRIMARY KEY (key));
INSERT INTO metadata VALUES ('version', '3');
INSERT INTO authors VALUES (1, 'Гина', 'Чипилска', 'Гина Чипилска');
INSERT INTO song_books VALUES (1, 'Песнарка', '');
INSERT INTO topics VALUES (1, 'Хваление');
INSERT INTO songs VALUES (1, 1, 'Стара песен', '', '<?xml version=''1.0'' encoding=''UTF-8''?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Ред]]></verse></lyrics></song>', '', '', '', '', '12', NULL, 'стара песен@', 'ред', '2015-03-01 10:00:00', '2015-03-01 10:00:00', 0);
INSERT INTO songs VALUES (2, NULL, 'Друга песен', '', '<?xml version=''1.0'' encoding=''UTF-8''?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Друг ред]]></verse></lyrics></song>', '', '', '', '', NULL, NULL, 'друга песен@', 'друг ред', '2015-03-01 10:00:00', '2015-03-01 10:00:00', 0);
INSERT INTO authors_songs VALUES (1, 1);
INSERT INTO authors_songs VALUES (1, 2);
INSERT INTO songs_topics VALUES (1, 1);
INSERT INTO media_files VALUES (1, 'songs/audio/1/a.mp3', 'audio', 1, 0);";

    fn store(schema: &str) -> (tempfile::TempDir, SongStore) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("songs").join("songs.sqlite");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        Connection::open(&p).unwrap().execute_batch(schema).unwrap();
        let s = SongStore::open(&p).unwrap();
        (dir, s)
    }

    pub(crate) fn song(title: &str, authors: &[(&str, &str)]) -> ImportedSong {
        ImportedSong {
            title: title.into(),
            authors: authors.iter().map(|(n, t)| ImportedAuthor { name: (*n).into(), author_type: (*t).into() }).collect(),
            verses: vec![ImportedVerse { verse_type: "v".into(), label: "1".into(), text: format!("{title} ред"), lang: None }],
            ..Default::default()
        }
    }

    #[test]
    fn service_songs_match_their_library_copy() {
        let (_d, s) = store(SCHEMA_V8);
        let ids: Vec<i64> = s
            .import_songs(&[
                song("Запетая", &[("Wesley, Charles", "")]),
                // OpenLP's xml_to_song stores words + music of one author as one words+music link;
                // OpenLP's own service file lists the name once per link.
                song("Две роли", &[("Георги Димов", "words+music")]),
                song("Два реда", &[("Иван Петров", "words"), ("Иван Петров", "music"), ("Анна Колева", "")]),
                song("Без автор", &[]),
            ])
            .unwrap()
            .into_iter()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(s.find_for_service("запетая@", "Wesley, Charles").unwrap(), vec![ids[0]]);
        assert_eq!(s.find_for_service("две роли@", "Георги Димов, Георги Димов").unwrap(), vec![ids[1]]);
        assert_eq!(s.find_for_service("две роли@", "Георги Димов").unwrap(), vec![ids[1]]);
        assert_eq!(s.find_for_service("два реда@", "Иван Петров, Иван Петров, Анна Колева").unwrap(), vec![ids[2]]);
        assert_eq!(s.find_for_service("два реда@", "Анна Колева, Иван Петров").unwrap(), vec![ids[2]]);
        // A song without authors is linked to "Author Unknown"; services list "" or that name.
        assert_eq!(s.find_for_service("без автор@", "").unwrap(), vec![ids[3]]);
        assert_eq!(s.find_for_service("без автор@", "Author Unknown").unwrap(), vec![ids[3]]);
        // Different authors are a different song, as in OpenLP.
        assert_eq!(s.find_for_service("два реда@", "Иван Петров").unwrap(), Vec::<i64>::new());
        assert_eq!(s.find_for_service("запетая@", "Charles Wesley").unwrap(), Vec::<i64>::new());
        // Same title and lyrics: the copy added from a service earlier.
        let (_, sl) = song_lyrics_and_search(&song("Две роли", &[]));
        assert_eq!(s.find_identical("две роли@", &sl).unwrap(), Some(ids[1]));
        assert_eq!(s.find_identical("две роли@", "друго").unwrap(), None);
    }

    #[test]
    fn saved_songs_get_openlp_timestamps_and_author_unknown() {
        let (_d, s) = store(SCHEMA_V8);
        let ed = EditableSong {
            id: None,
            title: "Песен от Planning Center".into(),
            alternate_title: None,
            authors: vec!["Author Unknown".into()],
            verse_order: String::new(),
            copyright: None,
            ccli_number: None,
            theme_name: None,
            comments: None,
            verses: vec![EditableVerse { verse_type: "v".into(), label: "1".into(), raw_text: "Ред".into(), lang: None }],
            arrangements: vec![],
            author_types: vec![],
            songbooks: None,
            topics: None,
        };
        let id = s.save_song(&ed).unwrap();
        let c = Connection::open(&s.db_path).unwrap();
        let (created, modified): (String, String) =
            c.query_row("SELECT create_date, last_modified FROM songs WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        let utc = chrono::NaiveDateTime::parse_from_str(&created, "%Y-%m-%d %H:%M:%S").expect("whole seconds");
        assert!((chrono::Utc::now().naive_utc() - utc).num_seconds().abs() < 5, "UTC: {created}");
        assert_eq!(created, modified);
        let (first, last): (String, String) =
            c.query_row("SELECT first_name, last_name FROM authors WHERE display_name='Author Unknown'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((first.as_str(), last.as_str()), ("", ""), "as clean_song creates it");
        // An existing "Author Unknown" row is reused.
        s.save_song(&EditableSong { title: "Втора".into(), ..ed }).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM authors WHERE display_name='Author Unknown'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn deletes_songs_from_an_openlp_2_2_database() {
        let (_d, s) = store(SCHEMA_V3);
        s.delete_song(1).unwrap();
        let c = Connection::open(&s.db_path).unwrap();
        let count = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count("SELECT COUNT(*) FROM songs"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM authors_songs"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM songs_topics"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM media_files"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM songs WHERE id=2"), 1);
    }
}
