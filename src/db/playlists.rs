//! Music playlists for before and after the service, in `<Data>/openworship_playlists.json`.
//! OpenLP has no playlists and never reads the file.
//!
//! ```json
//! { "version": 1, "playlists": [
//!   { "id": "…", "name": "Before the service", "shuffle": false, "repeat": true,
//!     "tracks": [ { "id": "…", "path": "C:\\Music\\intro.mp3" } ] } ] }
//! ```
//!
//! A track is the file of a media library entry. Its path is kept, not the entry's id: OpenLP
//! gives a new id to a file that is added again.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use super::sidecar::Sidecar;

pub const FILE_NAME: &str = "openworship_playlists.json";
const MAX_PLAYLISTS: usize = 200;
const MAX_TRACKS: usize = 1000;
const MAX_NAME: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub path: String,
}

impl Track {
    /// The file's name, for a path from Windows or from here.
    pub fn name(&self) -> &str {
        self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub repeat: bool,
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// What a later version keeps here stays when this one saves.
    #[serde(flatten)]
    other: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistsFile {
    #[serde(default = "version_1")]
    pub version: u32,
    #[serde(default)]
    pub playlists: Vec<Playlist>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

impl Default for PlaylistsFile {
    fn default() -> Self {
        Self { version: 1, playlists: Vec::new(), other: Map::new() }
    }
}

fn version_1() -> u32 {
    1
}

/// What to change in a playlist; `None` leaves it as it is.
#[derive(Debug, Default, Deserialize)]
pub struct Changes {
    pub name: Option<String>,
    pub shuffle: Option<bool>,
    pub repeat: Option<bool>,
    /// The ids of the tracks to keep, in their new order.
    pub tracks: Option<Vec<String>>,
}

pub struct Playlists {
    file: Sidecar<PlaylistsFile>,
    version: AtomicU64,
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..12].to_string()
}

fn clean_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    (!name.is_empty()).then_some(name)
}

impl Playlists {
    pub fn open(data_dir: &Path) -> Self {
        Self { file: Sidecar::open(data_dir, FILE_NAME), version: AtomicU64::new(0) }
    }

    pub fn reload(&self) {
        self.file.reload();
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    /// Goes up with every change, so the consoles know when to read the lists again.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }

    pub fn list(&self) -> Vec<Playlist> {
        self.file.read(|f| f.playlists.clone())
    }

    pub fn get(&self, id: &str) -> Option<Playlist> {
        self.file.read(|f| f.playlists.iter().find(|p| p.id == id).cloned())
    }

    fn update(&self, f: impl FnOnce(&mut PlaylistsFile) -> bool) -> Result<bool> {
        let changed = self.file.update(f)?;
        if changed {
            self.version.fetch_add(1, Ordering::SeqCst);
        }
        Ok(changed)
    }

    /// A new, empty playlist; its id. `None` without a name, or with too many already.
    pub fn create(&self, name: &str) -> Result<Option<String>> {
        let Some(name) = clean_name(name) else { return Ok(None) };
        let id = new_id();
        let made = self.update(|f| {
            let room = f.playlists.len() < MAX_PLAYLISTS;
            if room {
                f.playlists.push(Playlist { id: id.clone(), name, ..Default::default() });
            }
            room
        })?;
        Ok(made.then_some(id))
    }

    pub fn change(&self, id: &str, c: Changes) -> Result<bool> {
        self.update(|f| {
            let Some(p) = f.playlists.iter_mut().find(|p| p.id == id) else { return false };
            let before = p.clone();
            if let Some(name) = c.name.as_deref().and_then(clean_name) {
                p.name = name;
            }
            p.shuffle = c.shuffle.unwrap_or(p.shuffle);
            p.repeat = c.repeat.unwrap_or(p.repeat);
            if let Some(ids) = c.tracks {
                let mut left = std::mem::take(&mut p.tracks);
                for id in ids {
                    if let Some(i) = left.iter().position(|t| t.id == id) {
                        p.tracks.push(left.remove(i));
                    }
                }
            }
            *p != before
        })
    }

    pub fn delete(&self, id: &str) -> Result<bool> {
        self.update(|f| {
            let n = f.playlists.len();
            f.playlists.retain(|p| p.id != id);
            f.playlists.len() != n
        })
    }

    /// Add files at the end. The same file may be in the list twice.
    pub fn add_tracks(&self, id: &str, paths: Vec<String>) -> Result<bool> {
        self.update(|f| {
            let Some(p) = f.playlists.iter_mut().find(|p| p.id == id) else { return false };
            let before = p.tracks.len();
            p.tracks.extend(paths.into_iter().map(|path| Track { id: new_id(), path }));
            p.tracks.truncate(MAX_TRACKS);
            p.tracks.len() != before
        })
    }
}

/// The order to play `tracks` in. Shuffled: at random, or, when the list is already playing in the
/// order `now` (track ids), as it is with what is new in it at the end.
pub fn play_order(tracks: Vec<Track>, shuffle: bool, now: Option<&[String]>) -> Vec<Track> {
    if !shuffle {
        return tracks;
    }
    let mut keyed: Vec<_> = tracks
        .into_iter()
        .map(|t| {
            let place = now.map_or(0, |ids| ids.iter().position(|id| *id == t.id).unwrap_or(usize::MAX));
            (place, uuid::Uuid::new_v4(), t)
        })
        .collect();
    keyed.sort_by_key(|(place, random, _)| (*place, *random));
    keyed.into_iter().map(|(_, _, t)| t).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(p: &Playlist) -> Vec<&str> {
        p.tracks.iter().map(Track::name).collect()
    }

    #[test]
    fn playlists_are_made_changed_and_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let store = Playlists::open(dir.path());
        assert!(store.create("  ").unwrap().is_none());
        assert_eq!(store.version(), 0);
        let id = store.create(" Преди службата \n").unwrap().unwrap();
        assert_eq!(store.version(), 1);
        store.add_tracks(&id, vec![r"C:\Music\a.mp3".into(), "/music/b.ogg".into(), "/music/c.mp3".into()]).unwrap();
        let p = Playlists::open(dir.path()).get(&id).unwrap();
        assert_eq!(p.name, "Преди службата");
        assert_eq!(names(&p), ["a.mp3", "b.ogg", "c.mp3"]);

        // Reorder and take one out; unknown ids and one named twice add nothing.
        let t: Vec<String> = p.tracks.iter().map(|t| t.id.clone()).collect();
        let order = vec![t[2].clone(), "x".into(), t[0].clone(), t[2].clone()];
        assert!(store.change(&id, Changes { tracks: Some(order), repeat: Some(true), ..Default::default() }).unwrap());
        assert!(!store.change(&id, Changes { repeat: Some(true), name: Some(" ".into()), ..Default::default() }).unwrap());
        let p = Playlists::open(dir.path()).get(&id).unwrap();
        assert_eq!(names(&p), ["c.mp3", "a.mp3"]);
        assert!(p.repeat && !p.shuffle && p.name == "Преди службата");

        assert!(!store.delete("x").unwrap());
        assert!(store.delete(&id).unwrap());
        assert!(Playlists::open(dir.path()).list().is_empty());
    }

    #[test]
    fn what_a_later_version_wrote_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, r#"{"version":1,"colour":"x","playlists":[{"id":"a","name":"A","gain":-3}]}"#).unwrap();
        Playlists::open(dir.path()).change("a", Changes { shuffle: Some(true), ..Default::default() }).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((v["colour"].as_str(), v["playlists"][0]["gain"].as_i64()), (Some("x"), Some(-3)));
        assert_eq!(v["playlists"][0]["shuffle"], true);
    }

    #[test]
    fn shuffles_once_and_keeps_that_order_while_it_plays() {
        let tracks: Vec<Track> = (0..50).map(|i| Track { id: i.to_string(), path: format!("{i}.mp3") }).collect();
        assert_eq!(play_order(tracks.clone(), false, None), tracks);
        let mixed = play_order(tracks.clone(), true, None);
        assert_ne!(mixed, tracks);
        let mut sorted = mixed.clone();
        sorted.sort_by_key(|t| t.id.parse::<u32>().unwrap());
        assert_eq!(sorted, tracks, "each of them once");
        // One gone, one new: the others stay where they were.
        let now: Vec<String> = mixed.iter().map(|t| t.id.clone()).collect();
        let mut edited = tracks[1..].to_vec();
        edited.insert(0, Track { id: "new".into(), path: "new.mp3".into() });
        let again: Vec<String> = play_order(edited, true, Some(&now)).into_iter().map(|t| t.id).collect();
        let mut expected: Vec<String> = now.into_iter().filter(|i| i != "0").collect();
        expected.push("new".into());
        assert_eq!(again, expected);
    }
}
