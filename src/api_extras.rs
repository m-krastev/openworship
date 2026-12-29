//! HTTP routes for song favourites (openworship_favourites.json) and team notes on slides
//! (openworship_slide_notes.json). Changing them needs the same access as every other change:
//! the guard in src/auth_api.rs lets only this computer and logged-in devices (console, phone
//! on /remote) through; read-only screens (/stage, /display, /obs) can't.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

use crate::state::AppState;

type ApiResult<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/favourites", get(list_favourites))
        .route("/api/favourites/{id}", put(set_favourite))
        .route("/api/slide-notes", put(set_slide_note))
}

async fn list_favourites(State(st): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({ "song_ids": st.db.favourites.ids() }))
}

#[derive(Deserialize)]
struct FavouriteReq {
    favourite: bool,
}

async fn set_favourite(
    State(st): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<FavouriteReq>,
) -> ApiResult<Value> {
    if req.favourite && st.db.songs.song_briefs(&[id]).is_empty() {
        return Err((StatusCode::NOT_FOUND, format!("Song {id} is not in the library")));
    }
    let changed = st
        .db
        .favourites
        .set(id, req.favourite)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
    if changed {
        // Every console and phone shows the star (the snapshot carries the list).
        st.broadcast_now();
    }
    Ok(Json(json!({ "song_ids": st.db.favourites.ids() })))
}

#[derive(Deserialize)]
struct SlideNoteReq {
    /// "preview", "live" or "service".
    #[serde(rename = "where")]
    place: String,
    /// The item: a note typed while another one went live, or while the service was put in another
    /// order, stays with the slide it was typed for.
    #[serde(default)]
    item: Option<String>,
    #[serde(default)]
    service_index: Option<usize>,
    slide_index: usize,
    /// The words of the slide it was typed for. Live and the service can have the same item with its
    /// verses in another order (after Undo in the service).
    #[serde(default)]
    text: Option<String>,
    /// Empty removes the note.
    #[serde(default)]
    note: String,
}

/// Note for the team on one slide of the item shown in Preview, Live or the service. Where it
/// is kept (song verse, custom slide, or this service item) follows from the slide itself.
async fn set_slide_note(State(st): State<Arc<AppState>>, Json(req): Json<SlideNoteReq>) -> ApiResult<Value> {
    let snap = st.snapshot();
    let is_it = |i: &crate::model::ServiceItem| Some(&i.id) == req.item.as_ref();
    let mut index = req.slide_index;
    let item = match req.place.as_str() {
        "preview" | "live" | "service" if req.item.is_some() => {
            // Each copy of the item, the one it was typed at first.
            let mut copies = vec![("preview", &snap.preview.item), ("live", &snap.layers.slide.item), ("service", &None)];
            let in_service = snap.service.iter().find(|i| is_it(i)).cloned();
            copies[2].1 = &in_service;
            copies.sort_by_key(|(place, _)| *place != req.place);
            let copies: Vec<_> = copies.into_iter().filter_map(|(_, i)| i.as_ref()).filter(|i| is_it(i)).collect();
            if copies.is_empty() {
                None
            } else if let Some(text) = &req.text {
                let has = |i: &crate::model::ServiceItem, at: usize| i.slides.get(at).is_some_and(|s| s.raw_text == *text);
                let same = copies.iter().find(|i| has(i, index)).map(|i| (*i, index));
                let moved = || copies.iter().find_map(|i| Some((*i, (0..i.slides.len()).find(|at| has(i, *at))?)));
                let (found, at) = same.or_else(moved).ok_or((StatusCode::CONFLICT, "The slide has changed".to_string()))?;
                index = at;
                Some(found.clone())
            } else {
                Some(copies[0].clone())
            }
        }
        "preview" => snap.preview.item,
        "live" => snap.layers.slide.item,
        "service" => req.service_index.and_then(|i| snap.service.get(i).cloned()),
        other => return Err((StatusCode::BAD_REQUEST, format!("unknown place {other:?}"))),
    };
    let Some(item) = item else {
        return Err((StatusCode::NOT_FOUND, "No item there".into()));
    };
    let Some(key) = crate::db::slide_notes::key_for(&item, index) else {
        return Err((StatusCode::NOT_FOUND, "No such slide".into()));
    };
    let note = st
        .db
        .slide_notes
        .set(&key, &req.note)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
    // Every console, phone and stage screen gets the notes with the next snapshot.
    st.broadcast_now();
    Ok(Json(json!({ "note": note, "scope": key.scope() })))
}
