//! OpenLP's media library, `Data/media/media.sqlite`: videos and audio in folders, in the same
//! schema as the Images library, so it is a `FolderLibrary` (src/db/library.rs) too. Here is only
//! what is different about media: the kind of a file, and the flat list the phone page, the
//! playlists and a song's audio choose from.

use anyhow::Result;
use serde::Serialize;
use std::path::Path;

use super::library::FolderLibrary;

#[derive(Debug, Clone, Serialize)]
pub struct MediaEntry {
    pub id: i64,
    pub name: String,
    pub path: String,
    /// "Christmas / 2024", or none at the top level.
    pub folder: Option<String>,
    /// The file exists on this computer (OpenLP libraries often hold paths from another PC).
    pub exists: bool,
    /// "video" or "audio", from the extension.
    pub kind: &'static str,
}

pub const AUDIO_EXT: &[&str] = &["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac", "wma", "opus"];

/// "video" or "audio", from the file name.
pub fn kind_of(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if AUDIO_EXT.contains(&ext.as_str()) { "audio" } else { "video" }
}

impl FolderLibrary {
    /// Every file in one list, each with the folder it is in.
    pub fn list(&self) -> Result<Vec<MediaEntry>> {
        let tree = self.tree()?;
        Ok(tree
            .items
            .iter()
            .map(|i| MediaEntry {
                id: i.id,
                name: i.name.clone(),
                path: i.path.clone(),
                folder: tree.folder_path(i.folder_id),
                exists: i.exists,
                kind: kind_of(&i.name),
            })
            .collect())
    }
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
    use rusqlite::Connection;

    fn library(dir: &Path) -> FolderLibrary {
        FolderLibrary::open(&dir.join("media").join("media.sqlite"), dir, None)
    }

    #[test]
    fn adds_files_like_openlp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("song.mp3");
        std::fs::write(&file, b"abc").unwrap();
        let lib = library(dir.path());
        let p = file.to_string_lossy().to_string();
        assert_eq!(lib.add_files(&[p.clone(), p.clone()], None).unwrap().len(), 1);
        let list = lib.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, p);
        assert_eq!(list[0].kind, "audio");
        let conn = Connection::open(dir.path().join("media").join("media.sqlite")).unwrap();
        let hash: String = conn.query_row("SELECT file_hash FROM item", [], |r| r.get(0)).unwrap();
        // sha256("abc")
        assert_eq!(hash, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // OpenLP's media database has no version row to look after.
        assert!(conn.prepare("SELECT * FROM metadata").is_err());
    }

    #[test]
    fn says_which_folder_a_file_is_in() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("intro.mp4");
        std::fs::write(&file, b"abc").unwrap();
        let lib = library(dir.path());
        let christmas = lib.add_folder("Christmas", None).unwrap();
        let year = lib.add_folder("2024", Some(christmas)).unwrap();
        lib.add_files(&[file.to_string_lossy().into()], Some(year)).unwrap();
        let list = lib.list().unwrap();
        assert_eq!((list[0].folder.as_deref(), list[0].kind), (Some("Christmas / 2024"), "video"));
    }

    /// A database without the folder table, the folder column and the hash: still listed, and the
    /// first change adds what OpenLP 3 has.
    #[test]
    fn an_older_database_gets_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("old.mp4");
        std::fs::write(&file, b"abc").unwrap();
        std::fs::create_dir_all(dir.path().join("media")).unwrap();
        let conn = Connection::open(dir.path().join("media").join("media.sqlite")).unwrap();
        conn.execute_batch("CREATE TABLE item (id INTEGER NOT NULL PRIMARY KEY, name VARCHAR(255) NOT NULL, file_path VARCHAR(255));").unwrap();
        conn.execute("INSERT INTO item (name, file_path) VALUES (?1, ?1), ('networkstream:Live&&rtsp://10.0.0.5/1', NULL)", [file.to_string_lossy()])
            .unwrap();
        let lib = library(dir.path());
        let list = lib.list().unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|m| m.name == "old.mp4" && m.exists && m.folder.is_none()));
        // An address is not a file in the Data folder.
        assert!(list.iter().any(|m| m.path == "networkstream:Live&&rtsp://10.0.0.5/1" && !m.exists));
        let id = list.iter().find(|m| m.exists).unwrap().id;
        assert_eq!(lib.get(id).unwrap().unwrap().folder_id, None);

        let folder = lib.add_folder("Films", None).unwrap();
        lib.move_items(&[id], Some(folder)).unwrap();
        assert_eq!(lib.get(id).unwrap().unwrap().folder_id, Some(folder));
        assert_eq!(lib.list().unwrap().iter().find(|m| m.id == id).unwrap().folder.as_deref(), Some("Films"));
    }
}
