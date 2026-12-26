use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post, put},
};
use futures_util::{SinkExt, StreamExt};
use qrcode::QrCode;
use qrcode::render::svg;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

use crate::model::*;
use crate::service_history::StepKind;
use crate::state::AppState;
use crate::web::serve_spa;

type Peer = axum::extract::ConnectInfo<std::net::SocketAddr>;

/// Routes that read or write files by a path the client names, change credentials or this
/// computer's own set-up (its audio output), or start programs answer only the computer running
/// OpenWorship (the server listens on the whole network so phones can use /remote; the network
/// password, when set, only decides which devices may control, not these).
pub(crate) fn local_only(addr: &std::net::SocketAddr) -> Result<(), (StatusCode, String)> {
    if crate::auth::is_local(addr.ip()) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "Only on the computer running OpenWorship".into()))
    }
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        // WebSocket hub
        .route("/ws", get(ws_handler))
        // State & system info
        .route("/api/state", get(get_state))
        .route("/api/info", get(get_info))
        .route("/api/qr.svg", get(get_qr_svg))
        // Songs (Full CRUD + Quick Edit + Arrangements + Export)
        .route("/api/songs/meta", get(song_library_meta))
        .route("/api/songs", get(search_songs).post(create_song))
        .route("/api/songs/reindex", post(reindex_songs))
        .route("/api/songs/export.zip", get(export_songs_zip))
        .route("/api/songs/{id}", get(get_song).put(update_song).delete(delete_song))
        .route("/api/songs/{id}/edit", get(get_editable_song))
        .route("/api/songs/{id}/export", get(export_single_song))
        .route("/api/songs/{id}/quick-edit", post(quick_edit_song))
        // Song Maintenance + Find Duplicate Songs (src/api_maintenance.rs)
        .merge(crate::api_maintenance::routes())
        // The song editor's linked audio (src/api_song_audio.rs)
        .merge(crate::api_song_audio::routes())
        // Bibles
        .route("/api/bibles", get(list_bibles))
        .route("/api/bibles/{id}/books", get(list_bible_books))
        .route("/api/bibles/{id}/lookup", get(lookup_bible))
        .route("/api/bibles/{id}/passage", post(bible_passage))
        .route("/api/bibles/{id}/search", get(search_bible_text))
        // Custom slides (Full CRUD)
        .route("/api/custom", get(list_custom).post(create_custom))
        .route("/api/custom/{id}", get(get_custom).put(update_custom).delete(delete_custom))
        // Live / Preview / Layers / Undo / Auto-Loop
        .route("/api/preview", post(set_preview))
        .route("/api/preview/slide/{index}", post(set_preview_slide))
        .route("/api/live", post(set_live))
        .route("/api/live/from-preview", post(preview_to_live))
        .route("/api/live/slide/{index}", post(live_select_slide))
        .route("/api/live/tag/{tag}", post(live_jump_tag))
        .route("/api/live/next", post(live_next))
        .route("/api/live/prev", post(live_prev))
        .route("/api/live/undo", post(live_undo))
        .route("/api/live/loop", post(set_auto_loop))
        .route("/api/live/background-audio", post(replay_background_audio))
        .route("/api/layers/mask", post(set_mask))
        .route("/api/layers/clear/{layer}", post(clear_layer))
        .route("/api/layers/media", put(update_media_layer))
        .route("/api/layers/props", put(update_props))
        .route("/api/stage", put(update_stage))
        // Service playlist
        .route("/api/service/add", post(service_add))
        .route("/api/service/insert", post(service_insert))
        .route("/api/service/remove/{index}", post(service_remove))
        .route("/api/service/move", post(service_move))
        .route("/api/service/clear", post(service_clear))
        .route("/api/service/undo", post(service_undo))
        .route("/api/service/redo", post(service_redo))
        .route("/api/media/library", get(media_library))
        .route("/api/media/pick", post(media_pick))
        .route("/api/media/add", post(media_add))
        .route("/api/alerts", get(list_alerts).post(save_alert))
        .route("/api/alerts/{id}", axum::routing::delete(delete_alert))
        .route("/api/alerts/show", post(show_alert))
        .route("/api/service/export.osz", get(service_export_osz))
        .route("/api/service/export", post(service_export_prepare))
        .route("/api/service/mark-saved", post(service_mark_saved))
        .route(
            "/api/service/import-osz",
            // Services that embed images/audio can be large.
            post(service_import_osz).layer(axum::extract::DefaultBodyLimit::max(crate::zip_limits::SERVICE_UPLOAD_MAX as usize)),
        )
        .route("/api/service/open-local", post(service_open_local))
        .route("/api/service/open-recent", post(service_open_recent))
        .route("/api/service/recent", get(service_recent).delete(service_clear_recent))
        .route("/api/service/{index}/select", post(service_select))
        .route("/api/service/{index}/notes", put(service_notes))
        .route("/api/item/theme", post(apply_item_theme))
        // Macros
        .route("/api/macros", get(list_macros).post(create_macro))
        .route("/api/macros/reset", post(reset_macros))
        .route("/api/macros/{id}", put(update_macro).delete(delete_macro))
        .route("/api/macros/{id}/run", post(run_macro))
        // mpv media controller
        .route("/api/mpv/play", post(mpv_play))
        .route("/api/mpv/audio-devices", get(mpv_audio_devices))
        .route("/api/mpv/audio-device", post(mpv_set_audio_device))
        .route("/api/mpv/toggle-pause", post(mpv_toggle_pause))
        .route("/api/mpv/stop", post(mpv_stop))
        .route("/api/mpv/volume", post(mpv_volume))
        .route("/api/mpv/loop", post(mpv_loop))
        .route("/api/mpv/seek", post(mpv_seek))
        .route("/api/mpv/fade-out", post(mpv_fade_out))
        .route("/api/mpv/fade-in", post(mpv_fade_in))
        // Song usage tracking, reporting, pruning & CSV export
        .route("/api/usage", get(list_usage).delete(delete_usage))
        .route("/api/usage/prune-preview", get(preview_delete_usage))
        .route("/api/usage/tracking", post(toggle_usage_tracking))
        .route("/api/usage/export.csv", get(export_usage_csv))
        // File → Print Service
        .route("/api/print/media-lengths", post(crate::print::media_lengths))
        .route("/api/print/usage", post(crate::print::record_usage))
        // Planning Center Services sync
        .route("/api/pco/status", get(pco_status))
        .route("/api/pco/config", post(pco_save_config).delete(pco_clear_config))
        .route("/api/pco/service-types", get(pco_service_types))
        .route("/api/pco/service-types/{id}/plans", get(pco_plans))
        .route("/api/pco/sync", post(pco_sync))
        .route("/api/pco/resync", post(pco_resync))
        .merge(crate::pco_api::routes())
        // OpenLP Themes & Persistent Settings
        .route("/api/themes", get(list_themes).post(create_theme))
        .route("/api/themes/default", post(set_default_theme))
        .route("/api/themes/{name}", get(get_theme).put(save_theme_named).delete(delete_theme))
        .route("/api/themes/{name}/duplicate", post(duplicate_theme))
        .route("/api/themes/{name}/thumb", get(get_theme_thumb))
        .route("/api/themes/{name}/bg", get(get_theme_bg))
        .route("/api/display/all-caps", post(set_all_caps))
        .route("/api/display/screens", get(display_screens))
        .route("/api/display/extend", post(display_extend))
        .route("/api/display/launch", get(display_launch_info).post(display_launch))
        .route("/api/quit", post(quit_app))
        .route("/api/settings", get(get_settings).put(put_settings).patch(patch_settings))
        .route(
            "/api/settings/logo",
            get(get_logo)
                .post(upload_logo)
                .delete(delete_logo)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        // OpenLP theme files (.otz): import / export
        .merge(crate::otz_api::routes())
        // OBS text files: status and folder (src/obs_api.rs)
        .merge(crate::obs_api::routes())
        // Companion / Stream Deck control and the integrations settings (src/integrations)
        .merge(crate::integrations::companion::routes())
        // Backups: status, folder, back up now, restore (src/backup_api.rs)
        .merge(crate::backup_api::routes())
        // File > Import > Songs & Bibles
        .merge(crate::songimport::api::routes())
        .merge(crate::bibleimport::api::routes())
        // Images and Presentations libraries (api_pictures.rs)
        .merge(crate::api_pictures::routes())
        // Network access: login, pairing, devices (src/auth_api.rs)
        .merge(crate::auth_api::routes())
        .merge(crate::server_port::routes())
        .merge(crate::autostart::routes())
        .merge(crate::updates::routes())
        .merge(crate::webpage::routes())
        // Overlays and slide items: positioned text, countdowns, clocks, pictures, tickers
        // (src/overlays_api.rs)
        .merge(crate::overlays_api::routes())
        // Named outputs at /display/<id> (src/outputs_api.rs)
        .merge(crate::outputs_api::routes())
        // File > New from Template (src/service_templates.rs)
        .merge(crate::service_templates::routes())
        // Song favourites and team notes on slides (src/api_extras.rs)
        .merge(crate::api_extras::routes())
        // Music playlists (src/playlists_api.rs)
        .merge(crate::playlists_api::routes())
        // Embedded Svelte SPA
        .fallback(serve_spa)
        // No CORS layer: every client (control, display, stage, OBS, web remote) is served from this
        // origin. The guard refuses state changes from other websites' pages (Origin), names that
        // aren't this computer's (Host, against DNS rebinding) and, with a password set, devices
        // that haven't logged in.
        .layer(axum::middleware::from_fn_with_state(Arc::clone(&state), crate::auth_api::guard))
        .layer(catch_panics())
        .with_state(state)
}

/// A bug that panics in one request answers that request with a 500 (and is logged) instead
/// of dropping the connection; the server, and every screen on it, carries on. Locks a panic
/// leaves behind are not poisoned (src/sync.rs).
pub fn catch_panics() -> tower_http::catch_panic::CatchPanicLayer<fn(Box<dyn std::any::Any + Send + 'static>) -> axum::response::Response> {
    fn answer(err: Box<dyn std::any::Any + Send + 'static>) -> axum::response::Response {
        let what = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        tracing::error!("A request failed with an internal error (panic): {what}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Internal error (see the log)").into_response()
    }
    tower_http::catch_panic::CatchPanicLayer::custom(answer as fn(_) -> _)
}

#[derive(Deserialize)]
struct WsQuery {
    /// Which page is connecting (`display`, `control`, `stage`, ...).
    role: Option<String>,
    /// For `display`: which named output (src/outputs.rs); none = the projector.
    output: Option<String>,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Query(q): Query<WsQuery>,
    access: Option<axum::Extension<crate::auth::Access>>,
) -> impl IntoResponse {
    let output = crate::outputs::for_role(q.role.as_deref(), q.output.as_deref());
    // Only the projector counts as "the projector window is open"; another output (a lobby
    // TV) doesn't.
    let is_display = output.as_deref() == Some(crate::outputs::MAIN);
    // Set by the guard (src/auth_api.rs), which already refused devices without access.
    let access = access.map(|a| a.0).unwrap_or(crate::auth::Access::Local);
    let notes = NotesFor::of(&access, q.role.as_deref());
    ws.on_upgrade(move |socket| handle_ws(socket, state, is_display, access, notes, output))
}

/// Which team notes a WebSocket gets. They are for the band and the operators, not for the
/// congregation: the projector and OBS (drawn for everybody) get none, the stage and chord
/// screens only the live item's (what they show), consoles and phones all of them.
///
/// The role is whatever the page asked for, so the rule also looks at who is asking: a screen
/// opened without logging in (`Viewer`) never gets more than the live notes, whatever role it
/// names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotesFor {
    None,
    Live,
    All,
}

impl NotesFor {
    pub(crate) fn of(access: &crate::auth::Access, role: Option<&str>) -> Self {
        use crate::auth::Access;
        let wanted = match role {
            Some("display" | "obs") => NotesFor::None,
            Some("stage" | "chords") => NotesFor::Live,
            _ => NotesFor::All,
        };
        let most = match access {
            Access::Local | Access::Open | Access::Device(_) => NotesFor::All,
            Access::Viewer => NotesFor::Live,
            Access::None => NotesFor::None,
        };
        match (wanted, most) {
            (NotesFor::None, _) | (_, NotesFor::None) => NotesFor::None,
            (NotesFor::Live, _) | (_, NotesFor::Live) => NotesFor::Live,
            _ => NotesFor::All,
        }
    }

    pub(crate) fn apply(self, snap: &mut AppSnapshot) {
        match self {
            NotesFor::All => {}
            NotesFor::Live => {
                snap.team_notes.preview.clear();
                snap.team_notes.service.clear();
            }
            NotesFor::None => snap.team_notes = TeamNotes::default(),
        }
    }
}

fn snapshot_json(state: &AppState, mut snap: AppSnapshot, notes: NotesFor, output: Option<&str>) -> serde_json::Result<String> {
    notes.apply(&mut snap);
    crate::outputs::frame(state, snap, output)
}

/// Counts a connected projector window for as long as its socket lives.
struct DisplayGuard(Arc<AppState>);
impl Drop for DisplayGuard {
    fn drop(&mut self) {
        self.0.display_clients.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

const WS_PING_INTERVAL: std::time::Duration = std::time::Duration::from_secs(20);
/// How long one message may take to leave. A phone that walked out of the Wi-Fi takes nothing
/// more once the buffers are full; without a limit its socket would hang there for many minutes,
/// deaf to missed pings and to its access being taken away.
const WS_SEND_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

async fn ws_send(sender: &mut futures_util::stream::SplitSink<WebSocket, Message>, msg: Message) -> Result<(), ()> {
    match tokio::time::timeout(WS_SEND_LIMIT, sender.send(msg)).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(()),
    }
}

/// The WebSocket only sends state snapshots out: it never takes commands (everything that changes
/// something is a REST route behind the guard), so a read-only screen's socket can't control
/// anything. It closes when its device loses access (removed, password set, viewing switched off)
/// or stops answering keepalive pings.
async fn handle_ws(socket: WebSocket, state: Arc<AppState>, is_display: bool, access: crate::auth::Access, notes: NotesFor, output: Option<String>) {
    let _display_guard = is_display.then(|| {
        state.display_clients.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        DisplayGuard(Arc::clone(&state))
    });
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.subscribe();

    // Immediately send current full snapshot on connect/reconnect (<100ms resync)
    if let Ok(json) = snapshot_json(&state, state.snapshot(), notes, output.as_deref()) {
        if ws_send(&mut sender, Message::Text(json.into())).await.is_err() {
            return;
        }
    }

    let mut access_changed = state.auth.subscribe();
    let mut ping_interval = tokio::time::interval(WS_PING_INTERVAL);
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_interval.tick().await; // skip immediate first tick
    let mut awaiting_pong = false;

    loop {
        tokio::select! {
            res = rx.recv() => match res {
                Ok(snap) => {
                    if let Ok(json) = snapshot_json(&state, snap, notes, output.as_deref()) {
                        if ws_send(&mut sender, Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!("WebSocket client lagged by {skipped} updates; resyncing full snapshot");
                    if let Ok(json) = snapshot_json(&state, state.snapshot(), notes, output.as_deref()) {
                        if ws_send(&mut sender, Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            },
            _ = ping_interval.tick() => {
                if awaiting_pong {
                    tracing::debug!("WebSocket client missed keepalive pong; closing");
                    let _ = ws_send(&mut sender, Message::Close(None)).await;
                    break;
                }
                awaiting_pong = true;
                if ws_send(&mut sender, Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
                // App-level heartbeat so browser JS (which cannot observe RFC 6455 Ping/Pong)
                // can detect silent TCP drops.
                if ws_send(&mut sender, Message::Text(r#"{"type":"ping"}"#.into())).await.is_err() {
                    break;
                }
            }
            msg = receiver.next() => match msg {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(Message::Pong(_))) => {
                    awaiting_pong = false;
                }
                Some(Ok(Message::Ping(payload))) => {
                    awaiting_pong = false;
                    if ws_send(&mut sender, Message::Pong(payload)).await.is_err() {
                        break;
                    }
                }
                Some(Ok(_)) => {
                    awaiting_pong = false;
                }
            },
            changed = access_changed.changed() => {
                if changed.is_err() || !state.auth.still_allowed(&access) {
                    break;
                }
            }
        }
    }
}

async fn get_state(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.snapshot())
}

async fn get_info(State(state): State<Arc<AppState>>) -> Json<Value> {
    let ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    let base = crate::server_port::base_url(&ip, state.port);
    let control_url = format!("{base}/control");
    let display_url = format!("{base}/display");
    let stage_url = format!("{base}/stage");
    let obs_url = format!("{base}/obs");

    Json(json!({
        "name": "OpenWorship",
        "version": env!("CARGO_PKG_VERSION"),
        "data_dir": state.db.data_dir.display().to_string(),
        "song_count": state.db.songs.count(),
        "bible_count": state.db.bibles.list().len(),
        "theme_count": state.db.themes.count(),
        "local_ip": ip,
        "port": state.port,
        "urls": {
            "control": control_url,
            "display": display_url,
            "stage": stage_url,
            "obs": obs_url,
            "remote": format!("{base}/remote"),
        }
    }))
}

async fn get_qr_svg(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(peer): Peer,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    // With a password set, the console's QR code logs the phone in (a one-time pairing code).
    // Browsers say where a request comes from (Sec-Fetch-Site): the console's own page is
    // "same-origin", an address typed by hand "none". Browsers too old to say are let through.
    let same_origin = headers
        .get("sec-fetch-site")
        .is_none_or(|v| matches!(v.to_str().unwrap_or(""), "same-origin" | "none"));
    let url = crate::auth_api::remote_url(&state, &peer, &crate::server_port::base_url(&ip, state.port), same_origin);
    let svg_str = QrCode::new(url.as_bytes())
        .map(|code| {
            code.render::<svg::Color>()
                .min_dimensions(200, 200)
                .dark_color(svg::Color("#0f172a"))
                .light_color(svg::Color("#ffffff"))
                .build()
        })
        .unwrap_or_default();
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"), (header::CACHE_CONTROL, "no-store")],
        svg_str,
    )
}

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
    /// Song search type (all, title, lyrics, author, topic, songbook, ccli, copyright, theme)
    mode: Option<String>,
}

async fn song_library_meta(State(state): State<Arc<AppState>>) -> Json<SongLibraryMeta> {
    Json(state.db.songs.library_meta().unwrap_or_default())
}

#[derive(Deserialize)]
struct LaunchReq {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    /// Position in the browser's screen list and its name: remembered for next time.
    #[serde(default)]
    index: Option<u32>,
    #[serde(default)]
    label: Option<String>,
    /// Windows' id of the monitor, when it comes from `/api/display/screens`.
    #[serde(default)]
    device: String,
    /// Opened by the console at startup rather than by the operator: skipped when a
    /// projector window is already there.
    #[serde(default)]
    auto: bool,
    /// Open at custom geometry (windowed/LED-wall rectangle without `--kiosk`).
    #[serde(default)]
    custom_geometry: bool,
}

/// A projector window opened this recently is assumed to be still starting up.
const LAUNCH_GRACE: std::time::Duration = std::time::Duration::from_secs(20);

fn display_recently_launched(state: &AppState) -> bool {
    state
        .display_launched_at
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < LAUNCH_GRACE)
}

async fn display_launch_info(State(state): State<Arc<AppState>>) -> Json<Value> {
    let open = state.display_clients.load(std::sync::atomic::Ordering::SeqCst) > 0;
    Json(json!({
        "browser_available": crate::display_launch::browser_available(),
        "display_open": open || display_recently_launched(&state),
        // The program finds the screens and opens the projector by itself (src/screens.rs).
        "managed": cfg!(windows),
        "duplicated": crate::screens::duplicated(),
    }))
}

/// The monitors of this computer, for the console's screen picker. Empty where only the browser
/// can list them.
async fn display_screens(axum::extract::ConnectInfo(addr): Peer) -> Result<Json<Vec<crate::screens::Screen>>, (StatusCode, String)> {
    local_only(&addr)?;
    Ok(Json(crate::screens::list_named()))
}

/// Windows+P, "Extend": the projector shows the slides instead of a copy of the console.
async fn display_extend(axum::extract::ConnectInfo(addr): Peer) -> Result<StatusCode, (StatusCode, String)> {
    local_only(&addr)?;
    if !cfg!(windows) {
        return Err((StatusCode::NOT_IMPLEMENTED, "Only on Windows".into()));
    }
    std::process::Command::new("DisplaySwitch.exe")
        .arg("/extend")
        .spawn()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Open the projector window fullscreen on a monitor (only from this computer).
async fn display_launch(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<LaunchReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr).map_err(|(s, _)| (s, "The display can only be opened from the computer running OpenWorship".into()))?;
    if req.auto
        && (state.display_clients.load(std::sync::atomic::Ordering::SeqCst) > 0
            || display_recently_launched(&state))
    {
        return Ok(Json(json!({ "launched": false })));
    }
    let settings = state.get_settings();
    let use_custom = req.custom_geometry || (req.auto && settings.display_custom_geometry);
    let (left, top, width, height) = if req.auto && settings.display_custom_geometry {
        (settings.display_left, settings.display_top, settings.display_width, settings.display_height)
    } else {
        (req.left, req.top, req.width, req.height)
    };
    // A monitor Windows knows: its place now, not the one the page saw, and it is kept there.
    let known = crate::screens::list().into_iter().find(|s| !use_custom && !req.device.is_empty() && s.device == req.device);
    #[cfg(windows)]
    if let Some(s) = &known {
        if !crate::display_launch::browser_available() {
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "No Chrome, Edge or Chromium found to open the display window".into()));
        }
        *state.display_launched_at.lock().unwrap() = Some(std::time::Instant::now());
        crate::screens::open(&state, s);
        return Ok(Json(json!({ "launched": true })));
    }
    #[cfg(not(windows))]
    drop(known);
    crate::display_launch::launch(state.port, left, top, width, height, !use_custom)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    *state.display_launched_at.lock().unwrap() = Some(std::time::Instant::now());
    if let (false, Some(index)) = (req.auto, req.index) {
        let screen = SavedScreen {
            index,
            label: req.label.unwrap_or_default(),
            device: req.device,
            left: req.left,
            top: req.top,
            width: req.width,
            height: req.height,
            view: String::new(),
        };
        let mut settings = state.get_settings();
        if settings.display_screen.as_ref() != Some(&screen) {
            settings.display_screen = Some(screen);
            state.update_settings(settings);
        }
    }
    Ok(Json(json!({ "launched": true })))
}

#[derive(Deserialize)]
struct LogoUploadQuery {
    #[serde(default)]
    name: String,
}

async fn get_logo(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let Some(filename) = state.get_settings().logo_image else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let path = state.db.data_dir.join(&filename);
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let ext = filename.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        bytes,
    )
        .into_response()
}

async fn upload_logo(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LogoUploadQuery>,
    body: axum::body::Bytes,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    if body.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Empty logo file".into()));
    }
    let ext = q
        .name
        .rsplit('.')
        .next()
        .unwrap_or("png")
        .to_ascii_lowercase();
    let ext = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => ext,
        _ => "png".to_string(),
    };
    let filename = format!("openworship_logo.{ext}");
    if let Some(old) = state.get_settings().logo_image {
        if old != filename && !old.contains('/') && !old.contains('\\') {
            let _ = std::fs::remove_file(state.db.data_dir.join(old));
        }
    }
    let path = state.db.data_dir.join(&filename);
    crate::atomic::write(&path, &body)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(state.set_logo_image(Some(filename))))
}

async fn delete_logo(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    if let Some(old) = state.get_settings().logo_image {
        if !old.contains('/') && !old.contains('\\') {
            let _ = std::fs::remove_file(state.db.data_dir.join(old));
        }
    }
    Json(state.set_logo_image(None))
}

/// "Quit OpenWorship" in the console: stop the server (and mpv) cleanly. Only from this computer.
async fn quit_app(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
) -> StatusCode {
    if local_only(&addr).is_err() {
        return StatusCode::FORBIDDEN;
    }
    state.quit.notify_one();
    StatusCode::NO_CONTENT
}

async fn media_library(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!(state.db.media.list().unwrap_or_default()))
}

/// Show the system "open files" dialog on this computer and add the chosen files to OpenLP's
/// media library. Only for the computer running OpenWorship: the dialog appears on its screen.
async fn media_pick(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr).map_err(|(s, _)| (s, "Files can only be picked on the computer running OpenWorship".into()))?;
    let title = if state.get_settings().language == "bg" { "Добавяне на медия" } else { "Add media" };
    let paths = crate::file_picker::pick_files(title, crate::file_picker::MEDIA_EXTENSIONS)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let added = add_media(&state, paths.clone()).await?;
    Ok(Json(json!({ "paths": paths, "added": added })))
}

#[derive(Deserialize)]
struct MediaAddReq {
    paths: Vec<String>,
}

/// Add files by path (a typed path, or files dropped from somewhere that knows paths).
async fn media_add(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<MediaAddReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr)?;
    let added = add_media(&state, req.paths).await?;
    Ok(Json(json!({ "added": added })))
}

async fn add_media(state: &Arc<AppState>, paths: Vec<String>) -> Result<usize, (StatusCode, String)> {
    if paths.is_empty() {
        return Ok(0);
    }
    let st = Arc::clone(state);
    // Hashing a long video takes a moment: keep it off the async workers.
    tokio::task::spawn_blocking(move || st.db.media.add_files(&paths))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_alerts(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!(state.db.alerts.list().unwrap_or_default()))
}

#[derive(Deserialize)]
struct SaveAlertReq {
    id: Option<i64>,
    text: String,
}

async fn save_alert(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SaveAlertReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let text = req.text.trim();
    if text.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Alert text is empty".into()));
    }
    let id = state
        .db
        .alerts
        .save(req.id, text)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "id": id })))
}

async fn delete_alert(State(state): State<Arc<AppState>>, Path(id): Path<i64>) -> StatusCode {
    match state.db.alerts.delete(id) {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[derive(Deserialize)]
struct ShowAlertReq {
    text: Option<String>,
}

async fn show_alert(State(state): State<Arc<AppState>>, Json(req): Json<ShowAlertReq>) -> Json<AppSnapshot> {
    Json(state.show_alert(req.text))
}

async fn service_mark_saved(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.mark_service_saved())
}

/// Save the current service as an OpenLP 3 `.osz` (download). Written to a temporary file and
/// streamed from there: song audio and pictures make big zips.
async fn service_export_osz(State(state): State<Arc<AppState>>, Query(p): Query<ExportOszParams>) -> axum::response::Response {
    if let Some(id) = p.id {
        // Made by `service_export_prepare`: handed out once.
        let made = PREPARED_OSZ.lock().unwrap().take_if(|m| m.id == id);
        return match made {
            Some(m) => osz_response(m.file, &m.name, 0),
            None => (StatusCode::NOT_FOUND, "Save the service again").into_response(),
        };
    }
    match build_osz(&state).await {
        Ok((file, skipped, name)) => osz_response(file, &name, skipped.len()),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct ExportOszParams {
    id: Option<String>,
}

struct PreparedOsz {
    id: String,
    name: String,
    file: std::fs::File,
}

/// The last service file made for a console that hasn't fetched it yet (a temporary file that is
/// gone when closed). Only one is kept: with videos in it, it can be gigabytes.
static PREPARED_OSZ: std::sync::Mutex<Option<PreparedOsz>> = std::sync::Mutex::new(None);

/// Make the `.osz` and say what was left out; the console then downloads
/// `/api/service/export.osz?id=...` with an ordinary link, so a service with videos goes straight
/// to the disk and never into the browser's memory.
async fn service_export_prepare(State(state): State<Arc<AppState>>) -> Result<Json<Value>, (StatusCode, String)> {
    PREPARED_OSZ.lock().unwrap().take();
    let (file, skipped, name) = build_osz(&state).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let id = uuid::Uuid::new_v4().to_string();
    let answer = json!({ "id": id, "name": name, "skipped": skipped });
    *PREPARED_OSZ.lock().unwrap() = Some(PreparedOsz { id, name, file });
    Ok(Json(answer))
}

/// The service as an `.osz` in a temporary file, the titles left out, and the file's name.
async fn build_osz(state: &Arc<AppState>) -> anyhow::Result<(std::fs::File, Vec<String>, String)> {
    let snap = state.snapshot();
    let st = Arc::clone(state);
    // OpenLP's "service theme" is its own setting, not our global default: leave it unset.
    let zipped = tokio::task::spawn_blocking(move || -> anyhow::Result<(std::fs::File, Vec<String>)> {
        use std::io::{Seek, SeekFrom};
        let (mut file, skipped) = crate::osz::export_to(&st.db, &snap.service, None, crate::streaming::anonymous_temp_file()?)?;
        file.seek(SeekFrom::Start(0))?;
        Ok((file, skipped))
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    let (file, skipped) = zipped?;
    state.mark_service_saved();
    let settings = state.get_settings();
    let base = if settings.default_service_name_enabled && !settings.default_service_name_format.trim().is_empty() {
        chrono::Local::now().format(settings.default_service_name_format.trim()).to_string()
    } else {
        format!("service-{}", chrono::Local::now().format("%Y-%m-%d"))
    };
    let clean: String = base
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | '"' | ':' | '*' | '?' | '<' | '>' | '|') { '-' } else { c })
        .collect();
    let trimmed = clean.trim();
    let name = if trimmed.is_empty() {
        format!("service-{}.osz", chrono::Local::now().format("%Y-%m-%d"))
    } else if trimmed.to_ascii_lowercase().ends_with(".osz") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.osz")
    };
    Ok((file, skipped, name))
}

fn osz_response(file: std::fs::File, name: &str, skipped: usize) -> axum::response::Response {
    crate::streaming::file_response(
        file,
        vec![
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
            // Titles can be any language; keep the header ASCII-safe.
            (header::HeaderName::from_static("x-openworship-skipped"), skipped.to_string()),
        ],
    )
}

#[derive(Deserialize)]
struct ImportOszParams {
    /// "append" adds to the current service; anything else replaces it.
    mode: Option<String>,
}

/// Open an OpenLP `.osz` (raw file bytes in the body, saved to a temporary file as they arrive).
async fn service_import_osz(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Query(p): Query<ImportOszParams>,
    req: axum::extract::Request,
) -> Result<Json<Value>, (StatusCode, String)> {
    let body = std::io::BufReader::new(crate::streaming::body_to_temp_file(req).await?);
    let settings = state.get_settings();
    let (layout, add_songs) = (settings.bible_layout_style, settings.add_song_from_service);
    let metrics = state.bible_box_metrics();
    let allow_local_paths = local_only(&addr).is_ok();
    // Off the async workers: presentations in the file are drawn (or converted) while importing.
    let st = Arc::clone(&state);
    let imported = tokio::task::spawn_blocking(move || {
        crate::osz::import(&st.db, body, layout, &metrics, add_songs, allow_local_paths)
    })
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut imported = imported;
    if !allow_local_paths {
        // A file sent from another device may not point the service at files elsewhere on this
        // computer (a "lite" service lists original paths): those items are left out.
        let st = Arc::clone(&state);
        let items = std::mem::take(&mut imported.items);
        let (kept, refused) = tokio::task::spawn_blocking(move || {
            items.into_iter().partition::<Vec<_>, _>(|i| crate::api_pictures::check_item_files(&st, i).is_ok())
        })
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        imported.items = kept;
        imported.skipped.extend(refused.into_iter().map(|i| format!("{} (files not on this computer's lists)", i.title)));
        for item in std::mem::take(&mut imported.items) {
            match crate::webpage::check_item(&state, &addr, &item).await {
                Ok(()) => imported.items.push(item),
                Err(_) => imported.skipped.push(format!("{} (not an address on the internet)", item.title)),
            }
        }
    }
    let count = imported.items.len();
    let replace = p.mode.as_deref() != Some("append");
    state.service_replace_or_append(imported.items, replace, StepKind::Open);
    Ok(Json(json!({
        "imported": count,
        "skipped": imported.skipped,
        "service_theme": imported.service_theme,
        "added_songs": imported.added_songs
    })))
}

/// What a service file on this computer is, by its name: OpenLP's (`.osz`, `.oszl`, `.osj`) or
/// OpenWorship's own list (`.json`, File > Save as JSON).
enum ServiceFile {
    OpenLp,
    Json,
}

fn service_file(path: &std::path::Path) -> Option<ServiceFile> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "osz" | "oszl" | "osj" => Some(ServiceFile::OpenLp),
        "json" => Some(ServiceFile::Json),
        _ => None,
    }
}

async fn import_osz_from_local_path(
    state: &Arc<AppState>,
    raw_path: &str,
    replace: bool,
) -> Result<Value, (StatusCode, String)> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Service path is empty".into()));
    }
    let path = std::path::PathBuf::from(trimmed);
    let Some(kind) = service_file(&path) else {
        return Err((StatusCode::BAD_REQUEST, "Not a service file (.osz, .oszl, .osj or .json)".into()));
    };
    if !path.is_file() {
        return Err((StatusCode::NOT_FOUND, "Service file not found".into()));
    }
    let settings = state.get_settings();
    let (layout, add_songs) = (settings.bible_layout_style, settings.add_song_from_service);
    let metrics = state.bible_box_metrics();
    let st = Arc::clone(state);
    let p_clone = path.clone();
    let imported = tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(&p_clone)?;
        let reader = std::io::BufReader::new(file);
        match kind {
            ServiceFile::OpenLp => crate::osz::import(&st.db, reader, layout, &metrics, add_songs, true),
            ServiceFile::Json => {
                let items = serde_json::from_reader(reader).map_err(|e| anyhow::anyhow!("Not a saved service: {e}"))?;
                Ok(crate::osz::ImportedService { items, ..Default::default() })
            }
        }
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    let count = imported.items.len();
    state.service_replace_or_append(imported.items, replace, StepKind::Open);
    state.record_recent_service(trimmed);
    Ok(json!({
        "cancelled": false,
        "path": trimmed,
        "imported": count,
        "skipped": imported.skipped,
        "service_theme": imported.service_theme,
        "added_songs": imported.added_songs
    }))
}

/// Pick a local `.osz` service via the native file dialog (local computer only) and open it,
/// recording its on-disk path in Recent Services.
async fn service_open_local(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Query(p): Query<ImportOszParams>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr).map_err(|(s, _)| (s, "Files can only be picked on the computer running OpenWorship".into()))?;
    let picked = crate::file_picker::pick_files_labeled(
        "Open Service",
        "Services (*.osz, *.oszl, *.osj, *.json)",
        crate::file_picker::SERVICE_EXTENSIONS,
    )
    .await
    .map_err(|e| (StatusCode::NOT_IMPLEMENTED, e.to_string()))?;
    let Some(path) = picked.into_iter().next() else {
        return Ok(Json(json!({ "cancelled": true })));
    };
    let replace = p.mode.as_deref() != Some("append");
    Ok(Json(import_osz_from_local_path(&state, &path, replace).await?))
}

#[derive(Deserialize)]
struct OpenRecentReq {
    path: String,
    mode: Option<String>,
}

/// Open a `.osz` service from the Recent Services list (local computer only).
async fn service_open_recent(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<OpenRecentReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr)?;
    let replace = req.mode.as_deref() != Some("append");
    Ok(Json(import_osz_from_local_path(&state, &req.path, replace).await?))
}

async fn service_recent(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
) -> Result<Json<Vec<RecentService>>, (StatusCode, String)> {
    local_only(&addr)?;
    Ok(Json(state.recent_services()))
}

async fn service_clear_recent(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
) -> Result<Json<Vec<RecentService>>, (StatusCode, String)> {
    local_only(&addr)?;
    state.clear_recent_services();
    Ok(Json(state.recent_services()))
}

async fn search_songs(
    State(state): State<Arc<AppState>>,
    Query(params): Query<SearchParams>,
) -> Json<Vec<SongSummary>> {
    let limit = params.limit.unwrap_or(50).min(10_000);
    let mode = params.mode.as_deref().unwrap_or("all");
    let list = state.db.songs.search_mode(&params.q, mode, limit).unwrap_or_default();
    Json(list)
}

#[derive(Deserialize)]
struct SongGetQuery {
    verse_order: Option<String>,
}

async fn get_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Query(q): Query<SongGetQuery>,
) -> Result<Json<ServiceItem>, StatusCode> {
    let settings = state.get_settings();
    state
        .db
        .songs
        .get_service_item_with_order_opts(
            id,
            q.verse_order.as_deref(),
            settings.song_add_first_slide,
            &settings.ccli_number,
        )
        .ok()
        .flatten()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn get_editable_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<EditableSong>, StatusCode> {
    state
        .db
        .songs
        .get_editable(id)
        .ok()
        .flatten()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn create_song(
    State(state): State<Arc<AppState>>,
    Json(mut song): Json<EditableSong>,
) -> Result<Json<Value>, (StatusCode, String)> {
    song.id = None;
    let id = state
        .db
        .songs
        .save_song(&song)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let settings = state.get_settings();
    let item = state
        .db
        .songs
        .get_service_item_with_opts(id, settings.song_add_first_slide, &settings.ccli_number)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "id": id, "item": item })))
}

async fn update_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut song): Json<EditableSong>,
) -> Result<Json<Value>, (StatusCode, String)> {
    song.id = Some(id);
    state
        .db
        .songs
        .save_song(&song)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let snapshot = state.refresh_song_everywhere(id);
    let settings = state.get_settings();
    let item = state
        .db
        .songs
        .get_service_item_with_opts(id, settings.song_add_first_slide, &settings.ccli_number)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "id": id, "item": item, "snapshot": snapshot })))
}

async fn delete_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    state
        .db
        .songs
        .delete_song(id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    // Its entries in OpenWorship's own files go with it (a new song may get the same id).
    let unstarred = state.db.favourites.set(id, false).unwrap_or(false);
    let unnoted = state.db.slide_notes.forget_song(id).unwrap_or(false);
    let unitemed = state.overlays.forget(Some(id), None).unwrap_or_else(|e| {
        tracing::warn!("Slide items of deleted song {id}: {e:#}");
        false
    });
    if let Err(e) = state.pco.links.remove_song(id) {
        tracing::warn!("Planning Center links of deleted song {id}: {e:#}");
    }
    if unstarred || unnoted || unitemed {
        state.broadcast_now();
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct QuickEditReq {
    openlp_key: String,
    raw_text: String,
    /// The slide's text before the edit: which of several same-key verses was edited.
    #[serde(default)]
    original_raw_text: Option<String>,
}

async fn quick_edit_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<QuickEditReq>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    state
        .quick_edit_song_verse(id, &req.openlp_key, &req.raw_text, req.original_raw_text.as_deref())
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_bibles(State(state): State<Arc<AppState>>) -> Json<Vec<BibleInfo>> {
    Json(state.db.bibles.list())
}

async fn list_bible_books(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Json<Vec<BookInfo>> {
    Json(state.db.bibles.books(&id))
}

#[derive(Deserialize)]
struct BibleLookupParams {
    r#ref: Option<String>,
    book_id: Option<i64>,
    chapter: Option<i64>,
    start_verse: Option<i64>,
    end_verse: Option<i64>,
    /// Optional second Bible version shown side by side.
    second: Option<String>,
}

async fn lookup_bible(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(p): Query<BibleLookupParams>,
) -> Result<Json<ServiceItem>, StatusCode> {
    let mode = crate::webbible::mode(&state);
    if let Some(ref reference) = p.r#ref {
        crate::webbible::ensure(&state, state.db.bibles.web_chapters_for_reference(&id, reference, mode)).await;
    } else if let (Some(book_id), Some(chapter)) = (p.book_id, p.chapter) {
        crate::webbible::ensure(&state, state.db.bibles.web_chapters_for_ids(&id, book_id, chapter, mode)).await;
    }
    let settings = state.get_settings();
    let layout = settings.bible_layout_style;
    let metrics = state.bible_box_metrics();
    let res = if let Some(ref reference) = p.r#ref {
        state
            .db
            .bibles
            .lookup_reference_styled(&id, reference, layout, &metrics)
    } else if let (Some(book_id), Some(chapter)) = (p.book_id, p.chapter) {
        state
            .db
            .bibles
            .lookup_by_ids(&id, book_id, chapter, p.start_verse, p.end_verse, layout, &metrics)
    } else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let item = res.ok().flatten().ok_or(StatusCode::NOT_FOUND)?;
    if settings.bible_display_second {
        if let Some(second) = p.second.as_deref().filter(|s| !s.is_empty() && *s != id) {
            let keys = crate::db::bibles::item_verse_keys(&item);
            crate::webbible::ensure(&state, state.db.bibles.web_chapters_parallel(&id, second, &keys, mode)).await;
            if let Ok(Some(dual)) = state.db.bibles.passage_from_keys_dual(&id, Some(second), &keys, layout, &metrics) {
                return Ok(Json(dual));
            }
        }
    }
    Ok(Json(item))
}

#[derive(Deserialize)]
struct BiblePassageBody {
    /// `[book_id, chapter, verse]` in display order.
    verses: Vec<[i64; 3]>,
    /// Optional second Bible version shown side by side.
    #[serde(default)]
    second: Option<String>,
}

/// Build a passage item from an exact verse list (multi-select, non-contiguous, recent passages),
/// laid out and split with the current Bible layout style and theme.
async fn bible_passage(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<BiblePassageBody>,
) -> Result<Json<ServiceItem>, StatusCode> {
    let settings = state.get_settings();
    let effective_second = if settings.bible_display_second {
        body.second.as_deref().filter(|s| !s.is_empty())
    } else {
        None
    };
    if let Some(second) = effective_second {
        let mode = crate::webbible::mode(&state);
        crate::webbible::ensure(&state, state.db.bibles.web_chapters_parallel(&id, second, &body.verses, mode)).await;
    }
    let metrics = state.bible_box_metrics();
    state
        .db
        .bibles
        .passage_from_keys_dual(
            &id,
            effective_second,
            &body.verses,
            settings.bible_layout_style,
            &metrics,
        )
        .ok()
        .flatten()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn search_bible_text(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(p): Query<SearchParams>,
) -> Json<Vec<Slide>> {
    let limit = p.limit.unwrap_or(100).min(200);
    let mode = crate::webbible::mode(&state);
    crate::webbible::ensure(&state, state.db.bibles.web_chapters_for_reference(&id, &p.q, mode)).await;
    let list = state
        .db
        .bibles
        .search_verses(&id, &p.q, limit)
        .unwrap_or_default();
    Json(list)
}

async fn list_custom(
    State(state): State<Arc<AppState>>,
    Query(p): Query<SearchParams>,
) -> Json<Vec<CustomSummary>> {
    Json(state.db.custom.list(&p.q).unwrap_or_default())
}

async fn get_custom(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<ServiceItem>, StatusCode> {
    state
        .db
        .custom
        .get_service_item(id)
        .ok()
        .flatten()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
struct CreateCustomReq {
    title: String,
    slides: Vec<String>,
    credits: Option<String>,
    theme_name: Option<String>,
}

async fn create_custom(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateCustomReq>,
) -> Result<Json<ServiceItem>, (StatusCode, String)> {
    let id = state
        .db
        .custom
        .create(&req.title, &req.slides, req.credits.as_deref(), req.theme_name.as_deref())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    state
        .db
        .custom
        .get_service_item(id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Created custom slide not found".into()))
}

async fn update_custom(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<CreateCustomReq>,
) -> Result<Json<ServiceItem>, (StatusCode, String)> {
    state
        .db
        .custom
        .update(id, &req.title, &req.slides, req.credits.as_deref(), req.theme_name.as_deref())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    state
        .db
        .custom
        .get_service_item(id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Updated custom slide not found".into()))
}

async fn delete_custom(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    state
        .db
        .custom
        .delete(id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let unnoted = state.db.slide_notes.forget_custom(id).unwrap_or(false);
    let unitemed = state.overlays.forget(None, Some(id)).unwrap_or_else(|e| {
        tracing::warn!("Slide items of deleted custom slide {id}: {e:#}");
        false
    });
    if unnoted || unitemed {
        state.broadcast_now();
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ItemSlideReq {
    item: ServiceItem,
    #[serde(default)]
    slide_index: usize,
    service_index: Option<usize>,
    /// A media item repeats (the Media tab's Loop box). Only for /api/live.
    #[serde(default)]
    loop_media: bool,
}

/// A service item sent by a console on another device may only name files OpenWorship already
/// knows (see `api_pictures::check_item_files`); the computer running OpenWorship may name any.
async fn check_client_item(state: &Arc<AppState>, addr: &std::net::SocketAddr, item: &ServiceItem) -> Result<(), (StatusCode, String)> {
    crate::webpage::check_item(state, addr, item).await?;
    if local_only(addr).is_ok() || !crate::api_pictures::names_files(item) {
        return Ok(());
    }
    let st = Arc::clone(state);
    let item = item.clone();
    tokio::task::spawn_blocking(move || crate::api_pictures::check_item_files(&st, &item))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

async fn set_preview(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<ItemSlideReq>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    check_client_item(&state, &addr, &req.item).await?;
    Ok(Json(state.set_preview(req.item, req.slide_index)))
}

async fn set_preview_slide(
    State(state): State<Arc<AppState>>,
    Path(index): Path<usize>,
) -> Json<AppSnapshot> {
    Json(state.set_preview_slide(index))
}

async fn set_live(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<ItemSlideReq>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    check_client_item(&state, &addr, &req.item).await?;
    state.mpv.loop_next(req.loop_media);
    Ok(Json(state.go_live(req.item, req.slide_index, req.service_index)))
}

async fn preview_to_live(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.preview_to_live())
}

async fn live_select_slide(
    State(state): State<Arc<AppState>>,
    Path(index): Path<usize>,
) -> Json<AppSnapshot> {
    Json(state.live_select_slide(index))
}

async fn live_jump_tag(
    State(state): State<Arc<AppState>>,
    Path(tag): Path<String>,
) -> Json<AppSnapshot> {
    Json(state.live_jump_tag(&tag))
}

async fn live_next(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.live_next())
}

async fn live_prev(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.live_prev())
}

async fn live_undo(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.live_undo())
}

#[derive(Deserialize)]
struct LoopReqApi {
    enabled: bool,
    #[serde(default = "default_loop_secs")]
    interval_secs: u64,
    /// Stop at the last slide instead of looping.
    #[serde(default)]
    once: bool,
}
fn default_loop_secs() -> u64 {
    8
}

async fn set_auto_loop(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoopReqApi>,
) -> Json<AppSnapshot> {
    Json(state.set_auto_loop(req.enabled, req.interval_secs, req.once))
}

#[derive(Deserialize)]
struct MaskReq {
    mode: MaskMode,
}

async fn set_mask(
    State(state): State<Arc<AppState>>,
    Json(req): Json<MaskReq>,
) -> Json<AppSnapshot> {
    Json(state.set_mask(req.mode))
}

async fn clear_layer(
    State(state): State<Arc<AppState>>,
    Path(layer): Path<String>,
) -> Json<AppSnapshot> {
    Json(state.clear_layer(&layer))
}

async fn update_media_layer(
    State(state): State<Arc<AppState>>,
    Json(media): Json<MediaLayer>,
) -> Json<AppSnapshot> {
    Json(state.update_media_layer(media))
}

async fn update_props(
    State(state): State<Arc<AppState>>,
    Json(props): Json<PropsLayer>,
) -> Json<AppSnapshot> {
    Json(state.update_props(props))
}

async fn update_stage(
    State(state): State<Arc<AppState>>,
    Json(stage): Json<StageState>,
) -> Json<AppSnapshot> {
    Json(state.update_stage(stage))
}

async fn service_add(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(item): Json<ServiceItem>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    check_client_item(&state, &addr, &item).await?;
    Ok(Json(state.service_add(item)))
}

#[derive(Deserialize)]
struct ServiceInsertReq {
    index: usize,
    item: ServiceItem,
}

async fn service_insert(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<ServiceInsertReq>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    check_client_item(&state, &addr, &req.item).await?;
    Ok(Json(state.service_insert(req.index, req.item)))
}

#[derive(Deserialize)]
struct ItemThemeReq {
    target: String,
    service_index: Option<usize>,
    theme_name: Option<String>,
}

async fn apply_item_theme(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ItemThemeReq>,
) -> Json<AppSnapshot> {
    Json(state.apply_theme_to_target(&req.target, req.service_index, req.theme_name))
}

async fn service_remove(
    State(state): State<Arc<AppState>>,
    Path(index): Path<usize>,
) -> Json<AppSnapshot> {
    Json(state.service_remove(index))
}

#[derive(Deserialize)]
struct MoveReq {
    from: usize,
    to: usize,
}

async fn service_move(
    State(state): State<Arc<AppState>>,
    Json(req): Json<MoveReq>,
) -> Json<AppSnapshot> {
    Json(state.service_move(req.from, req.to))
}

async fn service_clear(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.service_clear())
}

async fn service_undo(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.service_undo(false))
}

async fn service_redo(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.service_undo(true))
}

#[derive(Deserialize)]
struct SelectReq {
    #[serde(default)]
    live: bool,
}

async fn service_select(
    State(state): State<Arc<AppState>>,
    Path(index): Path<usize>,
    Json(req): Json<SelectReq>,
) -> Json<AppSnapshot> {
    Json(state.service_select(index, req.live))
}

#[derive(Deserialize)]
struct NotesReq {
    notes: String,
}

async fn service_notes(
    State(state): State<Arc<AppState>>,
    Path(index): Path<usize>,
    Json(req): Json<NotesReq>,
) -> Json<AppSnapshot> {
    Json(state.service_set_notes(index, req.notes))
}

#[derive(Deserialize)]
struct MacroReq {
    name: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    actions: Vec<MacroAction>,
}

async fn list_macros(State(state): State<Arc<AppState>>) -> Json<Vec<MacroDef>> {
    Json(state.snapshot().macros)
}

async fn create_macro(
    State(state): State<Arc<AppState>>,
    Json(req): Json<MacroReq>,
) -> Result<(StatusCode, Json<AppSnapshot>), (StatusCode, String)> {
    state
        .create_macro(req.name, req.color, req.actions)
        .map(|snap| (StatusCode::CREATED, Json(snap)))
        .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

async fn update_macro(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<MacroReq>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    state
        .update_macro(&id, req.name, req.color, req.actions)
        .map(Json)
        .map_err(|e| {
            let code = if e.contains("not found") {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_REQUEST
            };
            (code, e)
        })
}

async fn delete_macro(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    state
        .delete_macro(&id)
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, e))
}

async fn reset_macros(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.reset_macros())
}

async fn run_macro(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Json<AppSnapshot> {
    Json(state.run_macro(&id).await)
}

#[derive(Deserialize)]
struct MpvPlayReq {
    path: String,
    #[serde(default)]
    loop_file: bool,
    #[serde(default)]
    audio_only: bool,
}

async fn mpv_play(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<MpvPlayReq>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    if local_only(&addr).is_err() {
        // Other devices play what is in the media library or the service, not any path.
        let st = Arc::clone(&state);
        let path = req.path.clone();
        tokio::task::spawn_blocking(move || crate::api_pictures::check_client_file(&st, &path))
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    }
    state
        .mpv
        .play(state.mpv.ask_for(), &req.path, req.loop_file, req.audio_only, state.get_settings().effective_video_screen())
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    state.media_started_by_hand();
    Ok(Json(state.broadcast_now()))
}

/// The audio output part of Settings: the chosen output, whether it is connected, and (when
/// mpv was asked) the outputs to choose from.
fn audio_device_json(state: &AppState, devices: Option<Result<Vec<crate::mpv::AudioDevice>, String>>) -> Value {
    let settings = state.get_settings();
    let mpv = state.mpv.status();
    let (devices, error) = match devices {
        Some(Ok(d)) => (Some(d), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    json!({
        "available": mpv.available,
        "selected": settings.audio_device,
        "selected_description": settings.audio_device_description,
        "missing": mpv.audio_device_missing,
        "devices": devices,
        "error": error,
    })
}

/// The audio outputs mpv can play through (Settings → General). Only on this computer: it
/// starts mpv, and only this computer chooses its output.
async fn mpv_audio_devices(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr)?;
    let devices = if state.mpv.status().available {
        Some(state.mpv.audio_devices().await.map_err(|e| format!("{e:#}")))
    } else {
        None
    };
    // The check may have found the chosen output unplugged (or back): tell every console.
    state.broadcast_now();
    Ok(Json(audio_device_json(&state, devices)))
}

#[derive(Deserialize)]
struct AudioDeviceReq {
    /// mpv's name for the output; "auto" (or empty) = the system default.
    name: String,
    #[serde(default)]
    description: String,
}

/// Choose the audio output for videos and song audio. Saved in the settings and sent to a
/// running mpv straight away. Only from the computer running OpenWorship.
async fn mpv_set_audio_device(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<AudioDeviceReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr)?;
    if req.name.len() > 1024 || req.description.len() > 1024 || req.name.chars().any(char::is_control) {
        return Err((StatusCode::BAD_REQUEST, "Not an audio output name".into()));
    }
    state.set_audio_device(&req.name, &req.description);
    state.mpv.apply_audio_device().await;
    state.broadcast_now();
    Ok(Json(audio_device_json(&state, None)))
}

/// Start the live song's background audio again (after Stop).
async fn replay_background_audio(State(state): State<Arc<AppState>>) -> StatusCode {
    if state.replay_background_audio() { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND }
}

async fn mpv_toggle_pause(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    let _ = state.mpv.toggle_pause().await;
    Json(state.broadcast_now())
}

async fn mpv_stop(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    let _ = state.mpv.stop(state.mpv.ask_for()).await;
    Json(state.broadcast_now())
}

#[derive(Deserialize)]
struct VolumeReq {
    volume: f64,
}

async fn mpv_volume(
    State(state): State<Arc<AppState>>,
    Json(req): Json<VolumeReq>,
) -> Json<AppSnapshot> {
    let _ = state.mpv.set_volume(req.volume).await;
    Json(state.broadcast_now())
}

#[derive(Deserialize)]
struct LoopReq {
    loop_file: bool,
}

async fn mpv_loop(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoopReq>,
) -> Json<AppSnapshot> {
    let _ = state.mpv.set_loop(req.loop_file).await;
    Json(state.broadcast_now())
}

#[derive(Deserialize)]
struct SeekReq {
    /// This far forward (or back, below 0) ...
    #[serde(default)]
    seconds: f64,
    /// ... or to this many seconds into the file (the timeline).
    #[serde(default)]
    position: Option<f64>,
}

async fn mpv_seek(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SeekReq>,
) -> Json<AppSnapshot> {
    let _ = match req.position {
        Some(position) => state.mpv.seek_to(position).await,
        None => state.mpv.seek(req.seconds).await,
    };
    Json(state.broadcast_now())
}

#[derive(Deserialize)]
struct FadeReq {
    #[serde(default = "default_fade_ms")]
    duration_ms: u64,
    #[serde(default = "default_target_vol")]
    target_volume: f64,
}
fn default_fade_ms() -> u64 {
    1500
}
fn default_target_vol() -> f64 {
    100.0
}

async fn mpv_fade_out(
    State(state): State<Arc<AppState>>,
    Json(req): Json<FadeReq>,
) -> Json<AppSnapshot> {
    let _ = state.mpv.fade_out(req.duration_ms).await;
    Json(state.broadcast_now())
}

async fn mpv_fade_in(
    State(state): State<Arc<AppState>>,
    Json(req): Json<FadeReq>,
) -> Json<AppSnapshot> {
    let _ = state.mpv.fade_in(req.duration_ms, req.target_volume).await;
    Json(state.broadcast_now())
}

#[derive(Deserialize)]
struct SongExportParams {
    format: Option<String>,
}

async fn export_single_song(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Query(p): Query<SongExportParams>,
) -> axum::response::Response {
    let format = match crate::songexport::ExportFormat::parse(p.format.as_deref()) {
        Ok(f) => f,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };
    let song = match state.db.songs.get_editable(id) {
        Ok(Some(s)) => s,
        Ok(None) => return (StatusCode::NOT_FOUND, "Song not found").into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let body = crate::songexport::export_song(&song, format);
    let stem = crate::songexport::sanitize_filename(&song.title, id);
    let disp = crate::songexport::content_disposition(&stem, format.extension());
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, format.content_type().to_string()),
            (header::CONTENT_DISPOSITION, disp),
        ],
        body,
    )
        .into_response()
}

#[derive(Deserialize)]
struct SongZipExportParams {
    format: Option<String>,
    ids: Option<String>,
}

async fn export_songs_zip(
    State(state): State<Arc<AppState>>,
    Query(p): Query<SongZipExportParams>,
) -> axum::response::Response {
    let format = match crate::songexport::ExportFormat::parse(p.format.as_deref()) {
        Ok(f) => f,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };
    let ids: Option<Vec<i64>> = match p.ids.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(raw) => {
            let mut parsed = Vec::new();
            for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                match part.parse::<i64>() {
                    Ok(id) => parsed.push(id),
                    Err(_) => {
                        return (StatusCode::BAD_REQUEST, format!("Invalid song id: {part}"))
                            .into_response();
                    }
                }
            }
            Some(parsed)
        }
    };
    let st = Arc::clone(&state);
    let zipped = tokio::task::spawn_blocking(move || -> anyhow::Result<(std::fs::File, usize)> {
        use std::io::{Seek, SeekFrom};
        let (mut file, count) = crate::songexport::export_zip_to(
            &st.db.songs,
            ids.as_deref(),
            format,
            crate::streaming::anonymous_temp_file()?,
        )?;
        file.seek(SeekFrom::Start(0))?;
        Ok((file, count))
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);

    match zipped {
        Ok((file, count)) => crate::streaming::file_response(
            file,
            vec![
                (header::CONTENT_TYPE, "application/zip".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{}\"", format.zip_filename()),
                ),
                (
                    header::HeaderName::from_static("x-openworship-exported"),
                    count.to_string(),
                ),
            ],
        ),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct UsageQuery {
    from: Option<String>,
    to: Option<String>,
    limit: Option<usize>,
}

async fn list_usage(
    State(state): State<Arc<AppState>>,
    Query(p): Query<UsageQuery>,
) -> Json<Vec<SongUsageRecord>> {
    let limit = p.limit.unwrap_or(10_000).clamp(1, 50_000);
    Json(
        state
            .db
            .usage
            .list_range(p.from.as_deref(), p.to.as_deref(), limit)
            .unwrap_or_default(),
    )
}

#[derive(Deserialize)]
struct UsageBeforeQuery {
    before: Option<String>,
}

async fn preview_delete_usage(
    State(state): State<Arc<AppState>>,
    Query(p): Query<UsageBeforeQuery>,
) -> Result<Json<crate::db::usage::UsagePrunePreview>, (StatusCode, String)> {
    let before = p
        .before
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing 'before' date (YYYY-MM-DD)".into()))?;
    if !crate::db::usage::is_valid_iso_date(before) {
        return Err((StatusCode::BAD_REQUEST, "Invalid date format (expected YYYY-MM-DD)".into()));
    }
    state
        .db
        .usage
        .preview_delete_before(before)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn delete_usage(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Query(p): Query<UsageBeforeQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    // These are OpenLP's own records, and there is no way back.
    local_only(&addr)?;
    let before = p
        .before
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing 'before' date (YYYY-MM-DD)".into()))?;
    if !crate::db::usage::is_valid_iso_date(before) {
        return Err((StatusCode::BAD_REQUEST, "Invalid date format (expected YYYY-MM-DD)".into()));
    }
    let deleted = state
        .db
        .usage
        .delete_before(before)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "deleted": deleted })))
}

#[derive(Deserialize)]
struct TrackingReq {
    enabled: bool,
}

async fn toggle_usage_tracking(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TrackingReq>,
) -> Json<AppSnapshot> {
    Json(state.set_song_usage_tracking(req.enabled))
}

#[derive(Deserialize)]
struct CsvParams {
    from: Option<String>,
    to: Option<String>,
}

async fn export_usage_csv(
    State(state): State<Arc<AppState>>,
    Query(p): Query<CsvParams>,
) -> impl IntoResponse {
    let church_ccli = state.get_settings().ccli_number;
    let csv = state
        .db
        .usage
        .export_csv(p.from.as_deref(), p.to.as_deref(), &church_ccli)
        .unwrap_or_default();
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"songusage.csv\"",
            ),
        ],
        csv,
    )
}

// --- Planning Center Services ---

async fn pco_status(State(state): State<Arc<AppState>>) -> Json<crate::pco::PcoStatus> {
    Json(state.pco.status())
}

#[derive(Deserialize)]
struct PcoConfigReq {
    app_id: String,
    secret: String,
}

/// Connect Planning Center (only from this computer: it replaces the church's credentials).
/// The API address is not taken from the request (it would let a client point the server, with
/// those credentials, at any address); PCO_BASE_URL can set it for testing.
async fn pco_save_config(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
    Json(req): Json<PcoConfigReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    local_only(&addr)?;
    if req.app_id.trim().is_empty() || req.secret.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Въведи Application ID и Secret.".into()));
    }
    let previous = state.pco.current_config();
    state
        .pco
        .save_config(req.app_id, req.secret, std::env::var("PCO_BASE_URL").ok())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let types = match state.pco.list_service_types().await {
        Ok(t) => t,
        Err(e) => {
            // Planning Center refused these credentials (a typo in the secret): put back what
            // was there, in OpenWorship and in OpenLP's shared settings, instead of replacing
            // working credentials with wrong ones. Offline, they stay saved: they can't be
            // checked now and may well be right.
            if matches!(e.kind, crate::pco::PcoErrorKind::Auth | crate::pco::PcoErrorKind::Forbidden) {
                match previous {
                    Some(p) => {
                        let _ = state.pco.save_config(p.app_id, p.secret, p.base_url);
                    }
                    None => state.pco.clear_config(),
                }
            }
            return Err((StatusCode::BAD_GATEWAY, e.to_string()));
        }
    };

    Ok(Json(json!({
        "status": state.pco.status(),
        "service_types": types,
    })))
}

async fn pco_clear_config(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): Peer,
) -> Result<Json<crate::pco::PcoStatus>, (StatusCode, String)> {
    local_only(&addr)?;
    state.pco.clear_config();
    Ok(Json(state.pco.status()))
}

async fn pco_service_types(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<crate::pco::PcoServiceType>>, (StatusCode, String)> {
    state
        .pco
        .list_service_types()
        .await
        .map(Json)
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))
}

fn pco_ids(ids: &[&str]) -> Result<(), (StatusCode, String)> {
    crate::pco_api::check_ids(ids).map_err(|_| (StatusCode::BAD_REQUEST, "Invalid Planning Center id".to_string()))
}

async fn pco_plans(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Vec<crate::pco::PcoPlan>>, (StatusCode, String)> {
    pco_ids(&[&id])?;
    state
        .pco
        .list_plans(&id)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))
}

#[derive(Deserialize)]
struct PcoSyncReq {
    service_type_id: String,
    plan_id: String,
    #[serde(default)]
    plan_title: String,
    #[serde(default)]
    plan_dates: String,
    #[serde(default = "default_true")]
    replace: bool,
    /// Use library songs that match Planning Center songs (CCLI number, then title).
    #[serde(default = "default_true")]
    use_local: bool,
}
fn default_true() -> bool {
    true
}

async fn pco_sync(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PcoSyncReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    pco_ids(&[&req.service_type_id, &req.plan_id])?;
    let title = if req.plan_title.trim().is_empty() {
        format!("Plan {}", req.plan_id)
    } else {
        req.plan_title.clone()
    };
    let (items, report) = state
        .pco
        .fetch_plan_items(&state.db, &req.service_type_id, &req.plan_id, &title, &req.plan_dates, req.use_local)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;

    let snapshot = state.service_replace_or_append(items, req.replace, StepKind::Pco);
    Ok(Json(json!({
        "report": report,
        "status": state.pco.status(),
        "snapshot": snapshot,
    })))
}

async fn pco_resync(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let linked = state
        .pco
        .linked_plan()
        .ok_or((StatusCode::BAD_REQUEST, "Няма свързан Planning Center план.".into()))?;
    let (items, report) = state
        .pco
        .fetch_plan_items(
            &state.db,
            &linked.service_type_id,
            &linked.plan_id,
            &linked.title,
            &linked.dates,
            true,
        )
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;

    let snapshot = state.service_replace_or_append(items, true, StepKind::Pco);
    Ok(Json(json!({
        "report": report,
        "status": state.pco.status(),
        "snapshot": snapshot,
    })))
}

// --- OpenLP Themes ---

async fn list_themes(State(state): State<Arc<AppState>>) -> Json<Vec<ThemeSummary>> {
    Json(state.db.themes.list())
}

async fn get_theme(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<OpenLpTheme>, StatusCode> {
    state
        .db
        .themes
        .get(&name)
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

/// POST /api/themes: create a new theme. Refuses to overwrite an existing one.
async fn create_theme(
    State(state): State<Arc<AppState>>,
    Json(theme): Json<OpenLpTheme>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if state.db.themes.get(theme.name.trim()).is_some() {
        return Err((
            StatusCode::CONFLICT,
            format!("A theme called \"{}\" already exists", theme.name.trim()),
        ));
    }
    save_theme(State(state), Json(theme)).await
}

async fn save_theme(
    State(state): State<Arc<AppState>>,
    Json(theme): Json<OpenLpTheme>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let saved = state
        .db
        .themes
        .save_theme(&theme)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let snapshot = state.broadcast_now();
    Ok(Json(json!({ "theme": saved, "snapshot": snapshot })))
}

/// PUT /api/themes/{name}: save, renaming first when the theme's name changed (OpenLP's
/// Rename Theme: songs, custom slides and settings that used the old name follow it).
async fn save_theme_named(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(theme): Json<OpenLpTheme>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if theme.name.trim() != name.trim() && state.db.themes.get(&name).is_some() {
        state
            .db
            .themes
            .rename_theme(&name, &theme.name)
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
        state.theme_renamed(&name, theme.name.trim());
    }
    save_theme(State(state), Json(theme)).await
}

/// DELETE /api/themes/{name}: OpenLP's Delete Theme. Like OpenLP it refuses the default theme
/// and a theme that songs, custom slides or the Bible settings use (409, with what uses it).
async fn delete_theme(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<AppSnapshot>, (StatusCode, Json<Value>)> {
    let Some(theme) = state.db.themes.get(&name) else {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "error": "not_found" }))));
    };
    let name = theme.name;
    let settings = state.get_settings();
    let songs = state.db.songs.theme_ref_count(&name).unwrap_or(0);
    let custom = state.db.custom.theme_ref_count(&name).unwrap_or(0);
    let is_default = settings.default_theme.as_deref() == Some(name.as_str());
    let bibles = settings.bible_theme.as_deref() == Some(name.as_str());
    let images = settings.image_theme.as_deref() == Some(name.as_str());
    if is_default || songs > 0 || custom > 0 || bibles || images {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({ "error": "theme_in_use", "default": is_default, "songs": songs, "custom": custom, "bibles": bibles, "images": images })),
        ));
    }
    state
        .db
        .themes
        .delete_theme(&name)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": "failed", "message": e.to_string() }))))?;
    Ok(Json(state.broadcast_now()))
}

#[derive(Deserialize)]
struct DupThemeReq {
    new_name: String,
}

async fn duplicate_theme(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(req): Json<DupThemeReq>,
) -> Result<Json<OpenLpTheme>, (StatusCode, String)> {
    state
        .db
        .themes
        .duplicate_theme(&name, &req.new_name)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct DefaultThemeReq {
    theme_name: Option<String>,
}

async fn set_default_theme(
    State(state): State<Arc<AppState>>,
    Json(req): Json<DefaultThemeReq>,
) -> Json<AppSnapshot> {
    Json(state.set_default_theme(req.theme_name))
}

#[derive(Deserialize)]
struct AllCapsReq {
    all_caps: bool,
}

async fn set_all_caps(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AllCapsReq>,
) -> Json<AppSnapshot> {
    Json(state.set_all_caps(req.all_caps))
}

async fn get_settings(State(state): State<Arc<AppState>>) -> Json<AppSettings> {
    Json(state.get_settings())
}

async fn put_settings(
    State(state): State<Arc<AppState>>,
    Json(settings): Json<AppSettings>,
) -> Json<AppSnapshot> {
    Json(state.update_settings(settings))
}

/// Only the fields that changed.
async fn patch_settings(
    State(state): State<Arc<AppState>>,
    Json(changes): Json<serde_json::Map<String, Value>>,
) -> Result<Json<AppSnapshot>, (StatusCode, String)> {
    state.patch_settings(changes).map(Json).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))
}

async fn reindex_songs(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    state
        .db
        .songs
        .rebuild_index()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "song_count": state.db.songs.count() })))
}

async fn get_theme_thumb(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    serve_file_asset(state.db.themes.thumb_path(&name)).await
}

#[derive(Deserialize)]
struct BgQuery {
    /// Device pixels the page draws the background across; bigger pictures are scaled down.
    w: Option<u32>,
}

async fn get_theme_bg(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(q): Query<BgQuery>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let path = match (state.db.themes.bg_path(&name), q.w) {
        (Some(p), Some(w)) if is_still_image(&p) => {
            Some(tokio::task::spawn_blocking(move || crate::bgcache::sized(&p, w)).await.unwrap_or_default())
        }
        (p, _) => p,
    };
    // Streamed, with Range: a video background is never read into memory, and <video> can seek.
    crate::streaming::serve_file(path.filter(|p| !p.as_os_str().is_empty()), &headers).await
}

fn is_still_image(p: &std::path::Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp" | "bmp")
    )
}

pub(crate) async fn serve_file_asset(path: Option<std::path::PathBuf>) -> axum::response::Response {
    crate::streaming::serve_file(path, &axum::http::HeaderMap::new()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::Request;
    use std::net::SocketAddr;
    use tower::ServiceExt;

    fn test_state() -> (tempfile::TempDir, Arc<AppState>) {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        let db = Arc::new(crate::db::Database::open(data).unwrap());
        let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
        (dir, state)
    }

    async fn call(
        state: &Arc<AppState>,
        peer: [u8; 4],
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let app = router(Arc::clone(state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
        let mut req = Request::builder().method(method).uri(uri);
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
        let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, val)
    }

    #[tokio::test]
    async fn macro_crud_and_reset() {
        let (_dir, state) = test_state();
        let local = [127, 0, 0, 1];

        let (st, list) = call(&state, local, "GET", "/api/macros", None).await;
        assert_eq!(st, StatusCode::OK);
        let initial_count = list.as_array().unwrap().len();
        assert_eq!(initial_count, 4);

        // Empty name rejected
        let (st, _) = call(
            &state,
            local,
            "POST",
            "/api/macros",
            Some(json!({ "name": "   ", "color": "#112233", "actions": [] })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);

        // Create
        let (st, snap) = call(
            &state,
            local,
            "POST",
            "/api/macros",
            Some(json!({
                "name": "Communion",
                "color": "#f59e0b",
                "actions": [
                    { "type": "clear_text" },
                    { "type": "set_logo", "visible": true },
                    { "type": "mpv_fade_out", "duration_ms": 2000 }
                ]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let macros = snap["macros"].as_array().unwrap();
        assert_eq!(macros.len(), initial_count + 1);
        let created = macros.last().unwrap();
        let id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["name"], "Communion");
        assert_eq!(created["color"], "#f59e0b");
        assert_eq!(created["actions"].as_array().unwrap().len(), 3);

        // Update
        let (st, snap) = call(
            &state,
            local,
            "PUT",
            &format!("/api/macros/{id}"),
            Some(json!({
                "name": "Lord's Supper",
                "color": "#a855f7",
                "actions": [{ "type": "set_mask", "mode": "black" }]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        let updated = snap["macros"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
        assert_eq!(updated["name"], "Lord's Supper");
        assert_eq!(updated["color"], "#a855f7");
        assert_eq!(updated["actions"][0]["type"], "set_mask");

        // Update unknown -> 404
        let (st, _) = call(
            &state,
            local,
            "PUT",
            "/api/macros/does-not-exist",
            Some(json!({ "name": "X", "color": "#fff", "actions": [] })),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);

        // Delete
        let (st, snap) = call(&state, local, "DELETE", &format!("/api/macros/{id}"), None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(snap["macros"].as_array().unwrap().len(), initial_count);

        // Delete a built-in, then reset defaults
        let (st, snap) = call(&state, local, "DELETE", "/api/macros/all-clear", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(snap["macros"].as_array().unwrap().len(), initial_count - 1);

        let (st, snap) = call(&state, local, "POST", "/api/macros/reset", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(snap["macros"].as_array().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn recent_services_tracking_validation_and_loading() {
        let (dir, state) = test_state();
        let local = [127, 0, 0, 1];
        let lan = [192, 168, 1, 50];

        // Track up to 8 and deduplicate
        for i in 1..=10 {
            state.record_recent_service(&format!("/tmp/service-{i}.osz"));
        }
        let recent = state.recent_services();
        assert_eq!(recent.len(), 8);
        assert_eq!(recent[0].name, "service-10.osz");
        assert_eq!(recent[7].name, "service-3.osz");
        // Re-opening an older one bumps it to top without duplicating
        state.record_recent_service("/tmp/service-5.osz");
        let recent = state.recent_services();
        assert_eq!(recent.len(), 8);
        assert_eq!(recent[0].name, "service-5.osz");

        // Non-.osz file rejected (400)
        let txt_path = dir.path().join("notes.txt");
        std::fs::write(&txt_path, "hello").unwrap();
        let (st, _) = call(
            &state,
            local,
            "POST",
            "/api/service/open-recent",
            Some(json!({ "path": txt_path.to_string_lossy() })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);

        // Missing .osz file rejected (404)
        let missing_path = dir.path().join("missing.osz");
        let (st, _) = call(
            &state,
            local,
            "POST",
            "/api/service/open-recent",
            Some(json!({ "path": missing_path.to_string_lossy() })),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);

        // Remote LAN peer rejected (403)
        let (st, _) = call(
            &state,
            lan,
            "POST",
            "/api/service/open-recent",
            Some(json!({ "path": missing_path.to_string_lossy() })),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = call(&state, lan, "DELETE", "/api/service/recent", None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);

        // Export a real .osz to disk and load it via /api/service/open-recent
        let sample_item = ServiceItem {
            id: "custom-1".into(),
            kind: ServiceItemKind::Custom,
            title: "Welcome Slide".into(),
            subtitle: None,
            slides: vec![Slide {
                id: "s1".into(),
                tag: "1".into(),
                openlp_key: None,
                section_type: SectionType::Custom,
                text: "Welcome to Church".into(),
                raw_text: "Welcome to Church".into(),
                footer: None,
                verse_ref: None,
                bible_meta: None,
                second_text: None,
                image: None,
            }],
            notes: String::new(),
            theme_name: None,
            source_id: None,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            web: None,
        };
        let osz_path = dir.path().join("Sunday-Service.osz");
        {
            let file = std::fs::File::create(&osz_path).unwrap();
            crate::osz::export_to(&state.db, &[sample_item], None, file).unwrap();
        }
        let (st, body) = call(
            &state,
            local,
            "POST",
            "/api/service/open-recent",
            Some(json!({ "path": osz_path.to_string_lossy() })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(body["imported"], 1);
        let snap = state.snapshot();
        assert_eq!(snap.service.len(), 1);
        assert_eq!(snap.service[0].title, "Welcome Slide");
        let recent = state.recent_services();
        assert_eq!(recent[0].name, "Sunday-Service.osz");
        assert_eq!(recent[0].path, osz_path.to_string_lossy());

        // The list names folders on this computer: only the console here gets it.
        let (st, list) = call(&state, local, "GET", "/api/service/recent", None).await;
        assert_eq!((st, list[0]["name"].as_str()), (StatusCode::OK, Some("Sunday-Service.osz")));
        assert_eq!(call(&state, lan, "GET", "/api/service/recent", None).await.0, StatusCode::FORBIDDEN);
        assert!(serde_json::to_value(state.snapshot()).unwrap().get("recent_services").is_none());

        // OpenWorship's own .json opens too
        let json_path = dir.path().join("mine.json");
        std::fs::write(&json_path, serde_json::to_string(&state.snapshot().service).unwrap()).unwrap();
        let (st, body) =
            call(&state, local, "POST", "/api/service/open-recent", Some(json!({ "path": json_path.to_string_lossy() }))).await;
        assert_eq!((st, body["imported"].as_u64()), (StatusCode::OK, Some(1)));
        assert_eq!(state.recent_services()[0].name, "mine.json");

        // Deleting usage records: only here
        let uri = "/api/usage?before=2020-01-01";
        assert_eq!(call(&state, lan, "DELETE", uri, None).await.0, StatusCode::FORBIDDEN);
        assert_eq!(call(&state, local, "DELETE", uri, None).await.0, StatusCode::OK);

        // Clear recent services
        let (st, list) = call(&state, local, "DELETE", "/api/service/recent", None).await;
        assert_eq!(st, StatusCode::OK);
        assert!(list.as_array().unwrap().is_empty());
    }

    #[test]
    fn osc_feature_enabled_by_default() {
        assert!(cfg!(feature = "osc"));
    }
}
