//! Videos from YouTube, for the media library: yt-dlp downloads one as an ordinary MP4 (or WebM)
//! file, or only its sound as an .m4a, into OpenWorship's own folder, and from then on it is a file
//! of the library like any other.
//!
//! The console on this computer and logged-in devices may ask for a video; without a password on
//! the network only this computer, so that nobody on the Wi-Fi fills its disk. Programs (yt-dlp and
//! its JavaScript runtime, program.rs) are fetched only from this computer. One thing at a time.
//!
//! Of what was pasted only the video's id is used (link.rs). No cookies and no accounts, so a video
//! that needs them isn't downloaded, unless the operator adds cookies to yt-dlp's options in
//! Settings, or chooses a browser there to take them from (options.rs).

mod formats;
mod link;
mod mp4;
mod options;
mod process;
mod program;
#[cfg(test)]
mod tests;
mod webm;

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{OwnedMutexGuard, watch};

use crate::auth::Access;
use crate::state::AppState;
use crate::sync::Mutex;
use formats::Want;
use options::{Change, Chosen, Lines};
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
/// What was stopped has let go of its files by then (it may be writing out the last of a big one).
const LET_GO: Duration = Duration::from_secs(30);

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
    /// So that a console stops or puts away the one it shows, and not the next one.
    id: u64,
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
    /// The finished file.
    path: Option<String>,
    /// It was here before, and nothing was downloaded.
    kept: bool,
    /// Why it failed, as a code the console has a sentence for, and yt-dlp's own words.
    error: Option<&'static str>,
    detail: Option<String>,
    /// The operator's own options were used: they may be why it failed, and `detail` may have
    /// something private from them in it.
    options: bool,
}

impl Job {
    fn new(programs: bool) -> Self {
        let phase = if programs { Phase::Downloading } else { Phase::Looking };
        // Not a count from 1: a console that stays open knows the ones from before a restart.
        let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        Self { id, programs, phase, title: String::new(), lines: 0, small: false, bytes: 0, total: 0, path: None, kept: false, error: None, detail: None, options: false }
    }
}

pub struct YouTube {
    programs: Programs,
    source: Source,
    chosen: Mutex<Chosen>,
    videos: PathBuf,
    job: Mutex<Option<Job>>,
    /// Held while something is going on, and until something that was stopped has let go of its
    /// files: `job` is empty by then.
    turn: Arc<tokio::sync::Mutex<()>>,
    /// Set with `job` locked, so a thing is either stopped or done.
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
            Trouble::Failed(said) => Failed(explain(&without_debug(&said)), last_error(&said)),
        }
    }
}

/// Without what the option --verbose adds to its errors: that is full of words with other meanings.
fn without_debug(said: &str) -> String {
    said.lines().filter(|l| !l.starts_with("[debug]") && !l.starts_with("  ")).collect::<Vec<_>>().join("\n")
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
        ("cookies", &["cookies database", "cookie database", "decrypt with dpapi", "failed to load cookies"]),
        ("slow", &["timed out", "timeout"]),
        ("bot", &["not a bot"]),
        ("age", &["confirm your age", "age-restricted", "inappropriate for some users"]),
        ("members", &["members-only", "join this channel", "requires payment", "available to this channel's members"]),
        ("private", &["private video", "video is private"]),
        ("region", &["in your country", "from your location", "geo restriction", "geo-restricted"]),
        ("live", &["premieres in", "live event will begin", "live stream recording is not available", "this live event"]),
        ("no_file", &["drm protected"]),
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

    /// Windows keeps the files of a program that was just stopped for a moment, and a virus scanner
    /// new ones.
    async fn clear(self) {
        let _ = tokio::task::spawn_blocking(move || gone(&self.0, |p| std::fs::remove_dir_all(p))).await;
    }
}

fn gone(path: &Path, remove: impl Fn(&Path) -> std::io::Result<()>) {
    for _ in 0..50 {
        match remove(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            _ => return,
        }
    }
    tracing::warn!("{} could not be deleted", path.display());
}

/// The endings of what is downloaded.
fn endings(want: Want) -> &'static [&'static str] {
    if want == Want::Sound { &["m4a"] } else { &["mp4", "webm"] }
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

impl YouTube {
    pub fn here() -> Self {
        #[cfg(all(test, unix))]
        if let Some(prepared) = tests::next() {
            return prepared;
        }
        Self::with(Programs::here(crate::pictures::service_dir("youtube")), Source::here(), crate::pictures::service_dir("videos"))
    }

    fn with(programs: Programs, source: Source, videos: PathBuf) -> Self {
        let chosen = Mutex::new(Chosen::load(&programs.settings()));
        Self { programs, source, chosen, videos, job: Mutex::default(), turn: Arc::default(), cancel: watch::channel(false).0 }
    }

    fn job(&self, change: impl FnOnce(&mut Job)) {
        if let Some(j) = self.job.lock().unwrap().as_mut() {
            change(j);
        }
    }

    /// Our turn, with `job` to show for it; None while something else is going on.
    async fn begin(&self, job: Job) -> Option<OwnedMutexGuard<()>> {
        let asked = Instant::now();
        let turn = loop {
            if let Ok(turn) = Arc::clone(&self.turn).try_lock_owned() {
                break turn;
            }
            // Nothing to show: it was stopped, and only its files are still being let go of.
            if self.job.lock().unwrap().is_some() || asked.elapsed() > LET_GO {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let mut now = self.job.lock().unwrap();
        self.cancel.send_replace(false);
        *now = Some(job);
        Some(turn)
    }

    /// The last word; false when the operator stopped it before, which needs no message.
    fn end(&self, result: Result<Option<&Path>, Failed>) -> bool {
        let mut job = self.job.lock().unwrap();
        if self.stopped() {
            return false;
        }
        if let Some(j) = job.as_mut() {
            match result {
                Ok(path) => (j.phase, j.path) = (Phase::Done, path.map(|p| p.to_string_lossy().into_owned())),
                Err(Failed(code, detail)) => {
                    let words = if j.options { "(with extra options)" } else { detail.as_deref().unwrap_or("") };
                    tracing::warn!("YouTube: {code} {words}");
                    (j.phase, j.error, j.detail) = (Phase::Failed, Some(code), detail);
                }
            }
        }
        true
    }

    fn stopped(&self) -> bool {
        *self.cancel.borrow()
    }

    /// What was downloaded of `id` before: videos, or only their sound.
    fn files(&self, id: &str, want: Want) -> Vec<PathBuf> {
        let here = std::fs::read_dir(self.videos.join(id)).into_iter().flatten().flatten().map(|e| e.path());
        here.filter(|p| p.extension().is_some_and(|e| endings(want).iter().any(|n| e == *n))).collect()
    }

    /// What every call of yt-dlp has. The operator's options (`mine`) come after what they may
    /// change and before what they may not: nothing from yt-dlp's settings files or plugins on this
    /// computer, no commands to run, and only the runtimes found here.
    fn options(&self, mine: &[String]) -> Vec<String> {
        let mut args = ["--socket-timeout", "30", "--retries", "5"].map(String::from).to_vec();
        args.extend_from_slice(mine);
        args.extend(
            [
                "--ignore-config", "--no-plugin-dirs", "--no-remote-components", "--no-exec", "--no-playlist", "--no-update", "--color", "never",
                "--encoding", "utf-8", "--cache-dir", "../.cache", "--no-js-runtimes",
            ]
            .map(String::from),
        );
        for r in self.programs.runtimes() {
            args.extend(["--js-runtimes".into(), r]);
        }
        args
    }

    /// Download the video into the videos folder and say where it is.
    async fn download(&self, program: &Path, id: &str, want: Want) -> Result<PathBuf, Failed> {
        let version = self.unless_stopped(async { self.programs.version(program).await.ok_or("cannot_run".into()) }).await?;
        if program::too_old(&version) {
            return Err(Failed("too_old", Some(version)));
        }
        // The file may be from another version, which took other options.
        let mine = self.chosen.lock().unwrap().args();
        self.job(|j| j.options = mine.as_ref().map_or(true, |m| !m.is_empty()));
        let mine = mine.map_err(|r| Failed("option", Some(r.option)))?;
        let work = Workshop::new(&self.videos, id)?;
        let done = self.download_in(&work.0, program, &mine, want, id).await;
        work.clear().await;
        done
    }

    async fn download_in(&self, dir: &Path, program: &Path, mine: &[String], want: Want, id: &str) -> Result<PathBuf, Failed> {
        let mut info = Vec::new();
        self.run(program, mine, vec!["-J".into(), "--".into(), link::watch_url(id)], dir, |line| {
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
        let choice = formats::choose(&about, want)?;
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
        let mut args = ["--newline", "--progress", "--fixup", "never", "--max-filesize", "4G", "--load-info-json", "info.json"].map(String::from).to_vec();
        args.extend(["-f".into(), choice.ids.join(","), "-o".into(), "%(format_id)s.%(ext)s".into(), "--progress-template".into()]);
        args.push("download:OW %(info.format_id)s %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s".into());
        let mut each: HashMap<String, (u64, Option<u64>)> = HashMap::new();
        self.run(program, mine, args, dir, |line| {
            // It then ends as if all were well, without the file.
            if line.trim_ascii_start().starts_with(b"[download] File is larger than max-filesize") {
                return Err("too_big");
            }
            let Some((id, got, total)) = progress_line(line) else { return Ok(()) };
            each.insert(id, (got, total));
            let bytes = each.values().map(|v| v.0).sum();
            self.job(|j| {
                j.bytes = bytes;
                if choice.bytes.is_none() {
                    // Only when it is known of both: the size of one would be a wrong promise.
                    let all = each.values().map(|v| v.1).sum::<Option<u64>>().filter(|_| each.len() == choice.ids.len());
                    j.total = all.unwrap_or(0);
                }
            });
            if bytes > MAX_VIDEO { Err("too_big") } else { Ok(()) }
        })
        .await?;

        let ending = choice.endings[0];
        let ready = match &choice.ids[..] {
            [picture, sound] => {
                self.job(|j| j.phase = Phase::Joining);
                let (picture, sound) = (format!("{picture}.{ending}"), format!("{sound}.{}", choice.endings[1]));
                if !dir.join(&picture).is_file() || !dir.join(&sound).is_file() {
                    return Err("outdated".into());
                }
                let out = format!("video.{ending}");
                self.put_together(dir, &picture, &sound, &out).await?;
                dir.join(out)
            }
            // YouTube's sound is in pieces ("fragmented"), which mpv plays and seeks as it is.
            ids => dir.join(format!("{}.{ending}", ids[0])),
        };
        if !ready.is_file() {
            return Err("outdated".into());
        }
        if self.stopped() {
            return Err("cancelled".into());
        }
        // Into its place only now that it is whole.
        let home = self.videos.join(id);
        std::fs::create_dir_all(&home)?;
        let place = home.join(format!("{title}.{ending}"));
        crate::atomic::rename_retrying(&ready, &place)?;
        crate::atomic::sync_dir(&home);
        Ok(place)
    }

    /// Picture and sound into one file: our own way (mp4.rs, webm.rs) or, for files it refuses, an ffmpeg that
    /// is installed on this computer. All that is needed to put another program in its place is here.
    async fn put_together(&self, dir: &Path, picture: &str, sound: &str, out: &str) -> Result<(), Failed> {
        let [p, s, o] = [picture, sound, out].map(|f| dir.join(f));
        let webm = out.ends_with(".webm");
        let stop = self.cancel.subscribe();
        // Waited for also when it is to stop, which it does soon: it has these files open.
        let joined = tokio::task::spawn_blocking(move || {
            #[cfg(all(test, unix))]
            tests::hold(&o, "hold-join");
            let join = if webm { webm::join } else { mp4::join };
            join(&p, &s, &o, &mut || !*stop.borrow())
        });
        let refused = match joined.await.map_err(|e| Failed("failed", Some(e.to_string())))? {
            Err(e) if matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::UnexpectedEof) => e.to_string(),
            other => return Ok(other?),
        };
        tracing::warn!("Picture and sound of a YouTube video: {refused}");
        let _ = std::fs::remove_file(dir.join(out));
        let ffmpeg = self.programs.ffmpeg().ok_or_else(|| Failed("not_joined", Some(refused)))?;
        let args = ["-nostdin", "-v", "error", "-xerror", "-i", picture, "-i", sound, "-map", "0:v:0", "-map", "1:a:0", "-c", "copy"];
        let end: &[&str] = if webm { &["-f", "webm"] } else { &["-movflags", "+faststart", "-f", "mp4"] };
        let args: Vec<String> = args.iter().chain(end).chain([&out]).map(|a| a.to_string()).collect();
        let long = Duration::from_secs(1800);
        self.unless_stopped(async {
            process::run(&ffmpeg, &args, dir, long, |_| Ok(())).await.map_err(|t| match t {
                Trouble::Failed(said) => {
                    let code = if explain(&said) == "disk_full" { "disk_full" } else { "not_joined" };
                    Failed(code, said.lines().last().map(|l| l.chars().take(300).collect()))
                }
                other => other.into(),
            })
        })
        .await
    }

    async fn run(
        &self,
        program: &Path,
        mine: &[String],
        more: Vec<String>,
        dir: &Path,
        line: impl FnMut(&[u8]) -> Result<(), &'static str>,
    ) -> Result<(), Failed> {
        let args = [self.options(mine), more].concat();
        self.unless_stopped(async {
            process::run(program, &args, dir, SILENCE, line).await.map_err(|t| match &t {
                Trouble::Failed(said) => options::rejected(mine, said).map_or_else(|| t.into(), |why| Failed("option", Some(why))),
                _ => t.into(),
            })
        })
        .await
    }

    /// `work`, dropped when the operator stops it. Not for anything with a thread of its own: that
    /// goes on after this.
    async fn unless_stopped<T>(&self, work: impl Future<Output = Result<T, Failed>>) -> Result<T, Failed> {
        let mut cancel = self.cancel.subscribe();
        tokio::select! {
            done = work => done,
            _ = cancel.wait_for(|c| *c) => Err("cancelled".into()),
        }
    }
}

/// Download `id`, or take the one that is here, and put it into the media library. Stopped at any
/// moment, it leaves nothing: neither the file nor a line in the library.
///
/// One that is in the library is taken as it is, whatever its quality: services have that file, and
/// it may be playing. Taken out of the library and asked for again, it is downloaded anew.
async fn fetch_video(state: &AppState, program: &Path, id: &str, want: Want) {
    let yt = &state.youtube;
    let before = yt.files(id, want);
    let db = Arc::clone(&state.db);
    let listed = tokio::task::spawn_blocking(move || db.media.list()).await.ok().and_then(Result::ok).unwrap_or_default();
    let kept = before.iter().find(|p| listed.iter().any(|m| Path::new(&m.path) == *p)).cloned();
    let path = match kept {
        Some(p) => {
            yt.job(|j| (j.kept, j.title) = (true, p.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
            Ok(p)
        }
        None => yt.download(program, id, want).await,
    };
    let path = match path {
        Ok(p) => p,
        Err(e) => {
            yt.end(Err(e));
            return;
        }
    };
    let (db, file) = (Arc::clone(&state.db), path.clone());
    let added = tokio::task::spawn_blocking(move || {
        #[cfg(all(test, unix))]
        tests::hold(&file, "hold-add");
        db.media.add_files(&[file.to_string_lossy().into_owned()], None)
    });
    let added = added.await.unwrap_or_else(|e| Err(e.into())).map_err(|e| Failed("not_added", Some(format!("{e:#}"))));
    let ids = added.as_ref().map(Vec::clone).unwrap_or_default();
    if yt.end(added.map(|_| Some(path.as_path()))) {
        return;
    }
    let db = Arc::clone(&state.db);
    let undone = tokio::task::spawn_blocking(move || {
        if !ids.is_empty() && let Err(e) = db.media.delete_items(&ids) {
            tracing::warn!("A stopped YouTube video is still in the library: {e:#}");
        }
        if !before.contains(&path) {
            gone(&path, |p| std::fs::remove_file(p));
            let _ = path.parent().map(std::fs::remove_dir);
        }
    });
    let _ = undone.await;
}

// --- Routes ---

type ApiError = (StatusCode, String);
type Peer = ConnectInfo<SocketAddr>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/youtube", get(status).post(start))
        .route("/api/youtube/cancel", post(cancel))
        .route("/api/youtube/program", get(program_status).post(program_get))
        .route("/api/youtube/settings", post(choose))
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
    let (lines, format) = {
        let chosen = yt.chosen.lock().unwrap();
        (chosen.lines, chosen.format)
    };
    let mut job = yt.job.lock().unwrap().clone();
    if let Some(j) = job.as_mut().filter(|j| j.options && !matches!(access, Access::Local)) {
        j.detail = None;
    }
    Json(json!({ "ready": yt.programs.ytdlp().is_some(), "allowed": may_download(&access), "lines": lines, "format": format, "job": job }))
}

#[derive(Deserialize)]
struct StartReq {
    link: String,
    /// For this one; otherwise as in Settings.
    lines: Option<Lines>,
    #[serde(default)]
    sound: bool,
}

async fn start(State(state): State<Arc<AppState>>, Extension(access): Extension<Access>, Json(req): Json<StartReq>) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !may_download(&access) {
        return Err(refuse(StatusCode::FORBIDDEN, "not_allowed"));
    }
    let id = link::video_id(&req.link).map_err(|code| refuse(StatusCode::BAD_REQUEST, code))?;
    let yt = &state.youtube;
    let program = yt.programs.ytdlp().ok_or_else(|| refuse(StatusCode::CONFLICT, "no_program"))?;
    let want = if req.sound {
        Want::Sound
    } else {
        let chosen = yt.chosen.lock().unwrap();
        Want::Picture(req.lines.map_or(chosen.lines, |l| l.0), chosen.format)
    };
    let job = Job::new(false);
    let started = json!({ "id": job.id });
    let turn = yt.begin(job).await.ok_or_else(|| refuse(StatusCode::CONFLICT, "busy"))?;
    let st = Arc::clone(&state);
    tokio::spawn(async move {
        let _turn = turn;
        fetch_video(&st, &program, &id, want).await;
    });
    Ok((StatusCode::ACCEPTED, Json(started)))
}

#[derive(Deserialize)]
struct CancelReq {
    /// The one the console shows; without it, whatever is going on.
    id: Option<u64>,
}

/// Stop what is going on, or put away what is said about the last thing. For the consoles it is
/// over at once; `turn` is free when it really is.
async fn cancel(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): Peer,
    Extension(access): Extension<Access>,
    req: Option<Json<CancelReq>>,
) -> Result<StatusCode, ApiError> {
    if !may_download(&access) {
        return Err(refuse(StatusCode::FORBIDDEN, "not_allowed"));
    }
    let yt = &state.youtube;
    let which = req.and_then(|r| r.id);
    let mut job = yt.job.lock().unwrap();
    if let Some(j) = job.as_ref().filter(|j| which.is_none_or(|id| id == j.id)) {
        if j.programs {
            crate::api::local_only(&peer)?;
        }
        if !matches!(j.phase, Phase::Done | Phase::Failed) {
            yt.cancel.send_replace(true);
        }
        *job = None;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Which yt-dlp there is, and what was chosen for it. It is started to ask its version, so only the console here asks.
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
    Ok(Json(json!({ "found": found, "megabytes": program::megabytes(), "settings": *state.youtube.chosen.lock().unwrap() })))
}

/// The format, the quality and how yt-dlp connects, from the next download on.
async fn choose(State(state): State<Arc<AppState>>, ConnectInfo(peer): Peer, Json(change): Json<Change>) -> Result<Response, ApiError> {
    crate::api::local_only(&peer)?;
    let yt = &state.youtube;
    let mut chosen = yt.chosen.lock().unwrap();
    let new = match chosen.with(change) {
        Ok(new) => new,
        Err(refused) => return Ok((StatusCode::BAD_REQUEST, Json(refused)).into_response()),
    };
    new.save(&yt.programs.settings()).map_err(|e| {
        tracing::warn!("The settings for YouTube were not saved: {e}");
        refuse(StatusCode::INTERNAL_SERVER_ERROR, "not_saved")
    })?;
    *chosen = new;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Get yt-dlp and what it needs, or newer ones.
async fn program_get(State(state): State<Arc<AppState>>, ConnectInfo(peer): Peer) -> Result<(StatusCode, Json<Value>), ApiError> {
    crate::api::local_only(&peer)?;
    let job = Job::new(true);
    let started = json!({ "id": job.id });
    let turn = state.youtube.begin(job).await.ok_or_else(|| refuse(StatusCode::CONFLICT, "busy"))?;
    let st = Arc::clone(&state);
    tokio::spawn(async move {
        let _turn = turn;
        let yt = &st.youtube;
        let mut show = |bytes, total| yt.job(|j| (j.bytes, j.total) = (bytes, total));
        let done = yt.unless_stopped(async { Ok(yt.programs.get(&yt.source, &mut show).await?) }).await;
        yt.end(done.map(|()| None));
    });
    Ok((StatusCode::ACCEPTED, Json(started)))
}
