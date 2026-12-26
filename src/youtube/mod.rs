//! Videos from YouTube, for the media library: yt-dlp downloads one as an ordinary H.264 + AAC MP4
//! file into OpenWorship's own folder, and from then on it is a video like any other.
//!
//! The console on this computer and logged-in devices may ask for a video; without a password on
//! the network only this computer, so that nobody on the Wi-Fi fills its disk. Programs (yt-dlp and
//! its JavaScript runtime, program.rs) are fetched only from this computer. One thing at a time.
//!
//! Of what was pasted only the video's id is used (link.rs). No cookies and no accounts: a video
//! that needs them isn't downloaded.

mod formats;
mod link;
mod mp4;
mod process;
mod program;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{OwnedMutexGuard, watch};

use crate::auth::Access;
use crate::state::AppState;
use crate::sync::Mutex;
use process::Trouble;
use program::{Programs, Source};

/// A service file can't carry more (src/zip_limits.rs).
const MAX_VIDEO: u64 = 4096 * crate::zip_limits::MB;
/// Left free on the disk.
const SPARE: u64 = 200 * crate::zip_limits::MB;
/// yt-dlp's list of what YouTube has.
const MAX_INFO: usize = 32 * 1024 * 1024;
/// Without a word from yt-dlp. Working out YouTube's addresses takes an old laptop a while.
const SILENCE: Duration = Duration::from_secs(300);
/// Folders of downloads that aren't finished.
const PART: &str = ".part-";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    /// Asking YouTube what there is.
    Looking,
    Downloading,
    Joining,
    Done,
    Failed,
}

/// What is going on, or how the last thing ended.
#[derive(Debug, Clone, Serialize)]
struct Job {
    /// The programs, not a video.
    programs: bool,
    phase: Phase,
    title: String,
    /// The picture's lines (1080), and that YouTube has more only in formats that aren't taken.
    lines: u64,
    small: bool,
    bytes: u64,
    /// 0: not known.
    total: u64,
    /// The finished video.
    path: Option<String>,
    /// Why it failed, as a code the console has a sentence for, and yt-dlp's own words.
    error: Option<&'static str>,
    detail: Option<String>,
}

impl Job {
    fn new(programs: bool) -> Self {
        let phase = if programs { Phase::Downloading } else { Phase::Looking };
        Self { programs, phase, title: String::new(), lines: 0, small: false, bytes: 0, total: 0, path: None, error: None, detail: None }
    }
}

pub struct YouTube {
    programs: Programs,
    source: Source,
    videos: PathBuf,
    job: Mutex<Option<Job>>,
    /// Held while something is going on.
    turn: Arc<tokio::sync::Mutex<()>>,
    cancel: watch::Sender<bool>,
}

/// Why it failed.
#[derive(Debug, PartialEq)]
struct Failed(&'static str, Option<String>);

impl From<&'static str> for Failed {
    fn from(code: &'static str) -> Self {
        Failed(code, None)
    }
}

impl From<std::io::Error> for Failed {
    fn from(e: std::io::Error) -> Self {
        let code = match e.kind() {
            ErrorKind::StorageFull => "disk_full",
            ErrorKind::Interrupted => "cancelled",
            _ => "not_saved",
        };
        Failed(code, Some(e.to_string()))
    }
}

impl From<Trouble> for Failed {
    fn from(t: Trouble) -> Self {
        match t {
            Trouble::NotStarted => "cannot_run".into(),
            Trouble::Silent => "slow".into(),
            Trouble::Stopped(code) => code.into(),
            Trouble::Failed(said) => Failed(explain(&said), last_error(&said)),
        }
    }
}

/// yt-dlp's last "ERROR: [youtube] id: words", without what comes before the words.
fn last_error(said: &str) -> Option<String> {
    let line = said.lines().rev().find_map(|l| l.trim().strip_prefix("ERROR: "))?;
    let words = match line.strip_prefix('[').and_then(|l| l.split_once("] ")) {
        Some((_, rest)) => rest.split_once(": ").map_or(rest, |(_, words)| words),
        None => line,
    };
    Some(words.chars().filter(|c| !c.is_control()).take(300).collect())
}

/// What yt-dlp's words mean for the operator. YouTube's own sentences come through it as they are,
/// so this knows the usual ones; anything else is shown as yt-dlp said it.
fn explain(said: &str) -> &'static str {
    const KNOWN: &[(&str, &[&str])] = &[
        ("disk_full", &["no space left on device", "errno 28", "not enough space on the disk", "winerror 112"]),
        (
            "offline",
            &[
                "getaddrinfo failed", "failed to resolve", "name or service not known", "nodename nor servname", "name resolution",
                "network is unreachable", "no route to host", "connection refused", "network is down", "unable to connect",
            ],
        ),
        ("slow", &["timed out", "timeout"]),
        ("bot", &["not a bot"]),
        ("age", &["confirm your age", "age-restricted", "inappropriate for some users"]),
        ("members", &["members-only", "join this channel", "requires payment", "available to this channel's members"]),
        ("private", &["private video", "video is private"]),
        ("region", &["in your country", "from your location", "geo restriction", "geo-restricted"]),
        ("live", &["premieres in", "live event will begin", "live stream recording is not available", "this live event"]),
        ("no_h264", &["drm protected"]),
        (
            "outdated",
            &[
                "http error 403", "unable to extract", "signature extraction", "challenge solving failed", "please report this issue",
                "requested format is not available", "no video formats found", "page needs to be reloaded", "not available on this app",
            ],
        ),
        ("removed", &["video unavailable", "has been removed", "no longer available", "account associated", "video is not available", "does not exist"]),
    ];
    let said = said.to_lowercase();
    KNOWN.iter().find(|(_, words)| words.iter().any(|w| said.contains(w))).map_or("failed", |(code, _)| code)
}

/// How much the disk `dir` is on can still take.
fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let dir = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        #[allow(clippy::unnecessary_cast)] // the fields' types differ between systems
        (unsafe { libc::statvfs(dir.as_ptr(), &mut s) } == 0).then(|| (s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let dir: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(dir.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        (ok != 0).then_some(free)
    }
}

/// A download's own folder, gone with what is in it when the download ends.
struct Workshop(PathBuf);

impl Workshop {
    /// Also clears away what an earlier download left behind when the computer was switched off.
    fn new(videos: &Path, id: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(videos)?;
        for old in std::fs::read_dir(videos)?.flatten() {
            if old.file_name().to_string_lossy().starts_with(PART) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
        let dir = videos.join(format!("{PART}{id}"));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One line of the progress template: (the file's name, bytes so far, all of them).
fn progress_line(line: &[u8]) -> Option<(String, u64, Option<u64>)> {
    let line = std::str::from_utf8(line).ok()?.strip_prefix("OW ")?;
    let mut words = line.split(' ');
    let id = words.next()?.to_string();
    let mut number = || words.next().and_then(|w| w.parse::<f64>().ok()).filter(|n| *n >= 0.0).map(|n| n as u64);
    let (got, total, guess) = (number()?, number(), number());
    Some((id, got, total.or(guess)))
}

/// Picture and sound into one file: our own way (mp4.rs) or, for files it refuses, an ffmpeg that
/// is installed on this computer. All that is needed to put another program in its place is here.
async fn put_together(programs: &Programs, dir: &Path, picture: &str, sound: &str, out: &str, cancel: watch::Receiver<bool>) -> Result<(), Failed> {
    let [p, s, o] = [picture, sound, out].map(|f| dir.join(f));
    let stop = cancel.clone();
    let joined = tokio::task::spawn_blocking(move || mp4::join(&p, &s, &o, &mut || !*stop.borrow())).await;
    let refused = match joined.map_err(|e| Failed("failed", Some(e.to_string())))? {
        Err(e) if matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::UnexpectedEof) => e.to_string(),
        other => return Ok(other?),
    };
    tracing::warn!("Picture and sound of a YouTube video: {refused}");
    let _ = std::fs::remove_file(dir.join(out));
    let ffmpeg = programs.ffmpeg().ok_or_else(|| Failed("not_joined", Some(refused)))?;
    let args = ["-nostdin", "-v", "error", "-xerror", "-i", picture, "-i", sound, "-map", "0:v:0", "-map", "1:a:0", "-c", "copy"];
    let args: Vec<String> = args.into_iter().chain(["-movflags", "+faststart", "-f", "mp4", out]).map(String::from).collect();
    process::run(&ffmpeg, &args, dir, Duration::from_secs(1800), |_| Ok(())).await.map_err(|t| match t {
        Trouble::Failed(said) => {
            let code = if explain(&said) == "disk_full" { "disk_full" } else { "not_joined" };
            Failed(code, said.lines().last().map(|l| l.chars().take(300).collect()))
        }
        other => other.into(),
    })
}

impl YouTube {
    pub fn here() -> Self {
        #[cfg(all(test, unix))]
        if let Some(prepared) = tests::next() {
            return prepared;
        }
        Self::with(Programs::here(crate::pictures::service_dir("youtube")), Source::here(), crate::pictures::service_dir("videos"))
    }

    fn with(programs: Programs, source: Source, videos: PathBuf) -> Self {
        Self { programs, source, videos, job: Mutex::default(), turn: Arc::default(), cancel: watch::channel(false).0 }
    }

    fn job(&self, change: impl FnOnce(&mut Job)) {
        if let Some(j) = self.job.lock().unwrap().as_mut() {
            change(j);
        }
    }

    /// Our turn, with `job` to show for it; None while something else is going on.
    fn begin(&self, job: Job) -> Option<OwnedMutexGuard<()>> {
        let turn = Arc::clone(&self.turn).try_lock_owned().ok()?;
        self.cancel.send_replace(false);
        *self.job.lock().unwrap() = Some(job);
        Some(turn)
    }

    fn end(&self, result: Result<Option<PathBuf>, Failed>) {
        let mut job = self.job.lock().unwrap();
        match result {
            // What the operator stopped needs no message.
            Err(Failed("cancelled", _)) => *job = None,
            Err(Failed(code, detail)) => {
                tracing::warn!("YouTube: {code} {}", detail.as_deref().unwrap_or(""));
                if let Some(j) = job.as_mut() {
                    (j.phase, j.error, j.detail) = (Phase::Failed, Some(code), detail);
                }
            }
            Ok(path) => {
                if let Some(j) = job.as_mut() {
                    (j.phase, j.path) = (Phase::Done, path.map(|p| p.to_string_lossy().into_owned()));
                }
            }
        }
    }

    /// A video that was downloaded before.
    fn kept(&self, id: &str) -> Option<PathBuf> {
        std::fs::read_dir(self.videos.join(id)).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "mp4"))
    }

    /// What every call of yt-dlp has: nothing from its settings files or plugins on this computer,
    /// no commands to run, and only the runtimes found here.
    fn options(&self) -> Vec<String> {
        let mut args: Vec<String> = [
            "--ignore-config", "--no-plugin-dirs", "--no-remote-components", "--no-exec", "--no-playlist", "--no-update", "--color", "never",
            "--encoding", "utf-8", "--socket-timeout", "30", "--retries", "5", "--cache-dir", "../.cache", "--no-js-runtimes",
        ]
        .map(String::from)
        .to_vec();
        for r in self.programs.runtimes() {
            args.extend(["--js-runtimes".into(), r]);
        }
        args
    }

    /// Download the video into the videos folder and say where it is.
    async fn download(&self, program: &Path, id: &str) -> Result<PathBuf, Failed> {
        let version = self.programs.version(program).await.ok_or("cannot_run")?;
        if program::too_old(&version) {
            return Err(Failed("too_old", Some(version)));
        }
        let work = Workshop::new(&self.videos, id)?;
        let dir = &work.0;

        let mut args = self.options();
        args.extend(["-J".into(), "--".into(), link::watch_url(id)]);
        let mut info = Vec::new();
        process::run(program, &args, dir, SILENCE, |line| {
            if info.len() + line.len() > MAX_INFO {
                return Err("failed");
            }
            info.extend_from_slice(line);
            info.push(b'\n');
            Ok(())
        })
        .await?;
        let about: Value = serde_json::from_slice(&info).map_err(|_| "outdated")?;
        let title = about["title"].as_str().and_then(crate::service_templates::clean_name).unwrap_or_else(|| id.to_string());
        self.job(|j| j.title = title.clone());
        let choice = formats::choose(&about)?;
        if choice.bytes.is_some_and(|b| b > MAX_VIDEO) {
            return Err("too_big".into());
        }
        // The picture and the sound, and then both again in one file.
        let needed = choice.bytes.unwrap_or(0) * if choice.ids.len() > 1 { 2 } else { 1 } + SPARE;
        if free_space(dir).is_some_and(|free| free < needed) {
            return Err("disk_full".into());
        }
        self.job(|j| (j.phase, j.lines, j.small, j.total) = (Phase::Downloading, choice.lines, choice.small, choice.bytes.unwrap_or(0)));

        // What was found out is used again: asking takes an old laptop long enough once.
        std::fs::write(dir.join("info.json"), &info)?;
        drop(info);
        let mut args = self.options();
        args.extend(["--newline", "--progress", "--fixup", "never", "--max-filesize", "4G", "--load-info-json", "info.json"].map(String::from));
        args.extend(["-f".into(), choice.ids.join(","), "-o".into(), "%(format_id)s.%(ext)s".into(), "--progress-template".into()]);
        args.push("download:OW %(info.format_id)s %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s".into());
        let mut each: HashMap<String, (u64, Option<u64>)> = HashMap::new();
        process::run(program, &args, dir, SILENCE, |line| {
            let Some((id, got, total)) = progress_line(line) else { return Ok(()) };
            each.insert(id, (got, total));
            let bytes = each.values().map(|v| v.0).sum();
            self.job(|j| {
                j.bytes = bytes;
                if choice.bytes.is_none() {
                    j.total = if each.len() == choice.ids.len() { each.values().filter_map(|v| v.1).sum() } else { 0 };
                }
            });
            if bytes > MAX_VIDEO { Err("too_big") } else { Ok(()) }
        })
        .await?;

        let ready = match &choice.ids[..] {
            [picture, sound] => {
                self.job(|j| j.phase = Phase::Joining);
                let (picture, sound) = (format!("{picture}.mp4"), format!("{sound}.m4a"));
                if !dir.join(&picture).is_file() || !dir.join(&sound).is_file() {
                    return Err("outdated".into());
                }
                put_together(&self.programs, dir, &picture, &sound, "video.mp4", self.cancel.subscribe()).await?;
                dir.join("video.mp4")
            }
            ids => dir.join(format!("{}.mp4", ids[0])),
        };
        if !ready.is_file() {
            return Err("outdated".into());
        }
        // Into its place only now that it is whole.
        let home = self.videos.join(id);
        std::fs::create_dir_all(&home)?;
        let place = home.join(format!("{title}.mp4"));
        crate::atomic::rename_retrying(&ready, &place)?;
        crate::atomic::sync_dir(&home);
        Ok(place)
    }

    /// `work`, unless the operator stops it first.
    async fn unless_cancelled<T>(&self, work: impl Future<Output = Result<T, Failed>>) -> Result<T, Failed> {
        let mut cancel = self.cancel.subscribe();
        tokio::select! {
            done = work => done,
            _ = cancel.wait_for(|c| *c) => Err("cancelled".into()),
        }
    }
}

// --- Routes ---

type ApiError = (StatusCode, String);
type Peer = ConnectInfo<SocketAddr>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/youtube", get(status).post(start))
        .route("/api/youtube/cancel", post(cancel))
        .route("/api/youtube/program", get(program_status).post(program_get))
}

/// This computer, or a device that has logged in.
fn may_download(access: &Access) -> bool {
    matches!(access, Access::Local | Access::Device(_))
}

fn refuse(status: StatusCode, code: &str) -> ApiError {
    (status, code.into())
}

async fn status(State(state): State<Arc<AppState>>, Extension(access): Extension<Access>) -> Json<Value> {
    let yt = &state.youtube;
    Json(json!({ "ready": yt.programs.ytdlp().is_some(), "allowed": may_download(&access), "job": *yt.job.lock().unwrap() }))
}

#[derive(Deserialize)]
struct StartReq {
    link: String,
}

async fn start(State(state): State<Arc<AppState>>, Extension(access): Extension<Access>, Json(req): Json<StartReq>) -> Result<StatusCode, ApiError> {
    if !may_download(&access) {
        return Err(refuse(StatusCode::FORBIDDEN, "not_allowed"));
    }
    let id = link::video_id(&req.link).map_err(|code| refuse(StatusCode::BAD_REQUEST, code))?;
    let yt = &state.youtube;
    let program = yt.programs.ytdlp().ok_or_else(|| refuse(StatusCode::CONFLICT, "no_program"))?;
    let turn = yt.begin(Job::new(false)).ok_or_else(|| refuse(StatusCode::CONFLICT, "busy"))?;
    let st = Arc::clone(&state);
    tokio::spawn(async move {
        let _turn = turn;
        let yt = &st.youtube;
        let work = async {
            let path = match yt.kept(&id) {
                Some(p) => {
                    yt.job(|j| j.title = p.file_stem().unwrap_or_default().to_string_lossy().into_owned());
                    p
                }
                None => yt.download(&program, &id).await?,
            };
            let (db, file) = (Arc::clone(&st.db), path.to_string_lossy().into_owned());
            let added = tokio::task::spawn_blocking(move || db.media.add_files(&[file], None)).await;
            match added {
                Ok(Ok(_)) => Ok(Some(path)),
                Ok(Err(e)) => Err(Failed("not_added", Some(format!("{e:#}")))),
                Err(e) => Err(Failed("not_added", Some(e.to_string()))),
            }
        };
        let done = yt.unless_cancelled(work).await;
        yt.end(done);
    });
    Ok(StatusCode::ACCEPTED)
}

/// Stop what is going on, or put away what is said about the last thing.
async fn cancel(State(state): State<Arc<AppState>>, ConnectInfo(peer): Peer, Extension(access): Extension<Access>) -> Result<StatusCode, ApiError> {
    if !may_download(&access) {
        return Err(refuse(StatusCode::FORBIDDEN, "not_allowed"));
    }
    let yt = &state.youtube;
    if yt.job.lock().unwrap().as_ref().is_some_and(|j| j.programs) {
        crate::api::local_only(&peer)?;
    }
    yt.cancel.send_replace(true);
    yt.job.lock().unwrap().take_if(|j| matches!(j.phase, Phase::Done | Phase::Failed));
    Ok(StatusCode::NO_CONTENT)
}

/// Which yt-dlp there is. It is started to ask its version, so only the console here asks.
async fn program_status(State(state): State<Arc<AppState>>, ConnectInfo(peer): Peer) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&peer)?;
    let programs = &state.youtube.programs;
    let found = match programs.ytdlp() {
        Some(path) => {
            let version = programs.version(&path).await;
            let old = version.as_deref().is_none_or(program::too_old);
            json!({ "path": path, "version": version, "old": old, "runtime": !programs.runtimes().is_empty() })
        }
        None => Value::Null,
    };
    Ok(Json(json!({ "found": found, "megabytes": program::megabytes() })))
}

/// Get yt-dlp and what it needs, or newer ones.
async fn program_get(State(state): State<Arc<AppState>>, ConnectInfo(peer): Peer) -> Result<StatusCode, ApiError> {
    crate::api::local_only(&peer)?;
    let turn = state.youtube.begin(Job::new(true)).ok_or_else(|| refuse(StatusCode::CONFLICT, "busy"))?;
    let st = Arc::clone(&state);
    tokio::spawn(async move {
        let _turn = turn;
        let yt = &st.youtube;
        let mut show = |bytes, total| yt.job(|j| (j.bytes, j.total) = (bytes, total));
        let done = yt.unless_cancelled(async { Ok(yt.programs.get(&yt.source, &mut show).await?) }).await;
        yt.end(done.map(|()| None));
    });
    Ok(StatusCode::ACCEPTED)
}
