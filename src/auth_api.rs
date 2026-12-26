//! Network access over HTTP (see src/auth.rs): the guard in front of every route, the login /
//! pairing routes for devices, and the settings routes for the computer running OpenWorship.
//!
//! The guard, for every request:
//! 1. Host must be an IP address, `localhost` or this computer's own name (DNS rebinding).
//! 2. POST/PUT/PATCH/DELETE and WebSocket upgrades that carry an Origin must come from a page
//!    served by this same address (another website open in a browser on this computer).
//!    Requests without Origin (curl, OBS's own requests) are not browsers' cross-site requests.
//! 3. With a password set, devices other than this computer need their device cookie, except
//!    for the login page and its files, (when allowed) the read-only screens, and the public page
//!    /lyrics with its own feed, which are 404 while it is off (src/lyrics.rs).

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;
use std::sync::Arc;

use crate::auth::{self, Access};
use crate::state::AppState;

/// Read-only screens: these pages, their WebSocket feed and the pictures they draw may open
/// without logging in when "Allow viewing screens without login" is on.
const VIEW_PAGES: [&str; 4] = ["/display", "/stage", "/obs", "/chords"];
const VIEW_ROLES: [&str; 4] = ["display", "stage", "obs", "chords"];

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/auth/status", get(status))
        .route("/api/auth/login", post(login))
        .route("/api/auth/pair", post(pair))
        .route("/api/auth/logout", post(logout))
        // Only on the computer running OpenWorship:
        .route("/api/auth/settings", get(settings))
        .route("/api/auth/password", post(set_password))
        .route("/api/auth/viewers", put(set_viewers))
        .route("/api/auth/devices", axum::routing::delete(remove_all))
        .route("/api/auth/devices/{id}", put(rename_device).delete(remove_device))
}

/// The device token: the cookie of a logged-in browser, or `Authorization: Bearer <key>` from a
/// Stream Deck / Companion / script given a key in Settings → Integrations (src/integrations).
fn token(headers: &HeaderMap) -> Option<String> {
    let cookies: Vec<&str> = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).collect();
    auth::token_from_cookies(&cookies).or_else(|| {
        let v = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
        let (scheme, key) = v.split_once(' ')?;
        Some(key.trim().to_string()).filter(|k| scheme.eq_ignore_ascii_case("bearer") && !k.is_empty())
    })
}

fn trimmed(path: &str) -> &str {
    let t = path.trim_end_matches('/');
    if t.is_empty() { "/" } else { t }
}

/// A file of the web app (scripts, styles, icons): the same for everybody, nothing secret.
fn is_static_file(path: &str) -> bool {
    !path.starts_with("/api/") && path != "/ws" && path.rsplit('/').next().is_some_and(|last| last.contains('.'))
}

/// Opens without a device cookie: the login page and what it needs.
fn is_public(method: &Method, path: &str) -> bool {
    let p = trimmed(path);
    (method == Method::GET && (p == "/login" || is_static_file(path) || path == crate::lyrics::PAGE || path == crate::lyrics::FEED))
        || matches!(p, "/api/auth/status" | "/api/auth/login" | "/api/auth/pair" | "/api/auth/logout")
}

/// Part of a read-only screen (only GET: nothing on these paths changes anything).
fn is_viewer(method: &Method, path: &str, query: Option<&str>) -> bool {
    if method != Method::GET && method != Method::HEAD {
        return false;
    }
    let p = trimmed(path);
    if VIEW_PAGES.contains(&p) || p == "/api/pictures/file" || p == "/api/live/background" || p == "/api/settings/logo" {
        return true;
    }
    // A named output (src/outputs.rs): /display/<id>.
    if p.strip_prefix("/display/").is_some_and(crate::outputs::valid_id) {
        return true;
    }
    if let Some(theme) = p.strip_prefix("/api/themes/") {
        return theme.ends_with("/bg") || theme.ends_with("/thumb");
    }
    if p == "/ws" {
        let role = query
            .unwrap_or("")
            .split('&')
            .find_map(|kv| kv.strip_prefix("role="))
            .unwrap_or("");
        return VIEW_ROLES.contains(&role);
    }
    false
}

/// A page the browser navigates to (not an API call, a file or the WebSocket).
fn is_page(path: &str) -> bool {
    !path.starts_with("/api/") && trimmed(path) != "/ws" && !is_static_file(path)
}

fn changes_state(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn is_ws_upgrade(headers: &HeaderMap) -> bool {
    headers
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

fn refuse(status: StatusCode, error: &str, message: &str) -> Response {
    (status, Json(json!({ "error": error, "message": message }))).into_response()
}

pub async fn guard(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut req: Request,
    next: Next,
) -> Response {
    let headers = req.headers();
    // A Host that isn't plain text is refused like an unknown name (not taken as no Host).
    let host = match headers.get(header::HOST).map(|v| v.to_str()) {
        None => None,
        Some(Ok(h)) => Some(h.to_string()),
        Some(Err(_)) => return refuse(StatusCode::BAD_REQUEST, "unknown_host", "The Host header is not readable"),
    };
    if let Some(h) = host.as_deref() {
        if !state.auth.host_allowed(h) {
            return refuse(
                StatusCode::FORBIDDEN,
                "unknown_host",
                "Open OpenWorship by this computer's IP address or name (set OPENWORSHIP_ALLOWED_HOSTS for other names)",
            );
        }
    }
    if changes_state(req.method()) || is_ws_upgrade(headers) {
        if let Some(origin) = headers.get(header::ORIGIN) {
            let ok = match (origin.to_str(), host.as_deref()) {
                (Ok(o), Some(h)) => auth::Auth::origin_matches(o, h),
                _ => false,
            };
            if !ok {
                tracing::warn!("Refused a cross-site {} {} from {}", req.method(), req.uri().path(), peer.ip());
                return refuse(StatusCode::FORBIDDEN, "cross_site", "Refused: this request came from another website");
            }
        }
    }

    let device_token = token(headers);
    let access = state.auth.access(peer.ip(), device_token.as_deref());
    let path = req.uri().path().to_string();
    let access = if access.allowed() {
        access
    } else if is_public(req.method(), &path) {
        Access::None
    } else if state.auth.allow_viewers() && is_viewer(req.method(), &path, req.uri().query()) {
        Access::Viewer
    } else if req.method() == Method::GET && is_page(&path) && !is_ws_upgrade(req.headers()) {
        // A page: to the login page, and back here afterwards.
        let back = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/");
        let to = format!("/login?next={}", urlencoding::encode(back));
        return (StatusCode::SEE_OTHER, [(header::LOCATION, to), (header::CACHE_CONTROL, "no-store".into())]).into_response();
    } else {
        return refuse(StatusCode::UNAUTHORIZED, "login_required", "Log in on this device first");
    };
    // Browsers keep a cookie at most 400 days (Chrome), whatever it asks for: each page a
    // logged-in device opens gives it the same token again, so a device used once a year or
    // more often stays logged in until it is removed.
    let refresh = matches!(access, Access::Device(_)) && req.method() == Method::GET && is_page(&path);
    req.extensions_mut().insert(access);
    let mut resp = next.run(req).await;
    if let (true, Some(t)) = (refresh, device_token) {
        if let Ok(v) = header::HeaderValue::from_str(&auth::set_cookie(&t)) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}

async fn status(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let access = state.auth.access(peer.ip(), token(&headers).as_deref());
    let device = match &access {
        Access::Device(id) => state.auth.devices().into_iter().find(|d| &d.id == id).map(|d| json!({ "id": d.id, "label": d.label })),
        _ => None,
    };
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "password_set": state.auth.password_set(),
            "access": access.as_str(),
            "logged_in": access.allowed(),
            "local": auth::is_local(peer.ip()),
            "allow_viewers": state.auth.allow_viewers(),
            "language": state.get_settings().language,
            "device": device,
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct LoginReq {
    #[serde(default)]
    password: String,
}

#[derive(Deserialize)]
struct PairReq {
    #[serde(default)]
    code: String,
}

fn too_many(wait: u64) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, wait.to_string())],
        Json(json!({ "error": "too_many_attempts", "retry_after": wait, "message": "Too many wrong attempts: wait and try again" })),
    )
        .into_response()
}

/// Already allowed without logging in (this computer, or no password): nothing to do.
fn no_login_needed(state: &AppState, peer: &SocketAddr) -> Option<Response> {
    (auth::is_local(peer.ip()) || !state.auth.password_set()).then(|| Json(json!({ "ok": true, "cookie": false })).into_response())
}

/// A new device: its cookie, and a note in the log (never the password or the token).
fn logged_in(state: &AppState, peer: &SocketAddr, headers: &HeaderMap, how: &str) -> Response {
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let label = auth::device_label(ua);
    state.auth.login_succeeded(peer.ip());
    match state.auth.add_device(&label, peer.ip()) {
        Ok(token) => {
            tracing::info!("Network access: {label} ({}) logged in with {how}", peer.ip());
            (
                [(header::SET_COOKIE, auth::set_cookie(&token)), (header::CACHE_CONTROL, "no-store".into())],
                Json(json!({ "ok": true, "cookie": true, "label": label })),
            )
                .into_response()
        }
        Err(e) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "save_failed", &e),
    }
}

async fn login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginReq>,
) -> Response {
    if let Some(r) = no_login_needed(&state, &peer) {
        return r;
    }
    if let Err(wait) = state.auth.login_allowed(peer.ip()) {
        return too_many(wait);
    }
    // Held until a failure is counted, so the next guess waiting for its turn sees it.
    let mut turn = None;
    let ok = if body.password.is_empty() || body.password.chars().count() > auth::MAX_PASSWORD {
        false
    } else {
        let Ok(permit) = state.auth.hashing.acquire().await else {
            return refuse(StatusCode::SERVICE_UNAVAILABLE, "busy", "Try again");
        };
        turn = Some(permit);
        // Checked again now that it is this request's turn: many guesses sent at once all
        // passed the first check while they waited, and each must count the failures before it.
        if let Err(wait) = state.auth.login_allowed(peer.ip()) {
            return too_many(wait);
        }
        let st = Arc::clone(&state);
        tokio::task::spawn_blocking(move || st.auth.check_password(&body.password)).await.unwrap_or(false)
    };
    if !ok {
        let wait = state.auth.login_failed(peer.ip());
        drop(turn);
        tracing::info!("Network access: wrong password from {}", peer.ip());
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "wrong_password", "retry_after": wait, "message": "Wrong password" })),
        )
            .into_response();
    }
    logged_in(&state, &peer, &headers, "the password")
}

async fn pair(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PairReq>,
) -> Response {
    if let Some(r) = no_login_needed(&state, &peer) {
        return r;
    }
    if let Err(wait) = state.auth.login_allowed(peer.ip()) {
        return too_many(wait);
    }
    if !state.auth.redeem_pair_code(&body.code) {
        let wait = state.auth.login_failed(peer.ip());
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "bad_code", "retry_after": wait, "message": "This QR code has expired or was already used" })),
        )
            .into_response();
    }
    logged_in(&state, &peer, &headers, "the console's QR code")
}

/// "Log out this device", from the device itself.
async fn logout(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Access::Device(id) = state.auth.access(peer.ip(), token(&headers).as_deref()) {
        let _ = state.auth.remove_devices(Some(&id));
    }
    ([(header::SET_COOKIE, auth::clear_cookie())], Json(json!({ "ok": true }))).into_response()
}

fn local(peer: &SocketAddr) -> Result<(), Response> {
    crate::api::local_only(peer).map_err(|(s, m)| refuse(s, "local_only", &m))
}

pub fn settings_json(state: &AppState) -> serde_json::Value {
    let devices: Vec<_> = state
        .auth
        .devices()
        .into_iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "created": d.created, "last_seen": d.last_seen, "last_ip": d.last_ip }))
        .collect();
    json!({
        "password_set": state.auth.password_set(),
        "unreadable": state.auth.unreadable(),
        "allow_viewers": state.auth.allow_viewers(),
        "lyrics": state.lyrics.is_on(),
        "store_path": state.auth.store_path().map(|p| p.display().to_string()),
        "min_password": auth::MIN_PASSWORD,
        "devices": devices,
    })
}

async fn settings(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Response {
    if let Err(r) = local(&peer) {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(settings_json(&state))).into_response()
}

fn done(state: &AppState, res: Result<(), String>) -> Response {
    match res {
        Ok(()) => Json(settings_json(state)).into_response(),
        Err(e) => refuse(StatusCode::BAD_REQUEST, "failed", &e),
    }
}

#[derive(Deserialize)]
struct PasswordReq {
    /// The new password; null removes it (the network is open again).
    password: Option<String>,
    #[serde(default)]
    logout_all: bool,
}

async fn set_password(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(body): Json<PasswordReq>,
) -> Response {
    if let Err(r) = local(&peer) {
        return r;
    }
    let st = Arc::clone(&state);
    let res = tokio::task::spawn_blocking(move || st.auth.set_password(body.password.as_deref(), body.logout_all))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    if res.is_ok() {
        tracing::info!("Network access: password {}", if state.auth.password_set() { "set" } else { "removed" });
    }
    done(&state, res)
}

#[derive(Deserialize)]
struct ViewersReq {
    allow: bool,
}

async fn set_viewers(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(body): Json<ViewersReq>,
) -> Response {
    if let Err(r) = local(&peer) {
        return r;
    }
    let res = state.auth.set_allow_viewers(body.allow);
    done(&state, res)
}

#[derive(Deserialize)]
struct RenameReq {
    label: String,
}

async fn rename_device(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    Json(body): Json<RenameReq>,
) -> Response {
    if let Err(r) = local(&peer) {
        return r;
    }
    match state.auth.rename_device(&id, &body.label) {
        Ok(true) => Json(settings_json(&state)).into_response(),
        Ok(false) => refuse(StatusCode::NOT_FOUND, "not_found", "No such device"),
        Err(e) => refuse(StatusCode::BAD_REQUEST, "failed", &e),
    }
}

async fn remove_device(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = local(&peer) {
        return r;
    }
    let res = state.auth.remove_devices(Some(&id)).map(|_| ());
    done(&state, res)
}

async fn remove_all(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Response {
    if let Err(r) = local(&peer) {
        return r;
    }
    let res = state.auth.remove_devices(None).map(|_| ());
    done(&state, res)
}

/// The QR code's address: on this computer, with a password set, it carries a one-time pairing
/// code so the phone that scans it is logged in without typing. Other devices get the plain one,
/// and so does a picture another website's page asks for (`same_origin` false): such a page
/// could otherwise ask for it again and again and push the console's own codes out.
pub fn remote_url(state: &AppState, peer: &SocketAddr, base: &str, same_origin: bool) -> String {
    if same_origin && auth::is_local(peer.ip()) && state.auth.password_set() {
        format!("{base}/login?pair={}&next=%2Fremote", state.auth.new_pair_code())
    } else {
        format!("{base}/remote")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_classes() {
        let get = Method::GET;
        assert!(is_public(&get, "/login"));
        assert!(is_public(&get, "/assets/index-abc.js"));
        assert!(!is_public(&get, "/api/service/export.osz"), "an API route with a dot is not a file");
        assert!(!is_public(&get, "/control"));
        assert!(is_viewer(&get, "/display", None));
        assert!(is_viewer(&get, "/chords/", None));
        assert!(is_viewer(&get, "/ws", Some("role=obs")));
        assert!(!is_viewer(&get, "/ws", Some("role=control")));
        assert!(!is_viewer(&get, "/ws", Some("role=remote")));
        assert!(is_viewer(&get, "/api/themes/Blue/bg", Some("v=1")));
        assert!(!is_viewer(&get, "/api/themes/Blue", None));
        assert!(!is_viewer(&Method::POST, "/display", None));
        assert!(!is_viewer(&get, "/api/state", None));
        assert!(is_page("/"));
        assert!(is_page("/remote"));
        assert!(!is_page("/api/state"));
        assert!(!is_page("/ws"));
    }
}
