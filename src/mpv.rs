use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

use crate::model::MpvStatus;

/// Official mpv builds OpenWorship can download for itself, pinned with GitHub's SHA-256 digests.
const MPV_VERSION: &str = "v0.42.0";
const MPV_DOWNLOADS: &[(&str, &str, &str, &str)] = &[
    // (os, arch, asset, sha256)
    ("windows", "x86_64", "mpv-v0.42.0-x86_64-pc-windows-msvc.zip", "8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef"),
    ("windows", "aarch64", "mpv-v0.42.0-aarch64-pc-windows-msvc.zip", "8e7d12a532dea783d891ee97eeee2c3c052be71e5644abad6dffb615396c035d"),
    ("macos", "aarch64", "mpv-v0.42.0-macos-15-arm.zip", "be1b8d2445e6880860869c080b8710dee189721f1fa4689840db6a2c10d7be69"),
    ("macos", "x86_64", "mpv-v0.42.0-macos-15-intel.zip", "2d2f34350ff844b6014c35f21ca142937275e19c0c673150a8564fcd2f3bfa14"),
];

fn download_asset() -> Option<(&'static str, &'static str)> {
    MPV_DOWNLOADS
        .iter()
        .find(|(os, arch, _, _)| *os == std::env::consts::OS && *arch == std::env::consts::ARCH)
        .map(|(_, _, asset, sha)| (*asset, *sha))
}

pub struct MpvController {
    ipc_path: String,
    binary: Mutex<Option<PathBuf>>,
    child: Mutex<Option<Child>>,
    status: Mutex<MpvStatus>,
}

impl MpvController {
    pub fn new() -> Arc<Self> {
        let binary = find_mpv();
        let pid = std::process::id();
        #[cfg(unix)]
        let ipc_path = format!("/tmp/openworship-mpv-{}.sock", pid);
        #[cfg(windows)]
        let ipc_path = format!(r"\\.\pipe\openworship-mpv-{}", pid);

        let mut status = MpvStatus::default();
        status.available = binary.is_some();
        status.path = binary.as_ref().map(|p| p.display().to_string());
        status.downloadable = download_asset().is_some();
        match &binary {
            Some(p) => tracing::info!("Using mpv at {}", p.display()),
            None => tracing::info!("mpv not found; media playback needs it (Media tab → Download mpv)"),
        }

        Arc::new(Self {
            ipc_path,
            binary: Mutex::new(binary),
            child: Mutex::new(None),
            status: Mutex::new(status),
        })
    }

    pub fn status(&self) -> MpvStatus {
        self.status.lock().unwrap().clone()
    }

    /// Download the official mpv build for this computer into OpenWorship's own folder
    /// (checked against its pinned SHA-256) and start using it.
    pub async fn download(&self) -> Result<MpvStatus> {
        let (asset, sha) = download_asset().ok_or_else(|| anyhow!("no mpv download for this platform; install mpv with the package manager"))?;
        let dir = managed_dir().ok_or_else(|| anyhow!("no folder for application data"))?;
        {
            let mut st = self.status.lock().unwrap();
            if st.downloading {
                return Ok(st.clone());
            }
            st.downloading = true;
            st.error = None;
        }
        let result = download_into(asset, sha, &dir).await;
        let mut st = self.status.lock().unwrap();
        st.downloading = false;
        let path = match result {
            Ok(p) => p,
            Err(e) => {
                st.error = Some(format!("{e:#}"));
                return Err(e);
            }
        };
        st.error = None;
        tracing::info!("Downloaded mpv {} to {}", MPV_VERSION, path.display());
        st.available = true;
        st.path = Some(path.display().to_string());
        *self.binary.lock().unwrap() = Some(path);
        Ok(st.clone())
    }

    async fn ensure_running(&self) -> Result<()> {
        let Some(binary) = self.binary.lock().unwrap().clone() else {
            anyhow::bail!("mpv was not found (Media tab → Download mpv)");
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

            let child = Command::new(&binary)
                .args([
                    "--idle=yes",
                    "--no-terminal",
                    "--force-window=no",
                    "--hwdec=auto-safe",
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
                .with_context(|| format!("starting {}", binary.display()))?;
            *self.child.lock().unwrap() = Some(child);

            // Give mpv a short moment to bind its IPC socket / pipe.
            for _ in 0..40 {
                #[cfg(unix)]
                if std::path::Path::new(&self.ipc_path).exists() {
                    break;
                }
                #[cfg(windows)]
                if tokio::net::windows::named_pipe::ClientOptions::new().open(&self.ipc_path).is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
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
            use tokio::net::windows::named_pipe::ClientOptions;
            let mut client = ClientOptions::new().open(&self.ipc_path)?;
            client.write_all(line.as_bytes()).await?;
            client.flush().await?;
        }
        Ok(())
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

/// Folder where OpenWorship keeps the mpv it downloads.
pub fn managed_dir() -> Option<PathBuf> {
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

/// Where to look for mpv, in order: OPENWORSHIP_MPV, next to the OpenWorship program (a
/// bundled copy), the copy OpenWorship downloaded, the usual install folders, then PATH.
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

fn find_mpv() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file() && runs(p))
}

fn runs(binary: &Path) -> bool {
    std::process::Command::new(binary)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

async fn download_into(asset: &str, sha: &str, dir: &Path) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let url = format!("https://github.com/mpv-player/mpv/releases/download/{MPV_VERSION}/{asset}");
    let client = reqwest::Client::builder().timeout(Duration::from_secs(600)).build()?;
    let resp = client.get(&url).send().await.with_context(|| format!("GET {url}"))?;
    if !resp.status().is_success() {
        return Err(anyhow!("{url} answered {}", resp.status()));
    }
    let bytes = resp.bytes().await?;
    let got = format!("{:x}", Sha256::digest(&bytes));
    if got != sha {
        return Err(anyhow!("mpv download {asset} has checksum {got}, expected {sha}"));
    }
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || unpack(&bytes, &dir)).await?
}

/// Unpack an mpv release zip into `dir`: the Windows zips hold mpv.exe and its DLL, the macOS
/// zips hold mpv.tar.gz with mpv.app. A fresh folder is filled and then swapped in.
fn unpack(bytes: &[u8], dir: &Path) -> Result<PathBuf> {
    let parent = dir.parent().ok_or_else(|| anyhow!("bad mpv folder"))?;
    std::fs::create_dir_all(parent)?;
    let staging = parent.join("mpv.download");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(name) = f.enclosed_name() else { continue };
        let out = staging.join(name);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut w = std::fs::File::create(&out)?;
        std::io::copy(&mut f, &mut w)?;
    }
    let tarball = staging.join("mpv.tar.gz");
    if tarball.exists() {
        let status = std::process::Command::new("tar")
            .arg("-xzf")
            .arg(&tarball)
            .arg("-C")
            .arg(&staging)
            .status()
            .context("running tar")?;
        if !status.success() {
            return Err(anyhow!("could not unpack mpv.tar.gz"));
        }
        let _ = std::fs::remove_file(&tarball);
    }
    let binary_in = |d: &Path| mpv_in(d).into_iter().find(|p| p.is_file());
    if binary_in(&staging).is_none() {
        return Err(anyhow!("the mpv download did not contain mpv"));
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::rename(&staging, dir)?;
    let binary = binary_in(dir).ok_or_else(|| anyhow!("mpv missing after unpacking"))?;
    if !runs(&binary) {
        return Err(anyhow!("the downloaded mpv does not start on this computer"));
    }
    Ok(binary)
}
