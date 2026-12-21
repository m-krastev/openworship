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

use crate::pco::{PLAN_OFFSET_MAX, PLAN_PAGE_MAX, PcoError, PcoErrorKind, PlanQuery, parse_plan_date, parse_plan_month};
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
            PcoErrorKind::NotConfigured | PcoErrorKind::BadRequest => StatusCode::BAD_REQUEST,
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

/// `GET …/plans` lists plans. Without parameters: OpenLP's list (the next 10 and the last 10),
/// as a plain array. With any of these it returns one page, `{plans, total, next_offset}`:
/// - `range=upcoming` / `range=past` (with `offset`, `limit`),
/// - `month=YYYY-MM`: the plans of that month, oldest first,
/// - `after=YYYY-MM-DD` and/or `before=YYYY-MM-DD` (`after` is the first day included,
///   `before` the first day left out).
#[derive(Deserialize, Default)]
struct PlansQuery {
    #[serde(default)]
    fresh: Option<String>,
    #[serde(default)]
    range: Option<String>,
    #[serde(default)]
    month: Option<String>,
    #[serde(default)]
    after: Option<String>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    offset: Option<String>,
    #[serde(default)]
    limit: Option<String>,
}

fn bad_request(msg: &str) -> PcoHttpError {
    PcoHttpError(PcoError { kind: PcoErrorKind::BadRequest, message: msg.into(), retry_after: None })
}

fn small_number(s: Option<&str>, what: &str) -> Result<Option<u32>, PcoHttpError> {
    match s {
        None | Some("") => Ok(None),
        Some(v) if v.len() <= 6 && v.bytes().all(|b| b.is_ascii_digit()) => Ok(v.parse().ok()),
        Some(_) => Err(bad_request(&format!("Invalid {what}"))),
    }
}

/// The page asked for, or `None` for the old parameterless list. Dates are checked strictly
/// (real `YYYY-MM-DD` dates only) before anything is put into a Planning Center URL.
fn plan_query(q: &PlansQuery) -> Result<Option<PlanQuery>, PcoHttpError> {
    let given = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.is_empty());
    if !(given(&q.range) || given(&q.month) || given(&q.after) || given(&q.before) || given(&q.offset) || given(&q.limit)) {
        return Ok(None);
    }
    let offset = small_number(q.offset.as_deref(), "offset")?.unwrap_or(0);
    if offset > PLAN_OFFSET_MAX {
        return Err(bad_request("Invalid offset"));
    }
    let limit = small_number(q.limit.as_deref(), "limit")?;
    if limit == Some(0) {
        return Err(bad_request("Invalid limit"));
    }
    let date = |v: &Option<String>, what: &str| -> Result<Option<chrono::NaiveDate>, PcoHttpError> {
        match v.as_deref() {
            None | Some("") => Ok(None),
            Some(s) => parse_plan_date(s).map(Some).ok_or_else(|| bad_request(&format!("Invalid {what} date (use YYYY-MM-DD)"))),
        }
    };
    let dated = given(&q.month) || given(&q.after) || given(&q.before);
    match q.range.as_deref().unwrap_or("") {
        "" => {}
        r @ ("upcoming" | "past") => {
            if dated {
                return Err(bad_request("range cannot be combined with month, after or before"));
            }
            let limit = limit.unwrap_or(25).min(PLAN_PAGE_MAX);
            return Ok(Some(if r == "upcoming" { PlanQuery::Upcoming { offset, limit } } else { PlanQuery::Past { offset, limit } }));
        }
        _ => return Err(bad_request("Invalid range (upcoming or past)")),
    }
    let asked = limit;
    // A month or a date range: everything in it fits in one page.
    let limit = limit.unwrap_or(PLAN_PAGE_MAX).min(PLAN_PAGE_MAX);
    if let Some(m) = q.month.as_deref().filter(|s| !s.is_empty()) {
        if given(&q.after) || given(&q.before) {
            return Err(bad_request("month cannot be combined with after or before"));
        }
        let (first, next) = parse_plan_month(m).ok_or_else(|| bad_request("Invalid month (use YYYY-MM)"))?;
        return Ok(Some(PlanQuery::Range { after: Some(first), before: Some(next), offset, limit }));
    }
    let after = date(&q.after, "after")?;
    let before = date(&q.before, "before")?;
    if let (Some(a), Some(b)) = (after, before) {
        if a >= b {
            return Err(bad_request("after must be before before"));
        }
    }
    if after.is_none() && before.is_none() {
        // Only offset/limit: past plans, like "load older".
        return Ok(Some(PlanQuery::Past { offset, limit: asked.unwrap_or(25).min(PLAN_PAGE_MAX) }));
    }
    Ok(Some(PlanQuery::Range { after, before, offset, limit }))
}

async fn plans(State(state): State<Arc<AppState>>, Path(st): Path<String>, Query(q): Query<PlansQuery>) -> Result<Response, PcoHttpError> {
    check_ids(&[&st])?;
    let fresh = matches!(q.fresh.as_deref(), Some("1") | Some("true"));
    Ok(match plan_query(&q)? {
        None => Json(state.pco.list_plans_opt(&st, fresh).await?).into_response(),
        Some(pq) => Json(state.pco.list_plans_page(&st, &pq, fresh).await?).into_response(),
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn q(pairs: &[(&str, &str)]) -> PlansQuery {
        let mut q = PlansQuery::default();
        for (k, v) in pairs {
            let v = Some(v.to_string());
            match *k {
                "range" => q.range = v,
                "month" => q.month = v,
                "after" => q.after = v,
                "before" => q.before = v,
                "offset" => q.offset = v,
                "limit" => q.limit = v,
                "fresh" => q.fresh = v,
                _ => panic!("{k}"),
            }
        }
        q
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn rejected(pairs: &[(&str, &str)]) -> bool {
        matches!(plan_query(&q(pairs)), Err(PcoHttpError(PcoError { kind: PcoErrorKind::BadRequest, .. })))
    }

    #[test]
    fn no_parameters_keep_the_old_list() {
        assert_eq!(plan_query(&q(&[])).ok().unwrap(), None);
        assert_eq!(plan_query(&q(&[("fresh", "1")])).ok().unwrap(), None);
        assert_eq!(plan_query(&q(&[("month", "")])).ok().unwrap(), None);
    }

    #[test]
    fn pages_months_and_ranges() {
        let ok = |p: &[(&str, &str)]| plan_query(&q(p)).ok().unwrap().unwrap();
        assert_eq!(ok(&[("range", "upcoming")]), PlanQuery::Upcoming { offset: 0, limit: 25 });
        assert_eq!(ok(&[("range", "past"), ("limit", "15"), ("offset", "30")]), PlanQuery::Past { offset: 30, limit: 15 });
        // Limits are capped at Planning Center's page size.
        assert_eq!(ok(&[("range", "past"), ("limit", "5000")]), PlanQuery::Past { offset: 0, limit: 100 });
        assert_eq!(ok(&[("limit", "15")]), PlanQuery::Past { offset: 0, limit: 15 });
        assert_eq!(
            ok(&[("month", "2025-12")]),
            PlanQuery::Range { after: Some(d("2025-12-01")), before: Some(d("2026-01-01")), offset: 0, limit: 100 }
        );
        assert_eq!(
            ok(&[("month", "2024-02")]),
            PlanQuery::Range { after: Some(d("2024-02-01")), before: Some(d("2024-03-01")), offset: 0, limit: 100 }
        );
        assert_eq!(
            ok(&[("before", "2025-12-26"), ("limit", "5")]),
            PlanQuery::Range { after: None, before: Some(d("2025-12-26")), offset: 0, limit: 5 }
        );
        assert_eq!(
            ok(&[("after", "2025-12-01"), ("before", "2026-01-01")]),
            PlanQuery::Range { after: Some(d("2025-12-01")), before: Some(d("2026-01-01")), offset: 0, limit: 100 }
        );
    }

    #[test]
    fn malformed_parameters_are_refused() {
        for bad in [
            "2025-12-1", "2025-1-01", "25-12-01", "2025/12/01", "2025-12-01T00", "2025-02-30", "2025-13-01",
            "2025-00-10", "2025-12-00", "+025-12-01", "2025-12-01&x", "２０２５-12-01", " 2025-12-01", "1899-12-31",
        ] {
            assert!(rejected(&[("before", bad)]), "{bad}");
            assert!(rejected(&[("after", bad)]), "{bad}");
        }
        for bad in ["2025-1", "2025-13", "2025-00", "2025-12-01", "2025_12", "abcd-ef", "2025-1x"] {
            assert!(rejected(&[("month", bad)]), "{bad}");
        }
        assert!(rejected(&[("range", "all")]));
        assert!(rejected(&[("range", "past"), ("month", "2025-12")]));
        assert!(rejected(&[("month", "2025-12"), ("before", "2025-12-24")]));
        assert!(rejected(&[("after", "2026-01-01"), ("before", "2025-12-01")]));
        assert!(rejected(&[("after", "2025-12-01"), ("before", "2025-12-01")]));
        assert!(rejected(&[("range", "past"), ("limit", "0")]));
        assert!(rejected(&[("range", "past"), ("limit", "-1")]));
        assert!(rejected(&[("range", "past"), ("offset", "1e3")]));
        assert!(rejected(&[("range", "past"), ("offset", "200000")]));
        // Leap day exists in 2024 only.
        assert!(!rejected(&[("before", "2024-02-29")]));
        assert!(rejected(&[("before", "2025-02-29")]));
    }
}
