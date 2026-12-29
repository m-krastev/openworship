//! Video and audio through mpv, an independent program OpenWorship starts and controls over
//! its JSON IPC (a Unix socket, or a named pipe on Windows).
//!
//! OpenWorship never downloads mpv: the packages put it next to openworship.exe (mpv.exe and
//! vulkan-1.dll on Windows, mpv.app on macOS; scripts/package*.sh, scripts/package.ps1).
//! Where it is looked for: `OPENWORSHIP_MPV`, next to the OpenWorship program (and inside the
//! macOS app bundle), the folder older versions downloaded it into (so those installs keep
//! working), the usual install folders, then `PATH`.

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::sync::Mutex;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

use crate::model::{MpvStatus, NotPlayed, PlaylistStatus, VideoDecoding};
use crate::mpv_options::Extra;
use crate::overlays::now_ms;

/// mpv's own name for "the system's default output".
pub const AUTO_DEVICE: &str = "auto";

/// The files that make up mpv in the OpenWorship package, for the "mpv not found" message.
#[cfg(windows)]
const PACKAGE_FILES: &str = "mpv.exe, vulkan-1.dll";
#[cfg(target_os = "macos")]
const PACKAGE_FILES: &str = "mpv.app";
#[cfg(all(unix, not(target_os = "macos")))]
const PACKAGE_FILES: &str = "mpv";

/// One audio output as mpv lists it (`audio-device-list`): `name` is what `audio-device` takes
/// (e.g. "wasapi/{0.0.0.00000000}.{...}"), `description` what people read ("Speakers (USB Audio)").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

/// The audio output chosen in Settings (`AppSettings::audio_device`).
#[derive(Debug, Clone)]
struct AudioChoice {
    name: String,
    description: String,
}

pub struct MpvController {
    ipc_path: String,
    binary: Option<PathBuf>,
    child: Mutex<Option<Child>>,
    status: Mutex<MpvStatus>,
    audio_wanted: Mutex<AudioChoice>,
    /// The `audio-device` the running mpv was last set to; `None` until it is set (a new mpv may
    /// have one in its own mpv.conf, so the first check always sets it).
    audio_applied: Mutex<Option<String>>,
    /// `request_id` for IPC questions, so the answer can be told from mpv's events.
    next_request: AtomicU64,
    /// This controller itself, for the task that follows a running mpv.
    me: Weak<MpvController>,
    /// Counts what was asked for (play, stop). Starting something takes several commands, and
    /// whoever finds a newer number gives up: the last request wins, however slow mpv is.
    asked: AtomicU64,
    /// Held while the commands of one request go to mpv, so two don't mix.
    gate: tokio::sync::Mutex<()>,
    /// The music playlist mpv has, if that is what was started last.
    queue: Mutex<Option<Queue>>,
    /// mpv's number for the file it started last (`playlist_entry_id`). It is never used twice,
    /// so late news from what played before can't be taken for a track of the playlist.
    entry: AtomicU64,
    files: Mutex<Files>,
    /// The request that is faded out; 0: none is.
    fading: AtomicU64,
    /// What was asked for last is music (sound only) and not a video: its volume is the one meant.
    for_music: AtomicBool,
    fade: Mutex<Option<Fade>>,
    decoding: Mutex<VideoDecoding>,
    extra: Mutex<Extra>,
    /// What the running mpv was started with (`wanted_args`).
    running_args: Mutex<Vec<String>>,
    /// Counts the mpvs started: the end of an earlier one is no news.
    run: AtomicU64,
    /// Called when mpv changed something by itself (a video ended, a new length or time).
    on_change: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

/// A fade under way: how much of the chosen volume is heard (0 to 1). The chosen one doesn't change
/// for it, so it is there for whatever plays next, however the fade ends.
struct Fade {
    id: u64,
    request: u64,
    share: f64,
}

/// Windows' "a DLL the program needs is missing" exit code (STATUS_DLL_NOT_FOUND).
const STATUS_DLL_NOT_FOUND: i32 = 0xC000_0135_u32 as i32;

/// The Microsoft Visual C++ runtime DLLs the official Windows mpv build is linked against.
/// They come with the "Microsoft Visual C++ Redistributable" (2015–2022, x64), which a fresh
/// Windows 10 doesn't have. OpenWorship doesn't ship them.
const VC_RUNTIME_DLLS: [&str; 3] = ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll"];

/// The operator's message when mpv can't start because the Visual C++ runtime is missing:
/// Windows says so with STATUS_DLL_NOT_FOUND, or the DLLs are neither next to mpv.exe nor in
/// System32. `None` when that is not the problem.
pub fn vc_runtime_problem(exit_code: Option<i32>, missing: &[&str]) -> Option<String> {
    if exit_code != Some(STATUS_DLL_NOT_FOUND) && missing.is_empty() {
        return None;
    }
    let which = if missing.is_empty() { String::new() } else { format!(" ({} not found)", missing.join(", ")) };
    Some(format!(
        "mpv needs the Microsoft Visual C++ Redistributable (x64){which}. Install vc_redist.x64.exe from Microsoft once \
         (https://aka.ms/vs/17/release/vc_redist.x64.exe), then start OpenWorship again."
    ))
}

/// The Visual C++ runtime DLLs that are neither next to `mpv` nor in Windows' System32
/// (always none on other systems).
fn missing_vc_runtime(mpv: &Path) -> Vec<&'static str> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let system = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32"));
    let dirs: Vec<PathBuf> = mpv.parent().map(Path::to_path_buf).into_iter().chain(system).collect();
    VC_RUNTIME_DLLS.iter().copied().filter(|dll| !dirs.iter().any(|d| d.join(dll).is_file())).collect()
}

/// Why mpv stopped right after it was started, in words for the operator.
fn exit_problem(binary: &Path, code: Option<i32>) -> String {
    vc_runtime_problem(code, &missing_vc_runtime(binary)).unwrap_or_else(|| match code {
        Some(c) => format!("mpv stopped as soon as it started (exit code {c:#x})"),
        None => "mpv stopped as soon as it started".to_string(),
    })
}

/// Open mpv's named pipe. mpv has one pipe instance waiting at a time and opens the next only
/// after a client connected, so right after another connection Windows answers
/// ERROR_PIPE_BUSY (231) for a moment: try again for up to 2 s.
#[cfg(windows)]
async fn open_pipe(path: &str) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(path) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && std::time::Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            other => return other,
        }
    }
}

impl MpvController {
    pub fn new() -> Arc<Self> {
        let (binary, problem) = find_mpv();
        Self::with(binary, problem)
    }

    fn with(binary: Option<PathBuf>, problem: Option<(PathBuf, String)>) -> Arc<Self> {
        let pid = std::process::id();
        // The tests have several in one program.
        #[cfg(test)]
        let pid = {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            format!("{pid}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
        };
        #[cfg(unix)]
        let ipc_path = format!("/tmp/openworship-mpv-{}.sock", pid);
        #[cfg(windows)]
        let ipc_path = format!(r"\\.\pipe\openworship-mpv-{}", pid);

        let mut status = MpvStatus::default();
        status.available = binary.is_some();
        status.path = binary.as_ref().or(problem.as_ref().map(|(p, _)| p)).map(|p| p.display().to_string());
        status.expected_files = PACKAGE_FILES.to_string();
        match (&binary, &problem) {
            (Some(p), _) => tracing::info!("Using mpv at {}", p.display()),
            (None, Some((p, why))) => {
                tracing::warn!("mpv at {} does not run: {why}", p.display());
                status.error = Some(why.clone());
            }
            (None, None) => tracing::warn!(
                "mpv not found: videos and song audio cannot play. The OpenWorship package has it next to the program ({PACKAGE_FILES})"
            ),
        }

        let (extra, fine) = Extra::open(Extra::default_file());
        status.options_failed = !fine;

        Arc::new_cyclic(|me| Self {
            ipc_path,
            binary,
            child: Mutex::new(None),
            status: Mutex::new(status),
            audio_wanted: Mutex::new(AudioChoice { name: AUTO_DEVICE.to_string(), description: String::new() }),
            audio_applied: Mutex::new(None),
            next_request: AtomicU64::new(FIRST_REQUEST),
            me: me.clone(),
            asked: AtomicU64::new(0),
            gate: tokio::sync::Mutex::new(()),
            queue: Mutex::new(None),
            entry: AtomicU64::new(0),
            files: Mutex::new(Files::default()),
            fading: AtomicU64::new(0),
            for_music: AtomicBool::new(false),
            fade: Mutex::new(None),
            decoding: Mutex::new(VideoDecoding::Auto),
            extra: Mutex::new(extra),
            running_args: Mutex::new(Vec::new()),
            run: AtomicU64::new(0),
            on_change: Mutex::new(None),
        })
    }

    #[cfg(test)]
    pub fn with_binary(binary: &Path) -> Arc<Self> {
        Self::with(Some(binary.to_path_buf()), None)
    }

    #[cfg(test)]
    pub fn pretend_playing(&self, playing: bool, audio_only: bool) {
        let mut st = self.status.lock().unwrap();
        (st.playing, st.audio_only) = (playing, audio_only);
    }

    /// As if it had crashed.
    #[cfg(all(test, unix))]
    pub async fn kill(&self) {
        let child = self.child.lock().unwrap().take();
        if let Some(mut c) = child {
            c.kill().await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    /// The mpv program, if there is one that runs.
    pub fn binary(&self) -> Option<&Path> {
        self.binary.as_deref()
    }

    /// What to do when mpv changed something by itself: tell the consoles.
    pub fn on_change(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.on_change.lock().unwrap() = Some(Arc::new(f));
    }

    fn changed(&self) {
        let f = self.on_change.lock().unwrap().clone();
        if let Some(f) = f {
            f();
        }
    }

    pub fn status(&self) -> MpvStatus {
        let mut st = self.status.lock().unwrap().clone();
        st.volume = *st.volume_of(self.for_music.load(Ordering::SeqCst));
        st.not_played = self.files.lock().unwrap().not_played.clone();
        if st.playing {
            st.fading = self.newest(self.fading.load(Ordering::SeqCst));
            st.playlist = self.queue.lock().unwrap().as_ref().and_then(|q| q.status(self.entry.load(Ordering::SeqCst)));
        }
        st
    }

    /// Remember the audio output chosen in Settings (at start-up, and when it is changed). It
    /// reaches mpv the next time mpv starts or plays, or now with `apply_audio_device`.
    pub fn prefer_audio_device(&self, name: &str, description: &str) {
        let name = if name.trim().is_empty() { AUTO_DEVICE } else { name };
        *self.audio_wanted.lock().unwrap() = AudioChoice { name: name.to_string(), description: description.to_string() };
        let mut st = self.status.lock().unwrap();
        st.audio_device = name.to_string();
        if name == AUTO_DEVICE {
            st.audio_device_missing = None;
        }
    }

    /// How videos are decoded (Settings). For the next file on; `outdated` sees to it.
    pub fn prefer_decoding(&self, decoding: VideoDecoding) {
        *self.decoding.lock().unwrap() = decoding;
        self.end_outdated();
    }

    /// The extra options from Settings, as they were typed.
    pub fn options(&self) -> String {
        self.extra.lock().unwrap().text.clone()
    }

    /// Other extra options (`args`: what `mpv_options::parse` made of the text), for the next file on.
    pub fn use_options(&self, text: &str, args: Vec<String>) -> std::io::Result<()> {
        self.extra.lock().unwrap().change(text, args)?;
        self.status.lock().unwrap().options_failed = false;
        self.end_outdated();
        Ok(())
    }

    /// What was chosen for how mpv is started: the decoder, and the extra options unless it didn't
    /// start with them.
    fn wanted_args(&self) -> Vec<String> {
        let failed = self.status.lock().unwrap().options_failed;
        let extra = if failed { Vec::new() } else { self.extra.lock().unwrap().args.clone() };
        extra.into_iter().chain([format!("--hwdec={}", self.hwdec())]).collect()
    }

    fn hwdec(&self) -> String {
        hwdec_from_env().unwrap_or_else(|| self.decoding.lock().unwrap().hwdec().to_string())
    }

    /// The running mpv was started before something else was chosen in Settings.
    fn outdated(&self) -> bool {
        self.is_running() && *self.running_args.lock().unwrap() != self.wanted_args()
    }

    /// An outdated mpv that only waits is ended now, and the next file starts a new one. One that
    /// plays (or is paused) is left alone until then (`prepare`).
    fn end_outdated(&self) {
        let (Some(me), true) = (self.me.upgrade(), self.outdated()) else { return };
        tokio::spawn(async move {
            let _gate = me.gate.lock().await;
            if me.outdated() && !me.status.lock().unwrap().playing {
                me.quit().await;
            }
        });
    }

    /// The audio outputs mpv sees now (starting mpv, without a window, if it isn't running).
    /// Also re-checks the chosen output: plugged back in, it is used again.
    pub async fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        self.ensure_running().await?;
        let list = self.query_ipc(json!(["get_property", "audio-device-list"])).await?;
        let devices = parse_device_list(&list);
        self.apply_audio_device_from(&devices).await;
        Ok(devices)
    }

    /// Send the chosen audio output to mpv now, if mpv is running (a change in Settings). When
    /// mpv isn't running it gets it when it starts.
    pub async fn apply_audio_device(&self) {
        if self.is_running() {
            self.check_audio_device().await;
        }
    }

    fn is_running(&self) -> bool {
        let mut guard = self.child.lock().unwrap();
        match guard.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    /// Point the running mpv at the chosen audio output, or at the system default when that
    /// output isn't connected (a USB sound card unplugged): mpv would otherwise play into a
    /// device that isn't there and nobody would hear anything. The status says when that happens.
    async fn check_audio_device(&self) {
        let wanted = self.audio_wanted.lock().unwrap().name.clone();
        if wanted == AUTO_DEVICE {
            self.apply_audio_device_from(&[]).await;
            return;
        }
        match self.query_ipc(json!(["get_property", "audio-device-list"])).await {
            Ok(list) => self.apply_audio_device_from(&parse_device_list(&list)).await,
            // mpv didn't answer: leave its device alone (playing still tries).
            Err(e) => tracing::warn!("Could not ask mpv for its audio outputs: {e:#}"),
        }
    }

    /// `devices`: mpv's current list (only looked at when a device other than "auto" is chosen).
    async fn apply_audio_device_from(&self, devices: &[AudioDevice]) {
        let wanted = self.audio_wanted.lock().unwrap().clone();
        let (target, missing) = choose_device(&wanted.name, devices);
        let already = self.audio_applied.lock().unwrap().as_deref() == Some(target);
        if !already {
            match self.send_ipc(json!({ "command": ["set_property", "audio-device", target] })).await {
                Ok(()) => *self.audio_applied.lock().unwrap() = Some(target.to_string()),
                Err(e) => tracing::warn!("Could not set mpv's audio output to {target}: {e:#}"),
            }
        }
        let was_missing = {
            let mut st = self.status.lock().unwrap();
            let was = st.audio_device_missing.is_some();
            st.audio_device_missing = missing.then(|| {
                if wanted.description.trim().is_empty() { wanted.name.clone() } else { wanted.description.clone() }
            });
            was
        };
        if missing && !was_missing {
            tracing::warn!(
                "The chosen audio output \"{}\" ({}) is not connected: playing through the system default",
                wanted.description,
                wanted.name
            );
        } else if !missing && was_missing {
            tracing::info!("The chosen audio output \"{}\" is connected again", wanted.description);
        }
    }

    /// Whatever the extra options are, there is an mpv after this: when it doesn't start with them,
    /// or ends at once, it is started without, and the console says so (`options_failed`).
    async fn ensure_running(&self) -> Result<()> {
        let Some(binary) = self.binary.clone() else {
            anyhow::bail!("mpv was not found: the OpenWorship package has it next to the program ({PACKAGE_FILES})");
        };
        if self.is_running() {
            return Ok(());
        }
        let args = self.wanted_args();
        let started = self.launch(&binary, &args).await;
        if started.is_ok() || args.len() == 1 {
            return started;
        }
        tracing::warn!("mpv did not start with the extra options from Settings: starting it without them");
        self.status.lock().unwrap().options_failed = true;
        self.launch(&binary, &self.wanted_args()).await
    }

    async fn launch(&self, binary: &Path, args: &[String]) -> Result<()> {
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.ipc_path);

        // Not known for a new mpv (its mpv.conf may name one): the first check always sets it.
        *self.audio_applied.lock().unwrap() = None;
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut window: Vec<String> = Vec::new();
        #[cfg(windows)]
        if let Some(w) = crate::video_surface::handle() {
            window.push(format!("--wid={w}"));
        }
        let spawned = Command::new(binary)
            .args(["--show-in-taskbar=no"].iter().filter(|_| cfg!(windows)))
            .args(&window)
            .args(args)
            .args([
                "--idle=yes",
                "--no-terminal",
                "--force-window=no",
                "--keep-open=no",
                // Videos cover the projector, above the browser display window.
                "--fullscreen",
                "--ontop",
                "--no-osc",
                "--no-input-default-bindings",
                &format!("--input-ipc-server={}", self.ipc_path),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("starting {}", binary.display()));
        let child = match spawned {
            Ok(c) => c,
            Err(e) => {
                self.status.lock().unwrap().error = Some(format!("{e:#}"));
                return Err(e);
            }
        };
        *self.child.lock().unwrap() = Some(child);

        // Give mpv a moment to open its IPC socket / pipe (an old laptop needs a few
        // seconds the first time). Not ready by then: stopped and reported, so the next
        // play starts a new one instead of talking to a pipe that isn't there.
        let mut ready = false;
        for _ in 0..100 {
            #[cfg(unix)]
            // (The file is there a moment before mpv listens.)
            if tokio::net::UnixStream::connect(&self.ipc_path).await.is_ok() {
                ready = true;
                break;
            }
            #[cfg(windows)]
            match tokio::net::windows::named_pipe::ClientOptions::new().open(&self.ipc_path) {
                // Busy (231): the pipe is there, another client is just connecting.
                Ok(_) => {
                    ready = true;
                    break;
                }
                Err(e) if e.raw_os_error() == Some(231) => {
                    ready = true;
                    break;
                }
                Err(_) => {}
            }
            let exited = self.child.lock().unwrap().as_mut().and_then(|c| c.try_wait().ok().flatten());
            if let Some(code) = exited {
                let why = exit_problem(binary, code.code());
                tracing::warn!("{why}");
                self.status.lock().unwrap().error = Some(why.clone());
                *self.child.lock().unwrap() = None;
                return Err(anyhow!(why));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // With the extra options it may be there and gone again: it has to answer.
        if ready && args.len() > 1 {
            ready = self.query_ipc(json!(["get_property", "mpv-version"])).await.is_ok();
        }
        if !ready {
            let child = self.child.lock().unwrap().take();
            if let Some(mut c) = child {
                let _ = c.kill().await;
            }
            let why = "mpv did not start in time (no answer on its control pipe)".to_string();
            tracing::warn!("{why}");
            self.status.lock().unwrap().error = Some(why.clone());
            return Err(anyhow!(why));
        }
        self.status.lock().unwrap().error = None;
        *self.running_args.lock().unwrap() = args.to_vec();
        let run = self.run.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::spawn(follow(self.me.clone(), self.ipc_path.clone(), run));
        Ok(())
    }

    /// Take in one line from mpv while following it. Returns what to ask mpv next.
    fn take_line(&self, line: &str) -> Vec<Value> {
        let Ok(msg) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        let (mut changed, mut ask) = apply_message(&mut self.status.lock().unwrap(), &msg, now_ms());
        if let Some(entry) = started_entry(&msg) {
            self.entry.store(entry, Ordering::SeqCst);
            if let Some(q) = self.queue.lock().unwrap().as_mut().filter(|q| q.at(entry).is_some()) {
                changed = true;
                if q.drop_removed(entry) {
                    ask.push(json!({ "command": ["playlist-remove", 0] }));
                }
            }
        }
        if let Some((entry, failed)) = ended_entry(&msg) {
            changed |= self.files.lock().unwrap().ended(entry, failed);
        }
        if changed {
            self.changed();
        }
        ask
    }

    /// mpv went away by itself (it crashed): nothing plays any more. The next one goes without the
    /// extra options, if it had any.
    fn gone(&self) {
        let blamed = self.running_args.lock().unwrap().len() > 1;
        let news = {
            let mut st = self.status.lock().unwrap();
            let news = st.playing || blamed;
            st.options_failed |= blamed;
            ended(&mut st, now_ms());
            news
        };
        if news {
            self.changed();
        }
    }

    /// Give mpv a command and wait until it has taken it. Every command has a connection of its
    /// own, and mpv reads those side by side: without waiting, a song's second track could reach
    /// it before the first, which then throws the second away. mpv's own "no" (nothing to seek
    /// in, ...) isn't an error here.
    async fn send_ipc(&self, mut payload: Value) -> Result<()> {
        let id = self.next_request.fetch_add(1, Ordering::Relaxed);
        payload["request_id"] = json!(id);
        let line = format!("{payload}\n");
        match tokio::time::timeout(Duration::from_secs(3), self.ask(&line, id)).await {
            Ok(Err(e)) if e.downcast_ref::<Refused>().is_some() => {
                tracing::debug!("mpv: {} -> {e}", payload["command"]);
                Ok(())
            }
            Ok(r) => r.map(|_| ()),
            Err(_) => Err(anyhow!("mpv did not answer")),
        }
    }

    /// Ask mpv something (`command`, e.g. `["get_property", "audio-device-list"]`) and return
    /// the answer's `data`.
    async fn query_ipc(&self, command: Value) -> Result<Value> {
        let id = self.next_request.fetch_add(1, Ordering::Relaxed);
        let mut line = serde_json::to_string(&json!({ "command": command, "request_id": id }))?;
        line.push('\n');
        tokio::time::timeout(Duration::from_secs(3), self.ask(&line, id))
            .await
            .map_err(|_| anyhow!("mpv did not answer"))?
    }

    async fn ask(&self, line: &str, id: u64) -> Result<Value> {
        #[cfg(unix)]
        let mut stream = tokio::net::UnixStream::connect(&self.ipc_path).await?;
        #[cfg(windows)]
        let mut stream = open_pipe(&self.ipc_path).await?;
        stream.write_all(line.as_bytes()).await?;
        stream.flush().await?;
        read_reply(stream, id).await
    }

    /// Quit the mpv player (OpenWorship is exiting).
    pub async fn shutdown(&self) {
        #[cfg(windows)]
        crate::video_surface::set_active(false);
        self.quit().await;
    }

    async fn quit(&self) {
        self.run.fetch_add(1, Ordering::SeqCst);
        let _ = self.send_ipc(json!({ "command": ["quit"] })).await;
        let child = self.child.lock().unwrap().take();
        if let Some(mut c) = child {
            if tokio::time::timeout(Duration::from_secs(2), c.wait()).await.is_err() {
                let _ = c.kill().await;
            }
        }
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.ipc_path);
    }

    /// True when mpv is currently playing a video (not audio-only).
    pub fn is_playing_video(&self) -> bool {
        let st = self.status.lock().unwrap();
        st.playing && !st.audio_only
    }

    /// A new request: whatever is still being started gives up. Taken when something is asked
    /// for, and not when its task gets to run: tasks can overtake each other, and "Clear All"
    /// right after a song must not be followed by the song's audio.
    pub fn ask_for(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The same for something to play. `music`: only its sound.
    pub fn ask_to_play(&self, music: bool) -> u64 {
        self.for_music.store(music, Ordering::SeqCst);
        self.ask_for()
    }

    fn newest(&self, request: u64) -> bool {
        self.asked.load(Ordering::SeqCst) == request
    }

    /// Play `path`; videos open fullscreen on `screen` (1 = main screen).
    pub async fn play(&self, request: u64, path: &str, loop_file: bool, audio_only: bool, screen: u32) -> Result<MpvStatus> {
        let _gate = self.gate.lock().await;
        self.start(request, path, loop_file, audio_only, screen, false).await?;
        Ok(self.status())
    }

    /// Where mpv is in what it plays now, to go on from there later.
    pub fn place(&self) -> Option<Place> {
        let files = self.files.lock().unwrap();
        let st = self.status.lock().unwrap();
        if !st.playing {
            return None;
        }
        let entry = self.entry.load(Ordering::SeqCst);
        let heard = files.given.iter().find(|(e, _)| *e == entry).map(|(_, p)| p.clone());
        Some(Place { path: heard.or_else(|| st.file.clone())?, position: st.position_now(now_ms()), paused: st.paused })
    }

    /// Play a file from `place` on.
    pub async fn play_from(&self, request: u64, place: &Place, loop_file: bool, audio_only: bool, screen: u32) -> Result<()> {
        let _gate = self.gate.lock().await;
        if self.start(request, &place.path, loop_file, audio_only, screen, true).await? {
            self.go_to(request, place).await;
        }
        Ok(())
    }

    /// A song's audio from `place` on: the track that was heard, then the ones after it.
    pub async fn play_tracks_from(&self, request: u64, tracks: &[String], place: &Place, screen: u32) -> Result<()> {
        // Taken out of the song since: from the beginning.
        let place = if tracks.contains(&place.path) { place.clone() } else { Place { position: 0.0, ..place.clone() } };
        let at = tracks.iter().position(|t| *t == place.path).unwrap_or(0);
        let Some((first, rest)) = tracks[at..].split_first() else { return Ok(()) };
        let _gate = self.gate.lock().await;
        if self.start(request, first, false, true, screen, true).await? && self.append(request, rest).await {
            self.go_to(request, &place).await;
        }
        Ok(())
    }

    /// The file just given to mpv, held at its start, goes on from `place` (with the gate held).
    /// mpv can go nowhere in it before it has opened it.
    async fn go_to(&self, request: u64, place: &Place) {
        let mut opened = false;
        for _ in 0..200 {
            if !self.newest(request) {
                return;
            }
            // Which file of its new list it plays (-1: none yet, it still ends the one before).
            let at = self.query_ipc(json!(["get_property", "playlist-playing-pos"])).await.ok().and_then(|v| v.as_i64());
            opened = at == Some(0) && self.query_ipc(json!(["get_property", "seekable"])).await.is_ok();
            // Another one: it couldn't play the file and went on to the next, which has no place yet.
            if opened || at.is_some_and(|at| at > 0) {
                break;
            }
            // It couldn't play it, nor any after it. (The "start-file" of one of them was heard:
            // before that, mpv's news may still be of the file that stopped.)
            let entry = self.entry.load(Ordering::SeqCst);
            let begun = Some(&self.files.lock().unwrap().given).is_some_and(|g| g.is_empty() || g.iter().any(|(e, _)| *e == entry));
            if begun && !self.status.lock().unwrap().playing {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if opened && place.position > 0.5 && self.newest(request) {
            self.send_ipc(json!({ "command": ["seek", place.position, "absolute"] })).await.ok();
        }
        if !self.newest(request) {
            return;
        }
        self.send_ipc(json!({ "command": ["set_property", "pause", place.paused] })).await.ok();
        let mut st = self.status.lock().unwrap();
        if st.playing {
            if opened {
                st.set_position(place.position, now_ms());
            }
            st.set_paused(place.paused, now_ms());
        }
    }

    /// What mpv needs to know before it gets a file. False: something newer was asked for.
    async fn prepare(&self, request: u64, loop_file: bool, loop_list: bool, audio_only: bool, screen: u32) -> Result<bool> {
        if !self.newest(request) {
            return Ok(false);
        }
        *self.files.lock().unwrap() = Files::default();
        // What plays goes first when it is heard at another volume than what comes: neither may be
        // heard at the other's, not even for a moment. Two videos follow each other without a gap.
        let faded = self.fade.lock().unwrap().take_if(|f| f.request != request).is_some();
        let other = {
            let st = self.status.lock().unwrap();
            st.playing && (faded || st.audio_only != audio_only)
        };
        if self.outdated() {
            self.quit().await;
            ended(&mut self.status.lock().unwrap(), now_ms());
        } else if other {
            self.send_ipc(json!({ "command": ["stop"] })).await.ok();
        }
        self.ensure_running().await.inspect_err(|_| self.changed())?;
        // Before the file opens its audio output: the chosen device, or the default if it is gone.
        self.check_audio_device().await;
        if !self.newest(request) {
            return Ok(false);
        }
        let idx = screen.max(1) - 1;
        let volume = self.volume_heard(audio_only);
        for (name, value) in [
            ("fs-screen", json!(idx.to_string())),
            ("screen", json!(idx.to_string())),
            ("fullscreen", json!(true)),
            ("volume", json!(volume)),
            ("vid", json!(if audio_only { "no" } else { "auto" })),
            ("loop-file", json!(if loop_file { "inf" } else { "no" })),
            ("loop-playlist", json!(if loop_list { "inf" } else { "no" })),
        ] {
            self.send_ipc(json!({ "command": ["set_property", name, value] })).await.ok();
        }
        Ok(self.newest(request))
    }

    /// The status of a file mpv is about to get. Set before mpv gets it: its own news about the
    /// file (it can't be opened, its length) must come after this.
    fn starting(&self, path: &str, loop_file: bool, audio_only: bool, queue: Option<Queue>) {
        *self.queue.lock().unwrap() = queue;
        self.for_music.store(audio_only, Ordering::SeqCst);
        let mut st = self.status.lock().unwrap();
        st.playing = true;
        st.paused = false;
        st.audio_only = audio_only;
        st.file = Some(path.to_string());
        st.loop_file = loop_file;
        st.duration = 0.0;
        st.set_position(0.0, now_ms());
        #[cfg(windows)]
        crate::video_surface::set_active(!audio_only);
    }

    /// Start one file (with the gate held); `held`: paused, for `go_to`. False: something newer was
    /// asked for meanwhile.
    async fn start(&self, request: u64, path: &str, loop_file: bool, audio_only: bool, screen: u32, held: bool) -> Result<bool> {
        if !self.prepare(request, loop_file, false, audio_only, screen).await? {
            return Ok(false);
        }
        if held {
            self.send_ipc(json!({ "command": ["set_property", "pause", true] })).await.ok();
        }
        self.starting(path, loop_file, audio_only, None);
        if let Err(e) = self.load(path, "replace").await {
            ended(&mut self.status.lock().unwrap(), now_ms());
            return Err(e);
        }
        if !held {
            self.send_ipc(json!({ "command": ["set_property", "pause", false] })).await.ok();
        }
        Ok(true)
    }

    /// The tracks after the one that was started. False: something newer was asked for meanwhile.
    async fn append(&self, request: u64, tracks: &[String]) -> bool {
        for t in tracks {
            if !self.newest(request) {
                return false;
            }
            // "-play": mpv may be through with the ones before already, when it can't play them.
            self.load(t, "append-play").await.ok();
        }
        true
    }

    /// mpv's `loadfile`. Returns mpv's number for the new entry in its list.
    async fn load(&self, path: &str, flags: &str) -> Result<Option<u64>> {
        match self.query_ipc(json!(["loadfile", path, flags])).await {
            Ok(data) => {
                let entry = data.get("playlist_entry_id").and_then(Value::as_u64);
                if let Some(entry) = entry
                    && self.files.lock().unwrap().given(entry, path)
                {
                    self.changed();
                }
                Ok(entry)
            }
            Err(e) if e.downcast_ref::<Refused>().is_some() => {
                tracing::debug!("mpv: loadfile {path} -> {e}");
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// A song's background audio: the tracks in order, sound only. `start_paused` is OpenLP's
    /// "Start background audio paused".
    pub async fn play_tracks(&self, request: u64, tracks: &[String], start_paused: bool, screen: u32) -> Result<MpvStatus> {
        let Some((first, rest)) = tracks.split_first() else {
            return Ok(self.status());
        };
        let _gate = self.gate.lock().await;
        if !self.start(request, first, false, true, screen, false).await? || !self.append(request, rest).await {
            return Ok(self.status());
        }
        if start_paused {
            self.send_ipc(json!({ "command": ["set_property", "pause", true] })).await.ok();
            self.status.lock().unwrap().set_paused(true, now_ms());
        }
        Ok(self.status())
    }

    /// Play a music playlist from its track `first` on. mpv gets the whole list before the
    /// first note and goes through it by itself: it passes over files it can't play, and stops
    /// when it can play none of them.
    pub async fn play_queue(&self, request: u64, mut queue: Queue, screen: u32) -> Result<MpvStatus> {
        let first = queue.first;
        let Some(path) = queue.tracks.get(first).map(|t| t.path.clone()) else {
            return Ok(self.status());
        };
        let _gate = self.gate.lock().await;
        if !self.prepare(request, false, queue.repeat, true, screen).await? {
            return Ok(self.status());
        }
        self.files.lock().unwrap().not_played = queue.missing.iter().map(|p| NotPlayed { path: p.clone(), missing: true }).collect();
        self.send_ipc(json!({ "command": ["stop"] })).await?;
        for t in &mut queue.tracks {
            if !self.newest(request) {
                return Ok(self.status());
            }
            t.entry = self.load(&t.path, "append").await?;
        }
        self.starting(&path, false, true, Some(queue));
        self.send_ipc(json!({ "command": ["set_property", "pause", false] })).await.ok();
        if let Err(e) = self.send_ipc(json!({ "command": ["playlist-play-index", first] })).await {
            *self.queue.lock().unwrap() = None;
            ended(&mut self.status.lock().unwrap(), now_ms());
            return Err(e);
        }
        Ok(self.status())
    }

    /// The playlist that plays now.
    pub fn queue(&self) -> Option<Queue> {
        let playing = self.status.lock().unwrap().playing;
        self.queue.lock().unwrap().clone().filter(|_| playing)
    }

    /// The playlist that plays was changed (tracks, order, name, repeat): the track that is
    /// heard goes on, the ones around it follow the new list. A track that was taken out plays
    /// to its end.
    pub async fn update_queue(&self, mut new: Queue) -> Result<()> {
        let _gate = self.gate.lock().await;
        let request = self.asked.load(Ordering::SeqCst);
        let Some(old) = self.queue().filter(|q| q.id == new.id) else { return Ok(()) };
        let loop_list = new.repeat && !new.tracks.is_empty();
        self.send_ipc(json!({ "command": ["set_property", "loop-playlist", if loop_list { "inf" } else { "no" }] })).await?;
        let ids = |q: &Queue| q.tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        if ids(&old) == ids(&new) {
            for (t, was) in new.tracks.iter_mut().zip(&old.tracks) {
                t.entry = was.entry;
            }
            *self.queue.lock().unwrap() = Some(new);
            return Ok(());
        }
        // mpv keeps only the file it plays; which one that is it says itself, as the next track
        // may have started since.
        self.send_ipc(json!({ "command": ["playlist-clear"] })).await?;
        let left = self.query_ipc(json!(["get_property", "playlist"])).await?;
        // None: the last track ended just now.
        let Some(heard) = left[0]["id"].as_u64().and_then(|e| old.at(e)).map(|i| old.tracks[i].clone()) else { return Ok(()) };
        let place = match new.tracks.iter().position(|t| t.id == heard.id) {
            Some(i) => {
                new.tracks[i].entry = heard.entry;
                i
            }
            None => {
                new.tracks.insert(0, QueueTrack { removed: true, ..heard });
                0
            }
        };
        for (i, t) in new.tracks.iter_mut().enumerate() {
            if i == place {
                continue;
            }
            if !self.newest(request) {
                return Ok(());
            }
            // "-play": the track that was heard may end before the next one is there.
            t.entry = self.load(&t.path, "append-play").await?;
        }
        if place > 0 {
            // In front of the entry one further on, which moves up once this one has left 0.
            self.send_ipc(json!({ "command": ["playlist-move", 0, place + 1] })).await?;
        }
        if self.follow_with(new) {
            self.send_ipc(json!({ "command": ["playlist-remove", 0] })).await?;
        }
        Ok(())
    }

    /// The changed list takes the old one's place. A track that was taken out of it may have
    /// ended while mpv was given the others: its "start-file" for the next one came too early
    /// for `take_line`, which knew only the old list. True when mpv still has the ended one.
    fn follow_with(&self, mut new: Queue) -> bool {
        let mut queue = self.queue.lock().unwrap();
        // Read with the list locked: later news waits, and finds the new one. An entry that isn't
        // in the new list is old news, and the track taken out is still heard.
        let entry = self.entry.load(Ordering::SeqCst);
        let ended = new.at(entry).is_some() && new.drop_removed(entry);
        *queue = Some(new);
        ended
    }

    /// The next or the previous track of the playlist. At the ends of a list that doesn't repeat
    /// the last track plays on, and the first starts over.
    pub async fn step_queue(&self, forward: bool) -> Result<MpvStatus> {
        if let Some(pl) = self.status().playlist {
            if forward {
                self.send_ipc(json!({ "command": ["playlist-next", "weak"] })).await?;
            } else if pl.position <= 1 && !pl.repeat {
                return self.seek_to(0.0).await;
            } else {
                self.send_ipc(json!({ "command": ["playlist-prev", "weak"] })).await?;
            }
        }
        Ok(self.status())
    }

    pub async fn toggle_pause(&self) -> Result<MpvStatus> {
        let paused = {
            let mut st = self.status.lock().unwrap();
            let paused = !st.paused;
            st.set_paused(paused, now_ms());
            paused
        };
        if self.status.lock().unwrap().available {
            let _ = self
                .send_ipc(json!({ "command": ["set_property", "pause", paused] }))
                .await;
        }
        Ok(self.status())
    }

    /// Nothing plays any more; a playlist ends with its track.
    pub async fn stop(&self, request: u64) -> Result<MpvStatus> {
        let _gate = self.gate.lock().await;
        if self.newest(request) {
            self.stop_now().await;
        }
        Ok(self.status())
    }

    /// Stop, with the gate held.
    async fn stop_now(&self) {
        if self.status.lock().unwrap().available {
            let _ = self.send_ipc(json!({ "command": ["stop"] })).await;
        }
        *self.queue.lock().unwrap() = None;
        *self.files.lock().unwrap() = Files::default();
        ended(&mut self.status.lock().unwrap(), now_ms());
    }

    /// The volume of music or of videos; None: of what was asked for last.
    pub async fn set_volume(&self, music: Option<bool>, volume: f64) -> Result<MpvStatus> {
        let music = music.unwrap_or_else(|| self.for_music.load(Ordering::SeqCst));
        *self.status.lock().unwrap().volume_of(music) = volume.clamp(0.0, 130.0);
        self.apply_volume().await;
        Ok(self.status())
    }

    /// The chosen volume, or what a fade leaves of it.
    fn volume_heard(&self, music: bool) -> f64 {
        let share = self.fade.lock().unwrap().as_ref().filter(|f| self.newest(f.request)).map_or(1.0, |f| f.share);
        *self.status.lock().unwrap().volume_of(music) * share
    }

    async fn apply_volume(&self) {
        let (available, music) = {
            let st = self.status.lock().unwrap();
            (st.available, st.audio_only)
        };
        if available {
            let _ = self.send_ipc(json!({ "command": ["set_property", "volume", self.volume_heard(music)] })).await;
        }
    }

    pub async fn set_loop(&self, loop_file: bool) -> Result<MpvStatus> {
        if self.status.lock().unwrap().available {
            let _ = self
                .send_ipc(json!({
                    "command": ["set_property", "loop-file", if loop_file { "inf" } else { "no" }]
                }))
                .await;
        }
        self.status.lock().unwrap().loop_file = loop_file;
        Ok(self.status())
    }

    /// "Audio only" or "Loop" was changed for `path`, which may be what plays: its picture goes (or
    /// comes) at once, and it is heard at the volume of music (or of videos).
    pub async fn change_choices(&self, path: &str, loop_file: bool, audio_only: bool) {
        let _gate = self.gate.lock().await;
        {
            let mut st = self.status.lock().unwrap();
            if !st.playing || st.file.as_deref() != Some(path) || self.queue.lock().unwrap().is_some() {
                return;
            }
            st.loop_file = loop_file;
            st.audio_only = audio_only;
        }
        self.for_music.store(audio_only, Ordering::SeqCst);
        #[cfg(windows)]
        crate::video_surface::set_active(!audio_only);
        for (name, value) in [("vid", if audio_only { "no" } else { "auto" }), ("loop-file", if loop_file { "inf" } else { "no" })] {
            self.send_ipc(json!({ "command": ["set_property", name, value] })).await.ok();
        }
        self.apply_volume().await;
        self.changed();
    }

    pub async fn seek(&self, seconds: f64) -> Result<MpvStatus> {
        if self.status().playing {
            let _ = self
                .send_ipc(json!({ "command": ["seek", seconds, "relative"] }))
                .await;
        }
        Ok(self.status())
    }

    /// Go to `position` seconds into the file (the timeline). mpv goes to the nearest picture it
    /// can start from, which is quick on an old laptop too, and then says where it is.
    pub async fn seek_to(&self, position: f64) -> Result<MpvStatus> {
        let target = {
            let mut st = self.status.lock().unwrap();
            if !st.playing {
                return Ok(st.clone());
            }
            let end = if st.duration > 0.0 { st.duration } else { f64::MAX };
            let target = position.clamp(0.0, end);
            st.set_position(target, now_ms());
            target
        };
        let _ = self.send_ipc(json!({ "command": ["seek", target, "absolute"] })).await;
        Ok(self.status())
    }

    /// Fade what plays to silence over `duration_ms`, then stop. Something started meanwhile ends
    /// the fade at once.
    pub async fn fade_out(&self, duration_ms: u64) -> Result<MpvStatus> {
        // On its own: the console that asked may be closed before the end.
        let request = self.asked.load(Ordering::SeqCst);
        if let Some(me) = self.me.upgrade()
            && self.status.lock().unwrap().playing
            && self.fading.compare_exchange(0, request, Ordering::SeqCst, Ordering::SeqCst).is_ok()
        {
            self.changed();
            let _ = tokio::spawn(async move {
                me.fade(request, duration_ms.min(30_000)).await;
                me.fading.store(0, Ordering::SeqCst);
                // Something came in between, and the same plays on.
                if me.status.lock().unwrap().playing {
                    me.changed();
                }
            })
            .await;
        }
        Ok(self.status())
    }

    async fn fade(&self, request: u64, duration_ms: u64) {
        let Some(id) = self.ramp(request, None, 0.0, duration_ms).await else { return };
        let _gate = self.gate.lock().await;
        if self.newest(request) && self.status.lock().unwrap().playing {
            self.ask_for();
            self.stop_now().await;
            // Said from here: the console that asked may be gone, and mpv's own "idle" is no news
            // any more.
            self.changed();
        }
        self.fade.lock().unwrap().take_if(|f| f.id == id);
    }

    /// Choose `target_volume` for what was asked for last, and get there from silence over
    /// `duration_ms`.
    pub async fn fade_in(&self, duration_ms: u64, target_volume: f64) -> Result<MpvStatus> {
        if let Some(me) = self.me.upgrade() {
            let music = self.for_music.load(Ordering::SeqCst);
            *self.status.lock().unwrap().volume_of(music) = target_volume.clamp(0.0, 100.0);
            let request = self.asked.load(Ordering::SeqCst);
            let _ = tokio::spawn(async move {
                if let Some(id) = me.ramp(request, Some(0.0), 1.0, duration_ms.min(60_000)).await {
                    me.fade.lock().unwrap().take_if(|f| f.id == id);
                }
            })
            .await;
        }
        Ok(self.status())
    }

    /// Take what is heard from one share of its volume (None: from where an earlier fade has it) to
    /// another. None when something else came in between: a new file, another fade.
    async fn ramp(&self, request: u64, from: Option<f64>, to: f64, duration_ms: u64) -> Option<u64> {
        const STEP_MS: u64 = 75;
        let steps = (duration_ms / STEP_MS).max(1);
        let id = self.next_request.fetch_add(1, Ordering::Relaxed);
        let from = {
            let mut fade = self.fade.lock().unwrap();
            let from = from.or(fade.as_ref().filter(|f| f.request == request).map(|f| f.share)).unwrap_or(1.0);
            *fade = Some(Fade { id, request, share: from });
            from
        };
        for i in 0..=steps {
            {
                let _gate = self.gate.lock().await;
                {
                    let mut fade = self.fade.lock().unwrap();
                    let fade = fade.as_mut().filter(|f| f.id == id && self.newest(request))?;
                    fade.share = from + (to - from) * (i as f64 / steps as f64);
                }
                let heard = {
                    let st = self.status.lock().unwrap();
                    st.playing && !st.paused
                };
                if to == 0.0 && !heard {
                    break;
                }
                self.apply_volume().await;
            }
            if i < steps {
                tokio::time::sleep(Duration::from_millis(STEP_MS)).await;
            }
        }
        Some(id)
    }
}

impl Drop for MpvController {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.start_kill();
            }
        }
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.ipc_path);
    }
}

/// Folder where older versions of OpenWorship downloaded mpv to. Nothing is downloaded any more,
/// but a copy there is still used.
fn managed_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("OpenWorship").join("mpv"))
}

/// The mpv executable inside a folder holding a Windows build (mpv.exe) or a macOS mpv.app.
fn mpv_in(dir: &Path) -> Vec<PathBuf> {
    vec![
        dir.join(if cfg!(windows) { "mpv.exe" } else { "mpv" }),
        dir.join("mpv").join(if cfg!(windows) { "mpv.exe" } else { "mpv" }),
        dir.join("mpv.app").join("Contents").join("MacOS").join("mpv"),
    ]
}

/// `OPENWORSHIP_MPV_HWDEC` names the video decoder, in mpv's words, and wins over the setting.
pub fn hwdec_from_env() -> Option<String> {
    hwdec_name(&std::env::var("OPENWORSHIP_MPV_HWDEC").ok()?)
}

fn hwdec_name(value: &str) -> Option<String> {
    let name = value.trim();
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ','));
    (plain && !name.is_empty()).then(|| name.to_string())
}

/// Where to look for mpv, in order: OPENWORSHIP_MPV, next to the OpenWorship program (the
/// package's copy), the copy older versions downloaded, the usual install folders, then PATH.
fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("OPENWORSHIP_MPV") {
        out.push(PathBuf::from(p));
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.extend(mpv_in(&exe_dir));
        // Inside a macOS app bundle: Contents/MacOS/openworship -> Contents/Resources/mpv.app
        if let Some(contents) = exe_dir.parent() {
            out.extend(mpv_in(&contents.join("Resources")));
        }
    }
    if let Some(dir) = managed_dir() {
        out.extend(mpv_in(&dir));
    }
    if cfg!(target_os = "macos") {
        out.push(PathBuf::from("/Applications/mpv.app/Contents/MacOS/mpv"));
        if let Some(home) = dirs::home_dir() {
            out.push(home.join("Applications/mpv.app/Contents/MacOS/mpv"));
        }
        out.push(PathBuf::from("/opt/homebrew/bin/mpv"));
        out.push(PathBuf::from("/usr/local/bin/mpv"));
    } else if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(var) {
                out.push(PathBuf::from(pf).join("mpv").join("mpv.exe"));
            }
        }
        if let Some(local) = dirs::data_local_dir() {
            out.push(local.join("Programs").join("mpv").join("mpv.exe"));
        }
        if let Some(home) = dirs::home_dir() {
            out.push(home.join("scoop").join("apps").join("mpv").join("current").join("mpv.exe"));
        }
        out.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin\mpv.exe"));
    } else {
        out.push(PathBuf::from("/usr/bin/mpv"));
        out.push(PathBuf::from("/usr/local/bin/mpv"));
        out.push(PathBuf::from("/snap/bin/mpv"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            out.push(dir.join(if cfg!(windows) { "mpv.exe" } else { "mpv" }));
        }
    }
    out
}

/// The first mpv that runs; else the first one found that doesn't, and why (in words for the
/// operator), when that is something they can fix (the Visual C++ runtime missing on Windows).
fn find_mpv() -> (Option<PathBuf>, Option<(PathBuf, String)>) {
    let mut problem = None;
    for p in candidates().into_iter().filter(|p| p.is_file()) {
        match runs(&p) {
            Ok(()) => return (Some(p), None),
            Err(code) => {
                if problem.is_none() {
                    problem = vc_runtime_problem(code, &missing_vc_runtime(&p)).map(|why| (p, why));
                }
            }
        }
    }
    (None, problem)
}

/// Does `mpv --version` work? Err holds its exit code (None: it could not be started at all).
fn runs(binary: &Path) -> Result<(), Option<i32>> {
    let mut c = std::process::Command::new(binary);
    c.arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match c.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(s.code()),
        Err(_) => Err(None),
    }
}

/// A moment in a file mpv played.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub path: String,
    pub position: f64,
    pub paused: bool,
}

/// One track of a playlist that plays.
#[derive(Debug, Clone, Default)]
pub struct QueueTrack {
    pub id: String,
    pub name: String,
    pub path: String,
    /// mpv's number for it (`playlist_entry_id`).
    entry: Option<u64>,
    /// Taken out of the list while it was heard: it plays to its end.
    removed: bool,
}

impl QueueTrack {
    pub fn new(id: String, name: String, path: String) -> Self {
        Self { id, name, path, ..Default::default() }
    }
}

/// A music playlist as mpv has it: the tracks in the order they are played.
#[derive(Debug, Clone, Default)]
pub struct Queue {
    pub id: String,
    pub name: String,
    pub tracks: Vec<QueueTrack>,
    pub shuffle: bool,
    pub repeat: bool,
    /// The place it was started from.
    pub first: usize,
    /// Tracks left out because their files aren't there.
    pub missing: Vec<String>,
}

impl Queue {
    /// The place of mpv's entry in the list.
    fn at(&self, entry: u64) -> Option<usize> {
        self.tracks.iter().position(|t| t.entry == Some(entry))
    }

    /// For the consoles, while mpv's `entry` plays. Right after the start mpv hasn't named one
    /// of ours yet: then it is the track it was started from.
    fn status(&self, entry: u64) -> Option<PlaylistStatus> {
        let i = self.at(entry).unwrap_or(self.first);
        let t = self.tracks.get(i).filter(|t| t.entry.is_some())?;
        Some(PlaylistStatus {
            id: self.id.clone(),
            name: self.name.clone(),
            track: t.id.clone(),
            title: t.name.clone(),
            position: i + 1,
            count: self.tracks.len(),
            repeat: self.repeat,
        })
    }

    /// Another track than the one taken out of the list plays now: forget that one. True when it
    /// is still in mpv's list (at its start).
    fn drop_removed(&mut self, entry: u64) -> bool {
        let done = self.tracks.first().is_some_and(|t| t.removed && t.entry != Some(entry));
        if done {
            self.tracks.remove(0);
        }
        done
    }
}

/// The files mpv was given since the last request, by its numbers for them, and which it didn't
/// play. The numbers are never used twice: late news of what played before is of no file here.
#[derive(Debug, Default)]
struct Files {
    given: Vec<(u64, String)>,
    /// mpv may say that a file failed before it has said which number that file has.
    failed: Vec<u64>,
    not_played: Vec<NotPlayed>,
}

impl Files {
    /// True when there is news for the consoles; the same goes for `ended`.
    fn given(&mut self, entry: u64, path: &str) -> bool {
        self.given.push((entry, path.to_string()));
        self.failed.contains(&entry) && self.add(entry)
    }

    /// A file ended. When it did play, the ones passed over before it are old news.
    fn ended(&mut self, entry: u64, failed: bool) -> bool {
        if failed {
            if !self.failed.contains(&entry) {
                self.failed.push(entry);
            }
            return self.add(entry);
        }
        let news = !self.not_played.is_empty() && self.given.iter().any(|(e, _)| *e == entry);
        if news {
            self.not_played.clear();
        }
        news
    }

    fn add(&mut self, entry: u64) -> bool {
        let Some((_, path)) = self.given.iter().find(|(e, _)| *e == entry) else { return false };
        if self.not_played.iter().any(|n| n.path == *path) {
            return false;
        }
        self.not_played.push(NotPlayed { path: path.clone(), missing: !Path::new(path).exists() });
        true
    }
}

/// mpv's number for the file that ended, in its "end-file" event, and whether it couldn't play it.
fn ended_entry(msg: &Value) -> Option<(u64, bool)> {
    (msg.get("event")?.as_str()? == "end-file").then(|| Some((msg.get("playlist_entry_id")?.as_u64()?, msg.get("reason")?.as_str()? == "error")))?
}

/// mpv's number for the file it begins, in its "start-file" event.
fn started_entry(msg: &Value) -> Option<u64> {
    (msg.get("event")?.as_str()? == "start-file").then(|| msg.get("playlist_entry_id")?.as_u64())?
}

// `request_id`s of the task that follows mpv; one-off questions count from FIRST_REQUEST.
const ASK_POSITION: u64 = 1;
const ASK_DURATION: u64 = 2;
const FIRST_REQUEST: u64 = 100;

/// How often the counted time is checked against mpv's own while something plays.
const CHECK_EVERY: Duration = Duration::from_secs(10);
/// A counted time this far off (seconds) is corrected on the consoles.
const DRIFT: f64 = 0.4;

fn ask_position() -> Value {
    json!({ "command": ["get_property", "time-pos"], "request_id": ASK_POSITION })
}

fn ended(st: &mut MpvStatus, now: i64) {
    st.playing = false;
    st.paused = false;
    st.set_position(0.0, now);
    #[cfg(windows)]
    crate::video_surface::set_active(false);
}

fn idle(st: &mut MpvStatus, now: i64) -> (bool, Vec<Value>) {
    let was = st.playing;
    if was {
        ended(st, now);
    }
    (was, Vec::new())
}

/// The file's length from mpv; true when it is news. Kept when a file ends, like its name.
fn set_duration(st: &mut MpvStatus, data: Option<&Value>) -> bool {
    match data.and_then(Value::as_f64) {
        Some(d) if d > 0.0 && (d - st.duration).abs() > 0.05 => {
            st.duration = d;
            true
        }
        _ => false,
    }
}

/// Follow the running mpv until it closes: what it does by itself (a video ends or can't be
/// opened, its length, where a seek landed) goes into the status. mpv's time isn't observed (it
/// would tell every frame), only asked for after a jump and now and then.
async fn follow(me: Weak<MpvController>, ipc_path: String, run: u64) {
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(&ipc_path).await;
    #[cfg(windows)]
    let stream = open_pipe(&ipc_path).await;
    match stream {
        Ok(s) => follow_stream(&me, s, run).await,
        Err(e) => tracing::warn!("Can't follow mpv, so the console shows no time: {e}"),
    }
}

async fn follow_stream<S>(me: &Weak<MpvController>, stream: S, run: u64)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite,
{
    use tokio::io::AsyncBufReadExt;
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = tokio::io::BufReader::new(reader).lines();
    let mut check = tokio::time::interval(CHECK_EVERY);
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut ask: Vec<Value> = ["pause", "duration", "path", "idle-active"]
        .iter()
        .enumerate()
        .map(|(i, p)| json!({ "command": ["observe_property", i + 1, p] }))
        .collect();
    loop {
        for q in ask.drain(..) {
            if writer.write_all(format!("{q}\n").as_bytes()).await.is_err() {
                break;
            }
        }
        tokio::select! {
            line = lines.next_line() => {
                let Some(mpv) = me.upgrade().filter(|m| m.run.load(Ordering::SeqCst) == run) else { return };
                match line {
                    Ok(Some(line)) => ask = mpv.take_line(&line),
                    _ => return mpv.gone(),
                }
            }
            _ = check.tick() => {
                let Some(mpv) = me.upgrade() else { return };
                let st = mpv.status();
                if st.playing && !st.paused {
                    ask.push(ask_position());
                }
            }
        }
    }
}

/// Put one message from mpv (an event, or an answer to `follow`'s own questions) into the
/// status. Returns whether the consoles need to know, and what to ask mpv next.
fn apply_message(st: &mut MpvStatus, msg: &Value, now: i64) -> (bool, Vec<Value>) {
    let none = (false, Vec::new());
    let data = msg.get("data");
    if let Some(id) = msg.get("request_id").and_then(Value::as_u64).filter(|_| msg.get("event").is_none()) {
        return match id {
            ASK_POSITION => match data.and_then(Value::as_f64) {
                Some(pos) if st.playing => {
                    let off = (pos - st.position_now(now)).abs() > DRIFT;
                    st.set_position(pos, now);
                    (off, Vec::new())
                }
                _ => none,
            },
            ASK_DURATION => (set_duration(st, data), Vec::new()),
            _ => none,
        };
    }
    match msg.get("event").and_then(Value::as_str) {
        // The end of a file ("end-file") isn't always the end: another may follow (a song's next
        // track, or a new video that replaced it). mpv is idle when nothing does. A late "idle"
        // from before a new file is put right by its "start-file".
        Some("idle") => idle(st, now),
        Some("start-file") => {
            let was = st.playing;
            st.playing = true;
            st.set_position(0.0, now);
            // The late "idle" hid the surface for videos too: show it again.
            #[cfg(windows)]
            crate::video_surface::set_active(!st.audio_only);
            (!was, Vec::new())
        }
        // Asked for here as well: mpv doesn't report a "change" when the same file starts again.
        Some("file-loaded") => {
            (false, vec![json!({ "command": ["get_property", "duration"], "request_id": ASK_DURATION })])
        }
        // Playing after a start, a jump, or the loop back to the beginning.
        Some("playback-restart") => (false, vec![ask_position()]),
        Some("property-change") => match (msg.get("name").and_then(Value::as_str), data) {
            (Some("pause"), Some(Value::Bool(paused))) if st.playing && *paused != st.paused => {
                st.set_paused(*paused, now);
                (true, vec![ask_position()])
            }
            (Some("idle-active"), Some(Value::Bool(true))) => idle(st, now),
            (Some("duration"), d) => (set_duration(st, d), Vec::new()),
            (Some("path"), Some(Value::String(path))) if st.file.as_deref() != Some(path) => {
                st.file = Some(path.clone());
                (true, Vec::new())
            }
            _ => none,
        },
        _ => none,
    }
}

/// mpv took a command but couldn't do it ("property unavailable", ...).
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "mpv answered: {}", self.0)
    }
}

impl std::error::Error for Refused {}

/// Read mpv's answers until the one to request `id` (other lines are events) and return its
/// `data`; mpv's own error ("property unavailable", ...) becomes an error.
async fn read_reply<R: tokio::io::AsyncRead + Unpin>(reader: R, id: u64) -> Result<Value> {
    use tokio::io::AsyncBufReadExt;
    let mut lines = tokio::io::BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        if v.get("request_id").and_then(Value::as_u64) != Some(id) {
            continue;
        }
        return match v.get("error").and_then(Value::as_str) {
            Some("success") => Ok(v.get("data").cloned().unwrap_or(Value::Null)),
            other => Err(Refused(other.unwrap_or("no result").to_string()).into()),
        };
    }
    Err(anyhow!("mpv closed the connection without answering"))
}

/// mpv's `audio-device-list` (`[{"name": ..., "description": ...}, ...]`), "auto" first.
pub fn parse_device_list(list: &Value) -> Vec<AudioDevice> {
    let mut out: Vec<AudioDevice> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let name = d.get("name")?.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            let description = d.get("description").and_then(Value::as_str).unwrap_or("").trim();
            Some(AudioDevice { name: name.to_string(), description: description.to_string() })
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    out.retain(|d| seen.insert(d.name.clone()));
    if let Some(i) = out.iter().position(|d| d.name == AUTO_DEVICE) {
        let auto = out.remove(i);
        out.insert(0, auto);
    }
    out
}

/// The `audio-device` to give mpv for the chosen output `wanted`, and whether it had to fall
/// back to "auto" because `wanted` is not in mpv's current list `devices`.
pub fn choose_device<'a>(wanted: &'a str, devices: &[AudioDevice]) -> (&'a str, bool) {
    if wanted.is_empty() || wanted == AUTO_DEVICE {
        (AUTO_DEVICE, false)
    } else if devices.iter().any(|d| d.name == wanted) {
        (wanted, false)
    } else {
        (AUTO_DEVICE, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, description: &str) -> AudioDevice {
        AudioDevice { name: name.into(), description: description.into() }
    }

    fn playing(position: f64, at: i64) -> MpvStatus {
        MpvStatus { playing: true, position, position_at: at, duration: 100.0, file: Some("a.mp4".into()), ..Default::default() }
    }

    #[test]
    fn counts_the_time_on_by_itself() {
        let mut st = playing(10.0, 1_000);
        assert_eq!(st.position_now(3_500), 12.5);
        assert_eq!(st.position_now(500), 10.0, "a clock set back doesn't go below");
        assert_eq!(st.position_now(500_000), 100.0, "not past the end");
        st.set_paused(true, 3_000);
        assert_eq!((st.position, st.position_now(60_000)), (12.0, 12.0));
        st.set_paused(false, 60_000);
        assert_eq!(st.position_now(61_000), 13.0);
    }

    #[test]
    fn follows_what_mpv_does_by_itself() {
        let mut st = playing(10.0, 0);
        let ev = |st: &mut MpvStatus, v: Value, now| apply_message(st, &v, now);

        // Its length, once.
        let d = json!({ "event": "property-change", "id": 2, "name": "duration", "data": 61.5 });
        assert!(ev(&mut st, d.clone(), 0).0);
        assert!(!ev(&mut st, d, 0).0);
        assert_eq!(st.duration, 61.5);
        assert!(!ev(&mut st, json!({ "event": "property-change", "name": "duration" }), 0).0, "unavailable");
        assert_eq!(st.duration, 61.5);

        // A jump: ask where it landed; small differences aren't news.
        let (changed, ask) = ev(&mut st, json!({ "event": "playback-restart" }), 0);
        assert!(!changed && ask == vec![ask_position()]);
        assert!(ev(&mut st, json!({ "request_id": ASK_POSITION, "error": "success", "data": 40.0 }), 1_000).0);
        assert!(!ev(&mut st, json!({ "request_id": ASK_POSITION, "error": "success", "data": 41.1 }), 2_000).0);
        assert_eq!(st.position, 41.1);
        assert!(!ev(&mut st, json!({ "request_id": ASK_POSITION, "error": "property unavailable" }), 2_000).0);

        // The next track of a song: still playing. The last one ended: not.
        let (changed, ask) = ev(&mut st, json!({ "event": "end-file", "reason": "eof" }), 3_000);
        assert!(!changed && ask.is_empty() && st.playing);
        assert!(!ev(&mut st, json!({ "event": "start-file" }), 3_000).0);
        assert!(!ev(&mut st, json!({ "event": "property-change", "name": "idle-active", "data": false }), 3_000).0);
        assert!(st.playing);
        assert!(ev(&mut st, json!({ "event": "idle" }), 3_000).0);
        assert!(!ev(&mut st, json!({ "event": "property-change", "name": "idle-active", "data": true }), 3_000).0, "known");
        assert!(!st.playing && !st.paused && st.position == 0.0);
        assert_eq!(st.file.as_deref(), Some("a.mp4"));

        // A new one starts. After a late "idle" it is still known to be sound only.
        st.audio_only = true;
        ev(&mut st, json!({ "event": "start-file" }), 4_000);
        ev(&mut st, json!({ "event": "idle" }), 4_000);
        assert!(ev(&mut st, json!({ "event": "start-file" }), 4_000).0);
        assert!(st.playing && st.audio_only);
        assert!(!ev(&mut st, json!({ "event": "property-change", "name": "pause", "data": false }), 4_000).0);
        assert!(ev(&mut st, json!({ "event": "property-change", "name": "pause", "data": true }), 5_000).0);
        assert_eq!(st.position_now(9_000), 1.0);
    }

    fn queue(ids: &[(&str, u64)]) -> Queue {
        let tracks = ids
            .iter()
            .map(|(id, entry)| QueueTrack { entry: Some(*entry), ..QueueTrack::new(id.to_string(), format!("{id}.mp3"), format!("/m/{id}.mp3")) })
            .collect();
        Queue { id: "p".into(), name: "Преди службата".into(), tracks, ..Default::default() }
    }

    #[test]
    fn the_playlists_place_comes_from_mpvs_entry_and_not_from_late_news() {
        let mpv = MpvController::new();
        let start = |entry: u64| mpv.take_line(&json!({ "event": "start-file", "playlist_entry_id": entry }).to_string());
        let place = || mpv.status().playlist.map(|p| (p.track, p.position, p.count));
        start(7);
        assert_eq!(place(), None, "something else plays");

        mpv.starting("/m/a.mp3", false, true, Some(queue(&[("a", 8), ("b", 9), ("c", 10)])));
        assert_eq!(place(), Some(("a".into(), 1, 3)), "before mpv's own word on it");
        // Late news of what played before: a file that began, and mpv having nothing to do.
        start(7);
        assert_eq!(place(), Some(("a".into(), 1, 3)));
        mpv.take_line(r#"{"event":"idle"}"#);
        assert!(!mpv.status().playing && place().is_none());
        start(8);
        assert!(mpv.status().playing && mpv.status().audio_only);
        assert_eq!(place(), Some(("a".into(), 1, 3)), "back with its first track");

        // b can't be played: mpv goes on to c by itself.
        start(9);
        mpv.take_line(r#"{"event":"end-file","reason":"error","playlist_entry_id":9}"#);
        start(10);
        assert_eq!(place(), Some(("c".into(), 3, 3)));
        // The end of the list; and a list that something else replaced says nothing any more.
        mpv.take_line(r#"{"event":"idle"}"#);
        assert_eq!(place(), None);
        mpv.starting("/m/video.mp4", false, false, None);
        start(10);
        assert_eq!(place(), None);
    }

    #[test]
    fn a_track_taken_out_while_it_is_heard_is_gone_after_it() {
        let mpv = MpvController::new();
        let mut q = queue(&[("x", 4), ("a", 5), ("b", 6)]);
        q.tracks[0].removed = true;
        mpv.starting("/m/x.mp3", false, true, Some(q));
        let start = |entry: u64| mpv.take_line(&json!({ "event": "start-file", "playlist_entry_id": entry }).to_string());
        assert!(start(4).is_empty());
        assert_eq!(start(5), vec![json!({ "command": ["playlist-remove", 0] })]);
        assert_eq!(mpv.status().playlist.map(|p| (p.track, p.position, p.count)), Some(("a".into(), 1, 2)));
        assert!(start(6).is_empty(), "only once");
    }

    #[test]
    fn a_track_taken_out_that_ends_during_the_change_is_gone_too() {
        let start = |mpv: &MpvController, entry: u64| mpv.take_line(&json!({ "event": "start-file", "playlist_entry_id": entry }).to_string());
        let place = |mpv: &MpvController| mpv.status().playlist.map(|p| (p.track, p.position, p.count));
        let changed = || {
            let mut q = queue(&[("x", 4), ("a", 7), ("b", 8)]);
            q.tracks[0].removed = true;
            q
        };
        // x ends while mpv is given a and b: a's start is told before the new list is in place.
        let mpv = MpvController::new();
        mpv.starting("/m/x.mp3", false, true, Some(queue(&[("x", 4), ("a", 5), ("b", 6)])));
        start(&mpv, 4);
        assert!(start(&mpv, 7).is_empty());
        assert!(mpv.follow_with(changed()), "mpv is told to forget it");
        assert_eq!(place(&mpv), Some(("a".into(), 1, 2)));
        assert!(start(&mpv, 8).is_empty(), "only once");

        // Still heard, or mpv's word that it began is still on its way: it stays until its end.
        for entry in [4, 3] {
            let mpv = MpvController::new();
            mpv.starting("/m/x.mp3", false, true, Some(queue(&[("w", 3), ("x", 4)])));
            start(&mpv, entry);
            assert!(!mpv.follow_with(changed()), "{entry}");
            assert_eq!(start(&mpv, 7), vec![json!({ "command": ["playlist-remove", 0] })]);
        }
    }

    #[test]
    fn a_playlist_says_which_files_it_skipped() {
        let mpv = MpvController::new();
        let told = Arc::new(AtomicU64::new(0));
        let n = Arc::clone(&told);
        mpv.on_change(move || drop(n.fetch_add(1, Ordering::SeqCst)));
        let end = |entry: u64, reason: &str| {
            mpv.take_line(&json!({ "event": "end-file", "playlist_entry_id": entry, "reason": reason }).to_string());
        };
        let skipped = || mpv.status().not_played.iter().map(|n| n.path.clone()).collect::<Vec<_>>();
        let given = |entry, path| mpv.files.lock().unwrap().given(entry, path);
        // mpv failed before its number for the file was known, and before that something older did.
        end(2, "error");
        end(4, "error");
        assert_eq!((skipped().len(), told.load(Ordering::SeqCst)), (0, 0));
        assert!(!given(3, "/m/a.mp3") && given(4, "/m/x.mp3") && !given(5, "/m/y.mp3") && !given(6, "/m/b.mp3"));
        assert_eq!(skipped(), ["/m/x.mp3"]);
        end(5, "error");
        end(5, "error");
        assert_eq!((skipped(), told.load(Ordering::SeqCst)), (vec!["/m/x.mp3".into(), "/m/y.mp3".into()], 1));
        // An old file's end is no news; once one of ours has played they are.
        end(1, "eof");
        assert_eq!(skipped().len(), 2);
        end(6, "eof");
        assert_eq!((skipped().len(), told.load(Ordering::SeqCst)), (0, 2));
    }

    #[tokio::test]
    async fn the_last_thing_asked_for_wins_whichever_runs_first() {
        let mpv = MpvController::new();
        // A song goes live, then Clear All, and the Stop gets to run first.
        let (song, clear) = (mpv.ask_for(), mpv.ask_for());
        mpv.stop(clear).await.unwrap();
        assert!(!mpv.play_tracks(song, &["/m/a.mp3".into()], false, 1).await.unwrap().playing);
        assert!(!mpv.play(song, "/m/a.mp4", false, false, 1).await.unwrap().playing);
        assert!(!mpv.play_queue(song, queue(&[("a", 1)]), 1).await.unwrap().playing);
        assert!(!mpv.is_running(), "not even started for it");
        // The other way round: a late Stop doesn't end what was started after it.
        let clear = mpv.ask_for();
        mpv.ask_for();
        mpv.starting("/m/b.mp3", false, true, None);
        assert!(mpv.stop(clear).await.unwrap().playing);
    }

    #[tokio::test]
    async fn the_end_of_a_fade_is_told_without_the_console_that_asked() {
        let mpv = MpvController::new();
        let told = Arc::new(AtomicU64::new(0));
        let (n, me) = (Arc::clone(&told), Arc::downgrade(&mpv));
        mpv.on_change(move || {
            assert!(!me.upgrade().unwrap().status().playing);
            n.fetch_add(1, Ordering::SeqCst);
        });
        mpv.starting("/m/a.mp3", false, true, None);
        mpv.fade(mpv.asked.load(Ordering::SeqCst), 100).await;
        assert_eq!(told.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_decoder_is_named_plainly() {
        assert_eq!(hwdec_name("  "), None);
        assert_eq!(hwdec_name(" dxva2-copy ").as_deref(), Some("dxva2-copy"));
        assert_eq!(hwdec_name("d3d11va,dxva2-copy").as_deref(), Some("d3d11va,dxva2-copy"));
        // Not an mpv option smuggled in through the value.
        assert_eq!(hwdec_name("no --vo=null"), None);
        assert_eq!(VideoDecoding::Auto.hwdec(), "auto-safe");
        assert_eq!(VideoDecoding::Software.hwdec(), "no");
        assert_eq!(VideoDecoding::Dxva2.hwdec(), if cfg!(windows) { "dxva2-copy" } else { "auto-safe" });
    }

    #[test]
    fn reads_the_device_list() {
        let list = json!([
            { "name": "wasapi/{0.0.0.00000000}.{a1}", "description": "Speakers (Realtek High Definition Audio)" },
            { "name": "auto", "description": "Autoselect device" },
            { "name": "wasapi/{0.0.0.00000000}.{b2}", "description": "  Speakers (USB Audio CODEC) " },
            { "name": "", "description": "nameless" },
            { "description": "no name" },
            { "name": "wasapi/{0.0.0.00000000}.{a1}", "description": "twice" },
            { "name": "openal" }
        ]);
        assert_eq!(
            parse_device_list(&list),
            vec![
                dev("auto", "Autoselect device"),
                dev("wasapi/{0.0.0.00000000}.{a1}", "Speakers (Realtek High Definition Audio)"),
                dev("wasapi/{0.0.0.00000000}.{b2}", "Speakers (USB Audio CODEC)"),
                dev("openal", ""),
            ]
        );
        assert!(parse_device_list(&Value::Null).is_empty());
        assert!(parse_device_list(&json!({ "name": "auto" })).is_empty());
    }

    #[test]
    fn explains_a_missing_visual_cpp_runtime() {
        // Windows' own exit code for "a DLL is missing", seen as a signed 32-bit number.
        let msg = vc_runtime_problem(Some(-1073741515), &[]).unwrap();
        assert!(msg.contains("Microsoft Visual C++ Redistributable (x64)") && msg.contains("vc_redist.x64.exe"), "{msg}");
        let msg = vc_runtime_problem(Some(1), &["VCRUNTIME140_1.dll"]).unwrap();
        assert!(msg.contains("VCRUNTIME140_1.dll not found"), "{msg}");
        assert_eq!(vc_runtime_problem(Some(1), &[]), None, "some other failure");
        assert_eq!(vc_runtime_problem(None, &[]), None);
        if !cfg!(windows) {
            assert!(missing_vc_runtime(Path::new("/usr/bin/mpv")).is_empty(), "only a Windows question");
        }
    }

    #[test]
    fn falls_back_to_auto_when_the_device_is_gone() {
        let usb = "wasapi/{0.0.0.00000000}.{b2}";
        let plugged = vec![dev("auto", "Autoselect device"), dev(usb, "Speakers (USB Audio CODEC)")];
        assert_eq!(choose_device("auto", &plugged), ("auto", false));
        assert_eq!(choose_device("", &[]), ("auto", false));
        assert_eq!(choose_device(usb, &plugged), (usb, false));
        // Unplugged: the system default, and the status says so.
        assert_eq!(choose_device(usb, &plugged[..1]), ("auto", true));
        assert_eq!(choose_device(usb, &[]), ("auto", true));
    }

    #[tokio::test]
    async fn waits_for_its_own_answer() {
        use tokio::io::AsyncWriteExt;
        let (mut ours, theirs) = tokio::io::duplex(4096);
        ours.write_all(
            b"{\"event\":\"idle\"}\nnot json\n{\"data\":1,\"request_id\":6,\"error\":\"success\"}\n{\"data\":[{\"name\":\"auto\"}],\"request_id\":7,\"error\":\"success\"}\n",
        )
        .await
        .unwrap();
        assert_eq!(read_reply(theirs, 7).await.unwrap(), json!([{ "name": "auto" }]));

        let (mut ours, theirs) = tokio::io::duplex(4096);
        ours.write_all(b"{\"request_id\":3,\"error\":\"property unavailable\"}\n").await.unwrap();
        assert!(read_reply(theirs, 3).await.unwrap_err().to_string().contains("property unavailable"));

        let (mut ours, theirs) = tokio::io::duplex(4096);
        ours.write_all(b"{\"event\":\"idle\"}\n").await.unwrap();
        drop(ours);
        assert!(read_reply(theirs, 1).await.is_err(), "mpv went away");
    }
}
