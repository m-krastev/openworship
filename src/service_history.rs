//! Undo and redo for the service list (adding, removing, moving, themes, notes, auto-play, New,
//! Open, Planning Center). Separate from "Undo live": nothing here touches what is on the
//! projector, only the list and the mark of which row is live.
//!
//! A step holds only what it takes to go back: the items that left the list (moved here, not
//! copied), or the one field that changed. Undo and redo are the same operation: applying a
//! change gives the change that takes it back.

use std::collections::VecDeque;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::model::{AutoPlay, PlayChoices, ServiceItem};

/// How many steps can be undone.
const MAX_STEPS: usize = 50;
/// Slides held by removed items in all steps together (roughly 1 kB each): a few big services
/// opened one after the other don't fill the memory of an old laptop. The last step always stays.
const MAX_SLIDES: usize = 4000;
/// Titles in the snapshot are for a tooltip.
const MAX_TITLE: usize = 60;

/// What a step did, for "Undo: remove "Title"" in the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Add,
    Remove,
    Move,
    Theme,
    Note,
    AutoPlay,
    /// "Audio only" or "Loop" of a video or audio.
    Play,
    /// A web page's address or title, or words changed for this service only.
    Edit,
    /// New Service.
    New,
    /// A service file opened.
    Open,
    /// A new service from a template.
    Template,
    /// Planning Center items.
    Pco,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepLabel {
    pub what: StepKind,
    /// The item's title; empty for steps that are about the whole service.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// A change to the list. Indexes are good because every change to the list's order goes through
/// [`ServiceHistory`].
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// `len` items at `at` give way to `items`.
    Splice { at: usize, len: usize, items: Vec<ServiceItem> },
    Move { from: usize, to: usize },
    Theme { at: usize, theme: Option<String> },
    Notes { at: usize, notes: String },
    AutoPlay { at: usize, auto_play: AutoPlay },
    Play { at: usize, play: PlayChoices },
    /// Another version of the same item.
    Item { at: usize, item: Box<ServiceItem> },
}

impl Change {
    /// Where the item at `row` is after this change; None when it is gone.
    fn follow(&self, row: usize) -> Option<usize> {
        match self {
            Change::Splice { at, len, items } => match row {
                r if r < *at => Some(r),
                r if r < at + len => None,
                r => Some(r - len + items.len()),
            },
            Change::Move { from, to } => Some(match row {
                r if r == *from => *to,
                r if r > *from && r <= *to => r - 1,
                r if r < *from && r >= *to => r + 1,
                r => r,
            }),
            _ => Some(row),
        }
    }

    /// Do it, and return the change that undoes it.
    fn apply(self, service: &mut Vec<ServiceItem>) -> Change {
        match self {
            Change::Splice { at, len, items } => {
                let at = at.min(service.len());
                let end = (at + len).min(service.len());
                let added = items.len();
                let items = service.splice(at..end, items).collect();
                Change::Splice { at, len: added, items }
            }
            Change::Move { from, to } => {
                if from < service.len() && to < service.len() {
                    let item = service.remove(from);
                    service.insert(to, item);
                }
                Change::Move { from: to, to: from }
            }
            Change::Theme { at, mut theme } => {
                if let Some(item) = service.get_mut(at) {
                    std::mem::swap(&mut item.theme_name, &mut theme);
                }
                Change::Theme { at, theme }
            }
            Change::Notes { at, mut notes } => {
                if let Some(item) = service.get_mut(at) {
                    std::mem::swap(&mut item.notes, &mut notes);
                }
                Change::Notes { at, notes }
            }
            Change::AutoPlay { at, mut auto_play } => {
                if let Some(item) = service.get_mut(at) {
                    std::mem::swap(&mut item.auto_play, &mut auto_play);
                }
                Change::AutoPlay { at, auto_play }
            }
            Change::Play { at, mut play } => {
                if let Some(item) = service.get_mut(at) {
                    std::mem::swap(&mut item.play, &mut play);
                }
                Change::Play { at, play }
            }
            Change::Item { at, mut item } => {
                if let Some(now) = service.get_mut(at) {
                    std::mem::swap(now, &mut *item);
                }
                Change::Item { at, item }
            }
        }
    }

    fn slides(&self) -> usize {
        match self {
            Change::Splice { items, .. } => items.iter().map(|i| i.slides.len().max(1)).sum(),
            _ => 0,
        }
    }
}

#[derive(Debug)]
struct Step {
    label: StepLabel,
    change: Change,
    /// The state of the list this step leads to.
    rev: u64,
    /// For steps that swap the whole service: what counts as saved there.
    saved: Option<Option<u64>>,
    /// `layout` when the items in `change` were put away.
    layout: u64,
}

/// The steps of the current run (not kept over a restart), and whether the list is saved.
#[derive(Debug)]
pub struct ServiceHistory {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// Which state the list is in; every change makes a new one.
    rev: u64,
    last_rev: u64,
    /// The state that is in the service file.
    saved: Option<u64>,
    /// Counts the times Bible passages were laid out anew for other settings.
    layout: u64,
}

impl ServiceHistory {
    pub fn new(modified: bool) -> Self {
        Self { undo: VecDeque::new(), redo: Vec::new(), rev: 0, last_rev: 0, saved: (!modified).then_some(0), layout: 0 }
    }

    /// The service differs from the file it was opened from or last saved to.
    pub fn modified(&self) -> bool {
        self.saved != Some(self.rev)
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.rev);
    }

    pub fn undo_label(&self) -> Option<StepLabel> {
        self.undo.back().map(|s| s.label.clone())
    }

    pub fn redo_label(&self) -> Option<StepLabel> {
        self.redo.last().map(|s| s.label.clone())
    }

    /// Change the list. `title` is the item it is about.
    pub fn change(&mut self, service: &mut Vec<ServiceItem>, active: &mut Option<usize>, what: StepKind, title: &str, change: Change) {
        *active = active.and_then(|row| change.follow(row));
        self.record(service, what, title, change, None);
    }

    /// Another service in place of this one. `saved`: it is as in its file (not "unsaved").
    pub fn replace(&mut self, service: &mut Vec<ServiceItem>, active: &mut Option<usize>, what: StepKind, items: Vec<ServiceItem>, saved: bool) {
        *active = None;
        let was = self.saved;
        let change = Change::Splice { at: 0, len: service.len(), items };
        self.record(service, what, "", change, Some(was));
        self.saved = saved.then_some(self.rev);
    }

    fn record(&mut self, service: &mut Vec<ServiceItem>, what: StepKind, title: &str, change: Change, saved: Option<Option<u64>>) {
        let label = StepLabel { what, title: short(title) };
        let step = Step { label, change: change.apply(service), rev: self.rev, saved, layout: self.layout };
        self.last_rev += 1;
        self.rev = self.last_rev;
        self.redo.clear();
        self.undo.push_back(step);
        let mut slides: usize = self.undo.iter().map(|s| s.change.slides()).sum();
        while self.undo.len() > 1 && (self.undo.len() > MAX_STEPS || slides > MAX_SLIDES) {
            slides -= self.undo.pop_front().map_or(0, |s| s.change.slides());
        }
    }

    /// Take back the last step. `live_id`: the item on the projector, whose row gets the live
    /// mark. Returns the rows whose Bible passages must be laid out anew (empty: none), or None
    /// when there was nothing to undo.
    pub fn undo(&mut self, service: &mut Vec<ServiceItem>, active: &mut Option<usize>, live_id: Option<&str>) -> Option<Range<usize>> {
        let step = self.undo.pop_back()?;
        let (back, rows) = self.step(step, service, active, live_id);
        self.redo.push(back);
        Some(rows)
    }

    /// Do the last undone step again (see [`Self::undo`]).
    pub fn redo(&mut self, service: &mut Vec<ServiceItem>, active: &mut Option<usize>, live_id: Option<&str>) -> Option<Range<usize>> {
        let step = self.redo.pop()?;
        let (back, rows) = self.step(step, service, active, live_id);
        self.undo.push_back(back);
        Some(rows)
    }

    fn step(&mut self, step: Step, service: &mut Vec<ServiceItem>, active: &mut Option<usize>, live_id: Option<&str>) -> (Step, Range<usize>) {
        let followed = active.and_then(|row| step.change.follow(row));
        let rows = match &step.change {
            Change::Splice { at, items, .. } if step.layout != self.layout => *at..at + items.len(),
            // How a passage breaks into slides depends on its theme.
            Change::Theme { at, .. } => *at..at + 1,
            _ => 0..0,
        };
        let back = Step {
            label: step.label,
            change: step.change.apply(service),
            rev: self.rev,
            saved: step.saved.map(|_| self.saved),
            layout: self.layout,
        };
        self.rev = step.rev;
        if let Some(saved) = step.saved {
            self.saved = saved;
        }
        let is_live = |row: usize| live_id.is_some() && service.get(row).map(|i| i.id.as_str()) == live_id;
        *active = match followed {
            Some(row) if is_live(row) => Some(row),
            _ => (0..service.len()).find(|&row| is_live(row)).or(followed),
        };
        (back, rows)
    }

    /// The items put away, so an edited song doesn't come back with its old words.
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut ServiceItem> {
        self.undo.iter_mut().chain(self.redo.iter_mut()).flat_map(|s| match &mut s.change {
            Change::Splice { items, .. } => items.as_mut_slice(),
            Change::Item { item, .. } => std::slice::from_mut(&mut **item),
            _ => &mut [],
        })
    }

    /// A theme was renamed: undoing a theme change must not bring the old name back.
    pub fn theme_renamed(&mut self, old: &str, new: &str) {
        for step in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            if let Change::Theme { theme, .. } = &mut step.change
                && theme.as_deref() == Some(old)
            {
                *theme = Some(new.to_string());
            }
        }
        for item in self.items_mut().filter(|i| i.theme_name.as_deref() == Some(old)) {
            item.theme_name = Some(new.to_string());
        }
    }

    /// The Bible passages in the service were laid out anew: those put away before are, too,
    /// when they come back.
    pub fn layout_changed(&mut self) {
        self.layout += 1;
    }
}

fn short(title: &str) -> String {
    if title.chars().count() <= MAX_TITLE {
        return title.to_string();
    }
    let cut: String = title.chars().take(MAX_TITLE - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Row;

    fn item(id: &str) -> ServiceItem {
        serde_json::from_value(serde_json::json!({ "id": id, "kind": "custom", "title": id, "slides": [] })).unwrap()
    }

    struct List {
        h: ServiceHistory,
        service: Vec<ServiceItem>,
        active: Option<usize>,
        live: Option<String>,
    }

    impl List {
        fn new(ids: &str) -> Self {
            Self { h: ServiceHistory::new(false), service: ids.chars().map(|c| item(&c.to_string())).collect(), active: None, live: None }
        }
        fn live(mut self, row: usize) -> Self {
            self.active = Some(row);
            self.live = Some(self.service[row].id.clone());
            self
        }
        fn ids(&self) -> String {
            self.service.iter().map(|i| i.id.as_str()).collect()
        }
        fn active_id(&self) -> &str {
            self.active.map_or("-", |r| &self.service[r].id)
        }
        fn do_(&mut self, what: StepKind, change: Change) {
            self.h.change(&mut self.service, &mut self.active, what, "x", change);
        }
        fn undo(&mut self) -> bool {
            self.h.undo(&mut self.service, &mut self.active, self.live.as_deref()).is_some()
        }
        fn redo(&mut self) -> bool {
            self.h.redo(&mut self.service, &mut self.active, self.live.as_deref()).is_some()
        }
    }

    fn remove(at: usize) -> Change {
        Change::Splice { at, len: 1, items: Vec::new() }
    }

    #[test]
    fn the_live_mark_follows_its_item_through_every_change_and_back() {
        let changes = [
            Change::Splice { at: 0, len: 0, items: vec![item("n")] },
            Change::Splice { at: 4, len: 0, items: vec![item("n")] },
            remove(0),
            remove(3),
            Change::Move { from: 0, to: 3 },
            Change::Move { from: 3, to: 0 },
            Change::Move { from: 1, to: 2 },
            Change::Move { from: 2, to: 0 },
        ];
        for change in changes {
            let mut l = List::new("abcd").live(1);
            l.do_(StepKind::Move, change.clone());
            let after = l.ids();
            assert_ne!(after, "abcd");
            assert_eq!(l.active_id(), "b", "{change:?}");
            assert!(l.undo());
            assert_eq!((l.ids().as_str(), l.active_id()), ("abcd", "b"), "undo {change:?}");
            assert!(l.redo());
            assert_eq!((l.ids(), l.active_id()), (after, "b"), "redo {change:?}");
        }
    }

    #[test]
    fn removing_the_live_item_and_undoing_marks_it_again() {
        let mut l = List::new("abc").live(1);
        l.do_(StepKind::Remove, remove(1));
        assert_eq!(l.active, None);
        l.undo();
        assert_eq!((l.ids().as_str(), l.active), ("abc", Some(1)));
        // Something else went live meanwhile: the mark is on that, or on nothing.
        l.redo();
        l.live = Some("not in the list".into());
        l.undo();
        assert_eq!((l.ids().as_str(), l.active), ("abc", None));
    }

    #[test]
    fn replacing_the_service_comes_back_whole_with_its_mark_and_its_star() {
        let mut l = List::new("abc").live(2);
        l.do_(StepKind::Note, Change::Notes { at: 0, notes: "hush".into() });
        l.h.replace(&mut l.service, &mut l.active, StepKind::New, Vec::new(), true);
        assert_eq!((l.ids().as_str(), l.active, l.h.modified()), ("", None, false));
        l.do_(StepKind::Add, Change::Splice { at: 0, len: 0, items: vec![item("z")] });
        l.h.mark_saved();
        l.undo();
        assert!(l.h.modified(), "the new service was saved with z in it");
        l.undo();
        assert_eq!((l.ids().as_str(), l.active_id(), l.service[0].notes.as_str()), ("abc", "c", "hush"));
        assert!(l.h.modified(), "the note was never saved");
        l.undo();
        assert_eq!(l.service[0].notes, "");
        assert!(!l.h.modified(), "back to what is in the file");
        for _ in 0..3 {
            assert!(l.redo());
        }
        assert_eq!(l.ids(), "z");
        assert!(!l.h.modified(), "forward to what is in the other file");
        assert!(!l.redo());
    }

    #[test]
    fn a_service_that_starts_unsaved_stays_unsaved() {
        let mut l = List::new("ab");
        l.h = ServiceHistory::new(true);
        l.do_(StepKind::Remove, remove(0));
        l.undo();
        assert!(l.h.modified());
        l.h.replace(&mut l.service, &mut l.active, StepKind::Template, vec![item("t")], false);
        assert!(l.h.modified(), "a service from a template is in no file");
    }

    #[test]
    fn a_new_change_ends_redo() {
        let mut l = List::new("ab");
        l.do_(StepKind::Remove, remove(0));
        l.undo();
        assert!(l.h.redo_label().is_some());
        l.do_(StepKind::Move, Change::Move { from: 0, to: 1 });
        assert_eq!(l.h.redo_label(), None);
        assert_eq!(l.h.undo_label().unwrap().what, StepKind::Move);
    }

    #[test]
    fn the_history_is_bounded() {
        let mut l = List::new("");
        for i in 0..200 {
            l.do_(StepKind::Add, Change::Splice { at: i, len: 0, items: vec![item("a")] });
        }
        let mut n = 0;
        while l.undo() {
            n += 1;
        }
        assert_eq!((n, l.service.len()), (MAX_STEPS, 200 - MAX_STEPS));

        // Big services: fewer steps, but always the last one.
        let slide = serde_json::json!({ "id": "s", "tag": "1", "openlp_key": null, "section_type": "other", "text": "", "raw_text": "",
                                        "footer": null, "verse_ref": null, "bible_meta": null });
        let mut big = item("big");
        big.slides = vec![serde_json::from_value(slide).unwrap(); MAX_SLIDES * 2 / 3];
        let mut l = List::new("");
        for _ in 0..5 {
            l.h.replace(&mut l.service, &mut l.active, StepKind::Open, vec![big.clone()], true);
        }
        assert_eq!(l.h.undo.iter().map(|s| s.change.slides()).sum::<usize>(), MAX_SLIDES * 2 / 3);
        big.slides.extend(big.slides.clone());
        l.h.replace(&mut l.service, &mut l.active, StepKind::Open, vec![big], true);
        l.h.replace(&mut l.service, &mut l.active, StepKind::New, Vec::new(), true);
        assert!(l.undo() && l.service.len() == 1, "New Service can always be undone");
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(short("Песен"), "Песен");
        let s = short(&"дълго ".repeat(40));
        assert!(s.chars().count() <= MAX_TITLE && s.ends_with('…'), "{s}");
    }

    // --- The same through the server ---

    use crate::extras_tests::{env, phone_logged_in, send};
    use axum::http::StatusCode;

    #[tokio::test]
    async fn undo_never_changes_what_is_live() {
        let e = env();
        let song = |id| e.state.db.songs.get_service_item(id).unwrap().unwrap();
        e.state.service_add(song(12));
        e.state.service_add(song(336));
        e.state.service_select(1, true);
        e.state.live_select_slide(2);
        let live = e.state.snapshot().layers;
        e.state.service_set_notes(1, "x".into());
        e.state.apply_theme_to_target("service", Some(1.into()), Some("Син".into()));
        e.state.service_set_auto_play(1, AutoPlay { mode: crate::model::AutoPlayMode::Loop, interval_secs: 5 });
        e.state.service_move(0, 1);
        e.state.service_remove(0);
        e.state.service_clear();
        for redo in [false, true, false] {
            while (if redo { e.state.snapshot().service_redo } else { e.state.snapshot().service_undo }).is_some() {
                let s = e.state.service_undo(redo);
                assert_eq!(s.layers, live);
                assert_eq!(s.preview, Default::default());
                let marked = s.active_service_index.map(|i| s.service[i].id.clone());
                let there = s.service.iter().find(|i| Some(&i.id) == live.slide.item.as_ref().map(|l| &l.id)).map(|i| i.id.clone());
                assert_eq!(marked, there);
            }
        }
        assert!(e.state.snapshot().service.is_empty());
        assert!(e.state.snapshot().can_undo, "Undo live has its own steps");
        // A step that changes nothing is no step.
        e.state.service_add(song(12));
        let before = e.state.snapshot().service_undo;
        e.state.service_set_notes(0, String::new());
        e.state.service_move(0, 0);
        e.state.service_remove(7);
        e.state.apply_theme_to_target("service", Some(0.into()), None);
        assert_eq!(e.state.snapshot().service_undo, before);
    }

    #[tokio::test]
    async fn a_song_corrected_meanwhile_comes_back_corrected() {
        let e = env();
        e.state.service_add(e.state.db.songs.get_service_item(336).unwrap().unwrap());
        e.state.apply_theme_to_target("service", Some(0.into()), Some("Стара".into()));
        e.state.service_set_notes(0, "x".into());
        e.state.service_remove(0);
        let mut song = e.state.db.songs.get_editable(336).unwrap().unwrap();
        song.verses.iter_mut().find(|v| v.verse_type == "c").unwrap().raw_text = "Поправен припев".into();
        song.theme_name = Some("Стара".into());
        e.state.db.songs.save_song(&song).unwrap();
        e.state.refresh_song_everywhere(336);
        e.state.theme_renamed("Стара", "Нова");
        let s = e.state.service_undo(false);
        assert_eq!(s.service[0].slides[1].text, "Поправен припев");
        assert_eq!(s.service[0].theme_name.as_deref(), Some("Нова"));
        e.state.service_undo(false);
        e.state.service_undo(false);
        assert_eq!(e.state.snapshot().service[0].theme_name, None);
        assert_eq!(e.state.service_undo(true).service[0].theme_name.as_deref(), Some("Нова"));
    }

    #[tokio::test]
    async fn a_phone_can_undo_and_the_snapshot_stays_small() {
        let e = env();
        assert!(!serde_json::to_string(&e.state.snapshot()).unwrap().contains("service_undo"));
        e.state.service_add(e.state.db.songs.get_service_item(12).unwrap().unwrap());
        assert_eq!(send(&e, [192, 168, 1, 50], "POST", "/api/service/remove/0", None, None).await.status, StatusCode::OK);
        let cookie = phone_logged_in(&e).await;
        // With a password set, only devices that logged in.
        assert_eq!(send(&e, [192, 168, 1, 51], "POST", "/api/service/undo", None, None).await.status, StatusCode::UNAUTHORIZED);
        let s = send(&e, [192, 168, 1, 50], "POST", "/api/service/undo", Some(&cookie), None).await.json();
        assert_eq!(s["service"].as_array().unwrap().len(), 1);
        assert_eq!(s["service_undo"], serde_json::json!({ "what": "add", "title": "amazing-grace" }));
        assert_eq!(s["service_redo"], serde_json::json!({ "what": "remove", "title": "amazing-grace" }));
    }

    /// Another device moved the items since the page that asks drew them.
    #[test]
    fn an_item_is_meant_and_not_its_place() {
        let e = env();
        let ids = || e.state.snapshot().service.iter().map(|i| i.id.clone()).collect::<String>();
        for id in ["a", "b", "c"] {
            e.state.service_add(item(id));
        }
        e.state.service_move(1, 2);
        assert_eq!(ids(), "acb");
        let b = || Row::Id("b".into());
        let snap = e.state.service_select(b(), true);
        assert_eq!((snap.layers.slide.item.unwrap().id, snap.active_service_index), ("b".into(), Some(2)));
        e.state.service_set_notes(b(), "бележка".into());
        e.state.apply_theme_to_target("service", Some(b()), Some("Син".into()));
        let now = e.state.snapshot().service[2].clone();
        assert_eq!((&now.notes[..], now.theme_name.as_deref()), ("бележка", Some("Син")));
        e.state.service_move(b(), 0);
        assert_eq!(ids(), "bac");
        // Its place is where it is now; one that was removed meanwhile has none.
        assert_eq!(e.state.go_live(item("c"), 0).active_service_index, Some(2));
        e.state.service_remove(b());
        e.state.service_remove(b());
        assert_eq!(ids(), "ac", "it is gone: nothing else goes for it");
        assert_eq!(e.state.go_live(item("b"), 0).active_service_index, Some(1), "as it was");
        e.state.go_live(item("c"), 0);
        assert_eq!(e.state.service_select(b(), true).layers.slide.item.unwrap().id, "c");
        // The same item once more, and a file opened twice.
        e.state.service_add(item("a"));
        e.state.service_replace_or_append(vec![item("a"), item("d")], false, StepKind::Open);
        let snap = e.state.snapshot();
        let own: std::collections::HashSet<_> = snap.service.iter().map(|i| &i.id).collect();
        assert_eq!((own.len(), snap.service.len()), (5, 5));
        for (path, row) in [("3", Some(Row::At(3))), ("id:3", Some(Row::Id("3".into()))), ("id:", Some(Row::Id(String::new()))), ("x", None), ("-1", None)] {
            assert_eq!(Row::in_path(path), row);
        }
    }

    #[test]
    fn another_version_of_an_item_that_was_put_away_follows_the_library() {
        let mut l = List::new("ab");
        let mut old = item("a");
        old.theme_name = Some("Стара".into());
        l.h.change(&mut l.service, &mut l.active, StepKind::Edit, "a", Change::Item { at: 0, item: Box::new(old) });
        l.h.change(&mut l.service, &mut l.active, StepKind::Edit, "a", Change::Item { at: 0, item: Box::new(item("a")) });
        l.h.theme_renamed("Стара", "Нова");
        l.h.items_mut().for_each(|i| i.title = "Поправено".into());
        l.h.undo(&mut l.service, &mut l.active, None);
        assert_eq!((l.service[0].theme_name.as_deref(), &l.service[0].title[..]), (Some("Нова"), "Поправено"));
    }
}
