//! Team notes on slides ("band repeats the chorus twice"): shown to the operator (Preview, Live,
//! slide grids) and on /stage, never on the projector or OBS. Kept in
//! `<Data>/openworship_slide_notes.json`; OpenLP never reads it.
//!
//! A note is keyed by what the slide is, so it follows it:
//! - a library song: song id + OpenLP verse key ("v1", "c1"), so the note is on that verse in
//!   every arrangement and every service;
//! - a custom slide: custom id + slide index;
//! - anything else (Bible passages, pictures, presentations, media, songs that came with a
//!   service file and aren't in the library): service item id + slide index. These also travel
//!   in the .osz (header key `openworship_slide_notes`, which OpenLP ignores).
//!
//! ```json
//! { "version": 1,
//!   "songs": { "336": { "c1": "Band repeats the chorus twice" } },
//!   "custom": { "5": { "0": "Lights down" } },
//!   "items": { "6f1c…": { "2": "Pastor reads this one" } } }
//! ```

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use super::sidecar::Sidecar;
use crate::model::{ServiceItem, ServiceItemKind};

pub const FILE_NAME: &str = "openworship_slide_notes.json";
/// A note is short: one line under the slide.
pub const MAX_CHARS: usize = 200;
/// The .osz service item header key.
pub const OSZ_HEADER_KEY: &str = "openworship_slide_notes";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotesFile {
    #[serde(default = "version_1")]
    pub version: u32,
    /// `songs.id` -> OpenLP verse key (lower case) -> note.
    #[serde(default)]
    pub songs: BTreeMap<i64, BTreeMap<String, String>>,
    /// `custom_slide.id` -> slide index (0-based) -> note.
    #[serde(default)]
    pub custom: BTreeMap<i64, BTreeMap<usize, String>>,
    /// Service item id -> slide index -> note.
    #[serde(default)]
    pub items: BTreeMap<String, BTreeMap<usize, String>>,
}

impl Default for NotesFile {
    fn default() -> Self {
        Self { version: 1, songs: BTreeMap::new(), custom: BTreeMap::new(), items: BTreeMap::new() }
    }
}

impl NotesFile {
    fn is_empty(&self) -> bool {
        self.songs.is_empty() && self.custom.is_empty() && self.items.is_empty()
    }

    fn get(&self, key: &NoteKey) -> Option<&String> {
        match key {
            NoteKey::Song { song_id, verse } => self.songs.get(song_id)?.get(verse),
            NoteKey::Custom { custom_id, slide } => self.custom.get(custom_id)?.get(slide),
            NoteKey::Item { item_id, slide } => self.items.get(item_id)?.get(slide),
        }
    }

    /// Set (or with an empty note, remove) one note. Returns whether anything changed.
    fn put(&mut self, key: &NoteKey, note: String) -> bool {
        fn put_in<K: Ord + Clone, S: Ord + Clone>(map: &mut BTreeMap<K, BTreeMap<S, String>>, k: &K, s: &S, note: String) -> bool {
            if note.is_empty() {
                let Some(inner) = map.get_mut(k) else { return false };
                let removed = inner.remove(s).is_some();
                if inner.is_empty() {
                    map.remove(k);
                }
                removed
            } else {
                let inner = map.entry(k.clone()).or_default();
                inner.insert(s.clone(), note.clone()) != Some(note)
            }
        }
        match key {
            NoteKey::Song { song_id, verse } => put_in(&mut self.songs, song_id, verse, note),
            NoteKey::Custom { custom_id, slide } => put_in(&mut self.custom, custom_id, slide, note),
            NoteKey::Item { item_id, slide } => put_in(&mut self.items, item_id, slide, note),
        }
    }
}

fn version_1() -> u32 {
    1
}

/// Where a slide's note is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteKey {
    Song { song_id: i64, verse: String },
    Custom { custom_id: i64, slide: usize },
    Item { item_id: String, slide: usize },
}

impl NoteKey {
    /// "song", "custom" or "item" (the console tells the operator how far the note reaches).
    pub fn scope(&self) -> &'static str {
        match self {
            NoteKey::Song { .. } => "song",
            NoteKey::Custom { .. } => "custom",
            NoteKey::Item { .. } => "item",
        }
    }
}

/// The key of slide `slide` of `item`; None when there is no such slide. Mirrored in
/// web/src/lib/slideNotes.js (noteScope).
pub fn key_for(item: &ServiceItem, slide: usize) -> Option<NoteKey> {
    let s = item.slides.get(slide)?;
    let verse = s.openlp_key.as_deref().map(str::trim).filter(|k| !k.is_empty());
    Some(match (item.kind, item.source_id, verse) {
        (ServiceItemKind::Song, Some(song_id), Some(v)) => NoteKey::Song { song_id, verse: v.to_lowercase() },
        (ServiceItemKind::Custom, Some(custom_id), _) => NoteKey::Custom { custom_id, slide: crate::own_words::first_place(item, slide) },
        _ => NoteKey::Item { item_id: item.id.clone(), slide: crate::own_words::first_place(item, slide) },
    })
}

/// A note as stored: one line, spaces collapsed, at most `MAX_CHARS` characters.
pub fn clean_note(raw: &str) -> String {
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line.chars().take(MAX_CHARS).collect::<String>().trim_end().to_string()
}

pub struct SlideNotes {
    file: Sidecar<NotesFile>,
}

impl SlideNotes {
    pub fn open(data_dir: &Path) -> Self {
        Self { file: Sidecar::open(data_dir, FILE_NAME) }
    }

    pub fn reload(&self) {
        self.file.reload();
    }

    pub fn get(&self, key: &NoteKey) -> Option<String> {
        self.file.read(|f| f.get(key).cloned())
    }

    /// Save a note (cleaned; empty removes it). Returns the note as saved.
    pub fn set(&self, key: &NoteKey, note: &str) -> Result<String> {
        let note = clean_note(note);
        let saved = note.clone();
        self.file.update(|f| f.put(key, note))?;
        Ok(saved)
    }

    /// Every slide's note for this item, by slide index (slides without one are left out).
    pub fn item_notes(&self, item: &ServiceItem) -> BTreeMap<usize, String> {
        self.file.read(|f| {
            let mut out = BTreeMap::new();
            if f.is_empty() {
                return out;
            }
            for i in 0..item.slides.len() {
                if let Some(n) = key_for(item, i).and_then(|k| f.get(&k).cloned()) {
                    out.insert(i, n);
                }
            }
            out
        })
    }

    /// Notes that came with a service file. Only slides kept by item (not library songs or
    /// custom slides, whose notes here are the ones that count) take them.
    pub fn import_item_notes(&self, item: &ServiceItem, notes: &BTreeMap<usize, String>) -> Result<()> {
        let keys: Vec<(NoteKey, String)> = notes
            .iter()
            .filter_map(|(&i, n)| match key_for(item, i)? {
                k @ NoteKey::Item { .. } => Some((k, clean_note(n))),
                _ => None,
            })
            .filter(|(_, n)| !n.is_empty())
            .collect();
        if keys.is_empty() {
            return Ok(());
        }
        self.file.update(|f| {
            let mut changed = false;
            for (k, n) in keys {
                changed |= f.put(&k, n);
            }
            changed
        })?;
        Ok(())
    }

    pub fn forget_song(&self, song_id: i64) -> Result<bool> {
        self.file.update(|f| f.songs.remove(&song_id).is_some())
    }

    pub fn forget_custom(&self, custom_id: i64) -> Result<bool> {
        self.file.update(|f| f.custom.remove(&custom_id).is_some())
    }

    /// Forget notes of songs and custom slides that are gone (each list `None` = that library
    /// could not be read or looks empty: keep its notes) and of service items that are no longer
    /// in the service, Preview or Live (`keep_items`; `None` = leave them). Returns how many
    /// entries went.
    pub fn prune(&self, songs: Option<&HashSet<i64>>, custom: Option<&HashSet<i64>>, keep_items: Option<&HashSet<String>>) -> usize {
        if !self.file.readable() {
            return 0;
        }
        let mut gone = 0;
        let result = self.file.update(|f| {
            let before = f.songs.len() + f.custom.len() + f.items.len();
            if let Some(ids) = songs {
                f.songs.retain(|id, _| ids.contains(id));
            }
            if let Some(ids) = custom {
                f.custom.retain(|id, _| ids.contains(id));
            }
            if let Some(keep) = keep_items {
                f.items.retain(|id, _| keep.contains(id));
            }
            gone = before - (f.songs.len() + f.custom.len() + f.items.len());
            gone > 0
        });
        match result {
            Ok(_) => gone,
            Err(e) => {
                tracing::warn!("Slide notes: could not prune: {e:#}");
                0
            }
        }
    }

    /// Song ids that have notes (for pruning).
    pub fn song_ids(&self) -> Vec<i64> {
        self.file.read(|f| f.songs.keys().copied().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SectionType, Slide};

    fn slide(key: Option<&str>) -> Slide {
        Slide {
            id: "s".into(),
            tag: "V1".into(),
            openlp_key: key.map(String::from),
            section_type: SectionType::Verse,
            text: "x".into(),
            raw_text: "x".into(),
            footer: None,
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        }
    }

    fn item(id: &str, kind: ServiceItemKind, source_id: Option<i64>, keys: &[Option<&str>]) -> ServiceItem {
        ServiceItem {
            id: id.into(),
            kind,
            title: "t".into(),
            subtitle: None,
            slides: keys.iter().map(|k| slide(*k)).collect(),
            notes: String::new(),
            theme_name: None,
            source_id,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            play: Default::default(),
            web: None,
            own_words: false,
        }
    }

    #[test]
    fn keys_follow_what_the_slide_is() {
        let song = item("a", ServiceItemKind::Song, Some(336), &[Some("V1"), Some("c1")]);
        assert_eq!(key_for(&song, 0), Some(NoteKey::Song { song_id: 336, verse: "v1".into() }));
        assert_eq!(key_for(&song, 2), None);
        let custom = item("b", ServiceItemKind::Custom, Some(5), &[Some("custom1"), Some("custom2")]);
        assert_eq!(key_for(&custom, 1), Some(NoteKey::Custom { custom_id: 5, slide: 1 }));
        // A song that came with a service file (not in the library) and a Bible passage: by item.
        let loose = item("c", ServiceItemKind::Song, None, &[Some("v1")]);
        assert_eq!(key_for(&loose, 0), Some(NoteKey::Item { item_id: "c".into(), slide: 0 }));
        let bible = item("d", ServiceItemKind::Bible, None, &[None, None]);
        assert_eq!(key_for(&bible, 1).unwrap().scope(), "item");
    }

    #[test]
    fn notes_are_one_short_line() {
        assert_eq!(clean_note("  band\n repeats   the chorus\ttwice "), "band repeats the chorus twice");
        assert_eq!(clean_note("   "), "");
        assert_eq!(clean_note(&"я".repeat(500)).chars().count(), MAX_CHARS);
    }

    #[test]
    fn a_song_note_is_on_that_verse_in_every_arrangement() {
        let dir = tempfile::tempdir().unwrap();
        let notes = SlideNotes::open(dir.path());
        let a = item("a", ServiceItemKind::Song, Some(336), &[Some("v1"), Some("c1"), Some("v2"), Some("c1")]);
        notes.set(&key_for(&a, 1).unwrap(), "Band repeats the chorus twice").unwrap();
        assert_eq!(
            notes.item_notes(&a),
            BTreeMap::from([(1, "Band repeats the chorus twice".to_string()), (3, "Band repeats the chorus twice".to_string())])
        );
        // Another arrangement (chorus first), another service item id: the same note.
        let b = item("other", ServiceItemKind::Song, Some(336), &[Some("c1"), Some("v1")]);
        assert_eq!(notes.item_notes(&b).get(&0).map(String::as_str), Some("Band repeats the chorus twice"));
        // Survives a restart; an empty note removes it and leaves no empty entries.
        let again = SlideNotes::open(dir.path());
        assert_eq!(again.item_notes(&b).len(), 1);
        again.set(&key_for(&b, 0).unwrap(), "  ").unwrap();
        assert!(again.item_notes(&a).is_empty());
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["songs"], serde_json::json!({}));
    }

    #[test]
    fn service_file_notes_only_fill_item_slides() {
        let dir = tempfile::tempdir().unwrap();
        let notes = SlideNotes::open(dir.path());
        let bible = item("b1", ServiceItemKind::Bible, None, &[None, None, None]);
        let song = item("s1", ServiceItemKind::Song, Some(12), &[Some("v1")]);
        let from_osz = BTreeMap::from([(0, "Read slowly".to_string()), (7, "no such slide".to_string())]);
        notes.import_item_notes(&bible, &from_osz).unwrap();
        notes.import_item_notes(&song, &BTreeMap::from([(0, "from another church".to_string())])).unwrap();
        assert_eq!(notes.item_notes(&bible), BTreeMap::from([(0, "Read slowly".to_string())]));
        assert!(notes.item_notes(&song).is_empty(), "library songs keep this library's notes");
    }

    #[test]
    fn pruning_forgets_deleted_songs_and_items_no_longer_used() {
        let dir = tempfile::tempdir().unwrap();
        let notes = SlideNotes::open(dir.path());
        notes.set(&NoteKey::Song { song_id: 1, verse: "v1".into() }, "a").unwrap();
        notes.set(&NoteKey::Song { song_id: 2, verse: "v1".into() }, "b").unwrap();
        notes.set(&NoteKey::Custom { custom_id: 9, slide: 0 }, "c").unwrap();
        notes.set(&NoteKey::Item { item_id: "kept".into(), slide: 0 }, "d").unwrap();
        notes.set(&NoteKey::Item { item_id: "old".into(), slide: 0 }, "e").unwrap();
        let keep: HashSet<String> = ["kept".to_string()].into();
        // Custom library unreadable: its notes stay.
        assert_eq!(notes.prune(Some(&[1].into()), None, Some(&keep)), 2);
        assert_eq!(notes.song_ids(), vec![1]);
        assert!(notes.get(&NoteKey::Custom { custom_id: 9, slide: 0 }).is_some());
        assert!(notes.get(&NoteKey::Item { item_id: "old".into(), slide: 0 }).is_none());
        assert_eq!(notes.prune(Some(&[1].into()), Some(&HashSet::new()), None), 1);
    }
}
