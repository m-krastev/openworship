//! Print Service Order (OpenLP's File → Print Service). The sheet itself is laid out in the
//! console (`web/src/lib/printService.js`) and printed by the browser; the server keeps the
//! dialog's options in the settings, finds the play length of media items (only when the dialog
//! asks for it) and logs printed songs in song usage, as OpenLP does.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use crate::sync::Mutex;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use crate::model::ServiceItemKind;
use crate::state::AppState;

/// The Print Service dialog's options (OpenLP keeps the same ones under `advanced/print …`).
/// The service note text is not kept, like in OpenLP: it belongs to one service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintSettings {
    /// Sheet title; empty means the translated "Service Sheet".
    pub title: String,
    /// "Include slide text if available".
    pub slide_text: bool,
    /// "Add page break before each text item".
    pub page_break: bool,
    /// "Include service item notes".
    pub notes: bool,
    /// "Include play length of media items".
    pub media_length: bool,
    /// Authors, copyright and CCLI number under each song (OpenLP prints the song footer).
    pub copyright: bool,
    /// "Show chords" above the lyrics.
    pub chords: bool,
    /// Preview zoom: "page", "width", "100", "75", "50".
    pub zoom: String,
    /// "text" (the sheet) or "slides" (the slides as the projector shows them).
    pub layout: String,
    /// Slides on a page: 1, 2 or 4.
    pub per_page: u8,
    /// The team's and the speaker's notes beside the slides.
    pub deck_notes: bool,
    /// Title and number under each slide.
    pub deck_captions: bool,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            title: String::new(),
            slide_text: true,
            page_break: false,
            notes: true,
            media_length: true,
            copyright: true,
            chords: false,
            zoom: "width".to_string(),
            layout: "text".to_string(),
            per_page: 2,
            deck_notes: false,
            deck_captions: true,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Play length of media files

/// Probed lengths by path, kept with the file's size and modification time so a replaced file
/// is probed again. Each file is probed at most once while OpenWorship runs.
type LengthCache = HashMap<String, (u64, Option<SystemTime>, Option<f64>)>;

fn cache() -> &'static Mutex<LengthCache> {
    static CACHE: OnceLock<Mutex<LengthCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

#[cfg(test)]
pub fn probed_paths() -> Vec<String> {
    cache().lock().unwrap().keys().cloned().collect()
}

#[derive(Deserialize)]
pub struct LengthsReq {
    paths: Vec<String>,
}

/// Probes running at once, over all requests (each one is an mpv or ffprobe process).
static PROBES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// `POST /api/print/media-lengths {paths}` → `{path: seconds or null}`. Only the media items of
/// the current service are probed (what the Print Service sheet lists); any other path is
/// answered with null without being looked at, so a client can't make the server open files.
pub async fn media_lengths(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LengthsReq>,
) -> Json<HashMap<String, Option<f64>>> {
    let snap = state.snapshot();
    let in_service: std::collections::HashSet<&str> = snap
        .service
        .iter()
        .filter(|i| i.kind == ServiceItemKind::Media)
        .filter_map(|i| i.media_path.as_deref())
        .collect();
    let mpv = state.mpv.status().path.map(PathBuf::from);
    let mut out = HashMap::new();
    for path in req.paths.into_iter().take(200) {
        if out.contains_key(&path) {
            continue;
        }
        let len = if in_service.contains(path.as_str()) { media_length(mpv.as_deref(), &path).await } else { None };
        out.insert(path, len);
    }
    Json(out)
}

/// The play length of a media file in seconds, from the cache or by asking mpv (the one
/// OpenWorship plays with), falling back to ffprobe when it is installed.
pub async fn media_length(mpv: Option<&Path>, path: &str) -> Option<f64> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let (size, modified) = (meta.len(), meta.modified().ok());
    if let Some((s, m, len)) = cache().lock().unwrap().get(path) {
        if *s == size && *m == modified {
            return *len;
        }
    }
    let _slot = PROBES.acquire().await.ok()?;
    let mut len = None;
    if let Some(mpv) = mpv {
        len = probe_with_mpv(mpv, path).await;
    }
    if len.is_none() {
        len = probe_with_ffprobe(path).await;
    }
    cache().lock().unwrap().insert(path.to_string(), (size, modified, len));
    len
}

/// On Windows mpv.exe is a GUI program; mpv.com next to it is the console front end whose
/// output can be read.
fn console_mpv(mpv: &Path) -> PathBuf {
    if cfg!(windows) {
        let com = mpv.with_extension("com");
        if com.is_file() {
            return com;
        }
    }
    mpv.to_path_buf()
}

async fn probe_with_mpv(mpv: &Path, path: &str) -> Option<f64> {
    let mut cmd = tokio::process::Command::new(console_mpv(mpv));
    cmd.args([
        "--no-config",
        "--vo=null",
        "--ao=null",
        "--ytdl=no",
        "--end=0.01",
        "--msg-level=all=no,term-msg=info",
        "--term-playing-msg=OWLEN=${=duration}",
        "--",
        path,
    ]);
    let out = run(cmd).await?;
    parse_mpv_length(&out)
}

async fn probe_with_ffprobe(path: &str) -> Option<f64> {
    let mut cmd = tokio::process::Command::new(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    cmd.args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", "--", path]);
    let out = run(cmd).await?;
    parse_seconds(out.lines().next().unwrap_or(""))
}

async fn run(mut cmd: tokio::process::Command) -> Option<String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up
    let out = tokio::time::timeout(PROBE_TIMEOUT, cmd.output()).await.ok()?.ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// mpv prints `OWLEN=<seconds>` (empty when the file has no known length).
fn parse_mpv_length(out: &str) -> Option<f64> {
    out.lines().find_map(|l| l.trim().strip_prefix("OWLEN=")).and_then(parse_seconds)
}

fn parse_seconds(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)
}

// ---------------------------------------------------------------------------------------------
// Speaker notes

/// `GET /api/print/speaker-notes` → `{item id: [the notes of each page]}`, for the presentations in
/// the service that have any. For this computer and the devices that logged in: without a network
/// password anyone in the building could read them, as in `NotesFor`.
pub async fn speaker_notes(
    State(state): State<Arc<AppState>>,
    access: Option<axum::Extension<crate::auth::Access>>,
) -> Result<Json<HashMap<String, Vec<String>>>, StatusCode> {
    use crate::auth::Access;
    if !matches!(access.map_or(Access::Local, |a| a.0), Access::Local | Access::Device(_)) {
        return Err(StatusCode::FORBIDDEN);
    }
    let service = state.snapshot().service.clone();
    let notes = tokio::task::spawn_blocking(move || {
        service
            .iter()
            .map(|i| (i.id.clone(), crate::speaker_notes::of_item(i)))
            .filter(|(_, notes)| notes.iter().any(|n| !n.is_empty()))
            .collect()
    });
    Ok(Json(notes.await.unwrap_or_default()))
}

// ---------------------------------------------------------------------------------------------
// Song usage

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct UsageReq {
    /// The only service item that was printed; without it, all were.
    item: Option<String>,
}

/// `POST /api/print/usage {item?}`: the operator printed or copied the sheet with the song words on it.
/// OpenLP's song usage plugin logs each song of the service as "printed" when that happens.
pub async fn record_usage(State(state): State<Arc<AppState>>, body: axum::body::Bytes) -> Result<Json<usize>, (StatusCode, String)> {
    let only = serde_json::from_slice::<UsageReq>(&body).unwrap_or_default().item;
    let snap = state.snapshot();
    if !snap.settings.song_usage_tracking {
        return Ok(Json(0));
    }
    let songs: Vec<_> = snap
        .service
        .iter()
        .filter(|i| i.kind == ServiceItemKind::Song && only.as_ref().is_none_or(|id| *id == i.id))
        .collect();
    state
        .db
        .usage
        .record_printed_songs(&songs)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mpv_output() {
        assert_eq!(parse_mpv_length("OWLEN=95.000000\n"), Some(95.0));
        assert_eq!(parse_mpv_length("something\r\nOWLEN=30.5\r\n"), Some(30.5));
        assert_eq!(parse_mpv_length("OWLEN=\n"), None, "stream without a length");
        assert_eq!(parse_mpv_length(""), None);
        assert_eq!(parse_seconds("nan"), None);
        assert_eq!(parse_seconds("0"), None);
    }

    #[test]
    fn old_settings_get_print_defaults() {
        let s: crate::model::AppSettings = serde_json::from_str(r#"{"language":"bg"}"#).unwrap();
        assert_eq!(s.print, PrintSettings::default());
        let p: PrintSettings = serde_json::from_str(r#"{"chords":true}"#).unwrap();
        assert!(p.chords && p.slide_text && p.zoom == "width");
    }

    #[tokio::test]
    async fn missing_file_has_no_length() {
        assert_eq!(media_length(None, "/no/such/file.mp4").await, None);
    }
}
