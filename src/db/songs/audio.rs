//! A song's linked audio, as OpenLP's song editor keeps it on its "Linked Audio" tab
//! (`editsongform.py`, save_song): each file is COPIED into `Data/songs/audio/<song id>/` and
//! gets a `media_files` row: type "audio", `weight` = its place in the list, `file_path` =
//! OpenLP's JSON form of a path relative to the Data folder, `file_hash` = SHA-256 (it names the
//! file inside OpenLP's service files). OpenLP 2 databases have `file_name` instead, a plain
//! absolute path, and no hash.
//!
//! Unlike OpenLP: a file with the same name is never overwritten, a link whose file is missing
//! stays until it is removed, and only the song's own copies are ever deleted (OpenLP deletes
//! whatever the row points at).

use anyhow::{Result, anyhow};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};

use super::{SongStore, resolve_openlp_path, table_has_column};
use crate::db::media::{AUDIO_EXT, sha256_file};

/// One linked file as the editor shows it: never its path.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SongAudioFile {
    pub id: i64,
    pub name: String,
    pub missing: bool,
}

/// A linked file the editor names. The name is checked too: OpenLP gives every row a new id each
/// time it saves the song.
#[derive(Debug, Clone, Deserialize)]
pub struct AudioRef {
    pub id: i64,
    pub name: String,
}

/// An entry of the list to save, in play order.
#[derive(Debug, Clone)]
pub enum AudioEntry {
    Linked(AudioRef),
    /// A file to copy in; `None` when it is no longer in the media library.
    Add(Option<PathBuf>),
}

/// An entry that could not be added: its place in the saved list, and "missing", "not_audio",
/// "disk_full", "denied" or "failed" (the console words it).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioFailure {
    pub index: usize,
    pub reason: &'static str,
}

struct Row {
    id: i64,
    path: Option<PathBuf>,
    name: String,
    weight: Option<i64>,
}

impl SongStore {
    fn data_dir(&self) -> Option<&Path> {
        self.db_path.parent().and_then(Path::parent)
    }

    fn audio_root(&self) -> PathBuf {
        self.db_path.with_file_name("audio")
    }

    fn audio_rows(&self, disk: &Connection, song_id: i64) -> Result<Vec<Row>> {
        // Before OpenLP's schema version 1 there is no song_id here either: nothing is linked.
        let Some(column) = path_column(disk) else { return Ok(Vec::new()) };
        let mut st = disk.prepare(&format!(
            "SELECT id, {column}, weight FROM media_files WHERE song_id = ?1 AND type = 'audio' ORDER BY weight, id"
        ))?;
        let rows = st
            .query_map([song_id], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<(i64, String, Option<i64>)>>>()?;
        Ok(rows
            .into_iter()
            .map(|(id, raw, weight)| {
                let path = resolve_openlp_path(&raw, self.data_dir());
                // Paths from a Windows computer have backslashes, also when read elsewhere.
                let text = path.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                let name = text.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                Row { id, path, name, weight }
            })
            .collect())
    }

    /// The linked files that are here, in play order (what plays while the song is live).
    pub(super) fn song_audio(&self, disk: &Connection, song_id: i64) -> Vec<String> {
        self.audio_rows(disk, song_id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| r.path.filter(|p| p.exists()))
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    /// Every linked file, in play order, for the song editor.
    pub fn list_audio(&self, song_id: i64) -> Result<Vec<SongAudioFile>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let disk = self.open_disk(true)?;
        Ok(self
            .audio_rows(&disk, song_id)?
            .into_iter()
            .map(|r| SongAudioFile { id: r.id, missing: !r.path.is_some_and(|p| p.is_file()), name: r.name })
            .collect())
    }

    /// Save the list as the operator left it. `removed` is unlinked and its copies deleted; a
    /// linked file named in neither list (linked meanwhile in OpenLP, say) stays, at the end. A
    /// file that can't be copied is left out and reported; the rest is saved.
    pub fn save_audio(&self, song_id: i64, entries: &[AudioEntry], removed: &[AudioRef]) -> Result<Vec<AudioFailure>> {
        let mut disk = self.open_disk(false)?;
        let column = path_column(&disk).ok_or_else(|| anyhow!("this song database has no place for linked audio"))?;
        let has_hash = table_has_column(&disk, "media_files", "file_hash");
        disk.query_row("SELECT 1 FROM songs WHERE id = ?1", [song_id], |_| Ok(()))
            .map_err(|_| anyhow!("song {song_id} not found"))?;

        let named = |r: &Row, a: &AudioRef| r.id == a.id && r.name == a.name;
        let (gone, mut kept): (Vec<Row>, Vec<Row>) =
            self.audio_rows(&disk, song_id)?.into_iter().partition(|r| removed.iter().any(|a| named(r, a)));

        // The copies first (slow, and what can fail), then the database in one transaction.
        let mut taken: Vec<String> = kept.iter().map(|r| r.name.to_lowercase()).collect();
        let mut copied: Vec<PathBuf> = Vec::new();
        let mut failed = Vec::new();
        enum Out {
            Row(Row),
            New { path: PathBuf, hash: String },
        }
        let mut order = Vec::new();
        for (index, e) in entries.iter().enumerate() {
            match e {
                AudioEntry::Linked(a) => {
                    if let Some(i) = kept.iter().position(|r| named(r, a)) {
                        order.push(Out::Row(kept.remove(i)));
                    }
                }
                AudioEntry::Add(src) => match self.bring_in(song_id, src.as_deref(), &taken) {
                    Ok(f) => {
                        taken.push(file_name(&f.path).to_lowercase());
                        if f.copied {
                            copied.push(f.path.clone());
                        }
                        order.push(Out::New { path: f.path, hash: f.hash });
                    }
                    Err(reason) => failed.push(AudioFailure { index, reason }),
                },
            }
        }
        order.extend(kept.into_iter().map(Out::Row));

        let write = |disk: &mut Connection| -> Result<()> {
            let tx = disk.transaction()?;
            for r in &gone {
                tx.execute("DELETE FROM media_files WHERE id = ?1 AND song_id = ?2", params![r.id, song_id])?;
            }
            for (weight, out) in order.iter().enumerate() {
                let weight = weight as i64;
                match out {
                    Out::Row(r) if r.weight == Some(weight) => {}
                    Out::Row(r) => {
                        tx.execute("UPDATE media_files SET weight = ?1 WHERE id = ?2 AND song_id = ?3", params![weight, r.id, song_id])?;
                    }
                    Out::New { path, hash } => {
                        let stored = if column == "file_path" { openlp_path(song_id, path) } else { path.to_string_lossy().into_owned() };
                        if has_hash {
                            tx.execute(
                                "INSERT INTO media_files (song_id, file_path, file_hash, type, weight) VALUES (?1, ?2, ?3, 'audio', ?4)",
                                params![song_id, stored, hash, weight],
                            )?;
                        } else {
                            tx.execute(
                                &format!("INSERT INTO media_files (song_id, {column}, type, weight) VALUES (?1, ?2, 'audio', ?3)"),
                                params![song_id, stored, weight],
                            )?;
                        }
                    }
                }
            }
            Ok(tx.commit()?)
        };
        if let Err(e) = write(&mut disk) {
            for p in &copied {
                let _ = std::fs::remove_file(p);
            }
            return Err(e);
        }
        for path in gone.iter().filter_map(|r| r.path.as_deref()) {
            self.delete_copy(&disk, song_id, path);
        }
        // Like OpenLP: a folder with nothing left in it goes too (never one with files in it).
        let _ = std::fs::remove_dir(self.audio_root().join(song_id.to_string()));
        Ok(failed)
    }

    /// Copy a file into the song's folder under a free name; one that is there already is
    /// linked where it is.
    fn bring_in(&self, song_id: i64, src: Option<&Path>, taken: &[String]) -> Result<Brought, &'static str> {
        let src = src.ok_or("missing")?;
        let meta = std::fs::metadata(src).map_err(|e| reason(&e, src))?;
        if !meta.is_file() {
            return Err("missing");
        }
        let ext = src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if !AUDIO_EXT.contains(&ext.as_str()) {
            return Err("not_audio");
        }
        let folder = self.audio_root().join(song_id.to_string());
        let name = file_name(src);
        if self.is_own_copy(song_id, src) && !taken.contains(&name.to_lowercase()) {
            let hash = sha256_file(src).map_err(|_| "failed")?;
            return Ok(Brought { path: folder.join(name), hash, copied: false });
        }
        std::fs::create_dir_all(&folder).map_err(|e| reason(&e, &folder))?;
        let mut from = std::fs::File::open(src).map_err(|e| reason(&e, src))?;
        let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = src.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        for n in 1..1000 {
            let candidate = if n == 1 { name.clone() } else { format!("{stem} ({n}).{ext}") };
            if taken.contains(&candidate.to_lowercase()) {
                continue;
            }
            let path = folder.join(candidate);
            // create_new: fails when anything is there by that name, a link included.
            let mut to = match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(reason(&e, &path)),
            };
            return match copy_hashed(&mut from, &mut to) {
                Ok(hash) => Ok(Brought { path, hash, copied: true }),
                Err(e) => {
                    drop(to);
                    let _ = std::fs::remove_file(&path);
                    Err(reason(&e, src))
                }
            };
        }
        Err("failed")
    }

    /// Is `path` a file directly in this song's own audio folder? Links are followed for the
    /// folder (one that leads elsewhere is not ours), not for the file itself.
    fn is_own_copy(&self, song_id: i64, path: &Path) -> bool {
        if path.components().any(|c| c == Component::ParentDir) {
            return false;
        }
        let (Ok(root), Some(Ok(parent))) = (std::fs::canonicalize(self.audio_root()), path.parent().map(std::fs::canonicalize)) else {
            return false;
        };
        parent == root.join(song_id.to_string()) && std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
    }

    /// Delete the copy behind a removed link, unless another link still uses it. A link in the
    /// folder is taken away itself, never the file it leads to.
    fn delete_copy(&self, disk: &Connection, song_id: i64, path: &Path) {
        if !self.is_own_copy(song_id, path) || self.still_linked(disk, path) {
            return;
        }
        if let Err(e) = std::fs::remove_file(path) {
            // Playing right now on Windows, say: it stays, linked to nothing.
            tracing::warn!("Audio removed from song {song_id} not deleted: {}: {e}", path.display());
        }
    }

    fn still_linked(&self, disk: &Connection, path: &Path) -> bool {
        let Some(column) = path_column(disk) else { return true };
        let rows = disk
            .prepare(&format!("SELECT {column} FROM media_files WHERE song_id IS NOT NULL"))
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>());
        let Ok(rows) = rows else { return true };
        let real = std::fs::canonicalize(path).ok();
        rows.iter().filter_map(|raw| resolve_openlp_path(raw, self.data_dir())).any(|p| {
            p == path || (real.is_some() && std::fs::canonicalize(&p).ok() == real)
        })
    }
}

struct Brought {
    path: PathBuf,
    hash: String,
    copied: bool,
}

/// `file_path` (OpenLP 3, JSON) or `file_name` (OpenLP 2, a plain path); None before OpenLP's
/// schema version 1, or without the table.
fn path_column(disk: &Connection) -> Option<&'static str> {
    if !table_has_column(disk, "media_files", "song_id") {
        return None;
    }
    ["file_path", "file_name"].into_iter().find(|c| table_has_column(disk, "media_files", c))
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What OpenLP's `PathType` writes for a file in its Data folder.
fn openlp_path(song_id: i64, path: &Path) -> String {
    let id = song_id.to_string();
    let name = file_name(path);
    crate::otz::py_json_value(&crate::osz_pictures::path_json(&["songs", "audio", &id, &name]))
}

fn reason(e: &std::io::Error, path: &Path) -> &'static str {
    tracing::warn!("Song audio not added: {}: {e}", path.display());
    match e.kind() {
        ErrorKind::NotFound => "missing",
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "disk_full",
        ErrorKind::PermissionDenied => "denied",
        _ => "failed",
    }
}

/// Copy, on the disk before it returns; the SHA-256 of what was copied.
fn copy_hashed(from: &mut std::fs::File, to: &mut std::fs::File) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 18];
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hash.update(&buf[..n]);
        to.write_all(&buf[..n])?;
    }
    to.sync_all()?;
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::super::store_tests::{SCHEMA_V3, SCHEMA_V8, song, store};
    use super::*;

    fn write(p: &Path, text: &str) -> PathBuf {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
        p.to_path_buf()
    }

    fn add(p: &Path) -> AudioEntry {
        AudioEntry::Add(Some(p.to_path_buf()))
    }

    fn linked(f: &SongAudioFile) -> AudioEntry {
        AudioEntry::Linked(aref(f))
    }

    fn aref(f: &SongAudioFile) -> AudioRef {
        AudioRef { id: f.id, name: f.name.clone() }
    }

    fn names(s: &SongStore, id: i64) -> Vec<String> {
        s.list_audio(id).unwrap().into_iter().map(|f| f.name).collect()
    }

    fn one_song() -> (tempfile::TempDir, SongStore, i64) {
        let (d, s) = store(SCHEMA_V8);
        let id = s.import_songs(&[song("Песен", &[])]).unwrap().remove(0).unwrap();
        (d, s, id)
    }

    /// A row as OpenLP would write it.
    fn link(s: &SongStore, id: i64, file_path: &str) {
        let c = Connection::open(&s.db_path).unwrap();
        c.execute("INSERT INTO media_files (song_id, file_path, type, weight, file_hash) VALUES (?1, ?2, 'audio', 9, 'NONE')", params![id, file_path])
            .unwrap();
    }

    #[test]
    fn a_file_is_copied_and_stored_as_openlp_does() {
        let (d, s, id) = one_song();
        let src = write(&d.path().join("music/Ц.mp3"), "abc");
        assert_eq!(s.save_audio(id, &[add(&src)], &[]).unwrap(), vec![]);
        let copy = d.path().join(format!("songs/audio/{id}/Ц.mp3"));
        assert_eq!(std::fs::read(&copy).unwrap(), b"abc");
        assert!(src.exists(), "the original stays");
        let row: (String, String, String, i64) = Connection::open(&s.db_path)
            .unwrap()
            .query_row("SELECT file_path, file_hash, type, weight FROM media_files WHERE song_id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap();
        // json.dumps(path, cls=OpenLPJSONEncoder, base_path=data_path), and sha256_file_hash.
        assert_eq!(row.0, format!(r#"{{"parts": ["songs", "audio", "{id}", "\u0426.mp3"], "json_meta": {{"class": "Path", "version": 1}}}}"#));
        assert_eq!(row.1, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!((row.2.as_str(), row.3), ("audio", 0));
        // And it plays: the service item names the copy.
        assert_eq!(s.get_service_item(id).unwrap().unwrap().background_audio, vec![copy.to_string_lossy().into_owned()]);
    }

    #[test]
    fn order_removal_and_files_with_the_same_name() {
        let (d, s, id) = one_song();
        let a = write(&d.path().join("one/a.mp3"), "first");
        let b = write(&d.path().join("two/A.MP3"), "second");
        s.save_audio(id, &[add(&a), add(&b)], &[]).unwrap();
        assert_eq!(names(&s, id), ["a.mp3", "A (2).MP3"]);
        let folder = d.path().join(format!("songs/audio/{id}"));
        assert_eq!(std::fs::read(folder.join("a.mp3")).unwrap(), b"first");
        assert_eq!(std::fs::read(folder.join("A (2).MP3")).unwrap(), b"second");

        let l = s.list_audio(id).unwrap();
        s.save_audio(id, &[linked(&l[1]), linked(&l[0])], &[]).unwrap();
        assert_eq!(names(&s, id), ["A (2).MP3", "a.mp3"]);

        // A file the editor didn't know about stays; a stale id touches nothing.
        s.save_audio(id, &[linked(&l[0])], &[AudioRef { id: l[1].id, name: "other.mp3".into() }]).unwrap();
        assert_eq!(names(&s, id), ["a.mp3", "A (2).MP3"]);

        s.save_audio(id, &[linked(&l[1])], &[aref(&l[0])]).unwrap();
        assert_eq!(names(&s, id), ["A (2).MP3"]);
        assert!(!folder.join("a.mp3").exists(), "the removed copy is deleted, as OpenLP does");
        assert!(a.exists());
        s.save_audio(id, &[], &[aref(&l[1])]).unwrap();
        assert!(!folder.exists(), "an empty folder goes too");
        assert!(d.path().join("songs/songs.sqlite").exists());
    }

    #[test]
    fn a_file_that_cannot_be_copied_leaves_the_rest_saved() {
        let (d, s, id) = one_song();
        let ok = write(&d.path().join("ok.ogg"), "ok");
        let text = write(&d.path().join("secret.txt"), "x");
        let got = s.save_audio(id, &[add(&d.path().join("gone.mp3")), add(&ok), add(&text), AudioEntry::Add(None), add(d.path())], &[]).unwrap();
        let why: Vec<_> = got.iter().map(|f| (f.index, f.reason)).collect();
        assert_eq!(why, [(0, "missing"), (2, "not_audio"), (3, "missing"), (4, "missing")]);
        assert_eq!(names(&s, id), ["ok.ogg"]);
        // The folder can't be made (a file is in its place): said, and nothing is linked.
        let other = s.import_songs(&[song("Друга", &[])]).unwrap().remove(0).unwrap();
        write(&d.path().join(format!("songs/audio/{other}")), "in the way");
        assert_eq!(s.save_audio(other, &[add(&ok)], &[]).unwrap().len(), 1);
        assert_eq!(names(&s, other), Vec::<String>::new());
        assert!(s.save_audio(9999, &[add(&ok)], &[]).is_err(), "no such song");
        assert!(!d.path().join("songs/audio/9999").exists());
    }

    #[test]
    fn only_the_songs_own_copies_are_ever_deleted() {
        let (d, s, id) = one_song();
        let other = s.import_songs(&[song("Друга", &[])]).unwrap().remove(0).unwrap();
        let outside = write(&d.path().join("music/outside.mp3"), "x");
        let theirs = write(&d.path().join(format!("songs/audio/{other}/theirs.mp3")), "x");
        let shared = write(&d.path().join(format!("songs/audio/{id}/shared.mp3")), "x");
        let json = |parts: &[&str]| crate::osz_pictures::path_json(parts).to_string();
        let (me, them) = (id.to_string(), other.to_string());
        link(&s, id, &outside.to_string_lossy());
        link(&s, id, &json(&["songs", "audio", &me, "..", &them, "theirs.mp3"]));
        link(&s, id, &json(&["songs", "audio", &them, "theirs.mp3"]));
        link(&s, id, &json(&["songs", "audio", &me, "..", "..", "songs.sqlite"]));
        link(&s, id, &json(&["songs", "audio", &me, "shared.mp3"]));
        link(&s, other, &json(&["songs", "audio", &me, "shared.mp3"]));
        let all: Vec<AudioRef> = s.list_audio(id).unwrap().iter().map(aref).collect();
        assert_eq!(all.len(), 5);
        s.save_audio(id, &[], &all).unwrap();
        assert_eq!(names(&s, id), Vec::<String>::new());
        for f in [&outside, &theirs, &shared, &s.db_path] {
            assert!(f.exists(), "{} was deleted", f.display());
        }
        // Its last link gone, but from another song's row: not that song's own copy.
        let l = s.list_audio(other).unwrap();
        s.save_audio(other, &[], &[aref(&l[0])]).unwrap();
        assert!(shared.exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_do_not_lead_a_deletion_or_a_copy_elsewhere() {
        use std::os::unix::fs::symlink;
        let (d, s, id) = one_song();
        let outside = write(&d.path().join("music/real.mp3"), "real");
        let folder = d.path().join(format!("songs/audio/{id}"));
        std::fs::create_dir_all(&folder).unwrap();
        // A link in the folder: only the link goes, and a copy never writes through it.
        symlink(&outside, folder.join("real.mp3")).unwrap();
        let new = write(&d.path().join("new/real.mp3"), "new");
        link(&s, id, &crate::osz_pictures::path_json(&["songs", "audio", &id.to_string(), "real.mp3"]).to_string());
        let l = s.list_audio(id).unwrap();
        s.save_audio(id, &[add(&new)], &[aref(&l[0])]).unwrap();
        assert_eq!(names(&s, id), ["real (2).mp3"]);
        assert!(std::fs::symlink_metadata(folder.join("real.mp3")).is_err());
        assert_eq!(std::fs::read(&outside).unwrap(), b"real");
        // The song's whole folder is a link to somewhere else: nothing there is deleted.
        let other = s.import_songs(&[song("Друга", &[])]).unwrap().remove(0).unwrap();
        symlink(d.path().join("music"), d.path().join(format!("songs/audio/{other}"))).unwrap();
        link(&s, other, &crate::osz_pictures::path_json(&["songs", "audio", &other.to_string(), "real.mp3"]).to_string());
        let l = s.list_audio(other).unwrap();
        s.save_audio(other, &[], &[aref(&l[0])]).unwrap();
        assert!(outside.exists());
    }

    #[test]
    fn missing_files_are_marked_and_kept_until_removed() {
        let (d, s, id) = one_song();
        link(&s, id, r#"{"parts": ["C:\\", "Users", "x", "a.mp3"], "json_meta": {"class": "Path", "version": 1}}"#);
        let l = s.list_audio(id).unwrap();
        assert!(l[0].missing && l[0].name.ends_with("a.mp3"), "{l:?}");
        // The same file added again doesn't take the missing one's name.
        link(&s, id, &crate::osz_pictures::path_json(&["songs", "audio", &id.to_string(), "b.mp3"]).to_string());
        let b = write(&d.path().join("b.mp3"), "b");
        s.save_audio(id, &[add(&b)], &[]).unwrap();
        let l = s.list_audio(id).unwrap();
        assert_eq!(l.iter().map(|f| (f.name.as_str(), f.missing)).collect::<Vec<_>>(), [("b (2).mp3", false), (l[1].name.as_str(), true), ("b.mp3", true)]);
        // In its place once the missing one is removed.
        s.save_audio(id, &[add(&b)], &[aref(&l[2]), aref(&l[0])]).unwrap();
        assert_eq!(names(&s, id)[0], "b.mp3");
        assert_eq!(std::fs::read(d.path().join(format!("songs/audio/{id}/b.mp3"))).unwrap(), b"b");
    }

    #[test]
    fn an_openlp_2_database_keeps_plain_paths() {
        let (d, s) = store(SCHEMA_V3);
        write(&d.path().join("songs/audio/1/a.mp3"), "a");
        assert_eq!(s.get_service_item(1).unwrap().unwrap().background_audio.len(), 1, "OpenLP 2's file_name plays too");
        let b = write(&d.path().join("b.mp3"), "b");
        let l = s.list_audio(1).unwrap();
        s.save_audio(1, &[add(&b), linked(&l[0])], &[]).unwrap();
        let stored: String = Connection::open(&s.db_path)
            .unwrap()
            .query_row("SELECT file_name FROM media_files WHERE song_id = 1 ORDER BY weight LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(Path::new(&stored), d.path().join("songs/audio/1/b.mp3"));
        assert_eq!(names(&s, 1), ["b.mp3", "a.mp3"]);
    }

    #[test]
    fn saving_the_song_itself_leaves_its_audio_alone_and_a_reused_id_overwrites_nothing() {
        let (d, s, id) = one_song();
        let a = write(&d.path().join("a.mp3"), "old");
        s.save_audio(id, &[add(&a)], &[]).unwrap();
        let ed = s.get_editable(id).unwrap().unwrap();
        s.save_song(&ed).unwrap();
        assert_eq!(names(&s, id), ["a.mp3"]);
        // A deleted song's files stay on disk; the next song may get its id, not its audio.
        s.delete_song(id).unwrap();
        let next = s.import_songs(&[song("Нова", &[])]).unwrap().remove(0).unwrap();
        assert_eq!(next, id);
        assert_eq!(names(&s, next), Vec::<String>::new());
        write(&a, "new");
        s.save_audio(next, &[add(&a)], &[]).unwrap();
        assert_eq!(names(&s, next), ["a (2).mp3"]);
        assert_eq!(std::fs::read(d.path().join(format!("songs/audio/{id}/a.mp3"))).unwrap(), b"old");
    }
}
