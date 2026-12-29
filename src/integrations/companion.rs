//! HTTP routes for Bitfocus Companion, Stream Deck plugins and scripts (docs/control-api.md):
//!
//! - `POST /api/control/{action}` and `POST /api/control/{action}/{arg}` (`item/3`,
//!   `slide/2`, `section/C`, `alert/Text`), or `POST /api/control` with the action as JSON;
//! - `GET /api/control/state`: a small summary of what is live, for button feedback.
//!
//! They sit behind the same guard as everything else (src/auth_api.rs): with a network password
//! set, a device needs its key, sent as `Authorization: Bearer <key>` (Companion's Generic HTTP
//! module can add that header). Keys are made in Settings → Integrations on this computer and
//! are ordinary logged-in devices, removable under Network access.
//!
//! Also the routes for the settings page (`/api/integrations...`): reading them is open to the
//! consoles, changing them only to this computer (they hold the OBS password and open ports).

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;

use super::{ACTION_NAMES, Action, IntegrationsConfig};
use crate::model::{AppSnapshot, MaskMode, ServiceItemKind};
use crate::state::AppState;

type ApiError = (StatusCode, String);

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/control", post(control_json))
        .route("/api/control/state", get(control_state))
        .route("/api/control/{action}", post(control))
        .route("/api/control/{action}/{arg}", post(control_arg))
        .route("/api/integrations", get(get_integrations).put(put_integrations))
        .route("/api/integrations/obs/test", post(obs_test))
        .route("/api/integrations/key", post(new_key))
        .route("/api/integrations/midi/ports", get(midi_ports))
}

pub fn kind_name(kind: ServiceItemKind) -> &'static str {
    match kind {
        ServiceItemKind::Song => "song",
        ServiceItemKind::Bible => "bible",
        ServiceItemKind::Custom => "custom",
        ServiceItemKind::Media => "video",
        ServiceItemKind::Image => "image",
        ServiceItemKind::Presentation => "presentation",
        ServiceItemKind::Web => "web",
    }
}

fn mask_name(mask: MaskMode) -> &'static str {
    match mask {
        MaskMode::Normal => "show",
        MaskMode::Black => "blank",
        MaskMode::Theme => "theme",
        MaskMode::Desktop => "desktop",
        MaskMode::ClearText => "text-hidden",
    }
}

/// What a Stream Deck button may want to show: numbers count from 1.
pub fn state_json(snap: &AppSnapshot) -> Value {
    let live = snap.layers.slide.item.as_ref();
    let idx = snap.layers.slide.slide_index;
    // The live item's place in the service, if it is from the service.
    let live_n = snap
        .active_service_index
        .filter(|&i| live.is_some_and(|l| snap.service.get(i).is_some_and(|s| s.id == l.id)))
        .map(|i| i + 1);
    json!({
        "display": mask_name(snap.layers.mask),
        "blank": snap.layers.mask != MaskMode::Normal,
        "live": live.map(|item| json!({
            "n": live_n,
            "title": item.title,
            "kind": kind_name(item.kind),
            "slide": idx + 1,
            "slides": item.slides.len(),
            "tag": item.slides.get(idx).map(|s| s.tag.as_str()).unwrap_or(""),
        })),
        "preview": snap.preview.item.as_ref().map(|i| json!({ "title": i.title, "kind": kind_name(i.kind) })),
        "service": snap.service.iter().enumerate().map(|(i, s)| json!({
            "n": i + 1,
            "title": s.title,
            "kind": kind_name(s.kind),
            "live": live_n == Some(i + 1),
        })).collect::<Vec<_>>(),
        "alert": snap.layers.props.alert_text,
    })
}

async fn control_state(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(state_json(&state.snapshot()))
}

#[derive(Deserialize, Default)]
struct ArgQuery {
    n: Option<String>,
    tag: Option<String>,
    text: Option<String>,
}

fn run(state: &Arc<AppState>, action: Option<Action>, name: &str) -> Result<Json<Value>, ApiError> {
    let action = action.ok_or_else(|| {
        (StatusCode::BAD_REQUEST, format!("Unknown action or missing number/text: {name} (actions: {})", ACTION_NAMES.join(", ")))
    })?;
    let snap = super::perform(state, &action);
    Ok(Json(state_json(&snap)))
}

async fn control(
    State(state): State<Arc<AppState>>,
    Path(action): Path<String>,
    Query(q): Query<ArgQuery>,
    body: Option<Json<ArgQuery>>,
) -> Result<Json<Value>, ApiError> {
    let b = body.map(|b| b.0).unwrap_or_default();
    let arg = q.n.or(q.tag).or(q.text).or(b.n).or(b.tag).or(b.text);
    run(&state, Action::from_name(&action, arg.as_deref()), &action)
}

async fn control_arg(
    State(state): State<Arc<AppState>>,
    Path((action, arg)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    run(&state, Action::from_name(&action, Some(&arg)), &action)
}

async fn control_json(State(state): State<Arc<AppState>>, Json(action): Json<Action>) -> Result<Json<Value>, ApiError> {
    let name = action.name();
    run(&state, Some(action), name)
}

// ---------------------------------------------------------------------------------------------
// Settings

fn integrations_json(state: &AppState) -> Value {
    let me = &state.integrations;
    json!({
        "config": me.config().public_json(),
        "status": me.status(),
        "features": { "midi": cfg!(feature = "midi"), "osc": cfg!(feature = "osc") },
        "actions": ACTION_NAMES,
        "port": state.port,
    })
}

async fn get_integrations(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(integrations_json(&state))
}

#[derive(Deserialize)]
struct PutReq {
    config: IntegrationsConfig,
    /// A new OBS password; absent = keep the saved one, "" = none.
    #[serde(default)]
    obs_password: Option<String>,
}

async fn put_integrations(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<PutReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let c = &req.config;
    for (on, port, what) in [(c.openlp_api.enabled, c.openlp_api.port, "OpenLP API"), (c.osc.enabled, c.osc.port, "OSC")] {
        if on && port < 1024 {
            return Err((StatusCode::BAD_REQUEST, format!("{what}: choose a port from 1024 to 65535")));
        }
    }
    if c.openlp_api.enabled && c.openlp_api.port == state.port {
        return Err((StatusCode::BAD_REQUEST, "OpenLP API: that is OpenWorship's own port".into()));
    }
    for ip in &c.osc.allow_from {
        if ip.trim().parse::<std::net::IpAddr>().is_err() {
            return Err((StatusCode::BAD_REQUEST, format!("OSC: not an IP address: {ip}")));
        }
    }
    state.integrations.save(req.config, req.obs_password).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    super::apply(&state);
    // Give a listener a moment to report a port that is taken.
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    Ok(Json(integrations_json(&state)))
}

#[derive(Deserialize, Default)]
struct ObsTestReq {
    host: Option<String>,
    port: Option<u16>,
    /// Absent: the saved password.
    password: Option<String>,
}

async fn obs_test(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    body: Option<Json<ObsTestReq>>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let req = body.map(|b| b.0).unwrap_or_default();
    let mut cfg = state.integrations.config().obs;
    if let Some(h) = req.host.filter(|h| !h.trim().is_empty()) {
        cfg.host = h.trim().to_string();
    }
    if let Some(p) = req.port {
        cfg.port = p;
    }
    if let Some(p) = req.password {
        cfg.password = p;
    }
    match super::obs_ws::test_connection(&cfg).await {
        Ok(v) => Ok(Json(v)),
        Err(e) => Ok(Json(json!({ "ok": false, "error": e }))),
    }
}

#[derive(Deserialize)]
struct KeyReq {
    #[serde(default)]
    label: String,
}

/// A key for a Stream Deck / Companion computer: a logged-in device whose token is shown once.
async fn new_key(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<KeyReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let label = Some(req.label.trim()).filter(|l| !l.is_empty()).unwrap_or("Companion / Stream Deck");
    let token = state.auth.add_device(label, addr.ip()).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "key": token, "label": crate::auth::clean_label(label) })))
}

async fn midi_ports(ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    // (The system can take its time to answer.)
    let ports = tokio::task::spawn_blocking(super::midi::input_ports).await.unwrap_or_else(|e| Err(e.to_string()));
    Ok(Json(match ports {
        Ok(p) => json!({ "available": cfg!(feature = "midi"), "ports": p }),
        Err(e) => json!({ "available": cfg!(feature = "midi"), "ports": [], "error": e }),
    }))
}
