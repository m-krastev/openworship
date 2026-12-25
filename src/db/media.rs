//! OpenLP's media library (`Data/media/media.sqlite`: `item(id, name, file_path, folder_id)` and
//! `folder(id, name, parent_id)`). OpenWorship lists and plays what OpenLP knows, and adds files
//! the way OpenLP's "Load new media" does (full path as name and file_path, SHA-256 file hash).

use anyhow::Result;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct MediaEntry {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub folder: Option<String>,
    /// The file exists on this computer (OpenLP libraries often hold paths from another PC).
    pub exists: bool,
    /// "video" or "audio", from the extension.
    pub kind: String,
}

pub struct MediaLibrary {
    db_path: PathBuf,
}

pub const AUDIO_EXT: &[&str] = &["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac", "wma", "opus"];

impl MediaLibrary {
    pub fn open(db_path: &Path) -> Self {
        Self { db_path: db_path.to_path_buf() }
    }

    /// Add files to the library (skipping ones already in it). Returns how many were added.
    /// Creates media.sqlite with OpenLP's schema when it doesn't exist yet.
    pub fn add_files(&self, paths: &[String]) -> Result<usize> {
        if let Some(dir) = self.db_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(&self.db_path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS folder (
                id INTEGER NOT NULL, name VARCHAR(255) NOT NULL, parent_id INTEGER,
                PRIMARY KEY (id), FOREIGN KEY(parent_id) REFERENCES folder (id));
             CREATE INDEX IF NOT EXISTS ix_folder_name ON folder (name);
             CREATE TABLE IF NOT EXISTS item (
                id INTEGER NOT NULL, name VARCHAR(255) NOT NULL, file_path VARCHAR(255),
                file_hash VARCHAR(255), folder_id INTEGER,
                PRIMARY KEY (id), FOREIGN KEY(folder_id) REFERENCES folder (id));
             CREATE INDEX IF NOT EXISTS ix_item_name ON item (name);",
        )?;
        let mut added = 0;
        for path in paths {
            let path = path.trim();
            if path.is_empty() || !Path::new(path).is_file() {
                continue;
            }
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM item WHERE file_path = ?1 OR name = ?1",
                [path],
                |r| r.get(0),
            )?;
            if exists > 0 {
                continue;
            }
            let hash = sha256_file(Path::new(path)).unwrap_or_default();
            conn.execute(
                "INSERT INTO item (name, file_path, file_hash, folder_id) VALUES (?1, ?1, ?2, NULL)",
                rusqlite::params![path, hash],
            )?;
            added += 1;
        }
        Ok(added)
    }

    pub fn list(&self) -> Result<Vec<MediaEntry>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        let mut folders: HashMap<i64, (String, Option<i64>)> = HashMap::new();
        if let Ok(mut st) = conn.prepare("SELECT id, name, parent_id FROM folder") {
            let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))?;
            for (id, name, parent) in rows.filter_map(|r| r.ok()) {
                folders.insert(id, (name, parent));
            }
        }
        let folder_path = |mut id: Option<i64>| -> Option<String> {
            let mut parts = Vec::new();
            let mut guard = 0;
            while let Some(fid) = id {
                let (name, parent) = folders.get(&fid)?;
                parts.push(name.clone());
                id = *parent;
                guard += 1;
                if guard > 32 {
                    break;
                }
            }
            parts.reverse();
            (!parts.is_empty()).then(|| parts.join(" / "))
        };
        let mut st = conn.prepare("SELECT id, name, COALESCE(file_path, name), folder_id FROM item ORDER BY name COLLATE NOCASE")?;
        let rows: Vec<(i64, String, String, Option<i64>)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows
            .into_iter()
            .map(|(id, name, path, folder_id)| {
                // OpenLP may store a JSON-encoded Path ({"parts": [...]}) or a plain string.
                let path = decode_openlp_path(&path);
                let file_name = path.rsplit(['/', '\\']).next().unwrap_or(&name).to_string();
                let ext = file_name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                MediaEntry {
                    id,
                    name: file_name,
                    exists: Path::new(&path).exists(),
                    kind: if AUDIO_EXT.contains(&ext.as_str()) { "audio" } else { "video" }.to_string(),
                    folder: folder_path(folder_id),
                    path,
                }
            })
            .collect())
    }
}

fn decode_openlp_path(raw: &str) -> String {
    if raw.trim_start().starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
            if let Some(parts) = v.get("parts").and_then(|p| p.as_array()) {
                let parts: Vec<&str> = parts.iter().filter_map(|p| p.as_str()).collect();
                return PathBuf::from_iter(parts).to_string_lossy().into_owned();
            }
        }
    }
    raw.to_string()
}

/// OpenLP's `sha256_file_hash`: SHA-256 of the file contents, read in blocks.
pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_files_like_openlp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("song.mp3");
        std::fs::write(&file, b"abc").unwrap();
        let lib = MediaLibrary::open(&dir.path().join("media").join("media.sqlite"));
        let p = file.to_string_lossy().to_string();
        assert_eq!(lib.add_files(&[p.clone(), p.clone()]).unwrap(), 1);
        let list = lib.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, p);
        assert_eq!(list[0].kind, "audio");
        let conn = Connection::open(dir.path().join("media").join("media.sqlite")).unwrap();
        let hash: String = conn.query_row("SELECT file_hash FROM item", [], |r| r.get(0)).unwrap();
        // sha256("abc")
        assert_eq!(hash, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
