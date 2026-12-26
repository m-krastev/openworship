//! OpenLP 3's remote API (`/api/v2/...`, OpenLP's openlp/core/api/versions/v2) and its state
//! WebSocket, on a port of their own (4316, OpenLP's), so tools made for OpenLP drive
//! OpenWorship unchanged: above all Bitfocus Companion's OpenLP module (companion-module-
//! openlp-http, "OpenLP version 3.0"), which always talks to port 4316 and asks
//! `/api/v2/core/system` where the WebSocket is. Here the WebSocket is on the same port.
//!
//! What is there: system/login/display, the service items (list, show, next/previous), the live
//! item (slides, show slide n, next/previous, clear) and alerts. What OpenLP's remote web page
//! needs beyond that (searching the libraries, themes, the live picture) is not.
//!
//! Access is OpenWorship's (src/auth.rs), not OpenLP's user name: this computer and, with no
//! network password, every device may control; with a password, a device logs in with
//! `POST /api/v2/core/login` and the network password (any user name) or a key made in
//! Settings → Integrations, and sends the token it gets in `Authorization`, as OpenLP's API
//! wants. The state WebSocket and `core/system` are open like OpenLP's: they carry counters
//! (slide number, blank or not), no text. Host and Origin are checked as on the main port.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        ConnectInfo, Path, Request, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use super::{Action, Status};
use crate::auth::{self, Access};
use crate::model::{AppSnapshot, MaskMode, ServiceItem, ServiceItemKind};
use crate::state::AppState;

/// The label of devices that logged in here with the network password.
const DEVICE_LABEL: &str = "OpenLP remote API (Companion)";

pub struct Server {
    stop: tokio::sync::watch::Sender<bool>,
}

impl Server {
    pub fn start(state: Arc<AppState>, host: String, port: u16, status: Arc<Mutex<Status>>) -> Self {
        let (stop, mut stopped) = tokio::sync::watch::channel(false);
        let ws_stop = stop.subscribe();
        tokio::spawn(async move {
            let listener = match tokio::net::TcpListener::bind((host.as_str(), port)).await {
                Ok(l) => l,
                Err(e) => {
                    let e = format!("Cannot listen on port {port} for the OpenLP API: {e} (is OpenLP running?)");
                    tracing::warn!("{e}");
                    status.lock().unwrap().openlp_api_error = Some(e);
                    return;
                }
            };
            tracing::info!("OpenLP remote API on port {port}");
            status.lock().unwrap().openlp_api_listening = Some(port);
            let app = router(state, port, ws_stop);
            let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .with_graceful_shutdown(async move {
                    let _ = stopped.wait_for(|s| *s).await;
                })
                .await;
        });
        Self { stop }
    }

    pub fn stop(self) {
        let _ = self.stop.send(true);
    }
}

#[derive(Clone)]
struct Api {
    app: Arc<AppState>,
    port: u16,
    stop: tokio::sync::watch::Receiver<bool>,
}

pub(crate) fn router(app: Arc<AppState>, port: u16, stop: tokio::sync::watch::Receiver<bool>) -> Router {
    let api = Api { app, port, stop };
    Router::new()
        .route("/", get(websocket))
        .route("/messages", get(websocket))
        .route("/api/v2/core/system", get(system))
        .route("/api/v2/core/language", get(language))
        .route("/api/v2/core/login", post(login))
        .route("/api/v2/core/display", post(display))
        .route("/api/v2/core/plugins", get(plugins))
        .route("/api/v2/service/items", get(service_items))
        .route("/api/v2/service/show", post(service_show))
        .route("/api/v2/service/show/{id}", post(service_show_id))
        .route("/api/v2/service/progress", post(service_progress))
        .route("/api/v2/controller/live-items", get(live_items))
        .route("/api/v2/controller/live-item", get(live_item))
        .route("/api/v2/controller/show", post(controller_show))
        .route("/api/v2/controller/progress", post(controller_progress))
        .route("/api/v2/controller/clear/{controller}", post(controller_clear))
        .route("/api/v2/plugins/alerts", post(alert))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(axum::middleware::from_fn_with_state(api.clone(), guard))
        .with_state(api)
}

// ---------------------------------------------------------------------------------------------
// Access

/// The token: OpenLP's API sends it as the whole `Authorization` value; `Bearer <token>` and
/// the console's cookie work too.
fn token(headers: &HeaderMap) -> Option<String> {
    let from_header = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim())
        .filter(|v| !v.is_empty() && !v.starts_with("Basic "))
        .map(|v| v.strip_prefix("Bearer ").unwrap_or(v).trim().to_string());
    from_header.or_else(|| {
        let cookies: Vec<&str> = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).collect();
        auth::token_from_cookies(&cookies)
    })
}

fn refuse(status: StatusCode) -> Response {
    status.into_response()
}

async fn guard(State(api): State<Api>, ConnectInfo(peer): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    let auth = &api.app.auth;
    let headers = req.headers();
    let host = headers.get(header::HOST).map(|v| v.to_str().map(str::to_string));
    let host = match host {
        None => None,
        Some(Ok(h)) => Some(h),
        Some(Err(_)) => return refuse(StatusCode::BAD_REQUEST),
    };
    if host.as_deref().is_some_and(|h| !auth.host_allowed(h)) {
        return refuse(StatusCode::FORBIDDEN);
    }
    let upgrade = headers.get(header::UPGRADE).is_some();
    if req.method() != Method::GET && req.method() != Method::HEAD || upgrade {
        if let Some(origin) = headers.get(header::ORIGIN) {
            let ok = matches!((origin.to_str(), host.as_deref()), (Ok(o), Some(h)) if auth::Auth::origin_matches(o, h));
            if !ok {
                tracing::warn!("OpenLP API: refused a cross-site {} {} from {}", req.method(), req.uri().path(), peer.ip());
                return refuse(StatusCode::FORBIDDEN);
            }
        }
    }
    let path = req.uri().path();
    let public = matches!(path, "/" | "/messages" | "/api/v2/core/system" | "/api/v2/core/login" | "/api/v2/core/language");
    if !public && !auth.access(peer.ip(), token(headers).as_deref()).allowed() {
        return refuse(StatusCode::UNAUTHORIZED);
    }
    next.run(req).await
}

/// Must this peer log in (OpenLP's "authentication enabled", per device)?
fn login_required(app: &AppState, peer: &SocketAddr) -> bool {
    app.auth.password_set() && !auth::is_local(peer.ip())
}

async fn system(State(api): State<Api>, ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Json<Value> {
    Json(json!({
        "websocket_port": api.port,
        "login_required": login_required(&api.app, &peer),
        "api_version": 2,
        "api_revision": 7,
    }))
}

async fn language(State(api): State<Api>) -> Json<Value> {
    Json(json!({ "language": api.app.get_settings().language }))
}

async fn plugins() -> Json<Value> {
    Json(json!([]))
}

async fn login(State(api): State<Api>, ConnectInfo(peer): ConnectInfo<SocketAddr>, body: Bytes) -> Response {
    let app = &api.app;
    if !login_required(app, &peer) {
        return Json(json!({ "token": "" })).into_response();
    }
    let password = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v["password"].as_str().map(str::to_string))
        .unwrap_or_default();
    if let Err(wait) = app.auth.login_allowed(peer.ip()) {
        return (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, wait.to_string())]).into_response();
    }
    // A key made in Settings (a device token) is its own token.
    if matches!(app.auth.access(peer.ip(), Some(password.trim())), Access::Device(_)) {
        app.auth.login_succeeded(peer.ip());
        return Json(json!({ "token": password.trim() })).into_response();
    }
    let mut turn = None;
    let ok = if password.is_empty() || password.chars().count() > auth::MAX_PASSWORD {
        false
    } else {
        let Ok(permit) = app.auth.hashing.acquire().await else {
            return refuse(StatusCode::SERVICE_UNAVAILABLE);
        };
        turn = Some(permit);
        if let Err(wait) = app.auth.login_allowed(peer.ip()) {
            return (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, wait.to_string())]).into_response();
        }
        let st = Arc::clone(app);
        tokio::task::spawn_blocking(move || st.auth.check_password(&password)).await.unwrap_or(false)
    };
    if !ok {
        app.auth.login_failed(peer.ip());
        drop(turn);
        tracing::info!("OpenLP API: wrong password from {}", peer.ip());
        return refuse(StatusCode::UNAUTHORIZED);
    }
    app.auth.login_succeeded(peer.ip());
    // Companion logs in again whenever it (re)starts: one device per address, not one per login.
    let ip = peer.ip().to_string();
    for d in app.auth.devices() {
        if d.label == DEVICE_LABEL && d.last_ip.as_deref() == Some(ip.as_str()) {
            let _ = app.auth.remove_devices(Some(&d.id));
        }
    }
    match app.auth.add_device(DEVICE_LABEL, peer.ip()) {
        Ok(token) => {
            tracing::info!("OpenLP API: {} logged in", peer.ip());
            Json(json!({ "token": token })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

// ---------------------------------------------------------------------------------------------
// Actions

fn body_json(body: &Bytes) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

fn act(api: &Api, action: Action) -> StatusCode {
    super::perform(&api.app, &action);
    StatusCode::NO_CONTENT
}

async fn display(State(api): State<Api>, body: Bytes) -> StatusCode {
    let action = match body_json(&body)["display"].as_str().unwrap_or("").to_ascii_lowercase().as_str() {
        "show" => Action::Show,
        "blank" => Action::Blank,
        "theme" => Action::Theme,
        "hide" | "desktop" => Action::Desktop,
        _ => return StatusCode::BAD_REQUEST,
    };
    act(&api, action)
}

fn progress(body: &Bytes, next: Action, prev: Action) -> Option<Action> {
    match body_json(body)["action"].as_str().unwrap_or("").to_ascii_lowercase().as_str() {
        "next" => Some(next),
        "previous" => Some(prev),
        _ => None,
    }
}

async fn service_progress(State(api): State<Api>, body: Bytes) -> StatusCode {
    match progress(&body, Action::NextItem, Action::PrevItem) {
        Some(a) => act(&api, a),
        None => StatusCode::BAD_REQUEST,
    }
}

async fn controller_progress(State(api): State<Api>, body: Bytes) -> StatusCode {
    match progress(&body, Action::NextSlide, Action::PrevSlide) {
        Some(a) => act(&api, a),
        None => StatusCode::BAD_REQUEST,
    }
}

/// A service item by its id (as `service/items` lists it) or by its place (from 0, as OpenLP).
fn show_item(api: &Api, id: &str) -> StatusCode {
    let snap = api.app.snapshot();
    let index = snap.service.iter().position(|s| s.id == id).or_else(|| id.trim().parse::<usize>().ok());
    match index {
        Some(i) if i < snap.service.len() => {
            api.app.service_select(i, true);
            StatusCode::NO_CONTENT
        }
        _ => StatusCode::BAD_REQUEST,
    }
}

async fn service_show(State(api): State<Api>, body: Bytes) -> StatusCode {
    let v = body_json(&body);
    let id = [&v["id"], &v["uid"]].into_iter().find_map(|x| match x {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    });
    match id {
        Some(id) => show_item(&api, &id),
        None => StatusCode::BAD_REQUEST,
    }
}

async fn service_show_id(State(api): State<Api>, Path(id): Path<String>) -> StatusCode {
    show_item(&api, &id)
}

async fn controller_show(State(api): State<Api>, body: Bytes) -> StatusCode {
    let v = body_json(&body)["id"].clone();
    let n = v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()));
    match n {
        Some(n) => act(&api, Action::Slide { n: n as usize + 1 }),
        None => StatusCode::BAD_REQUEST,
    }
}

async fn controller_clear(State(api): State<Api>, Path(controller): Path<String>) -> StatusCode {
    match controller.as_str() {
        "live" => act(&api, Action::ClearText),
        // OpenWorship's Preview isn't cleared from outside.
        "preview" => StatusCode::NO_CONTENT,
        _ => StatusCode::NOT_FOUND,
    }
}

async fn alert(State(api): State<Api>, body: Bytes) -> StatusCode {
    match body_json(&body)["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => act(&api, Action::Alert { text: t.to_string() }),
        None => StatusCode::BAD_REQUEST,
    }
}

// ---------------------------------------------------------------------------------------------
// What is live, in OpenLP's shapes

fn plugin_name(kind: ServiceItemKind) -> &'static str {
    match kind {
        ServiceItemKind::Song => "songs",
        ServiceItemKind::Bible => "bibles",
        // OpenLP has no web pages: as in a saved service, a text slide with the address.
        ServiceItemKind::Custom | ServiceItemKind::Web => "custom",
        ServiceItemKind::Media => "media",
        ServiceItemKind::Image => "images",
        ServiceItemKind::Presentation => "presentations",
    }
}

fn is_text(item: &ServiceItem) -> bool {
    matches!(item.kind, ServiceItemKind::Song | ServiceItemKind::Bible | ServiceItemKind::Custom | ServiceItemKind::Web)
}

/// The live item is this service item (by place, else by id).
fn is_live(snap: &AppSnapshot, index: usize) -> bool {
    let Some(live) = snap.layers.slide.item.as_ref() else { return false };
    snap.service.get(index).is_some_and(|s| s.id == live.id)
}

async fn service_items(State(api): State<Api>) -> Json<Value> {
    let snap = api.app.snapshot();
    Json(Value::Array(
        snap.service
            .iter()
            .enumerate()
            .map(|(i, s)| {
                json!({
                    "id": s.id,
                    "title": s.title,
                    "plugin": plugin_name(s.kind),
                    "ccli_number": s.ccli_number.clone().unwrap_or_default(),
                    "notes": s.notes,
                    "selected": is_live(&snap, i),
                    "is_valid": true,
                })
            })
            .collect(),
    ))
}

/// OpenLP's ServiceItem.to_dict(): the parts remote tools read.
fn item_dict(snap: &AppSnapshot, only_current: bool) -> Value {
    let Some(item) = snap.layers.slide.item.as_ref() else { return json!({}) };
    let current = snap.layers.slide.slide_index;
    let settings = &snap.settings;
    let caps = settings.all_caps && item.kind == ServiceItemKind::Song;
    let text_item = is_text(item);
    let slides: Vec<Value> = item
        .slides
        .iter()
        .enumerate()
        .filter(|(i, _)| !only_current || *i == current)
        .map(|(i, s)| {
            let (tag, text) = if text_item {
                (Value::from(s.tag.clone()), crate::obs_text::plain_text(&s.text, &settings.custom_format_tags, caps))
            } else {
                let name = s.image.as_deref().or(item.media_path.as_deref()).unwrap_or(&item.title);
                let name = std::path::Path::new(name).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                (Value::from(i + 1), name)
            };
            let html = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>");
            json!({
                "tag": tag,
                "title": item.title,
                "selected": i == current,
                "text": text,
                "html": html,
                "footer": s.footer.clone().unwrap_or_default(),
            })
        })
        .collect();
    let footer: Vec<String> = [item.title.clone(), item.authors.clone().unwrap_or_default(), item.copyright.clone().unwrap_or_default()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    json!({
        "id": item.id,
        "title": item.title,
        "name": plugin_name(item.kind),
        "type": if text_item { 1 } else if item.kind == ServiceItemKind::Media { 3 } else { 2 },
        "theme": item.theme_name,
        "footer": footer,
        "notes": item.notes,
        "audit": [],
        "data": {},
        "fromPlugin": false,
        "capabilities": [],
        "backgroundAudio": [],
        "isThemeOverwritten": false,
        "slides": slides,
    })
}

async fn live_items(State(api): State<Api>) -> Json<Value> {
    let snap = api.app.snapshot();
    Json(item_dict(&snap, false))
}

async fn live_item(State(api): State<Api>) -> Json<Value> {
    let snap = api.app.snapshot();
    Json(item_dict(&snap, true))
}

/// OpenLP's WebSocketPoller state. `service` goes up whenever the service list changes
/// (Companion then fetches the list again).
pub(crate) fn poll_state(app: &AppState, snap: &AppSnapshot, secure: bool) -> Value {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for s in &snap.service {
        (&s.id, &s.title).hash(&mut h);
    }
    let sig = h.finish();
    let service = {
        let mut c = app.integrations.service_counter.lock().unwrap();
        if c.1 == 0 || c.0 != sig {
            *c = (sig, c.1 + 1);
        }
        c.1
    };
    let live = snap.layers.slide.item.as_ref();
    let mask = snap.layers.mask;
    json!({ "results": {
        "counter": live.map(|i| i.slides.len()).unwrap_or(0),
        "service": service,
        "slide": snap.layers.slide.slide_index,
        "item": live.map(|i| i.id.as_str()).unwrap_or(""),
        "twelve": false,
        "blank": mask == MaskMode::Black,
        "theme": mask == MaskMode::Theme,
        "display": mask == MaskMode::Desktop,
        "version": 3,
        "isSecure": secure,
        "chordNotation": "english",
    }})
}

async fn websocket(
    State(api): State<Api>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    ws: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
) -> Response {
    match ws {
        Ok(ws) => {
            let secure = login_required(&api.app, &peer);
            ws.on_upgrade(move |socket| state_feed(socket, api, secure)).into_response()
        }
        Err(_) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], "OpenWorship: OpenLP 3 remote API (/api/v2)\n").into_response(),
    }
}

async fn state_feed(socket: WebSocket, api: Api, secure: bool) {
    let (mut tx, mut rx) = socket.split();
    let mut updates = api.app.subscribe();
    let mut stop = api.stop.clone();
    let mut last = poll_state(&api.app, &api.app.snapshot(), secure).to_string();
    if tx.send(Message::Text(last.clone().into())).await.is_err() {
        return;
    }
    loop {
        let snap = tokio::select! {
            r = updates.recv() => match r {
                Ok(s) => s,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => api.app.snapshot(),
                Err(_) => break,
            },
            m = rx.next() => match m {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => continue,
            },
            _ = stop.wait_for(|s| *s) => break,
        };
        let now = poll_state(&api.app, &snap, secure).to_string();
        if now != last {
            if tx.send(Message::Text(now.clone().into())).await.is_err() {
                break;
            }
            last = now;
        }
    }
    let _ = tx.close().await;
}
