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
use crate::sync::Mutex;
use std::time::{Duration, Instant};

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
    links: Mutex<Links>,
}

struct Links {
    map: BTreeMap<String, StoredLink>,
    /// The file is there but could not be read (locked by another program, no permission):
    /// when the last attempt was. Nothing is saved until a read works, so a save never replaces
    /// links that are only temporarily out of reach.
    load_failed: Option<Instant>,
}

/// How the file was read.
enum Loaded {
    Links(BTreeMap<String, StoredLink>),
    /// Could not be read now; maybe later.
    Failed(std::io::Error),
}

/// How often `get`/`all` try again to read a file that could not be read.
const RETRY_READ: Duration = Duration::from_secs(2);

fn load(path: &Path) -> Loaded {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::Links(BTreeMap::new()),
        Err(e) => {
            tracing::warn!("{}: {e}; not saving links until it can be read", path.display());
            return Loaded::Failed(e);
        }
    };
    let parsed = std::str::from_utf8(&bytes)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<LinksFile>(text).map_err(|e| e.to_string()));
    match parsed {
        Ok(f) => Loaded::Links(f.links),
        Err(e) => {
            // Keep the unreadable file (renamed) instead of overwriting it on the next save.
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let aside = path.with_file_name(format!("{FILE_NAME}.unreadable-{stamp}"));
            tracing::warn!("{}: {e}; kept as {}", path.display(), aside.display());
            match std::fs::rename(path, &aside) {
                Ok(()) => Loaded::Links(BTreeMap::new()),
                Err(re) => {
                    tracing::warn!("{}: could not be kept aside ({re}); not saving links", path.display());
                    Loaded::Failed(re)
                }
            }
        }
    }
}

impl PcoLinkStore {
    pub fn open(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE_NAME);
        let links = match load(&path) {
            Loaded::Links(map) => Links { map, load_failed: None },
            Loaded::Failed(_) => Links { map: BTreeMap::new(), load_failed: Some(Instant::now()) },
        };
        Self { path, links: Mutex::new(links) }
    }

    /// The links, read again first when the file could not be read before (every time when
    /// `force`, else at most every `RETRY_READ`). Err while it still can't be read.
    fn ready(&self, force: bool) -> Result<std::sync::MutexGuard<'_, Links>> {
        let mut links = self.links.lock().unwrap();
        if let Some(at) = links.load_failed {
            if force || at.elapsed() >= RETRY_READ {
                match load(&self.path) {
                    Loaded::Links(map) => *links = Links { map, load_failed: None },
                    Loaded::Failed(e) => {
                        links.load_failed = Some(Instant::now());
                        anyhow::bail!("{} could not be read ({e}); links were not saved so none are lost", self.path.display());
                    }
                }
            }
        }
        Ok(links)
    }

    fn read(&self) -> std::sync::MutexGuard<'_, Links> {
        self.ready(false).unwrap_or_else(|_| self.links.lock().unwrap())
    }

    /// Read the file again (after a restore from a backup put another one in place).
    pub fn reload(&self) {
        let mut links = self.links.lock().unwrap();
        *links = match load(&self.path) {
            Loaded::Links(map) => Links { map, load_failed: None },
            Loaded::Failed(_) => Links { map: BTreeMap::new(), load_failed: Some(Instant::now()) },
        };
    }

    pub fn get(&self, pco_song_id: &str) -> Option<StoredLink> {
        self.read().map.get(pco_song_id).cloned()
    }

    pub fn all(&self) -> BTreeMap<String, StoredLink> {
        self.read().map.clone()
    }

    /// Link (or re-link) several Planning Center songs and save once.
    pub fn set_many(&self, links: Vec<(String, StoredLink)>) -> Result<()> {
        let mut state = self.ready(true)?;
        let mut next = state.map.clone();
        for (id, mut link) in links {
            if link.linked_at.is_empty() {
                link.linked_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            }
            next.insert(id, link);
        }
        self.save(&next)?;
        state.map = next;
        Ok(())
    }

    pub fn set(&self, pco_song_id: &str, link: StoredLink) -> Result<()> {
        self.set_many(vec![(pco_song_id.to_string(), link)])
    }

    /// Forget every link to library song `song_id` (it was deleted). Returns how many went.
    pub fn remove_song(&self, song_id: i64) -> Result<usize> {
        if !self.read().map.values().any(|l| l.song_id == song_id) {
            return Ok(0);
        }
        let mut state = self.ready(true)?;
        let mut next = state.map.clone();
        next.retain(|_, l| l.song_id != song_id);
        let gone = state.map.len() - next.len();
        self.save(&next)?;
        state.map = next;
        Ok(gone)
    }

    /// Forget a link. Returns whether there was one.
    pub fn remove(&self, pco_song_id: &str) -> Result<bool> {
        let mut state = self.ready(true)?;
        if !state.map.contains_key(pco_song_id) {
            return Ok(false);
        }
        let mut next = state.map.clone();
        next.remove(pco_song_id);
        self.save(&next)?;
        state.map = next;
        Ok(true)
    }

    /// Write a temporary file and rename it over the old one, so a crash or full disk never
    /// leaves half a file (rename replaces the target on Windows too).
    fn save(&self, links: &BTreeMap<String, StoredLink>) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let doc = LinksFile { version: 1, links: links.clone() };
        crate::atomic::write(&self.path, serde_json::to_string_pretty(&doc)?.as_bytes())?;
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

    #[test]
    fn a_file_that_is_not_utf8_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), b"{\"links\": \xff\xfe}").unwrap();
        let store = PcoLinkStore::open(dir.path());
        assert!(store.all().is_empty());
        store.set("1", link(1)).unwrap();
        let kept: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{FILE_NAME}.unreadable-")))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"{\"links\": \xff\xfe}");
    }

    /// A file that exists but can't be read right now (here: no read permission; on Windows
    /// another program holding it) is never overwritten: saving fails until it can be read,
    /// and then the old links are kept.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_now_is_not_overwritten() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        PcoLinkStore::open(dir.path()).set("old", link(336)).unwrap();
        let path = dir.path().join(FILE_NAME);
        let before = std::fs::read(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&path).is_ok() {
            // Running as root: permissions don't stop reading.
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }
        let store = PcoLinkStore::open(dir.path());
        assert!(store.get("old").is_none());
        assert!(store.set("new", link(124)).is_err());
        assert!(store.remove("old").is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before, "untouched");
        // Readable again: the save reads it first and keeps the old link.
        store.set("new", link(124)).unwrap();
        let again = PcoLinkStore::open(dir.path());
        assert_eq!(again.get("old").map(|l| l.song_id), Some(336));
        assert_eq!(again.get("new").map(|l| l.song_id), Some(124));
        assert_eq!(store.get("old").map(|l| l.song_id), Some(336));
    }
}
