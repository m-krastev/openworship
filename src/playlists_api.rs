//! HTTP routes for the music playlists of the Media tab (src/db/playlists.rs), and playing them.
//! mpv goes from track to track by itself (`MpvController::play_queue`), so the music doesn't
//! need an open console. Paths of this computer are neither taken nor given: tracks are added by
//! their id in the media library.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

use crate::db::playlists::{Changes, Playlist, Track, play_order};
use crate::model::AppSnapshot;
use crate::mpv::{Queue, QueueTrack};
use crate::state::AppState;

type ApiError = (StatusCode, String);
type St = State<Arc<AppState>>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/playlists", get(list).post(create))
        .route("/api/playlists/next", post(next))
        .route("/api/playlists/previous", post(previous))
        .route("/api/playlists/{id}", put(change).delete(delete))
        .route("/api/playlists/{id}/tracks", post(add_tracks))
        .route("/api/playlists/{id}/play", post(play))
}

fn failed(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"))
}

fn no_such() -> ApiError {
    (StatusCode::NOT_FOUND, "No such playlist".into())
}

/// Away from the async workers: a file on a drive that is gone can take seconds to look for.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(failed)
}

fn exists(t: &Track) -> bool {
    std::path::Path::new(&t.path).is_file()
}

async fn lists(state: &Arc<AppState>) -> Result<Json<Value>, ApiError> {
    let all = state.db.playlists.list();
    blocking(move || {
        let out: Vec<Value> = all
            .iter()
            .map(|p| {
                let tracks: Vec<Value> =
                    p.tracks.iter().map(|t| json!({ "id": t.id, "name": t.name(), "exists": exists(t) })).collect();
                json!({ "id": p.id, "name": p.name, "shuffle": p.shuffle, "repeat": p.repeat, "tracks": tracks })
            })
            .collect();
        Json(json!(out))
    })
    .await
}

async fn list(State(state): St) -> Result<Json<Value>, ApiError> {
    lists(&state).await
}

#[derive(Deserialize)]
struct NewReq {
    name: String,
}

async fn create(State(state): St, Json(req): Json<NewReq>) -> Result<Json<Value>, ApiError> {
    let id = state
        .db
        .playlists
        .create(&req.name)
        .map_err(failed)?
        .ok_or((StatusCode::BAD_REQUEST, "A playlist needs a name".to_string()))?;
    state.broadcast_now();
    Ok(Json(json!({ "id": id })))
}

async fn change(State(state): St, Path(id): Path<String>, Json(req): Json<Changes>) -> Result<Json<Value>, ApiError> {
    if state.db.playlists.change(&id, req).map_err(failed)? {
        follow_changes(&state, &id).await?;
    }
    lists(&state).await
}

async fn delete(State(state): St, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    if state.db.playlists.delete(&id).map_err(failed)? {
        if state.mpv.queue().is_some_and(|q| q.id == id) {
            let _ = state.mpv.stop(state.mpv.ask_for()).await;
        }
        state.broadcast_now();
    }
    lists(&state).await
}

#[derive(Deserialize)]
struct AddReq {
    /// Media library ids (`/api/media/library`).
    media: Vec<i64>,
}

async fn add_tracks(State(state): St, Path(id): Path<String>, Json(req): Json<AddReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let library = blocking(move || st.db.media.list()).await?.map_err(failed)?;
    let paths = req
        .media
        .iter()
        .filter_map(|id| library.iter().find(|m| m.id == *id && m.kind == "audio"))
        .map(|m| m.path.clone())
        .collect();
    if state.db.playlists.add_tracks(&id, paths).map_err(failed)? {
        follow_changes(&state, &id).await?;
    }
    lists(&state).await
}

/// A playlist as mpv plays it; files that aren't on this computer now are left out. `now`: the
/// same playlist, when it is already playing.
fn queue_of(p: Playlist, now: Option<&Queue>) -> Queue {
    let order: Option<Vec<String>> = now.filter(|q| q.shuffle).map(|q| q.tracks.iter().map(|t| t.id.clone()).collect());
    let (tracks, missing): (Vec<_>, Vec<_>) = p.tracks.into_iter().partition(exists);
    Queue {
        id: p.id,
        name: p.name,
        shuffle: p.shuffle,
        repeat: p.repeat,
        tracks: play_order(tracks, p.shuffle, order.as_deref())
            .into_iter()
            .map(|t| QueueTrack::new(t.id.clone(), t.name().to_string(), t.path))
            .collect(),
        first: 0,
        missing: missing.into_iter().map(|t| t.path).collect(),
    }
}

/// The playlist was changed: when it is the one that plays, the music follows.
async fn follow_changes(state: &Arc<AppState>, id: &str) -> Result<(), ApiError> {
    if let (Some(now), Some(p)) = (state.mpv.queue().filter(|q| q.id == id), state.db.playlists.get(id)) {
        let queue = blocking(move || queue_of(p, Some(&now))).await?;
        let mpv = Arc::clone(&state.mpv);
        // On its own: half of it must not be left undone when the console goes away.
        let done = tokio::spawn(async move { mpv.update_queue(queue).await }).await.map_err(failed)?;
        if let Err(e) = done {
            tracing::warn!("Playlist {id}: mpv did not take the change: {e:#}");
        }
    }
    state.broadcast_now();
    Ok(())
}

#[derive(Deserialize)]
struct PlayReq {
    /// Start with this track (its id); none = the first, or any when shuffled.
    #[serde(default)]
    track: Option<String>,
}

async fn play(State(state): St, Path(id): Path<String>, Json(req): Json<PlayReq>) -> Result<Json<AppSnapshot>, ApiError> {
    let p = state.db.playlists.get(&id).ok_or_else(no_such)?;
    // Before the files are looked for, which can take seconds: a Stop meanwhile is the newer wish.
    let request = state.mpv.ask_to_play(true);
    let mut queue = blocking(move || queue_of(p, None)).await?;
    if queue.tracks.is_empty() {
        return Err((StatusCode::NOT_FOUND, "None of the playlist's files is on this computer".into()));
    }
    if let Some(track) = req.track {
        let Some(i) = queue.tracks.iter().position(|t| t.id == track) else {
            return Err((StatusCode::NOT_FOUND, "The file is not on this computer".into()));
        };
        if queue.shuffle {
            queue.tracks.swap(0, i);
        } else {
            queue.first = i;
        }
    }
    // Like music started by hand in the Media tab: it doesn't belong to the live item.
    state.media_started_by_hand();
    let st = Arc::clone(&state);
    let screen = state.get_settings().effective_video_screen();
    tokio::spawn(async move { st.mpv.play_queue(request, queue, screen).await })
        .await
        .map_err(failed)?
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    Ok(Json(state.broadcast_now()))
}

async fn next(State(state): St) -> Json<AppSnapshot> {
    let _ = state.mpv.step_queue(true).await;
    Json(state.broadcast_now())
}

async fn previous(State(state): St) -> Json<AppSnapshot> {
    let _ = state.mpv.step_queue(false).await;
    Json(state.broadcast_now())
}

#[cfg(test)]
#[path = "playlists_tests.rs"]
mod tests;
