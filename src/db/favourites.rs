//! Song favourites (the star in the song library), in `<Data>/openworship_favourites.json`,
//! keyed by OpenLP's `songs.id`. OpenLP has no such column and never reads the file.
//!
//! ```json
//! { "version": 1, "songs": { "336": { "added": "2026-12-21 10:15:00" } } }
//! ```

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use super::sidecar::Sidecar;

pub const FILE_NAME: &str = "openworship_favourites.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Favourite {
    /// When it was starred (local time), for people reading the file.
    #[serde(default)]
    pub added: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FavouritesFile {
    #[serde(default = "version_1")]
    pub version: u32,
    /// `songs.id` -> favourite.
    #[serde(default)]
    pub songs: BTreeMap<i64, Favourite>,
}

impl Default for FavouritesFile {
    fn default() -> Self {
        Self { version: 1, songs: BTreeMap::new() }
    }
}

fn version_1() -> u32 {
    1
}

pub struct Favourites {
    file: Sidecar<FavouritesFile>,
}

impl Favourites {
    pub fn open(data_dir: &Path) -> Self {
        Self { file: Sidecar::open(data_dir, FILE_NAME) }
    }

    pub fn reload(&self) {
        self.file.reload();
    }

    /// Favourite song ids, smallest first.
    pub fn ids(&self) -> Vec<i64> {
        self.file.read(|f| f.songs.keys().copied().collect())
    }

    pub fn contains(&self, song_id: i64) -> bool {
        self.file.read(|f| f.songs.contains_key(&song_id))
    }

    /// Star or unstar a song. Returns whether anything changed.
    pub fn set(&self, song_id: i64, favourite: bool) -> Result<bool> {
        self.file.update(|f| {
            if favourite {
                if f.songs.contains_key(&song_id) {
                    return false;
                }
                let added = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                f.songs.insert(song_id, Favourite { added });
                true
            } else {
                f.songs.remove(&song_id).is_some()
            }
        })
    }

    /// Forget favourites of songs that are no longer in the library. `existing` gets the
    /// favourite ids and returns those that still exist. Nothing is pruned when the library
    /// looks empty (`library_count == 0`: songs.sqlite missing or unreadable), so a library
    /// that is only out of reach for a moment doesn't lose its stars. Returns how many went.
    pub fn prune(&self, library_count: usize, existing: impl FnOnce(&[i64]) -> Vec<i64>) -> usize {
        if library_count == 0 || !self.file.readable() {
            return 0;
        }
        let ids = self.ids();
        if ids.is_empty() {
            return 0;
        }
        let keep: std::collections::HashSet<i64> = existing(&ids).into_iter().collect();
        let gone: Vec<i64> = ids.into_iter().filter(|id| !keep.contains(id)).collect();
        if gone.is_empty() {
            return 0;
        }
        match self.file.update(|f| {
            for id in &gone {
                f.songs.remove(id);
            }
            true
        }) {
            Ok(_) => {
                tracing::info!("Favourites: forgot {} deleted song(s): {:?}", gone.len(), gone);
                gone.len()
            }
            Err(e) => {
                tracing::warn!("Favourites: could not prune deleted songs: {e:#}");
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let fav = Favourites::open(dir.path());
        assert!(fav.ids().is_empty());
        assert!(fav.set(336, true).unwrap());
        assert!(!fav.set(336, true).unwrap(), "already a favourite");
        assert!(fav.set(12, true).unwrap());
        assert!(fav.contains(336));

        let again = Favourites::open(dir.path());
        assert_eq!(again.ids(), vec![12, 336]);
        assert!(again.set(12, false).unwrap());
        assert!(!again.set(12, false).unwrap());
        assert_eq!(Favourites::open(dir.path()).ids(), vec![336]);

        let text = std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["version"], 1);
        assert!(v["songs"]["336"]["added"].as_str().is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn deleted_songs_are_pruned_but_not_when_the_library_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let fav = Favourites::open(dir.path());
        for id in [1, 2, 3] {
            fav.set(id, true).unwrap();
        }
        // songs.sqlite unreadable / empty: keep everything.
        assert_eq!(fav.prune(0, |_| Vec::new()), 0);
        assert_eq!(fav.ids(), vec![1, 2, 3]);
        // Song 2 was deleted (in OpenLP, or here).
        assert_eq!(fav.prune(480, |ids| ids.iter().copied().filter(|&i| i != 2).collect()), 1);
        assert_eq!(Favourites::open(dir.path()).ids(), vec![1, 3]);
        assert_eq!(fav.prune(480, |ids| ids.to_vec()), 0);
    }

    #[test]
    fn a_file_with_unknown_fields_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"version": 1, "songs": {"5": {"added": "x", "colour": "red"}, "9": {}}, "later": true}"#,
        )
        .unwrap();
        assert_eq!(Favourites::open(dir.path()).ids(), vec![5, 9]);
    }
}
