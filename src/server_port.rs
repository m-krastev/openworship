//! The port OpenWorship listens on, as chosen in Settings > Network access.
//!
//! It belongs to this computer, not to the OpenLP data folder (a folder copied to another
//! computer must not move that computer's port), so it is kept next to `auth.json` in the app's
//! own data folder, in `server.json`. It is read once at start-up, before the server listens, and
//! a change takes effect the next time OpenWorship starts. `--port` / `OPENWORSHIP_PORT` win over
//! the saved port. When the wanted port cannot be used (another program has it, or the system
//! refuses it), OpenWorship starts on the default port, or else on the first free one of a short
//! fixed list, and Settings says why. A port given with `--port` is never changed.

use axum::{
    extract::{ConnectInfo, State},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use crate::state::AppState;

pub const DEFAULT_PORT: u16 = 4317;
/// Tried in this order when the wanted port and the default one are taken: the addresses then
/// stay the same from one start to the next, as far as they can.
const FALLBACK: std::ops::RangeInclusive<u16> = 4318..=4337;
/// OpenLP's own port, where our OpenLP API listens too (src/integrations): never suggested.
const OPENLP_PORT: u16 = 4316;

/// How this run chose its port, for Settings.
#[derive(Debug, Clone, Default)]
pub struct Startup {
    /// Set by `--port` or `OPENWORSHIP_PORT`: the saved port is not used while it is.
    pub fixed: Option<u16>,
    /// Why the wanted port was not used, when it wasn't.
    pub problem: Option<Problem>,
}

/// A port that could not be used.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    pub port: u16,
    /// The system's words; `None` when the port is simply taken.
    pub message: Option<String>,
}

impl Problem {
    fn new(port: u16, e: &std::io::Error) -> Self {
        use std::io::ErrorKind::{AddrInUse, PermissionDenied};
        // Windows says "permission denied" for ports it or another program has reserved.
        let taken = e.kind() == AddrInUse || (cfg!(windows) && e.kind() == PermissionDenied);
        Self { port, message: (!taken).then(|| e.to_string()) }
    }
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

/// The ports to try at start-up, in order.
pub fn tries(fixed: Option<u16>, saved: Option<u16>) -> Vec<u16> {
    if let Some(p) = fixed {
        return vec![p];
    }
    let mut v: Vec<u16> = saved.into_iter().collect();
    v.extend(std::iter::once(DEFAULT_PORT).chain(FALLBACK).filter(|p| Some(*p) != saved));
    v
}

/// Listen on this address. Windows and macOS let us listen on all addresses while another
/// program has the port on 127.0.0.1 only, and the console would then open that program: such a
/// port counts as taken.
pub fn bind(addr: SocketAddr) -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind(addr)?;
    if !addr.ip().is_unspecified() {
        return Ok(listener);
    }
    drop(listener);
    drop(TcpListener::bind((Ipv4Addr::LOCALHOST, addr.port()))?);
    TcpListener::bind(addr)
}

/// What `choose` found.
#[derive(Debug, PartialEq)]
pub enum Choice<T> {
    /// Listening; with what was wrong with the wanted port, when this is another one.
    Listen(T, u16, Option<Problem>),
    /// OpenWorship already runs, on this port.
    Running(u16),
    /// None of them; what was wrong with the first.
    Nothing(Option<Problem>),
}

/// The first of these ports that `bind` gets, unless OpenWorship (`ours`) holds one before it.
pub async fn choose<T>(ports: &[u16], bind: impl Fn(u16) -> std::io::Result<T>, ours: impl AsyncFn(u16) -> bool) -> Choice<T> {
    let mut problem = None;
    for &port in ports {
        match bind(port) {
            Ok(l) => return Choice::Listen(l, port, problem),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && ours(port).await => return Choice::Running(port),
            Err(e) => {
                tracing::warn!("Cannot listen on port {port}: {e}");
                problem.get_or_insert_with(|| Problem::new(port, &e));
            }
        }
    }
    Choice::Nothing(problem)
}

/// A port to use instead of a taken one: the next free one after it, else one of our own list.
fn suggest(taken: u16, free: impl Fn(u16) -> bool) -> Option<u16> {
    (1..=20)
        .filter_map(|n| taken.checked_add(n))
        .chain(tries(None, None))
        .find(|&p| p != taken && p != OPENLP_PORT && allowed(p).is_ok() && free(p))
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
    let port = req.port.unwrap_or(DEFAULT_PORT);
    allowed(port).map_err(|code| (StatusCode::BAD_REQUEST, code.to_string()))?;
    // Is it free? (The port this run already uses is, for us.)
    let free = |p: u16| p == state.port || bind((Ipv4Addr::UNSPECIFIED, p).into()).is_ok();
    if !free(port) {
        let instead = suggest(port, free).map(|p| format!(" {p}")).unwrap_or_default();
        return Err((StatusCode::CONFLICT, format!("port_in_use{instead}")));
    }
    save(Some(port).filter(|&p| p != DEFAULT_PORT)).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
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

    #[test]
    fn ports_tried_at_start_up() {
        assert_eq!(tries(Some(9000), Some(8123)), [9000], "--port is never changed");
        assert_eq!(tries(None, None)[..3], [4317, 4318, 4319]);
        assert_eq!(tries(None, Some(8123))[..3], [8123, 4317, 4318]);
        assert_eq!(tries(None, Some(4319))[..4], [4319, 4317, 4318, 4320]);
        let all = tries(None, None);
        assert_eq!(all.len(), 21);
        assert!(all.iter().all(|&p| allowed(p).is_ok() && p != OPENLP_PORT));
    }

    /// `choose` when these ports are held by other programs, and `ours` by OpenWorship.
    async fn chosen(ports: &[u16], taken: &[u16], ours: Option<u16>) -> Choice<()> {
        let bind = |p: u16| {
            if taken.contains(&p) || ours == Some(p) { Err(std::io::ErrorKind::AddrInUse.into()) } else { Ok(()) }
        };
        choose(ports, bind, async |p| ours == Some(p)).await
    }

    #[tokio::test]
    async fn the_first_free_port() {
        let taken = |port| Some(Problem { port, message: None });
        let usual = tries(None, None);
        let saved = tries(None, Some(8123));
        assert_eq!(chosen(&usual, &[], None).await, Choice::Listen((), 4317, None));
        assert_eq!(chosen(&saved, &[], None).await, Choice::Listen((), 8123, None));
        assert_eq!(chosen(&saved, &[8123], None).await, Choice::Listen((), 4317, taken(8123)));
        assert_eq!(chosen(&usual, &[4317], None).await, Choice::Listen((), 4318, taken(4317)));
        assert_eq!(chosen(&saved, &[8123, 4317, 4318], None).await, Choice::Listen((), 4319, taken(8123)));
        assert_eq!(chosen(&usual, &usual, None).await, Choice::Nothing(taken(4317)));
        assert_eq!(chosen(&tries(Some(9000), None), &[9000], None).await, Choice::Nothing(taken(9000)));
        // Never a second copy.
        assert_eq!(chosen(&usual, &[], Some(4317)).await, Choice::Running(4317));
        assert_eq!(chosen(&saved, &[8123], Some(4317)).await, Choice::Running(4317));
        assert_eq!(chosen(&usual, &[4317], Some(4318)).await, Choice::Running(4318));
    }

    #[tokio::test]
    async fn a_port_the_system_refuses() {
        let bind = |p: u16| if p == 4317 { Err(std::io::ErrorKind::PermissionDenied.into()) } else { Ok(()) };
        let Choice::Listen((), 4318, Some(why)) = choose(&tries(None, None), bind, async |_| panic!("nobody has it")).await else {
            panic!("the next port");
        };
        assert_eq!((why.port, why.message.is_none()), (4317, cfg!(windows)));
    }

    #[test]
    fn a_port_taken_on_this_computer_only() {
        let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = other.local_addr().unwrap().port();
        let e = bind((Ipv4Addr::UNSPECIFIED, port).into()).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AddrInUse);
        drop(other);
        let ours = bind((Ipv4Addr::UNSPECIFIED, port).into()).unwrap();
        assert!(bind((Ipv4Addr::UNSPECIFIED, port).into()).is_err());
        drop(ours);
    }

    #[test]
    fn a_port_instead_of_a_taken_one() {
        assert_eq!(suggest(8123, |_| true), Some(8124));
        assert_eq!(suggest(8123, |p| p != 8124), Some(8125));
        assert_eq!(suggest(80, |_| true), Some(4317));
        assert_eq!(suggest(4315, |_| true), Some(4317), "not OpenLP's 4316");
        assert_eq!(suggest(5059, |_| true), Some(5062), "not one browsers refuse");
        assert_eq!(suggest(65535, |_| true), Some(4317));
        assert_eq!(suggest(4317, |_| false), None);
    }
}
