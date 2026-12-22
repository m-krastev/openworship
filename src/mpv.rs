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
use std::sync::atomic::{AtomicU64, Ordering};
use crate::sync::Mutex;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

use crate::model::MpvStatus;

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
        let pid = std::process::id();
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

        Arc::new(Self {
            ipc_path,
            binary,
            child: Mutex::new(None),
            status: Mutex::new(status),
            audio_wanted: Mutex::new(AudioChoice { name: AUTO_DEVICE.to_string(), description: String::new() }),
            audio_applied: Mutex::new(None),
            next_request: AtomicU64::new(1),
        })
    }

    pub fn status(&self) -> MpvStatus {
        self.status.lock().unwrap().clone()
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

    async fn ensure_running(&self) -> Result<()> {
        let Some(binary) = self.binary.clone() else {
            anyhow::bail!("mpv was not found: the OpenWorship package has it next to the program ({PACKAGE_FILES})");
        };
        let needs_spawn = {
            let mut guard = self.child.lock().unwrap();
            match guard.as_mut() {
                Some(c) => c.try_wait().ok().flatten().is_some(),
                None => true,
            }
        };

        if needs_spawn {
            #[cfg(unix)]
            let _ = std::fs::remove_file(&self.ipc_path);

            // Not known for a new mpv (its mpv.conf may name one): the first check always sets it.
            *self.audio_applied.lock().unwrap() = None;
            let hwdec = format!("--hwdec={}", hwdec_choice(std::env::var("OPENWORSHIP_MPV_HWDEC").ok().as_deref()));
            #[cfg_attr(not(windows), allow(unused_mut))]
            let mut window: Vec<String> = Vec::new();
            #[cfg(windows)]
            if let Some(w) = crate::video_surface::handle() {
                window.push(format!("--wid={w}"));
            }
            let spawned = Command::new(&binary)
                .args(["--show-in-taskbar=no"].iter().filter(|_| cfg!(windows)))
                .args(&window)
                .args([
                    "--idle=yes",
                    "--no-terminal",
                    "--force-window=no",
                    &hwdec,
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
                if std::path::Path::new(&self.ipc_path).exists() {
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
                    let why = exit_problem(&binary, code.code());
                    tracing::warn!("{why}");
                    self.status.lock().unwrap().error = Some(why.clone());
                    *self.child.lock().unwrap() = None;
                    return Err(anyhow!(why));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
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
        }
        Ok(())
    }

    async fn send_ipc(&self, payload: Value) -> Result<()> {
        let mut line = serde_json::to_string(&payload)?;
        line.push('\n');

        #[cfg(unix)]
        {
            use tokio::net::UnixStream;
            let mut stream = UnixStream::connect(&self.ipc_path).await?;
            stream.write_all(line.as_bytes()).await?;
            stream.flush().await?;
        }
        #[cfg(windows)]
        {
            let mut client = open_pipe(&self.ipc_path).await?;
            client.write_all(line.as_bytes()).await?;
            client.flush().await?;
        }
        Ok(())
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

    /// Play `path`; videos open fullscreen on `screen` (1 = main screen).
    pub async fn play(&self, path: &str, loop_file: bool, audio_only: bool, screen: u32) -> Result<MpvStatus> {
        self.ensure_running().await?;
        // Before the file opens its audio output: the chosen device, or the default if it is gone.
        self.check_audio_device().await;
        let idx = screen.max(1) - 1;
        self.send_ipc(json!({ "command": ["set_property", "fs-screen", idx.to_string()] })).await.ok();
        self.send_ipc(json!({ "command": ["set_property", "screen", idx.to_string()] })).await.ok();
        self.send_ipc(json!({ "command": ["set_property", "fullscreen", true] })).await.ok();
        // A volume chosen before mpv was running hasn't reached it yet.
        let volume = self.status.lock().unwrap().volume;
        self.send_ipc(json!({ "command": ["set_property", "volume", volume] })).await.ok();
        self.send_ipc(json!({ "command": ["set_property", "vid", if audio_only { "no" } else { "auto" }] }))
            .await
            .ok();
        self.send_ipc(json!({ "command": ["set_property", "loop-file", if loop_file { "inf" } else { "no" }] }))
            .await
            .ok();
        self.send_ipc(json!({ "command": ["loadfile", path, "replace"] }))
            .await?;
        self.send_ipc(json!({ "command": ["set_property", "pause", false] }))
            .await
            .ok();

        let mut st = self.status.lock().unwrap();
        st.playing = true;
        st.paused = false;
        st.file = Some(path.to_string());
        st.loop_file = loop_file;
        Ok(st.clone())
    }

    /// A song's background audio: the tracks in order, sound only. `start_paused` is OpenLP's
    /// "Start background audio paused".
    pub async fn play_tracks(&self, tracks: &[String], start_paused: bool, screen: u32) -> Result<MpvStatus> {
        let Some((first, rest)) = tracks.split_first() else {
            return Ok(self.status());
        };
        self.play(first, false, true, screen).await?;
        for t in rest {
            self.send_ipc(json!({ "command": ["loadfile", t, "append"] })).await.ok();
        }
        if start_paused {
            self.send_ipc(json!({ "command": ["set_property", "pause", true] })).await.ok();
            self.status.lock().unwrap().paused = true;
        }
        Ok(self.status())
    }

    pub async fn toggle_pause(&self) -> Result<MpvStatus> {
        let paused = {
            let mut st = self.status.lock().unwrap();
            st.paused = !st.paused;
            st.paused
        };
        if self.status.lock().unwrap().available {
            let _ = self
                .send_ipc(json!({ "command": ["set_property", "pause", paused] }))
                .await;
        }
        Ok(self.status())
    }

    pub async fn stop(&self) -> Result<MpvStatus> {
        if self.status.lock().unwrap().available {
            let _ = self.send_ipc(json!({ "command": ["stop"] })).await;
        }
        let mut st = self.status.lock().unwrap();
        st.playing = false;
        st.paused = false;
        st.position = 0.0;
        Ok(st.clone())
    }

    pub async fn set_volume(&self, volume: f64) -> Result<MpvStatus> {
        let vol = volume.clamp(0.0, 130.0);
        if self.status.lock().unwrap().available {
            let _ = self
                .send_ipc(json!({ "command": ["set_property", "volume", vol] }))
                .await;
        }
        let mut st = self.status.lock().unwrap();
        st.volume = vol;
        Ok(st.clone())
    }

    pub async fn set_loop(&self, loop_file: bool) -> Result<MpvStatus> {
        if self.status.lock().unwrap().available {
            let _ = self
                .send_ipc(json!({
                    "command": ["set_property", "loop-file", if loop_file { "inf" } else { "no" }]
                }))
                .await;
        }
        let mut st = self.status.lock().unwrap();
        st.loop_file = loop_file;
        Ok(st.clone())
    }

    pub async fn seek(&self, seconds: f64) -> Result<MpvStatus> {
        if self.status.lock().unwrap().available {
            let _ = self
                .send_ipc(json!({ "command": ["seek", seconds, "relative"] }))
                .await;
        }
        Ok(self.status())
    }

    /// Smoothly fade audio volume from current level to 0 over `duration_ms`, then stop.
    pub async fn fade_out(&self, duration_ms: u64) -> Result<MpvStatus> {
        let start_vol = self.status().volume;
        let steps = 20u64;
        let step_ms = (duration_ms / steps).max(15);
        for i in 1..=steps {
            let v = start_vol * (1.0 - (i as f64 / steps as f64));
            let _ = self.set_volume(v).await;
            tokio::time::sleep(Duration::from_millis(step_ms)).await;
        }
        let _ = self.stop().await;
        // Restore volume ready for next playback
        self.set_volume(start_vol.max(80.0)).await
    }

    /// Smoothly fade audio volume up to `target_volume` over `duration_ms`.
    pub async fn fade_in(&self, duration_ms: u64, target_volume: f64) -> Result<MpvStatus> {
        let target = target_volume.clamp(0.0, 100.0);
        let steps = 20u64;
        let step_ms = (duration_ms / steps).max(15);
        for i in 0..=steps {
            let v = target * (i as f64 / steps as f64);
            let _ = self.set_volume(v).await;
            tokio::time::sleep(Duration::from_millis(step_ms)).await;
        }
        Ok(self.status())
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

/// mpv's video decoder: `auto-safe` (hardware decoding where mpv trusts it), unless
/// `OPENWORSHIP_MPV_HWDEC` names another, e.g. `dxva2-copy` for an old Intel GMA 4500 that has
/// DXVA2 but no Direct3D 11 video decoding, or `no` for software decoding.
fn hwdec_choice(env: Option<&str>) -> String {
    match env.map(str::trim) {
        Some(v) if !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ',')) => v.to_string(),
        _ => "auto-safe".to_string(),
    }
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
            other => Err(anyhow!("mpv answered: {}", other.unwrap_or("no result"))),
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

    #[test]
    fn hwdec_defaults_to_auto_safe_and_takes_a_plain_name() {
        assert_eq!(hwdec_choice(None), "auto-safe");
        assert_eq!(hwdec_choice(Some("  ")), "auto-safe");
        assert_eq!(hwdec_choice(Some("dxva2-copy")), "dxva2-copy");
        assert_eq!(hwdec_choice(Some("d3d11va,dxva2-copy")), "d3d11va,dxva2-copy");
        // Not an mpv option smuggled in through the value.
        assert_eq!(hwdec_choice(Some("no --vo=null")), "auto-safe");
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
