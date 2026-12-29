//! Words changed for one service only: a song's or custom slide's text here, on one item, wherever
//! that item is (the service, Preview, Live). The library keeps its own words, and an item with
//! words of its own is left alone when the song is edited there.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;

use crate::model::{AppSnapshot, SectionType, ServiceItem, ServiceItemKind, Slide};
use crate::state::AppState;
use crate::xml::{MAX_ORDER_SLIDES, slide_pages, strip_chords};

/// Ours, in the header of a song or custom slide in a service file; OpenLP ignores it.
const KEY: &str = "openworship_own_words";
/// The library's slide that each slide of a custom item is: they may have changed places, and their
/// notes are the library slide's.
const FROM: &str = "openworship_words_from";
/// Bytes on one slide: a whole song is far less.
const MAX_TEXT: usize = 20_000;

/// One slide as it is to be: slide `from` with these words.
#[derive(Debug, Deserialize)]
pub struct Words {
    from: usize,
    text: String,
}

pub fn can_have(item: &ServiceItem) -> bool {
    matches!(item.kind, ServiceItemKind::Song | ServiceItemKind::Custom)
}

fn with_words(like: &Slide, words: String) -> Slide {
    Slide { text: strip_chords(&words), raw_text: words, ..like.clone() }
}

/// Every slide its own id: the screens tell slides apart by it.
fn own_ids(slides: &mut [Slide]) {
    let mut seen = std::collections::HashSet::new();
    for s in slides {
        let first = s.id.split('~').next().unwrap_or_default().to_string();
        let mut n = 1;
        while !seen.insert(s.id.clone()) {
            n += 1;
            s.id = format!("{first}~{n}");
        }
    }
}

/// The slide of the library (or of the service file) that slide `index` of this item is: here they may
/// have changed places. (Its id says so: "custom-5-2", or "custom-5-2~3".)
pub fn first_place(item: &ServiceItem, index: usize) -> usize {
    if !item.own_words {
        return index;
    }
    let id = item.slides.get(index).map_or("", |s| &s.id);
    id.split('~').next().and_then(|id| id.rsplit('-').next()?.parse().ok()).unwrap_or(index)
}

/// The new slides, each with the one it came from. A slide can be there twice or not at all, and
/// OpenLP's split marks make several of one. None: they don't fit the item.
pub fn changed(old: &[Slide], words: &[Words]) -> Option<Vec<(usize, Slide)>> {
    if words.is_empty() || words.iter().any(|w| w.text.len() > MAX_TEXT) {
        return None;
    }
    let mut out = Vec::new();
    for w in words {
        let was = old.get(w.from)?;
        let now = w.text.replace("\r\n", "\n");
        if now.trim_end() == was.raw_text.trim_end() {
            out.push((w.from, was.clone()));
        } else {
            out.extend(slide_pages(&now).into_iter().take(MAX_ORDER_SLIDES + 1).map(|page| (w.from, with_words(was, page))));
        }
        if out.len() > MAX_ORDER_SLIDES {
            return None;
        }
    }
    let (from, mut slides): (Vec<usize>, Vec<Slide>) = out.into_iter().unzip();
    own_ids(&mut slides);
    // Custom slides are numbered.
    if old.iter().enumerate().all(|(i, s)| s.tag == (i + 1).to_string()) {
        slides.iter_mut().enumerate().for_each(|(i, s)| s.tag = (i + 1).to_string());
    }
    Some(from.into_iter().zip(slides).collect())
}

/// Where slide `index` is among the new ones.
pub fn follow(index: usize, from: &[usize]) -> usize {
    if from.get(index) == Some(&index) {
        return index;
    }
    from.iter().position(|f| *f == index).unwrap_or(index.min(from.len().saturating_sub(1)))
}

/// Where the slide at `index` is among other slides of the same item: the very same one, or else the
/// same tag, and of several (a chorus, a long verse) the same one of them.
pub fn same_verse(index: usize, old: &[Slide], new: &[Slide]) -> usize {
    let last = new.len().saturating_sub(1);
    if let Some(was) = old.get(index) {
        // (Custom slides are numbered by their place: the number doesn't say which one it is.)
        let mut same = new.iter().enumerate().filter(|(_, s)| s.id == was.id && s.raw_text == was.raw_text);
        if let (Some((at, _)), None) = (same.next(), same.next()) {
            return at;
        }
    }
    let Some(tag) = old.get(index).map(|s| &s.tag) else { return index.min(last) };
    let which = old[..index].iter().filter(|s| s.tag == *tag).count();
    let mut there = new.iter().enumerate().filter(|(_, s)| s.tag == *tag).map(|(i, _)| i);
    // (Fewer of them now: the last one.)
    there.clone().nth(which).or_else(|| there.next_back()).unwrap_or(index.min(last))
}

pub fn mark(item: &ServiceItem, header: &mut serde_json::Map<String, Value>) {
    if item.own_words {
        header.insert(KEY.into(), true.into());
        if item.kind == ServiceItemKind::Custom {
            let from: Vec<usize> = (0..item.slides.len()).map(|i| first_place(item, i)).collect();
            header.insert(FROM.into(), from.into());
        }
    }
}

/// `local`, the item from the library, with the words the service file has, when they were its own.
pub fn from_file(mut local: ServiceItem, header: &Value, data: &[Value]) -> Result<ServiceItem, ServiceItem> {
    if header[KEY] != true || data.is_empty() || local.slides.is_empty() {
        return Err(local);
    }
    let from = |i: usize| local.slides.get(usize::try_from(header[FROM].get(i)?.as_u64()?).ok()?).filter(|_| local.kind == ServiceItemKind::Custom);
    let mut slides: Vec<Slide> = data
        .iter()
        .take(MAX_ORDER_SLIDES)
        .enumerate()
        .map(|(i, d)| {
            let (tag, raw) = (d["verseTag"].as_str().unwrap_or(""), d["raw_slide"].as_str().unwrap_or(""));
            let same = |s: &&Slide| s.tag.eq_ignore_ascii_case(tag);
            let moved = |s: &&Slide| local.kind == ServiceItemKind::Custom && s.raw_text == raw;
            let all = || local.slides.iter();
            let like = from(i).or_else(|| all().find(|s| same(s) && s.raw_text == raw)).or_else(|| all().find(moved)).or_else(|| all().find(same));
            let mut slide = with_words(like.unwrap_or(&local.slides[0]), raw.to_string());
            if !tag.is_empty() {
                slide.tag = tag.to_ascii_uppercase();
            }
            // A verse that the library's song doesn't have (any more), or the title slide: not the
            // first verse, whose notes and layout it would get.
            if like.is_none() && local.kind == ServiceItemKind::Song {
                (slide.openlp_key, slide.section_type) = if slide.tag == "T" {
                    (None, SectionType::Intro)
                } else {
                    (crate::overlays::verse_key(tag), SectionType::from_openlp_type(tag.get(..1).unwrap_or("")))
                };
            }
            slide
        })
        .collect();
    own_ids(&mut slides);
    (local.slides, local.own_words) = (slides, true);
    Ok(local)
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/words", post(change))
}

#[derive(Deserialize)]
struct Change {
    /// The service item's id, wherever it is.
    id: String,
    /// The words of its slides when they were read: another console may have changed them since.
    #[serde(default)]
    had: Vec<String>,
    /// None: as in the library again.
    slides: Option<Vec<Words>>,
}

async fn change(State(state): State<Arc<AppState>>, Json(req): Json<Change>) -> Result<Json<AppSnapshot>, StatusCode> {
    match req.slides {
        Some(words) => state.change_words(&req.id, &req.had, &words),
        None => state.library_words(&req.id),
    }
    .map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extras_tests::env;
    use serde_json::json;

    fn w(from: usize, text: &str) -> Words {
        Words { from, text: text.into() }
    }
    fn texts(item: &ServiceItem) -> Vec<&str> {
        item.slides.iter().map(|s| s.text.as_str()).collect()
    }
    fn raw(item: &ServiceItem) -> Vec<String> {
        item.slides.iter().map(|s| s.raw_text.clone()).collect()
    }
    fn as_is(item: &ServiceItem) -> Vec<Words> {
        item.slides.iter().enumerate().map(|(i, s)| w(i, &s.raw_text)).collect()
    }

    #[test]
    fn slides_are_changed_left_out_repeated_and_split() {
        let e = env();
        let song = e.state.db.songs.get_service_item(336).unwrap().unwrap();
        let new = |words: &[Words]| changed(&song.slides, words);
        let got = new(&[w(1, "[G]Нов"), w(0, "а\r\n[--}{--]\r\nб"), w(1, "[G]Нов")]).unwrap();
        assert_eq!(got.iter().map(|(f, s)| (*f, s.text.as_str())).collect::<Vec<_>>(), [(1, "Нов"), (0, "а"), (0, "б"), (1, "Нов")]);
        assert_eq!((got[0].1.raw_text.as_str(), &got[0].1.tag), ("[G]Нов", &song.slides[1].tag));
        assert_eq!(got.iter().map(|(_, s)| &s.id).collect::<std::collections::HashSet<_>>().len(), 4);
        assert!(new(&[]).is_none() && new(&[w(99, "x")]).is_none() && new(&[w(0, &"x".repeat(MAX_TEXT + 1))]).is_none());
        let from = [1, 0, 0, 1];
        assert_eq!([0, 1, 7].map(|i| follow(i, &from)), [1, 0, 3]);
        assert_eq!(follow(2, &[0, 1, 2]), 2);
    }

    #[tokio::test]
    async fn only_this_service_and_what_is_on_the_screen_change() {
        let e = env();
        let s = &e.state;
        let (id, stored) = (336, s.db.songs.get_editable(336).unwrap().unwrap());
        for _ in 0..2 {
            s.service_add(s.db.songs.get_service_item(id).unwrap().unwrap());
        }
        s.service_select(0, true);
        s.service_select(0, false);
        s.live_select_slide(1);
        let item = s.snapshot().service[0].clone();
        let was: Vec<String> = texts(&item).iter().map(|t| t.to_string()).collect();
        let mut words = as_is(&item);
        words[1].text = "Поправено".into();
        assert_eq!(s.change_words(&item.id, &raw(&item)[1..], &words).unwrap_err(), StatusCode::CONFLICT, "changed meanwhile");
        assert_eq!(s.change_words("няма", &raw(&item), &words).unwrap_err(), StatusCode::NOT_FOUND);
        let snap = s.change_words(&item.id, &raw(&item), &words).unwrap();
        for shown in [&snap.service[0], snap.preview.item.as_ref().unwrap(), snap.layers.slide.item.as_ref().unwrap()] {
            assert_eq!((shown.slides[1].text.as_str(), shown.own_words), ("Поправено", true));
        }
        assert_eq!(snap.layers.slide.slide_index, 1);
        assert_eq!(texts(&snap.service[1]), was, "another item with the same song");
        assert_eq!(serde_json::to_value(s.db.songs.get_editable(id).unwrap()).unwrap(), serde_json::to_value(Some(&stored)).unwrap());

        // The song edited in the library: the other item follows, this one keeps its words.
        let mut song = stored.clone();
        song.verses[0].raw_text = "Ново в библиотеката".into();
        s.db.songs.save_song(&song).unwrap();
        let snap = s.refresh_song_everywhere(id);
        assert_eq!((texts(&snap.service[0])[0], texts(&snap.service[1])[0]), (was[0].as_str(), "Ново в библиотеката"));

        // Without the slide on the screen: Live stays within the song.
        let snap = s.change_words(&item.id, &raw(&snap.service[0]), &[w(0, &was[0])]).unwrap();
        assert_eq!((snap.service[0].slides.len(), snap.layers.slide.slide_index), (1, 0));
        let snap = s.library_words(&item.id).unwrap();
        assert_eq!((texts(&snap.service[0]), snap.service[0].own_words), (texts(&snap.service[1]), false));
        assert_eq!(s.service_undo(false).service[0].slides.len(), 1, "and it can be undone");
    }

    #[tokio::test]
    async fn two_consoles_do_not_overwrite_each_other() {
        let e = env();
        let s = &e.state;
        s.service_add(s.db.songs.get_service_item(336).unwrap().unwrap());
        s.service_select(0, true);
        let item = s.snapshot().service[0].clone();
        let (mut one, mut two) = (as_is(&item), as_is(&item));
        one[0].text = "Едната".into();
        two[1].text = "Другата".into();
        s.change_words(&item.id, &raw(&item), &one).unwrap();
        assert_eq!(s.change_words(&item.id, &raw(&item), &two).unwrap_err(), StatusCode::CONFLICT);
        let now = s.snapshot().service[0].clone();
        assert_eq!(texts(&now)[..2], ["Едната", item.slides[1].text.as_str()]);
        // Undone in the service, Live has the first change still: it can be changed from there.
        s.service_undo(false);
        two[0].text = "Едната".into();
        let snap = s.change_words(&item.id, &raw(&now), &two).unwrap();
        for shown in [&snap.service[0], snap.layers.slide.item.as_ref().unwrap()] {
            assert_eq!(texts(shown)[..2], ["Едната", "Другата"]);
        }
    }

    #[tokio::test]
    async fn the_way_back_and_undo_find_the_verse_where_it_is_now() {
        let e = env();
        let s = &e.state;
        s.service_add(s.db.songs.get_service_item(336).unwrap().unwrap());
        let other = || ServiceItem { id: "друго".into(), ..s.db.custom.get_service_item(5).unwrap().unwrap() };
        let turned = |item: &ServiceItem| as_is(item).into_iter().rev().collect::<Vec<_>>();
        let on = |snap: &AppSnapshot| {
            let l = &snap.layers.slide;
            l.item.as_ref().unwrap().slides[l.slide_index].text.clone()
        };
        for undo in [false, true] {
            s.service_select(0, true);
            let was = on(&s.live_select_slide(1));
            s.go_live(other(), 0, None);
            let item = s.snapshot().service[0].clone();
            assert_ne!(item.slides[0].text, was);
            let moved = turned(&item);
            assert_ne!(moved[1].text, item.slides[1].raw_text, "it is elsewhere now");
            s.change_words(&item.id, &raw(&item), &moved).unwrap();
            assert_eq!(on(&if undo { s.live_undo() } else { s.live_return() }), was);
            // As in the library again: the same verse still.
            s.go_live(other(), 0, None);
            s.library_words(&item.id).unwrap();
            assert_eq!(on(&if undo { s.live_undo() } else { s.live_return() }), was);
        }
    }

    #[test]
    fn a_verse_is_found_by_its_tag() {
        let e = env();
        let one = e.state.db.songs.get_service_item(336).unwrap().unwrap().slides[0].clone();
        let tags = |t: &str| t.split(' ').map(|t| Slide { tag: t.into(), ..one.clone() }).collect::<Vec<_>>();
        let (old, new) = (tags("V1 C1 V2 C1"), tags("I1 V1 C1 V2 C1"));
        assert_eq!([0, 1, 2, 3].map(|i| same_verse(i, &old, &new)), [1, 2, 3, 4]);
        assert_eq!([0, 1, 2, 3].map(|i| same_verse(i, &old, &tags("C1 V1"))), [1, 0, 1, 0]);
        assert_eq!((same_verse(9, &old, &new), same_verse(2, &old, &[])), (4, 0));
    }

    #[test]
    fn a_custom_slide_changed_and_moved_keeps_its_note_in_a_service_file() {
        let e = env();
        let db = &e.state.db;
        let library = db.custom.get_service_item(5).unwrap().unwrap();
        assert!(library.slides.len() > 1);
        for i in 0..2 {
            db.slide_notes.set(&crate::db::slide_notes::key_for(&library, i).unwrap(), &format!("бележка {i}")).unwrap();
        }
        let mut item = library.clone();
        item.slides = changed(&item.slides, &[w(1, "Второто, друго"), w(0, "Първото, друго")]).unwrap().into_iter().map(|(_, s)| s).collect();
        item.own_words = true;
        let notes = |i: &ServiceItem| db.slide_notes.item_notes(i).into_values().collect::<Vec<_>>();
        assert_eq!(notes(&item), ["бележка 1", "бележка 0"]);
        let (file, _) = crate::osz::export_to(db, &[item.clone()], None, std::io::Cursor::new(Vec::new())).unwrap();
        let back = crate::osz::import_with(db, std::io::Cursor::new(file.into_inner()), e.state.get_settings().bible_layout_style, &e.state.bible_box_metrics(), false, false, None).unwrap().items;
        assert_eq!((texts(&back[0]), notes(&back[0])), (texts(&item), notes(&item)));
        // On the screen the same slide stays on when they change places, whatever its number is.
        assert_eq!([0, 1].map(|i| same_verse(i, &item.slides, &[item.slides[1].clone(), item.slides[0].clone()])), [1, 0]);
    }

    #[test]
    fn a_service_file_keeps_them_and_a_template_does_not() {
        let e = env();
        let db = &e.state.db;
        let mut song = db.songs.get_service_item(336).unwrap().unwrap();
        let library = song.slides.len();
        let words = [w(0, "Само днес"), w(0, "[G]И още")];
        song.slides = changed(&song.slides, &words).unwrap().into_iter().map(|(_, s)| s).collect();
        song.own_words = true;
        let mut custom = db.custom.get_service_item(5).unwrap().unwrap();
        custom.slides = changed(&custom.slides, &[w(0, "Друго")]).unwrap().into_iter().map(|(_, s)| s).collect();
        custom.own_words = true;
        let (file, _) = crate::osz::export_to(db, &[song.clone(), custom], None, std::io::Cursor::new(Vec::new())).unwrap();
        let metrics = e.state.bible_box_metrics();
        let open = |find: Option<&dyn Fn(&Value) -> Option<ServiceItem>>| {
            crate::osz::import_with(db, std::io::Cursor::new(file.get_ref().clone()), e.state.get_settings().bible_layout_style, &metrics, false, false, find).unwrap().items
        };
        let back = open(None);
        assert_eq!((texts(&back[0]), back[0].source_id, back[0].own_words), (vec!["Само днес", "И още"], Some(336), true));
        assert_eq!((texts(&back[1]), back[1].source_id, back[1].own_words), (vec!["Друго"], Some(5), true));
        let find = |_: &Value| db.songs.get_service_item(336).unwrap();
        let fresh = open(Some(&find));
        assert_eq!((fresh[0].slides.len(), fresh[0].own_words, fresh[1].own_words), (library, false, false));
        // Without the mark the library's words are used, as before.
        let plain = from_file(back[0].clone(), &json!({}), &[json!({ "raw_slide": "x" })]);
        assert!(plain.is_err());
    }

    #[test]
    fn slides_keep_ids_of_their_own_however_often_they_are_changed() {
        let e = env();
        let song = e.state.db.songs.get_service_item(336).unwrap().unwrap();
        let once: Vec<Slide> = changed(&song.slides, &[w(0, "а"), w(0, "б"), w(0, "в")]).unwrap().into_iter().map(|(_, s)| s).collect();
        let twice = changed(&once, &[w(2, "в"), w(1, "б"), w(1, "г"), w(1, "д"), w(0, "а")]).unwrap();
        let ids: std::collections::HashSet<&str> = twice.iter().map(|(_, s)| &s.id[..]).collect();
        assert_eq!(ids.len(), 5, "{ids:?}");
        let many = "x\n[--}{--]\n".repeat(1500);
        assert!(changed(&song.slides, &[w(0, &many), w(0, &many), w(0, &many)]).is_none());
    }

    #[test]
    fn a_slide_the_library_does_not_have_is_not_its_first_verse() {
        let e = env();
        let song = e.state.db.songs.get_service_item(336).unwrap().unwrap();
        let data = [json!({ "verseTag": "T", "raw_slide": "Заглавие" }), json!({ "verseTag": "V1", "raw_slide": "а" }), json!({ "verseTag": "B7", "raw_slide": "б" })];
        let back = from_file(song.clone(), &json!({ (KEY): true }), &data).unwrap();
        let kind = |s: &Slide| (s.tag.clone(), s.openlp_key.clone(), s.section_type);
        assert_eq!(kind(&back.slides[0]), ("T".into(), None, SectionType::Intro));
        assert_eq!(kind(&back.slides[1]).1, song.slides.iter().find(|s| s.tag == "V1").unwrap().openlp_key);
        assert_eq!(kind(&back.slides[2]), ("B7".into(), Some("b7".into()), SectionType::Bridge));
    }

    #[test]
    fn a_custom_slides_note_and_layout_move_with_it() {
        use crate::db::slide_notes::{NoteKey, key_for};
        let e = env();
        let mut custom = e.state.db.custom.get_service_item(5).unwrap().unwrap();
        custom.slides = vec![custom.slides[0].clone(); 3];
        custom.slides.iter_mut().zip(["а", "б", "в"]).enumerate().for_each(|(i, (s, t))| (s.id, s.raw_text, s.tag) = (format!("custom-5-{i}"), t.into(), (i + 1).to_string()));
        let library = custom.clone();
        custom.slides = changed(&custom.slides, &[w(2, "в"), w(0, "друго"), w(2, "в")]).unwrap().into_iter().map(|(_, s)| s).collect();
        custom.own_words = true;
        let from = |item: &ServiceItem| (0..3).map(|i| match key_for(item, i) {
            Some(NoteKey::Custom { slide, .. }) => slide,
            other => panic!("{other:?}"),
        }).collect::<Vec<_>>();
        assert_eq!(from(&custom), [2, 0, 2]);
        assert_eq!(crate::overlays::slide_ref(&custom, 1), crate::overlays::slide_ref(&library, 0));
        // Also when it comes back from a file, as far as the words tell.
        let data: Vec<Value> = custom.slides.iter().map(|s| json!({ "verseTag": s.tag, "raw_slide": s.raw_text })).collect();
        assert_eq!(from(&from_file(library, &json!({ (KEY): true }), &data).unwrap())[..1], [2]);
    }
}
