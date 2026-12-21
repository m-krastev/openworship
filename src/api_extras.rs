//! HTTP routes for song favourites (openworship_favourites.json). Changing them needs the
//! same access as every other change: the guard in src/auth_api.rs lets only this computer
//! and logged-in devices (console, phone on /remote) through; read-only screens can't.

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
