//! The port OpenWorship listens on, as chosen in Settings > Network access.
//!
//! It belongs to this computer, not to the OpenLP data folder (a folder copied to another
//! computer must not move that computer's port), so it is kept next to `auth.json` in the app's
//! own data folder, in `server.json`. It is read once at start-up, before the server listens, and
//! a change takes effect the next time OpenWorship starts. `--port` / `OPENWORSHIP_PORT` win over
//! the saved port. When the saved port cannot be used (another program has it, or the system
//! refuses it), OpenWorship starts on the default port instead and Settings says why.

use axum::{
    extract::{ConnectInfo, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use crate::state::AppState;

pub const DEFAULT_PORT: u16 = 4317;

/// How this run chose its port, for Settings.
#[derive(Debug, Clone, Default)]
pub struct Startup {
    /// Set by `--port` or `OPENWORSHIP_PORT`: the saved port is not used while it is.
    pub fixed: Option<u16>,
    /// Why the saved port was not used, when it wasn't.
    pub problem: Option<String>,
}

static STARTUP: OnceLock<Startup> = OnceLock::new();

pub fn set_startup(s: Startup) {
    let _ = STARTUP.set(s);
}

fn file() -> Option<PathBuf> {
    crate::auth::app_data_dir().map(|d| d.join("server.json"))
}

/// The port saved in Settings, if one is.
pub fn saved() -> Option<u16> {
    let text = std::fs::read_to_string(file()?).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v.get("port")?.as_u64().and_then(|p| u16::try_from(p).ok()).filter(|&p| allowed(p).is_ok())
}

/// The port OpenWorship runs on now is noted here (without `--port` only: a trial run beside the
/// real one is nobody's "already running"), so a second start and `--quit` find it after the port
/// was changed in Settings. After a crash the note is stale: whoever reads it checks the port.
fn running_file() -> Option<PathBuf> {
    crate::auth::app_data_dir().map(|d| d.join("running-port"))
}

pub fn running() -> Option<u16> {
    std::fs::read_to_string(running_file()?).ok()?.trim().parse().ok()
}

/// `None` when OpenWorship ends.
pub fn set_running(port: Option<u16>) {
    let Some(path) = running_file() else { return };
    let done = match port {
        Some(p) => path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, p.to_string())),
        None => std::fs::remove_file(&path),
    };
    if let Err(e) = done {
        tracing::warn!("{}: {e}", path.display());
    }
}

fn save(port: Option<u16>) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no folder for the app's own settings"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let body = serde_json::to_vec_pretty(&json!({ "port": port })).unwrap_or_default();
    crate::atomic::write(&path, &body)
}

/// Ports browsers refuse to open (Chrome's and Firefox's "unsafe ports").
const BROWSER_BLOCKED: &[u16] = &[
    1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102,
    103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465,
    512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993,
    995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668,
    6669, 6697, 10080,
];

/// 80 (addresses without a port number) or 1024–65535, except ports browsers refuse.
pub fn allowed(port: u16) -> Result<(), &'static str> {
    if port != 80 && port < 1024 {
        return Err("port_low");
    }
    if BROWSER_BLOCKED.contains(&port) {
        return Err("port_blocked");
    }
    Ok(())
}

/// `http://host` for port 80, `http://host:port` otherwise.
pub fn base_url(host: &str, port: u16) -> String {
    if port == 80 {
        format!("http://{host}")
    } else {
        format!("http://{host}:{port}")
    }
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/server/port", get(get_port).put(put_port))
}

fn info(state: &AppState) -> Value {
    let s = STARTUP.get().cloned().unwrap_or_default();
    json!({
        "running": state.port,
        "saved": saved(),
        "default": DEFAULT_PORT,
        "fixed": s.fixed,
        "problem": s.problem,
    })
}

async fn get_port(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Result<Json<Value>, (axum::http::StatusCode, String)> {
    crate::api::local_only(&peer)?;
    Ok(Json(info(&state)))
}

#[derive(Deserialize)]
struct PortReq {
    /// `null` goes back to the default port.
    port: Option<u16>,
}

async fn put_port(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<PortReq>,
) -> Result<Json<Value>, (axum::http::StatusCode, String)> {
    use axum::http::StatusCode;
    crate::api::local_only(&peer)?;
    let port = req.port.filter(|&p| p != DEFAULT_PORT);
    if let Some(p) = port {
        allowed(p).map_err(|code| (StatusCode::BAD_REQUEST, code.to_string()))?;
        // Is it free? (The port this run already uses is, for us.)
        if p != state.port && std::net::TcpListener::bind(("0.0.0.0", p)).is_err() {
            return Err((StatusCode::CONFLICT, "port_in_use".into()));
        }
    }
    save(port).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(info(&state)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_a_browser_opens() {
        assert!(allowed(80).is_ok());
        assert!(allowed(8080).is_ok());
        assert!(allowed(4317).is_ok());
        assert_eq!(allowed(443), Err("port_low"));
        assert_eq!(allowed(6000), Err("port_blocked"));
        assert_eq!(allowed(10080), Err("port_blocked"));
        assert_eq!(base_url("192.168.1.5", 80), "http://192.168.1.5");
        assert_eq!(base_url("192.168.1.5", 4317), "http://192.168.1.5:4317");
    }
}
