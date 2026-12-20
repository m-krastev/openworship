use anyhow::Result;
use serde_json::{Value, json};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

use crate::model::MpvStatus;

pub struct MpvController {
    ipc_path: String,
    child: Mutex<Option<Child>>,
    status: Mutex<MpvStatus>,
}

impl MpvController {
    pub fn new() -> Arc<Self> {
        let available = is_mpv_installed();
        let pid = std::process::id();
        #[cfg(unix)]
        let ipc_path = format!("/tmp/openworship-mpv-{}.sock", pid);
        #[cfg(windows)]
        let ipc_path = format!(r"\\.\pipe\openworship-mpv-{}", pid);

        let mut status = MpvStatus::default();
        status.available = available;

        Arc::new(Self {
            ipc_path,
            child: Mutex::new(None),
            status: Mutex::new(status),
        })
    }

    pub fn status(&self) -> MpvStatus {
        self.status.lock().unwrap().clone()
    }

    async fn ensure_running(&self) -> Result<()> {
        if !self.status.lock().unwrap().available {
            anyhow::bail!("mpv executable not found in PATH");
        }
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

            let child = Command::new("mpv")
                .args([
                    "--idle=yes",
                    "--no-terminal",
                    "--force-window=no",
                    "--hwdec=auto-safe",
                    "--keep-open=no",
                    &format!("--input-ipc-server={}", self.ipc_path),
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            *self.child.lock().unwrap() = Some(child);

            // Give mpv a short moment to bind its IPC socket
            for _ in 0..20 {
                #[cfg(unix)]
                if std::path::Path::new(&self.ipc_path).exists() {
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

    pub async fn play(&self, path: &str, loop_file: bool, audio_only: bool) -> Result<MpvStatus> {
        self.ensure_running().await?;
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

fn is_mpv_installed() -> bool {
    std::process::Command::new("mpv")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
