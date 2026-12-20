//! OpenLP's Song Maintenance (authors, topics, song books) and Find Duplicate Songs, working
//! directly on OpenLP's songs.sqlite.
//!
//! Mirrors `openlp/plugins/songs/forms/songmaintenanceform.py`:
//! - an entry is "the same" as another when authors match on first name + last name + display
//!   name, topics on name, and books on name + publisher;
//! - an edit that makes an entry identical to another one can be merged: the songs are pointed
//!   at the existing entry and the edited one is removed;
//! - only entries that no song uses can be deleted.
//!
//! Every change runs in one SQLite transaction.

use anyhow::{Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::compare;
use super::{SongStore, table_exists};
use crate::xml::{parse_openlp_xml, strip_chords};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Authors,
    Topics,
    Books,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "authors" => Some(Self::Authors),
            "topics" => Some(Self::Topics),
            "books" => Some(Self::Books),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MaintAuthor {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub display_name: String,
    /// Number of songs that use this author (any role).
    pub songs: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaintTopic {
    pub id: i64,
    pub name: String,
    pub songs: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaintBook {
    pub id: i64,
    pub name: String,
    pub publisher: String,
    pub songs: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MaintenanceLists {
    pub authors: Vec<MaintAuthor>,
    pub topics: Vec<MaintTopic>,
    pub books: Vec<MaintBook>,
}

/// What the operator typed into the add/edit form. Authors use first/last/display name, topics
/// use `name`, books use `name` + `publisher`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct EntryInput {
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub last_name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub publisher: String,
}

/// Result of an add/edit/delete.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EditOutcome {
    /// Saved; `id` is the entry that now holds the value.
    Saved { id: i64 },
    /// An identical entry already exists (adding: refused; editing: may be merged with `merge`).
    Exists { existing_id: i64, existing_name: String },
    /// Merged into `id`; `songs` song links were moved.
    Merged { id: i64, songs: usize },
    /// Delete refused because songs still use the entry.
    InUse { songs: Vec<String> },
    Deleted,
}

/// One song as shown in the duplicate review (OpenLP's SongReviewWidget fields).
#[derive(Debug, Clone, Serialize)]
pub struct ReviewSong {
    pub id: i64,
    pub title: String,
    pub alternate_title: String,
    pub last_modified: String,
    pub theme_name: String,
    pub ccli_number: String,
    pub copyright: String,
    pub comments: String,
    pub authors: Vec<String>,
    pub verse_order: String,
    pub songbooks: Vec<String>,
    pub topics: Vec<String>,
    pub audio_files: i64,
    /// (verse tag like "V1", plain text)
    pub verses: Vec<(String, String)>,
}

/// A song in a duplicate group.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DuplicateSong {
    pub id: i64,
    pub title: String,
}

/// Progress of a running duplicate search, shared with the HTTP handlers.
#[derive(Default)]
pub struct DuplicateProgress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

fn natural_key(s: &str) -> (String, String) {
    (s.to_lowercase(), s.to_string())
}

fn nz(s: Option<String>) -> String {
    s.unwrap_or_default()
}

impl SongStore {
    fn open_rw(&self) -> Result<Connection> {
        if !self.db_path.exists() {
            bail!("songs.sqlite not found");
        }
        self.open_disk(false)
    }

    /// Authors, topics and song books with how many songs use each, sorted by name like OpenLP.
    pub fn maintenance_lists(&self) -> Result<MaintenanceLists> {
        if !self.db_path.exists() {
            return Ok(MaintenanceLists::default());
        }
        let disk = self.open_disk(true)?;
        let mut out = MaintenanceLists::default();
        {
            let mut st = disk.prepare(
                "SELECT a.id, a.first_name, a.last_name, a.display_name,
                        (SELECT COUNT(DISTINCT x.song_id) FROM authors_songs x WHERE x.author_id = a.id)
                 FROM authors a",
            )?;
            out.authors = st
                .query_map([], |r| {
                    Ok(MaintAuthor {
                        id: r.get(0)?,
                        first_name: nz(r.get(1)?),
                        last_name: nz(r.get(2)?),
                        display_name: nz(r.get(3)?),
                        songs: r.get(4)?,
                    })
                })?
                .filter_map(|r| r.ok())
                .collect();
        }
        if table_exists(&disk, "topics") {
            let link = if table_exists(&disk, "songs_topics") {
                "(SELECT COUNT(DISTINCT x.song_id) FROM songs_topics x WHERE x.topic_id = t.id)"
            } else {
                "0"
            };
            let mut st = disk.prepare(&format!("SELECT t.id, t.name, {link} FROM topics t"))?;
            out.topics = st
                .query_map([], |r| Ok(MaintTopic { id: r.get(0)?, name: nz(r.get(1)?), songs: r.get(2)? }))?
                .filter_map(|r| r.ok())
                .collect();
        }
        if table_exists(&disk, "song_books") {
            let link = if table_exists(&disk, "songs_songbooks") {
                "(SELECT COUNT(DISTINCT x.song_id) FROM songs_songbooks x WHERE x.songbook_id = b.id)"
            } else {
                "(SELECT COUNT(*) FROM songs s WHERE s.song_book_id = b.id)"
            };
            let mut st = disk.prepare(&format!("SELECT b.id, b.name, b.publisher, {link} FROM song_books b"))?;
            out.books = st
                .query_map([], |r| {
                    Ok(MaintBook { id: r.get(0)?, name: nz(r.get(1)?), publisher: nz(r.get(2)?), songs: r.get(3)? })
                })?
                .filter_map(|r| r.ok())
                .collect();
        }
        out.authors.sort_by_key(|a| natural_key(&author_label(&a.first_name, &a.last_name, &a.display_name)));
        out.topics.sort_by_key(|t| natural_key(&t.name));
        out.books.sort_by_key(|b| natural_key(&b.name));
        Ok(out)
    }

    /// Titles of the songs that use an entry (shown when a delete is refused).
    pub fn maintenance_songs_using(&self, kind: Kind, id: i64) -> Result<Vec<String>> {
        let disk = self.open_disk(true)?;
        songs_using(&disk, kind, id)
    }

    /// Add an author/topic/book. Refused (`Exists`) when an identical one is already there.
    pub fn maintenance_add(&self, kind: Kind, input: &EntryInput) -> Result<EditOutcome> {
        let input = validate(kind, input)?;
        let mut disk = self.open_rw()?;
        let tx = disk.transaction()?;
        if let Some((existing_id, existing_name)) = find_identical(&tx, kind, &input, None)? {
            return Ok(EditOutcome::Exists { existing_id, existing_name });
        }
        match kind {
            Kind::Authors => tx.execute(
                "INSERT INTO authors (first_name, last_name, display_name) VALUES (?1, ?2, ?3)",
                params![input.first_name, input.last_name, input.display_name],
            )?,
            Kind::Topics => tx.execute("INSERT INTO topics (name) VALUES (?1)", params![input.name])?,
            Kind::Books => tx.execute(
                "INSERT INTO song_books (name, publisher) VALUES (?1, ?2)",
                params![input.name, input.publisher],
            )?,
        };
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(EditOutcome::Saved { id })
    }

    /// Edit an entry. If the new value makes it identical to another entry, nothing changes and
    /// `Exists` is returned, unless `merge` is set: then every song using the edited entry is
    /// pointed at the existing one and the edited entry is removed (OpenLP's merge_*).
    pub fn maintenance_update(&self, kind: Kind, id: i64, input: &EntryInput, merge: bool) -> Result<EditOutcome> {
        let input = validate(kind, input)?;
        let mut disk = self.open_rw()?;
        let tx = disk.transaction()?;
        if !entry_exists(&tx, kind, id)? {
            bail!("entry {id} not found");
        }
        let outcome = match find_identical(&tx, kind, &input, Some(id))? {
            None => {
                match kind {
                    Kind::Authors => tx.execute(
                        "UPDATE authors SET first_name = ?1, last_name = ?2, display_name = ?3 WHERE id = ?4",
                        params![input.first_name, input.last_name, input.display_name, id],
                    )?,
                    Kind::Topics => tx.execute("UPDATE topics SET name = ?1 WHERE id = ?2", params![input.name, id])?,
                    Kind::Books => tx.execute(
                        "UPDATE song_books SET name = ?1, publisher = ?2 WHERE id = ?3",
                        params![input.name, input.publisher, id],
                    )?,
                };
                EditOutcome::Saved { id }
            }
            Some((existing_id, existing_name)) if !merge => EditOutcome::Exists { existing_id, existing_name },
            Some((existing_id, _)) => {
                let songs = match kind {
                    Kind::Authors => merge_authors(&tx, id, existing_id)?,
                    Kind::Topics => merge_topics(&tx, id, existing_id)?,
                    Kind::Books => merge_books(&tx, id, existing_id)?,
                };
                EditOutcome::Merged { id: existing_id, songs }
            }
        };
        tx.commit()?;
        if !matches!(outcome, EditOutcome::Exists { .. }) {
            self.rebuild_index()?;
        }
        Ok(outcome)
    }

    /// Delete an entry that no song uses (OpenLP refuses otherwise and lists the songs).
    pub fn maintenance_delete(&self, kind: Kind, id: i64) -> Result<EditOutcome> {
        let mut disk = self.open_rw()?;
        let tx = disk.transaction()?;
        if !entry_exists(&tx, kind, id)? {
            bail!("entry {id} not found");
        }
        let songs = songs_using(&tx, kind, id)?;
        if !songs.is_empty() {
            return Ok(EditOutcome::InUse { songs });
        }
        let table = match kind {
            Kind::Authors => "authors",
            Kind::Topics => "topics",
            Kind::Books => "song_books",
        };
        tx.execute(&format!("DELETE FROM {table} WHERE id = ?1"), params![id])?;
        tx.commit()?;
        Ok(EditOutcome::Deleted)
    }

    /// One song with everything OpenLP's duplicate review shows.
    pub fn review_song(&self, id: i64) -> Result<Option<ReviewSong>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let disk = self.open_disk(true)?;
        let row = disk
            .query_row(
                "SELECT title, alternate_title, COALESCE(last_modified, ''), theme_name, ccli_number, copyright,
                        comments, verse_order, lyrics FROM songs WHERE id = ?1",
                params![id],
                |r| {
                    Ok((
                        nz(r.get(0)?),
                        nz(r.get(1)?),
                        r.get::<_, String>(2)?,
                        nz(r.get(3)?),
                        nz(r.get(4)?),
                        nz(r.get(5)?),
                        nz(r.get(6)?),
                        nz(r.get(7)?),
                        nz(r.get(8)?),
                    ))
                },
            )
            .optional()?;
        let Some((title, alternate_title, last_modified, theme_name, ccli_number, copyright, comments, verse_order, lyrics)) = row
        else {
            return Ok(None);
        };
        let list = |sql: &str| -> Vec<String> {
            disk.prepare(sql)
                .and_then(|mut st| st.query_map(params![id], |r| r.get::<_, String>(0)).map(|rows| rows.filter_map(|r| r.ok()).collect()))
                .unwrap_or_default()
        };
        let authors = list(
            "SELECT a.display_name FROM authors_songs x JOIN authors a ON a.id = x.author_id WHERE x.song_id = ?1
             GROUP BY a.id ORDER BY MIN(x.rowid)",
        );
        let songbooks = list(
            "SELECT CASE WHEN x.entry = '' THEN b.name ELSE b.name || ' #' || x.entry END
             FROM songs_songbooks x JOIN song_books b ON b.id = x.songbook_id WHERE x.song_id = ?1",
        );
        let topics = list("SELECT t.name FROM songs_topics x JOIN topics t ON t.id = x.topic_id WHERE x.song_id = ?1");
        let audio_files = if table_exists(&disk, "media_files") {
            disk.query_row("SELECT COUNT(*) FROM media_files WHERE song_id = ?1", params![id], |r| r.get(0))?
        } else {
            0
        };
        let verses = parse_openlp_xml(&lyrics)
            .into_iter()
            .map(|v| (format!("{}{}", v.verse_type.to_uppercase(), v.label), strip_chords(&v.raw_text)))
            .collect();
        Ok(Some(ReviewSong {
            id,
            title,
            alternate_title,
            // OpenLP shows "%Y-%m-%d %H:%M:%S"; the column also carries microseconds.
            last_modified: last_modified.chars().take(19).collect(),
            theme_name,
            ccli_number,
            copyright,
            comments,
            authors,
            verse_order,
            songbooks,
            topics,
            audio_files,
            verses,
        }))
    }

    /// OpenLP's duplicate search: compare the `search_lyrics` of every pair of songs and group
    /// the matches. Returns groups of songs, each in the order OpenLP would add them.
    /// Runs on the calling thread plus helper threads; meant for `spawn_blocking`.
    pub fn find_duplicates(&self, progress: &DuplicateProgress) -> Result<Vec<Vec<DuplicateSong>>> {
        // Like OpenLP (cpu_count - 1): leave a core for the console and the projector.
        let workers = std::thread::available_parallelism().map(|n| n.get().saturating_sub(1)).unwrap_or(1).clamp(1, 4);
        self.find_duplicates_with(progress, workers)
    }

    fn find_duplicates_with(&self, progress: &DuplicateProgress, workers: usize) -> Result<Vec<Vec<DuplicateSong>>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let (songs, lyrics): (Vec<DuplicateSong>, Vec<String>) = {
            let disk = self.open_disk(true)?;
            // OpenLP: get_all_objects(Song) (all rows, id order). Temporary songs (from opened
            // service files) are not part of the library, so they are left out.
            let mut st = disk.prepare(
                "SELECT id, title, COALESCE(search_lyrics, '') FROM songs WHERE COALESCE(\"temporary\", 0) = 0 ORDER BY id",
            )?;
            let rows: Vec<(DuplicateSong, String)> = st
                .query_map([], |r| Ok((DuplicateSong { id: r.get(0)?, title: nz(r.get(1)?) }, r.get(2)?)))?
                .filter_map(|r| r.ok())
                .collect();
            rows.into_iter().unzip()
        };
        let n = songs.len();
        let total = n * n.saturating_sub(1) / 2;
        progress.total.store(total, Ordering::Relaxed);
        progress.done.store(0, Ordering::Relaxed);
        if n < 2 {
            return Ok(Vec::new());
        }
        let prepared = compare::prepare_all(&lyrics);
        drop(lyrics);

        // Rows of the pair triangle are handed out one outer song at a time; each worker keeps
        // its own scratch buffers. Results are merged in pair order afterwards, so grouping is
        // the same as a sequential run of OpenLP's generator.
        let next_row = AtomicUsize::new(0);
        let mut hits: Vec<(usize, usize)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut scratch = compare::Scratch::default();
                        let mut found = Vec::new();
                        loop {
                            let i = next_row.fetch_add(1, Ordering::Relaxed);
                            if i + 1 >= n || progress.cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            for j in i + 1..n {
                                if compare::probably_equal(&prepared[i], &prepared[j], &mut scratch) {
                                    found.push((i, j));
                                }
                            }
                            progress.done.fetch_add(n - i - 1, Ordering::Relaxed);
                        }
                        found
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        if progress.cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        hits.sort_unstable();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, j) in hits {
            compare::add_to_groups(&mut groups, i, j);
        }
        Ok(groups.into_iter().map(|g| g.into_iter().map(|i| songs[i].clone()).collect()).collect())
    }
}

fn author_label(first: &str, last: &str, display: &str) -> String {
    if display.is_empty() { format!("{first} {last}").trim().to_string() } else { display.to_string() }
}

/// Trim the input and apply the forms' rules: an author needs a display name (built from the
/// first and last name when left empty, as OpenLP offers); topics and books need a name.
fn validate(kind: Kind, input: &EntryInput) -> Result<EntryInput> {
    let mut v = EntryInput {
        first_name: input.first_name.trim().to_string(),
        last_name: input.last_name.trim().to_string(),
        display_name: input.display_name.trim().to_string(),
        name: input.name.trim().to_string(),
        publisher: input.publisher.trim().to_string(),
    };
    match kind {
        Kind::Authors => {
            if v.display_name.is_empty() {
                v.display_name = format!("{} {}", v.first_name, v.last_name).trim().to_string();
            }
            if v.display_name.is_empty() {
                bail!("name_required");
            }
        }
        Kind::Topics | Kind::Books => {
            if v.name.is_empty() {
                bail!("name_required");
            }
        }
    }
    Ok(v)
}

fn entry_exists(conn: &Connection, kind: Kind, id: i64) -> Result<bool> {
    let table = match kind {
        Kind::Authors => "authors",
        Kind::Topics => "topics",
        Kind::Books => "song_books",
    };
    Ok(conn
        .query_row(&format!("SELECT 1 FROM {table} WHERE id = ?1"), params![id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Another entry identical to `input` (OpenLP's check_*_exists), with its display name.
fn find_identical(conn: &Connection, kind: Kind, input: &EntryInput, except: Option<i64>) -> Result<Option<(i64, String)>> {
    let except = except.unwrap_or(-1);
    let found = match kind {
        Kind::Authors => conn
            .query_row(
                "SELECT id, display_name FROM authors
                 WHERE COALESCE(first_name, '') = ?1 AND COALESCE(last_name, '') = ?2 AND display_name = ?3 AND id != ?4
                 ORDER BY id LIMIT 1",
                params![input.first_name, input.last_name, input.display_name, except],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
        Kind::Topics => conn
            .query_row(
                "SELECT id, name FROM topics WHERE name = ?1 AND id != ?2 ORDER BY id LIMIT 1",
                params![input.name, except],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
        Kind::Books => conn
            .query_row(
                "SELECT id, name FROM song_books WHERE name = ?1 AND COALESCE(publisher, '') = ?2 AND id != ?3
                 ORDER BY id LIMIT 1",
                params![input.name, input.publisher, except],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
    };
    Ok(found)
}

fn songs_using(conn: &Connection, kind: Kind, id: i64) -> Result<Vec<String>> {
    let sql = match kind {
        Kind::Authors => "SELECT DISTINCT s.title FROM authors_songs x JOIN songs s ON s.id = x.song_id WHERE x.author_id = ?1",
        Kind::Topics => {
            if !table_exists(conn, "songs_topics") {
                return Ok(Vec::new());
            }
            "SELECT DISTINCT s.title FROM songs_topics x JOIN songs s ON s.id = x.song_id WHERE x.topic_id = ?1"
        }
        Kind::Books => {
            if table_exists(conn, "songs_songbooks") {
                "SELECT DISTINCT s.title FROM songs_songbooks x JOIN songs s ON s.id = x.song_id WHERE x.songbook_id = ?1"
            } else {
                "SELECT title FROM songs WHERE song_book_id = ?1"
            }
        }
    };
    let mut st = conn.prepare(sql)?;
    let mut titles: Vec<String> = st.query_map(params![id], |r| r.get(0))?.filter_map(|r| r.ok()).collect();
    titles.sort_by_key(|t| natural_key(t));
    Ok(titles)
}

/// Move every song link of author `old` to `existing`, keeping each link's author type, then
/// delete `old`. Returns the number of songs touched.
fn merge_authors(tx: &Transaction, old: i64, existing: i64) -> Result<usize> {
    let links: Vec<(i64, String)> = {
        let mut st = tx.prepare("SELECT song_id, author_type FROM authors_songs WHERE author_id = ?1")?;
        st.query_map(params![old], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (song_id, author_type) in &links {
        tx.execute(
            "INSERT OR IGNORE INTO authors_songs (author_id, song_id, author_type) VALUES (?1, ?2, ?3)",
            params![existing, song_id, author_type],
        )?;
    }
    tx.execute("DELETE FROM authors_songs WHERE author_id = ?1", params![old])?;
    tx.execute("DELETE FROM authors WHERE id = ?1", params![old])?;
    Ok(count_distinct(links.iter().map(|l| l.0)))
}

fn merge_topics(tx: &Transaction, old: i64, existing: i64) -> Result<usize> {
    if !table_exists(tx, "songs_topics") {
        tx.execute("DELETE FROM topics WHERE id = ?1", params![old])?;
        return Ok(0);
    }
    let songs: Vec<i64> = {
        let mut st = tx.prepare("SELECT song_id FROM songs_topics WHERE topic_id = ?1")?;
        st.query_map(params![old], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    for song_id in &songs {
        tx.execute("INSERT OR IGNORE INTO songs_topics (song_id, topic_id) VALUES (?1, ?2)", params![song_id, existing])?;
    }
    tx.execute("DELETE FROM songs_topics WHERE topic_id = ?1", params![old])?;
    tx.execute("DELETE FROM topics WHERE id = ?1", params![old])?;
    Ok(count_distinct(songs.into_iter()))
}

/// OpenLP's merge_song_books: for each song in the old book, keep its number. If the song is
/// already in the existing book, that link stays (and takes the old number if it had none);
/// otherwise a new link with the old number is created. Then the old link and book go.
fn merge_books(tx: &Transaction, old: i64, existing: i64) -> Result<usize> {
    if !table_exists(tx, "songs_songbooks") {
        // OpenLP 2.2-and-older schema: one book per song on the songs row.
        let n = tx.execute("UPDATE songs SET song_book_id = ?1 WHERE song_book_id = ?2", params![existing, old])?;
        tx.execute("DELETE FROM song_books WHERE id = ?1", params![old])?;
        return Ok(n);
    }
    let links: Vec<(i64, String)> = {
        let mut st = tx.prepare("SELECT song_id, entry FROM songs_songbooks WHERE songbook_id = ?1 ORDER BY rowid")?;
        st.query_map(params![old], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (song_id, entry) in &links {
        let current: Option<String> = tx
            .query_row(
                "SELECT entry FROM songs_songbooks WHERE songbook_id = ?1 AND song_id = ?2 ORDER BY rowid LIMIT 1",
                params![existing, song_id],
                |r| r.get::<_, Option<String>>(0).map(|e| e.unwrap_or_default()),
            )
            .optional()?;
        match current {
            Some(cur) => {
                if cur.is_empty() && !entry.is_empty() {
                    tx.execute(
                        "UPDATE OR IGNORE songs_songbooks SET entry = ?1 WHERE songbook_id = ?2 AND song_id = ?3 AND entry = ''",
                        params![entry, existing, song_id],
                    )?;
                }
            }
            None => {
                tx.execute(
                    "INSERT OR IGNORE INTO songs_songbooks (songbook_id, song_id, entry) VALUES (?1, ?2, ?3)",
                    params![existing, song_id, entry],
                )?;
            }
        }
        tx.execute(
            "DELETE FROM songs_songbooks WHERE songbook_id = ?1 AND song_id = ?2 AND entry = ?3",
            params![old, song_id, entry],
        )?;
    }
    let left: i64 = tx.query_row("SELECT COUNT(*) FROM songs_songbooks WHERE songbook_id = ?1", params![old], |r| r.get(0))?;
    if left > 0 {
        return Err(anyhow!("could not move every song out of book {old}"));
    }
    tx.execute("DELETE FROM song_books WHERE id = ?1", params![old])?;
    Ok(count_distinct(links.iter().map(|l| l.0)))
}

fn count_distinct(ids: impl Iterator<Item = i64>) -> usize {
    let mut v: Vec<i64> = ids.collect();
    v.sort_unstable();
    v.dedup();
    v.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SCHEMA: &str = "
        CREATE TABLE authors (id INTEGER NOT NULL, first_name VARCHAR(128), last_name VARCHAR(128),
            display_name VARCHAR(255) NOT NULL, PRIMARY KEY (id));
        CREATE TABLE song_books (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, publisher VARCHAR(128), PRIMARY KEY (id));
        CREATE TABLE songs (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255),
            lyrics TEXT NOT NULL, verse_order VARCHAR(128), copyright VARCHAR(255), comments TEXT,
            ccli_number VARCHAR(64), theme_name VARCHAR(128), search_title VARCHAR(255) NOT NULL,
            search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN, PRIMARY KEY (id));
        CREATE TABLE topics (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, PRIMARY KEY (id));
        CREATE TABLE media_files (id INTEGER NOT NULL, song_id INTEGER, file_path VARCHAR NOT NULL,
            type VARCHAR(64) NOT NULL, weight INTEGER, file_hash VARCHAR(128), PRIMARY KEY (id));
        CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL,
            author_type VARCHAR(255) DEFAULT \"\" NOT NULL, PRIMARY KEY (author_id, song_id, author_type));
        CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL,
            entry VARCHAR(255) NOT NULL, PRIMARY KEY (songbook_id, song_id, entry));
        CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, PRIMARY KEY (song_id, topic_id));
    ";

    /// Removes a test's scratch folder when the test ends.
    struct DirGuard(PathBuf);
    impl Drop for DirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture(name: &str) -> (SongStore, PathBuf, DirGuard) {
        let dir = std::env::temp_dir().join(format!("ow-maint-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("songs")).unwrap();
        let db = dir.join("songs").join("songs.sqlite");
        let c = Connection::open(&db).unwrap();
        c.execute_batch(SCHEMA).unwrap();
        let lyr = "<?xml version='1.0' encoding='UTF-8'?><song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Ред едно]]></verse></lyrics></song>";
        for (id, title) in [(1, "Песен А"), (2, "Песен Б"), (3, "Песен В")] {
            c.execute(
                "INSERT INTO songs (id, title, lyrics, search_title, search_lyrics, \"temporary\") VALUES (?1, ?2, ?3, ?2, 'ред едно', 0)",
                params![id, title, lyr],
            )
            .unwrap();
        }
        c.execute_batch(
            "INSERT INTO authors VALUES (1, '', '', 'Author Unknown');
             INSERT INTO authors VALUES (2, 'Гина', 'Чипилска', 'Гина Чипилска');
             INSERT INTO authors VALUES (3, 'Гина', 'Чипилска', 'Гина Ч.');
             INSERT INTO authors_songs VALUES (1, 1, '');
             INSERT INTO authors_songs VALUES (2, 2, 'words');
             INSERT INTO authors_songs VALUES (3, 2, 'words');
             INSERT INTO authors_songs VALUES (3, 3, 'music');
             INSERT INTO topics VALUES (1, 'Хваление');
             INSERT INTO topics VALUES (2, 'хвалeние');
             INSERT INTO songs_topics VALUES (1, 1);
             INSERT INTO songs_topics VALUES (1, 2);
             INSERT INTO songs_topics VALUES (2, 2);
             INSERT INTO song_books VALUES (1, 'Песнарка', '');
             INSERT INTO song_books VALUES (2, 'Песнарка 2', '');
             INSERT INTO song_books VALUES (3, 'Празна', NULL);
             INSERT INTO songs_songbooks VALUES (1, 1, '');
             INSERT INTO songs_songbooks VALUES (2, 1, '12');
             INSERT INTO songs_songbooks VALUES (2, 2, '7');",
        )
        .unwrap();
        drop(c);
        (SongStore::open(&db).unwrap(), db, DirGuard(dir))
    }

    fn q(db: &PathBuf, sql: &str) -> Vec<String> {
        let c = Connection::open(db).unwrap();
        let mut st = c.prepare(sql).unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|r| r.unwrap()).collect()
    }

    #[test]
    fn lists_with_usage_counts() {
        let (store, _, _guard) = fixture("lists");
        let l = store.maintenance_lists().unwrap();
        let names: Vec<_> = l.authors.iter().map(|a| (a.display_name.as_str(), a.songs)).collect();
        assert_eq!(names, vec![("Author Unknown", 1), ("Гина Ч.", 2), ("Гина Чипилска", 1)]);
        assert_eq!(l.books.iter().map(|b| b.songs).collect::<Vec<_>>(), vec![1, 2, 0]);
        assert_eq!(l.books[2].publisher, "");
    }

    #[test]
    fn edit_to_existing_author_merges_and_keeps_roles() {
        let (store, db, _guard) = fixture("merge-author");
        let input = EntryInput { first_name: "Гина".into(), last_name: "Чипилска".into(), display_name: "Гина Чипилска".into(), ..Default::default() };
        // Without merge: nothing changes.
        match store.maintenance_update(Kind::Authors, 3, &input, false).unwrap() {
            EditOutcome::Exists { existing_id, .. } => assert_eq!(existing_id, 2),
            o => panic!("{o:?}"),
        }
        assert_eq!(q(&db, "SELECT display_name FROM authors WHERE id = 3"), vec!["Гина Ч."]);
        match store.maintenance_update(Kind::Authors, 3, &input, true).unwrap() {
            EditOutcome::Merged { id, songs } => assert_eq!((id, songs), (2, 2)),
            o => panic!("{o:?}"),
        }
        assert_eq!(
            q(&db, "SELECT author_id || ':' || song_id || ':' || author_type FROM authors_songs ORDER BY 1"),
            vec!["1:1:", "2:2:words", "2:3:music"]
        );
        assert!(q(&db, "SELECT id FROM authors WHERE id = 3").is_empty());
        // The search index follows.
        assert_eq!(store.search_mode("Чипилска", "author", 10).unwrap().len(), 2);
    }

    #[test]
    fn plain_edit_and_add_refuses_duplicates() {
        let (store, db, _guard) = fixture("edit");
        let input = EntryInput { display_name: "Неизвестен автор".into(), ..Default::default() };
        assert!(matches!(store.maintenance_update(Kind::Authors, 1, &input, false).unwrap(), EditOutcome::Saved { id: 1 }));
        assert_eq!(q(&db, "SELECT display_name FROM authors WHERE id = 1"), vec!["Неизвестен автор"]);
        let dup = EntryInput { name: "Хваление".into(), ..Default::default() };
        assert!(matches!(store.maintenance_add(Kind::Topics, &dup).unwrap(), EditOutcome::Exists { existing_id: 1, .. }));
        let auto = EntryInput { first_name: "Иван".into(), last_name: "Петров".into(), ..Default::default() };
        let EditOutcome::Saved { id } = store.maintenance_add(Kind::Authors, &auto).unwrap() else { panic!() };
        assert_eq!(q(&db, &format!("SELECT display_name FROM authors WHERE id = {id}")), vec!["Иван Петров"]);
        assert!(store.maintenance_add(Kind::Books, &EntryInput::default()).is_err());
    }

    #[test]
    fn merge_topics_without_duplicate_links() {
        let (store, db, _guard) = fixture("topics");
        let input = EntryInput { name: "Хваление".into(), ..Default::default() };
        let EditOutcome::Merged { id, songs } = store.maintenance_update(Kind::Topics, 2, &input, true).unwrap() else { panic!() };
        assert_eq!((id, songs), (1, 2));
        assert_eq!(q(&db, "SELECT song_id || ':' || topic_id FROM songs_topics ORDER BY 1"), vec!["1:1", "2:1"]);
        assert_eq!(q(&db, "SELECT name FROM topics"), vec!["Хваление"]);
    }

    #[test]
    fn merge_books_moves_numbers_like_openlp() {
        let (store, db, _guard) = fixture("books");
        // Rename "Песнарка 2" to "Песнарка": song 1 is in both (no number in the kept book, so it
        // takes #12); song 2 only in the old one (moves with #7).
        let input = EntryInput { name: "Песнарка".into(), ..Default::default() };
        let EditOutcome::Merged { id, songs } = store.maintenance_update(Kind::Books, 2, &input, true).unwrap() else { panic!() };
        assert_eq!((id, songs), (1, 2));
        assert_eq!(
            q(&db, "SELECT songbook_id || ':' || song_id || ':' || entry FROM songs_songbooks ORDER BY 1"),
            vec!["1:1:12", "1:2:7"]
        );
        assert_eq!(q(&db, "SELECT name FROM song_books ORDER BY id"), vec!["Песнарка", "Празна"]);
    }

    #[test]
    fn delete_only_unused() {
        let (store, db, _guard) = fixture("delete");
        match store.maintenance_delete(Kind::Books, 1).unwrap() {
            EditOutcome::InUse { songs } => assert_eq!(songs, vec!["Песен А"]),
            o => panic!("{o:?}"),
        }
        assert!(matches!(store.maintenance_delete(Kind::Books, 3).unwrap(), EditOutcome::Deleted));
        assert_eq!(q(&db, "SELECT COUNT(*) || '' FROM song_books"), vec!["2"]);
        assert!(store.maintenance_delete(Kind::Books, 3).is_err());
    }

    /// Timing on a real library, one thread: OW_SONGS_DB=/path/songs.sqlite cargo test --release -- --ignored bench
    #[test]
    #[ignore]
    fn bench_find_duplicates_single_thread() {
        let Ok(db) = std::env::var("OW_SONGS_DB") else { return };
        let store = SongStore::open(std::path::Path::new(&db)).unwrap();
        let t = std::time::Instant::now();
        let groups = store.find_duplicates_with(&DuplicateProgress::default(), 1).unwrap();
        eprintln!("{} groups in {:.2?} (1 thread)", groups.len(), t.elapsed());
    }

    #[test]
    fn duplicates_and_review() {
        let (store, _, _guard) = fixture("dups");
        let p = DuplicateProgress::default();
        // All three songs have the same (short) lyrics: one group, in OpenLP's order.
        let ids: Vec<Vec<i64>> = store.find_duplicates(&p).unwrap().iter().map(|g| g.iter().map(|s| s.id).collect()).collect();
        assert_eq!(ids, vec![vec![1, 2, 3]]);
        assert_eq!(p.done.load(Ordering::Relaxed), 3);
        let r = store.review_song(2).unwrap().unwrap();
        assert_eq!(r.authors, vec!["Гина Чипилска", "Гина Ч."]);
        assert_eq!(r.songbooks, vec!["Песнарка 2 #7"]);
        assert_eq!(r.verses, vec![("V1".to_string(), "Ред едно".to_string())]);
    }
}
