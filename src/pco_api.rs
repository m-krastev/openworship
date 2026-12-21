//! HTTP routes for browsing Planning Center from the console's library panel: plans and their
//! items, the song library, and turning either into service items. (Connecting, and importing a
//! whole plan, stay in `api.rs`.)
//!
//! Errors come back as plain text (the message) with the error kind in an `X-PCO-Error` header
//! and, for a rate limit, a `Retry-After` header, so the console can explain them.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use crate::pco::{PcoError, PcoErrorKind};
use crate::state::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/pco/browse/service-types", get(service_types))
        .route("/api/pco/browse/service-types/{st}/plans", get(plans))
        .route("/api/pco/browse/service-types/{st}/plans/{plan}/items", get(plan_items))
        .route("/api/pco/browse/item", post(plan_item))
        .route("/api/pco/songs", get(search_songs))
        .route("/api/pco/songs/{id}/arrangements", get(arrangements))
        .route("/api/pco/songs/{id}/item", post(song_item))
        .route("/api/pco/songs/{id}/import", post(import_song))
        // Planning Center song -> library song links. Like editing the song library (which the
        // network may do too), not local-only: they name no file, start nothing and hold no
        // credentials; ids are checked and the library song must exist.
        .route("/api/pco/links", get(list_links).post(link_many))
        .route("/api/pco/links/{id}", axum::routing::put(link_one).delete(unlink))
}

pub struct PcoHttpError(PcoError);

impl From<PcoError> for PcoHttpError {
    fn from(e: PcoError) -> Self {
        Self(e)
    }
}

impl IntoResponse for PcoHttpError {
    fn into_response(self) -> Response {
        let e = self.0;
        let status = match e.kind {
            PcoErrorKind::NotConfigured => StatusCode::BAD_REQUEST,
            PcoErrorKind::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            PcoErrorKind::Timeout => StatusCode::GATEWAY_TIMEOUT,
            _ => StatusCode::BAD_GATEWAY,
        };
        let mut resp = (status, e.message.clone()).into_response();
        let h = resp.headers_mut();
        h.insert("x-pco-error", HeaderValue::from_static(e.kind.code()));
        if let Some(secs) = e.retry_after {
            if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
                h.insert("retry-after", v);
            }
        }
        resp
    }
}

type ApiResult<T> = Result<Json<T>, PcoHttpError>;

/// Planning Center ids are numbers. Anything else (e.g. "..", which the URL parser would
/// resolve to another API path, sent with the church's credentials) is refused.
pub fn check_ids(ids: &[&str]) -> Result<(), PcoHttpError> {
    if ids.iter().all(|id| !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric())) {
        Ok(())
    } else {
        Err(PcoHttpError(PcoError { kind: PcoErrorKind::NotFound, message: "Invalid Planning Center id".into(), retry_after: None }))
    }
}

#[derive(Deserialize, Default)]
struct FreshQuery {
    #[serde(default)]
    fresh: Option<String>,
}

impl FreshQuery {
    fn fresh(&self) -> bool {
        matches!(self.fresh.as_deref(), Some("1") | Some("true"))
    }
}

async fn service_types(State(state): State<Arc<AppState>>, Query(q): Query<FreshQuery>) -> ApiResult<Vec<crate::pco::PcoServiceType>> {
    Ok(Json(state.pco.list_service_types_opt(q.fresh()).await?))
}

async fn plans(
    State(state): State<Arc<AppState>>,
    Path(st): Path<String>,
    Query(q): Query<FreshQuery>,
) -> ApiResult<Vec<crate::pco::PcoPlan>> {
    check_ids(&[&st])?;
    Ok(Json(state.pco.list_plans_opt(&st, q.fresh()).await?))
}

async fn plan_items(
    State(state): State<Arc<AppState>>,
    Path((st, plan)): Path<(String, String)>,
    Query(q): Query<FreshQuery>,
) -> ApiResult<Vec<crate::pco::PcoPlanItem>> {
    check_ids(&[&st, &plan])?;
    Ok(Json(state.pco.plan_items(&state.db, &st, &plan, q.fresh()).await?))
}

#[derive(Deserialize)]
struct PlanItemReq {
    service_type_id: String,
    plan_id: String,
    item_id: String,
    #[serde(default = "yes")]
    use_local: bool,
}

fn yes() -> bool {
    true
}

async fn plan_item(State(state): State<Arc<AppState>>, Json(req): Json<PlanItemReq>) -> ApiResult<crate::model::ServiceItem> {
    check_ids(&[&req.service_type_id, &req.plan_id])?;
    Ok(Json(
        state
            .pco
            .plan_item_service_item(&state.db, &req.service_type_id, &req.plan_id, &req.item_id, req.use_local)
            .await?,
    ))
}

#[derive(Deserialize)]
struct SongSearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    field: String,
    #[serde(default)]
    offset: u64,
    #[serde(default)]
    fresh: Option<String>,
}

async fn search_songs(State(state): State<Arc<AppState>>, Query(q): Query<SongSearchQuery>) -> ApiResult<crate::pco::PcoSongPage> {
    let fresh = matches!(q.fresh.as_deref(), Some("1") | Some("true"));
    Ok(Json(state.pco.search_songs(&state.db, &q.field, &q.q, q.offset, fresh).await?))
}

async fn arrangements(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(q): Query<FreshQuery>,
) -> ApiResult<Vec<crate::pco::PcoArrangement>> {
    check_ids(&[&id])?;
    Ok(Json(state.pco.song_arrangements(&id, q.fresh()).await?))
}

#[derive(Deserialize)]
struct SongItemReq {
    #[serde(default)]
    arrangement_id: Option<String>,
    #[serde(default)]
    use_local: bool,
}

async fn song_item(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<SongItemReq>,
) -> ApiResult<crate::model::ServiceItem> {
    check_ids(&[&id])?;
    Ok(Json(
        state
            .pco
            .song_service_item(&state.db, &id, req.arrangement_id.as_deref(), req.use_local)
            .await?,
    ))
}

async fn import_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<SongItemReq>,
) -> ApiResult<serde_json::Value> {
    check_ids(&[&id])?;
    let (song_id, title) = state.pco.import_song(&state.db, &id, req.arrangement_id.as_deref()).await?;
    Ok(Json(json!({ "song_id": song_id, "title": title })))
}

// --- Links -------------------------------------------------------------------------------------

type LinkResult<T> = Result<Json<T>, (StatusCode, String)>;

fn link_ids(ids: &[&str]) -> Result<(), (StatusCode, String)> {
    check_ids(ids).map_err(|_| (StatusCode::BAD_REQUEST, "Invalid Planning Center id".to_string()))
}

async fn on_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, (StatusCode, String)> {
    tokio::task::spawn_blocking(f).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_links(State(state): State<Arc<AppState>>) -> LinkResult<Vec<crate::pco::PcoLinkEntry>> {
    let st = Arc::clone(&state);
    Ok(Json(on_blocking(move || crate::pco::list_links(&st.db, &st.pco.links)).await?))
}

#[derive(Deserialize)]
struct LinkReq {
    song_id: i64,
    #[serde(default)]
    pco_title: String,
}

#[derive(Deserialize)]
struct LinkManyItem {
    pco_song_id: String,
    song_id: i64,
    #[serde(default)]
    pco_title: String,
}

#[derive(Deserialize)]
struct LinkManyReq {
    links: Vec<LinkManyItem>,
}

async fn save_links(state: &Arc<AppState>, wanted: Vec<(String, i64, String)>) -> Result<Vec<crate::pco::PcoLinkView>, (StatusCode, String)> {
    let st = Arc::clone(state);
    on_blocking(move || crate::pco::link_songs(&st.db, &st.pco.links, &wanted))
        .await?
        .map_err(|e| (StatusCode::NOT_FOUND, e))
}

fn short_title(t: String) -> String {
    t.chars().take(300).collect()
}

async fn link_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<LinkReq>,
) -> LinkResult<crate::pco::PcoLinkView> {
    link_ids(&[&id])?;
    let mut views = save_links(&state, vec![(id, req.song_id, short_title(req.pco_title))]).await?;
    views.pop().map(Json).ok_or((StatusCode::INTERNAL_SERVER_ERROR, "no link".into()))
}

async fn link_many(State(state): State<Arc<AppState>>, Json(req): Json<LinkManyReq>) -> LinkResult<Vec<crate::pco::PcoLinkView>> {
    if req.links.len() > 500 {
        return Err((StatusCode::BAD_REQUEST, "Too many links at once".into()));
    }
    for l in &req.links {
        link_ids(&[&l.pco_song_id])?;
    }
    let wanted = req.links.into_iter().map(|l| (l.pco_song_id, l.song_id, short_title(l.pco_title))).collect();
    Ok(Json(save_links(&state, wanted).await?))
}

async fn unlink(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> LinkResult<serde_json::Value> {
    link_ids(&[&id])?;
    let st = Arc::clone(&state);
    let removed = on_blocking(move || st.pco.links.remove(&id))
        .await?
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "removed": removed })))
}
