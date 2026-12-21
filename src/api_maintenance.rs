//! HTTP routes for Song Maintenance (authors / topics / song books) and Find Duplicate Songs.
//! The work itself is in `db::songs::maintenance`; database work runs on blocking threads.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use crate::sync::Mutex;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use crate::db::songs::maintenance::{DuplicateProgress, DuplicateSong, EditOutcome, EntryInput, Kind};
use crate::state::AppState;

type ApiResult<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/songs/maintenance", get(lists))
        .route("/api/songs/maintenance/{kind}", post(add_entry))
        .route("/api/songs/maintenance/{kind}/{id}", axum::routing::put(update_entry).delete(delete_entry))
        .route("/api/songs/maintenance/{kind}/{id}/songs", get(songs_using))
        .route("/api/songs/duplicates", get(duplicates_status))
        .route("/api/songs/duplicates/start", post(duplicates_start))
        .route("/api/songs/duplicates/cancel", post(duplicates_cancel))
        .route("/api/songs/review/{id}", get(review_song))
}

fn err(e: anyhow::Error) -> (StatusCode, String) {
    let msg = e.to_string();
    let code = if msg == "name_required" || msg.contains("not found") {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    (code, msg)
}

fn kind(s: &str) -> Result<Kind, (StatusCode, String)> {
    Kind::parse(s).ok_or((StatusCode::NOT_FOUND, format!("unknown list {s}")))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, (StatusCode, String)> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(err)
}

async fn lists(State(st): State<Arc<AppState>>) -> ApiResult<Value> {
    let l = blocking(move || st.db.songs.maintenance_lists()).await?;
    Ok(Json(serde_json::to_value(l).unwrap_or_default()))
}

async fn songs_using(State(st): State<Arc<AppState>>, Path((k, id)): Path<(String, i64)>) -> ApiResult<Vec<String>> {
    let k = kind(&k)?;
    Ok(Json(blocking(move || st.db.songs.maintenance_songs_using(k, id)).await?))
}

async fn add_entry(
    State(st): State<Arc<AppState>>,
    Path(k): Path<String>,
    Json(input): Json<EntryInput>,
) -> ApiResult<EditOutcome> {
    let k = kind(&k)?;
    Ok(Json(blocking(move || st.db.songs.maintenance_add(k, &input)).await?))
}

#[derive(Deserialize)]
struct MergeQuery {
    #[serde(default)]
    merge: bool,
}

async fn update_entry(
    State(st): State<Arc<AppState>>,
    Path((k, id)): Path<(String, i64)>,
    Query(q): Query<MergeQuery>,
    Json(input): Json<EntryInput>,
) -> ApiResult<EditOutcome> {
    let k = kind(&k)?;
    Ok(Json(blocking(move || st.db.songs.maintenance_update(k, id, &input, q.merge)).await?))
}

async fn delete_entry(State(st): State<Arc<AppState>>, Path((k, id)): Path<(String, i64)>) -> ApiResult<EditOutcome> {
    let k = kind(&k)?;
    Ok(Json(blocking(move || st.db.songs.maintenance_delete(k, id)).await?))
}

async fn review_song(State(st): State<Arc<AppState>>, Path(id): Path<i64>) -> ApiResult<Value> {
    match blocking(move || st.db.songs.review_song(id)).await? {
        Some(s) => Ok(Json(serde_json::to_value(s).unwrap_or_default())),
        None => Err((StatusCode::NOT_FOUND, "song not found".into())),
    }
}

/// The one duplicate search that may run at a time (the console polls its progress).
struct DuplicateJob {
    progress: Arc<DuplicateProgress>,
    running: bool,
    started: Option<Instant>,
    seconds: f64,
    groups: Option<Vec<Vec<DuplicateSong>>>,
    error: Option<String>,
}

fn job() -> &'static Mutex<DuplicateJob> {
    static JOB: OnceLock<Mutex<DuplicateJob>> = OnceLock::new();
    JOB.get_or_init(|| {
        Mutex::new(DuplicateJob {
            progress: Arc::new(DuplicateProgress::default()),
            running: false,
            started: None,
            seconds: 0.0,
            groups: None,
            error: None,
        })
    })
}

fn job_json(j: &DuplicateJob) -> Value {
    use std::sync::atomic::Ordering;
    json!({
        "running": j.running,
        "done": j.progress.done.load(Ordering::Relaxed),
        "total": j.progress.total.load(Ordering::Relaxed),
        "seconds": if j.running { j.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0) } else { j.seconds },
        "groups": j.groups,
        "error": j.error,
    })
}

async fn duplicates_status() -> Json<Value> {
    Json(job_json(&job().lock().unwrap()))
}

async fn duplicates_start(State(st): State<Arc<AppState>>) -> Json<Value> {
    let progress = {
        let mut j = job().lock().unwrap();
        if j.running {
            return Json(job_json(&j));
        }
        j.progress = Arc::new(DuplicateProgress::default());
        j.running = true;
        j.started = Some(Instant::now());
        j.groups = None;
        j.error = None;
        j.progress.clone()
    };
    let p = progress.clone();
    tokio::spawn(async move {
        let res = tokio::task::spawn_blocking(move || st.db.songs.find_duplicates(&p)).await;
        let mut j = job().lock().unwrap();
        // A newer search may have replaced this one after a cancel; leave that one alone.
        if !Arc::ptr_eq(&j.progress, &progress) {
            return;
        }
        j.running = false;
        j.seconds = j.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0);
        match res {
            Ok(Ok(groups)) => j.groups = Some(groups),
            Ok(Err(e)) => j.error = Some(e.to_string()),
            Err(e) => j.error = Some(e.to_string()),
        }
    });
    Json(job_json(&job().lock().unwrap()))
}

async fn duplicates_cancel() -> Json<Value> {
    let j = job().lock().unwrap();
    j.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    Json(job_json(&j))
}
