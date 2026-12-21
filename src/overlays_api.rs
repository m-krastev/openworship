//! HTTP routes for overlays and slide items (src/overlays.rs).
//!
//! Like every route, these sit behind the guard in src/auth_api.rs (the layer over the whole
//! router): POST/PUT/DELETE from another website's page are refused, and with a network
//! password set only logged-in devices may change anything. On top of that, the file dialog
//! opens only for the computer running OpenWorship, and a console on another device may only
//! name pictures OpenWorship already knows (the Images library, the service, items already
//! saved), so it can't put any file of this computer on the screen.
//!
//! The projector, stage and OBS pages never call these: what they draw comes in the state
//! snapshot (`overlays` in AppSnapshot), so read-only screens need no extra access.

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;

use crate::overlays::{self, Expiry, Item, Overlay, SlideRef};
use crate::state::AppState;

type ApiError = (StatusCode, String);

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/overlays", get(list))
        .route("/api/overlays/all-off", post(all_off))
        .route("/api/overlays/pick-image", post(pick_image))
        .route("/api/overlays/{id}", put(save).delete(remove))
        .route("/api/overlays/{id}/active", post(set_active))
        .route("/api/slide-items", get(get_slide_items).put(save_slide_items))
        .route("/api/slide-items/index", get(index))
}

fn bad(msg: String) -> ApiError {
    (StatusCode::BAD_REQUEST, msg)
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

/// A store error: over a limit is the request's fault (400), anything else this computer's.
fn store_error(e: anyhow::Error) -> ApiError {
    match e.downcast_ref::<overlays::TooMany>() {
        Some(t) => bad(t.0.clone()),
        None => internal(e),
    }
}

fn list_json(state: &AppState) -> Value {
    json!({ "overlays": state.overlays.list(), "active": state.overlays.active_ids() })
}

async fn list(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(list_json(&state))
}

/// Items from another device may only show pictures OpenWorship already knows.
async fn check_pictures(state: &Arc<AppState>, peer: &SocketAddr, items: &[Item]) -> Result<(), ApiError> {
    if crate::auth::is_local(peer.ip()) {
        return Ok(());
    }
    let paths: Vec<String> = items
        .iter()
        .filter_map(|i| i.image.as_ref())
        .map(|im| im.path.clone())
        .filter(|p| !p.is_empty())
        .collect();
    if paths.is_empty() {
        return Ok(());
    }
    let st = Arc::clone(state);
    tokio::task::spawn_blocking(move || {
        for p in &paths {
            if !st.overlays.uses_picture(p) {
                crate::api_pictures::check_client_file(&st, p)?;
            }
        }
        Ok::<(), ApiError>(())
    })
    .await
    .map_err(internal)?
}

/// "Hide when the countdown ends": switch the overlay off a moment after zero (the screens
/// already stop drawing it at zero), unless it was switched off and on again or edited since.
fn arm(state: &Arc<AppState>, e: Expiry) {
    let st = Arc::clone(state);
    tokio::spawn(async move {
        let wait = (e.end_ms - overlays::now_ms()).max(0) as u64 + 1000;
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        if st.overlays.expire(&e.id, e.seq) {
            st.broadcast_now();
        }
    });
}

/// Save (create or replace) an overlay. The id comes from the console, so a new overlay is
/// saved the same way as an edited one.
async fn save(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    Json(mut ov): Json<Overlay>,
) -> Result<Json<Value>, ApiError> {
    if !overlays::valid_id(&id) {
        return Err(bad("Not an overlay id".into()));
    }
    ov.id = id;
    let ov = overlays::normalize_overlay(ov).map_err(bad)?;
    check_pictures(&state, &peer, &ov.items).await?;
    let saved = ov.clone();
    let st = Arc::clone(&state);
    let expiry = tokio::task::spawn_blocking(move || st.overlays.save(ov))
        .await
        .map_err(internal)?
        .map_err(store_error)?;
    if let Some(e) = expiry {
        arm(&state, e);
    }
    // On the projector at once when it is on.
    state.broadcast_now();
    Ok(Json(json!({ "overlay": saved, "active": state.overlays.active_ids() })))
}

async fn remove(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let found = tokio::task::spawn_blocking(move || st.overlays.delete(&id))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    if !found {
        return Err((StatusCode::NOT_FOUND, "No such overlay".into()));
    }
    state.broadcast_now();
    Ok(Json(list_json(&state)))
}

#[derive(Deserialize)]
struct ActiveReq {
    on: bool,
}

async fn set_active(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<ActiveReq>,
) -> Result<Json<Value>, ApiError> {
    let expiry = state
        .overlays
        .set_active(&id, req.on, overlays::now_ms())
        .map_err(|e| (StatusCode::NOT_FOUND, e))?;
    if let Some(e) = expiry {
        arm(&state, e);
    }
    state.broadcast_now();
    Ok(Json(json!({ "active": state.overlays.active_ids() })))
}

async fn all_off(State(state): State<Arc<AppState>>) -> Json<Value> {
    if state.overlays.all_off() {
        state.broadcast_now();
    }
    Json(json!({ "active": [] }))
}

/// The system file dialog for a picture item, on the computer running OpenWorship. The picture
/// is not added to the Images library; it may be shown from now on (the editor draws it before
/// the item is saved).
async fn pick_image(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&peer)?;
    let (title, label) = if state.get_settings().language == "bg" {
        ("Избор на картина", "Изображения")
    } else {
        ("Choose a picture", "Images")
    };
    let paths = crate::file_picker::pick_files_labeled(title, label, crate::pictures::IMAGE_EXTENSIONS)
        .await
        .map_err(internal)?;
    let path = paths
        .into_iter()
        .find(|p| p.len() <= overlays::MAX_PATH && crate::pictures::is_picture(std::path::Path::new(p)));
    if let Some(p) = &path {
        state.overlays.allow_picture(p);
    }
    Ok(Json(json!({ "path": path })))
}

#[derive(Deserialize)]
struct SlideQuery {
    song_id: Option<i64>,
    custom_id: Option<i64>,
}

/// All slide items of one song (verse key -> items) or custom slide (index -> items).
async fn get_slide_items(State(state): State<Arc<AppState>>, Query(q): Query<SlideQuery>) -> Result<Json<Value>, ApiError> {
    let items = match (q.song_id, q.custom_id) {
        (Some(id), None) => state.overlays.items_of_song(id),
        (None, Some(id)) => state.overlays.items_of_custom(id),
        _ => return Err(bad("Give song_id or custom_id".into())),
    };
    Ok(Json(json!({ "items": items })))
}

#[derive(Deserialize)]
struct SlideItemsReq {
    song_id: Option<i64>,
    /// OpenLP verse key ("v1") for a song.
    key: Option<String>,
    custom_id: Option<i64>,
    /// Slide index for a custom slide.
    index: Option<usize>,
    #[serde(default)]
    items: Vec<Item>,
}

/// Custom slides with more slides than this don't exist in practice.
const MAX_CUSTOM_INDEX: usize = 999;

fn slide_ref_of(req: &SlideItemsReq) -> Result<SlideRef, ApiError> {
    match (req.song_id, req.custom_id) {
        (Some(id), None) => {
            let key = req
                .key
                .as_deref()
                .and_then(overlays::verse_key)
                .ok_or_else(|| bad("Not an OpenLP verse key".into()))?;
            Ok(SlideRef::Song(id, key))
        }
        (None, Some(id)) => match req.index {
            Some(i) if i <= MAX_CUSTOM_INDEX => Ok(SlideRef::Custom(id, i)),
            _ => Err(bad("Give the slide's index".into())),
        },
        _ => Err(bad("Give song_id or custom_id".into())),
    }
}

/// Set the items of one slide (no items removes them). Only OpenWorship's own file changes:
/// the song's lyrics in songs.sqlite stay exactly as they are.
async fn save_slide_items(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<SlideItemsReq>,
) -> Result<Json<Value>, ApiError> {
    let r = slide_ref_of(&req)?;
    let items = overlays::normalize_items(req.items).map_err(bad)?;
    check_pictures(&state, &peer, &items).await?;
    let saved = items.clone();
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || st.overlays.set_slide_items(&r, items))
        .await
        .map_err(internal)?
        .map_err(store_error)?;
    // The live slide (and Preview) show the change at once.
    state.broadcast_now();
    Ok(Json(json!({ "items": saved })))
}

/// Which slides have items, for the console's markers on slides.
async fn index(State(state): State<Arc<AppState>>) -> Json<Value> {
    let (songs, custom) = state.overlays.index();
    Json(json!({ "songs": songs, "custom": custom }))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Request, StatusCode};
    use serde_json::{Value, json};
    use std::net::SocketAddr;
    use std::sync::Arc;
    use tower::ServiceExt;

    const LAN: [u8; 4] = [192, 168, 88, 50];
    const LOCAL: [u8; 4] = [127, 0, 0, 1];

    struct Env {
        _dir: tempfile::TempDir,
        data: std::path::PathBuf,
        state: Arc<crate::state::AppState>,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
        let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
        Env { _dir: dir, data, state }
    }

    async fn call(e: &Env, peer: [u8; 4], method: &str, uri: &str, headers: &[(&str, &str)], body: Option<Value>) -> (StatusCode, Value) {
        let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let body = match body {
            Some(v) => {
                req = req.header("content-type", "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let resp = app.oneshot(req.body(body).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    fn countdown_overlay() -> Value {
        json!({
            "name": "Начало",
            "obs": true,
            "items": [{ "id": "cd", "type": "countdown", "x": 30, "y": 40, "w": 40, "h": 20, "text": "Начало след {time}",
                        "countdown": { "mode": "duration", "duration": 300 } }]
        })
    }

    #[tokio::test]
    async fn an_overlay_is_saved_switched_on_and_reaches_the_snapshot() {
        let e = env();
        let (status, body) = call(&e, LOCAL, "PUT", "/api/overlays/ov1", &[], Some(countdown_overlay())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["overlay"]["id"], "ov1");
        assert!(e.data.join(crate::overlays::OVERLAYS_FILE).exists());
        assert!(e.state.snapshot().overlays.active.is_empty(), "saved, not on");

        let (status, _) = call(&e, LOCAL, "POST", "/api/overlays/ov1/active", &[], Some(json!({ "on": true }))).await;
        assert_eq!(status, StatusCode::OK);
        let snap = e.state.snapshot();
        assert_eq!(snap.overlays.active.len(), 1);
        assert_eq!(snap.overlays.active[0].items[0].kind, "countdown");
        assert!(snap.overlays.active[0].obs);

        // Clear and Black are slide things: the overlay stays on (the projector page hides it
        // under Black itself).
        e.state.clear_layer("text");
        e.state.set_mask(crate::model::MaskMode::Black);
        assert_eq!(e.state.snapshot().overlays.active.len(), 1);

        let (status, _) = call(&e, LOCAL, "POST", "/api/overlays/nope/active", &[], Some(json!({ "on": true }))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (_, body) = call(&e, LOCAL, "POST", "/api/overlays/all-off", &[], None).await;
        assert_eq!(body["active"], json!([]));
        assert!(e.state.snapshot().overlays.active.is_empty());

        let (status, _) = call(&e, LOCAL, "DELETE", "/api/overlays/ov1", &[], None).await;
        assert_eq!(status, StatusCode::OK);
        let (_, body) = call(&e, LOCAL, "GET", "/api/overlays", &[], None).await;
        assert_eq!(body["overlays"], json!([]));
    }

    #[tokio::test]
    async fn bad_overlays_are_refused() {
        let e = env();
        let mut bad = countdown_overlay();
        bad["items"][0]["type"] = json!("hologram");
        let (status, _) = call(&e, LOCAL, "PUT", "/api/overlays/ov1", &[], Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(&e, LOCAL, "PUT", "/api/overlays/a%20b", &[], Some(countdown_overlay())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "ids are letters, digits, - and _");
        let many: Vec<Value> = (0..crate::overlays::MAX_ITEMS + 1).map(|_| json!({ "type": "text" })).collect();
        let (status, _) = call(&e, LOCAL, "PUT", "/api/overlays/ov2", &[], Some(json!({ "name": "x", "items": many }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // One overlay more than the limit: the request's fault (400), not the server's.
        for i in 0..crate::overlays::MAX_OVERLAYS {
            let (status, _) = call(&e, LOCAL, "PUT", &format!("/api/overlays/n{i}"), &[], Some(json!({ "name": "x", "items": [] }))).await;
            assert_eq!(status, StatusCode::OK);
        }
        let (status, body) = call(&e, LOCAL, "PUT", "/api/overlays/one-more", &[], Some(json!({ "name": "x", "items": [] }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    #[tokio::test]
    async fn other_devices_cannot_show_any_file_and_cannot_pick_files() {
        let e = env();
        let secret = e.data.join("..").join("private.png");
        let item = json!({ "name": "x", "items": [{ "type": "image", "image": { "path": secret } }] });
        let (status, _) = call(&e, LAN, "PUT", "/api/overlays/pic", &[], Some(item.clone())).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(&e, LAN, "PUT", "/api/slide-items", &[], Some(json!({ "custom_id": 1, "index": 0, "items": item["items"] }))).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(&e, LAN, "POST", "/api/overlays/pick-image", &[], None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        // Text from another device is fine.
        let (status, _) = call(&e, LAN, "PUT", "/api/overlays/ok", &[], Some(countdown_overlay())).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn changes_from_other_websites_and_without_login_are_refused() {
        let e = env();
        let evil = [("origin", "http://evil.example"), ("host", "127.0.0.1:4317")];
        for (method, uri, body) in [
            ("PUT", "/api/overlays/ov1", Some(countdown_overlay())),
            ("POST", "/api/overlays/ov1/active", Some(json!({ "on": true }))),
            ("POST", "/api/overlays/all-off", None),
            ("DELETE", "/api/overlays/ov1", None),
            ("PUT", "/api/slide-items", Some(json!({ "song_id": 1, "key": "v1", "items": [] }))),
        ] {
            let (status, _) = call(&e, LOCAL, method, uri, &evil, body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri} from another website");
        }
        e.state.auth.set_password(Some("amazing-grace"), false).unwrap();
        for (method, uri, body) in [
            ("GET", "/api/overlays", None),
            ("PUT", "/api/overlays/ov1", Some(countdown_overlay())),
            ("POST", "/api/overlays/ov1/active", Some(json!({ "on": true }))),
            ("PUT", "/api/slide-items", Some(json!({ "song_id": 1, "key": "v1", "items": [] }))),
            ("GET", "/api/slide-items/index", None),
        ] {
            let (status, _) = call(&e, LAN, method, uri, &[], body).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} without logging in");
        }
    }

    #[tokio::test]
    async fn slide_items_are_kept_outside_openlps_files() {
        let e = env();
        let songs_db = e.data.join("songs").join("songs.sqlite");
        let before = std::fs::read(&songs_db).ok();
        let items = json!([{ "type": "text", "text": "Слава", "x": 5, "y": 5, "w": 30, "h": 10 }]);
        let (status, body) = call(&e, LOCAL, "PUT", "/api/slide-items", &[], Some(json!({ "song_id": 336, "key": "V1", "items": items }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (_, body) = call(&e, LOCAL, "GET", "/api/slide-items?song_id=336", &[], None).await;
        assert_eq!(body["items"]["v1"][0]["text"], "Слава");
        let (_, body) = call(&e, LOCAL, "GET", "/api/slide-items/index", &[], None).await;
        assert_eq!(body["songs"]["336"], json!(["v1"]));
        assert_eq!(std::fs::read(&songs_db).ok(), before, "songs.sqlite untouched");
        assert!(e.data.join(crate::overlays::SLIDE_ITEMS_FILE).exists());

        let (status, _) = call(&e, LOCAL, "PUT", "/api/slide-items", &[], Some(json!({ "song_id": 336, "key": "../v1", "items": [] }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(&e, LOCAL, "PUT", "/api/slide-items", &[], Some(json!({ "items": [] }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(&e, LOCAL, "GET", "/api/slide-items", &[], None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}
