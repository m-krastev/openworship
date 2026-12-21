//! Remembered links from Planning Center songs to library songs ("this PCO song is our song
//! 336"), in `<Data>/openworship_pco_links.json`. OpenLP ignores the file.
//!
//! A linked Planning Center song is always shown from the library (its own lyrics, verse order,
//! theme, audio); Planning Center's text is only used for songs that aren't linked. A link
//! whose library song was deleted stays in the file and shows as broken until it is changed or
//! removed.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE_NAME: &str = "openworship_pco_links.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredLink {
    /// `songs.id` in OpenLP's songs.sqlite.
    pub song_id: i64,
    /// Titles when the link was made, to show something for a broken link.
    #[serde(default)]
    pub pco_title: String,
    #[serde(default)]
    pub song_title: String,
    #[serde(default)]
    pub linked_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct LinksFile {
    #[serde(default = "version_1")]
    version: u32,
    /// Planning Center song id -> link.
    #[serde(default)]
    links: BTreeMap<String, StoredLink>,
}

fn version_1() -> u32 {
    1
}

pub struct PcoLinkStore {
    path: PathBuf,
    links: Mutex<BTreeMap<String, StoredLink>>,
}

impl PcoLinkStore {
    pub fn open(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE_NAME);
        let links = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<LinksFile>(&text) {
                Ok(f) => f.links,
                Err(e) => {
                    // Keep the unreadable file (renamed) instead of overwriting it on the next save.
                    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                    let aside = path.with_file_name(format!("{FILE_NAME}.unreadable-{stamp}"));
                    tracing::warn!("{}: {e}; kept as {}", path.display(), aside.display());
                    let _ = std::fs::rename(&path, &aside);
                    BTreeMap::new()
                }
            },
            Err(_) => BTreeMap::new(),
        };
        Self { path, links: Mutex::new(links) }
    }

    pub fn get(&self, pco_song_id: &str) -> Option<StoredLink> {
        self.links.lock().unwrap().get(pco_song_id).cloned()
    }

    pub fn all(&self) -> BTreeMap<String, StoredLink> {
        self.links.lock().unwrap().clone()
    }

    /// Link (or re-link) several Planning Center songs and save once.
    pub fn set_many(&self, links: Vec<(String, StoredLink)>) -> Result<()> {
        let mut map = self.links.lock().unwrap();
        let mut next = map.clone();
        for (id, mut link) in links {
            if link.linked_at.is_empty() {
                link.linked_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            }
            next.insert(id, link);
        }
        self.save(&next)?;
        *map = next;
        Ok(())
    }

    pub fn set(&self, pco_song_id: &str, link: StoredLink) -> Result<()> {
        self.set_many(vec![(pco_song_id.to_string(), link)])
    }

    /// Forget a link. Returns whether there was one.
    pub fn remove(&self, pco_song_id: &str) -> Result<bool> {
        let mut map = self.links.lock().unwrap();
        if !map.contains_key(pco_song_id) {
            return Ok(false);
        }
        let mut next = map.clone();
        next.remove(pco_song_id);
        self.save(&next)?;
        *map = next;
        Ok(true)
    }

    /// Write a temporary file and rename it over the old one, so a crash or full disk never
    /// leaves half a file (rename replaces the target on Windows too).
    fn save(&self, links: &BTreeMap<String, StoredLink>) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let doc = LinksFile { version: 1, links: links.clone() };
        let tmp = self.path.with_file_name(format!("{FILE_NAME}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(&doc)?)?;
        if let Err(e) = std::fs::rename(&tmp, &self.path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: i64) -> StoredLink {
        StoredLink { song_id: id, pco_title: "79.MРАЗЕН И СЪДЕН".into(), song_title: "79-mrazen-i-syden".into(), linked_at: String::new() }
    }

    #[test]
    fn links_survive_a_restart_and_unlink() {
        let dir = tempfile::tempdir().unwrap();
        let store = PcoLinkStore::open(dir.path());
        assert!(store.get("7118074").is_none());
        store.set("7118074", link(336)).unwrap();
        store.set_many(vec![("9389120".into(), link(124)), ("30693195".into(), link(483))]).unwrap();
        assert!(!dir.path().join(format!("{FILE_NAME}.tmp")).exists());

        let again = PcoLinkStore::open(dir.path());
        assert_eq!(again.get("7118074").map(|l| l.song_id), Some(336));
        assert!(!again.get("7118074").unwrap().linked_at.is_empty());
        assert_eq!(again.all().len(), 3);
        // Re-linking replaces.
        again.set("9389120", link(464)).unwrap();
        assert!(again.remove("7118074").unwrap());
        assert!(!again.remove("7118074").unwrap());

        let third = PcoLinkStore::open(dir.path());
        assert!(third.get("7118074").is_none());
        assert_eq!(third.get("9389120").map(|l| l.song_id), Some(464));
        let text = std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        assert!(text.contains("\"version\": 1"));
    }

    #[test]
    fn an_unreadable_file_is_kept_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), "{ not json").unwrap();
        let store = PcoLinkStore::open(dir.path());
        assert!(store.all().is_empty());
        let kept: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{FILE_NAME}.unreadable-")))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "{ not json");
        store.set("1", link(1)).unwrap();
        assert_eq!(PcoLinkStore::open(dir.path()).get("1").map(|l| l.song_id), Some(1));
    }
}
