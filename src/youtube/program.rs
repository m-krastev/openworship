//! yt-dlp and the JavaScript runtime it needs for YouTube: finding them on this computer, and
//! getting them when the operator presses the button in Settings.
//!
//! Looked for: `OPENWORSHIP_YTDLP`, OpenWorship's own copy in its app-data folder (the button puts
//! it there), next to the OpenWorship program, the PATH.
//!
//! Fetched: the newest yt-dlp from its own GitHub release, checked against that release's
//! SHA2-256SUMS, and QuickJS-NG, a small JavaScript runtime, in the version and with the SHA-256
//! below. Both are written beside their place, checked, tried, and only then put there.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use reqwest::{Client, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::process;
use crate::sync::Mutex;

/// Older ones get nothing from YouTube any more: since August 2026 it turns away the client they
/// speak as.
const OLDEST: Version = (2026, 8, 19, 0);
/// The first start after a download is slow: a virus scanner reads all of it.
const START: Duration = Duration::from_secs(120);

const API: &str = "https://api.github.com";
const FILES: &str = "https://github.com";
/// The answer about a release, and its list of checksums.
const MAX_TEXT: usize = 4 * 1024 * 1024;
const MAX_PROGRAM: u64 = 150 * 1024 * 1024;

const QJS_VERSION: &str = "v0.19.0";

/// This system's files: yt-dlp's name, QuickJS-NG's name and SHA-256, and how much both are, in MB.
struct Files {
    ytdlp: &'static str,
    qjs: &'static str,
    qjs_sha256: &'static str,
    megabytes: u32,
}

const WANTED: Option<Files> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some(Files {
        ytdlp: "yt-dlp.exe",
        qjs: "qjs-windows-x86_64.exe",
        qjs_sha256: "b1315b129faab4fd7fa466946289f33446917476e86cbb5ad523124318e6628c",
        megabytes: 26,
    })
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some(Files {
        ytdlp: "yt-dlp_macos",
        qjs: "qjs-darwin-arm64",
        qjs_sha256: "7d5cb645b74e3c3f69b5b3b1c0467851d8d6e597c6edff12f60492a5af09e662",
        megabytes: 40,
    })
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some(Files {
        ytdlp: "yt-dlp_macos",
        qjs: "qjs-darwin-x86_64",
        qjs_sha256: "e1238931b00aa6957cd47d87708d01004c316be42e35bc973e54b519f75ea0a1",
        megabytes: 40,
    })
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(Files {
        ytdlp: "yt-dlp_linux",
        qjs: "qjs-linux-x86_64",
        qjs_sha256: "a3ccc5e977de30b9441a9100fa07479f2e307330d9df6cd62dec0ea7e14393cb",
        megabytes: 45,
    })
} else {
    None
};

type Version = (u32, u32, u32, u32);

/// yt-dlp's versions are dates, sometimes with a number after them ("2026.12.12", "2026.10.26.1").
fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| {
        let digits = !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| p.parse().ok()).flatten()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??, parts.next().unwrap_or(Some(0))?);
    (parts.next().is_none() && version.0 >= 2021).then_some(version)
}

pub fn too_old(version: &str) -> bool {
    parse_version(version).is_none_or(|v| v < OLDEST)
}

fn file_name(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

pub struct Programs {
    /// OpenWorship's own copies.
    home: PathBuf,
    /// OPENWORSHIP_YTDLP: this one, and none of those installed on the computer.
    chosen: Option<PathBuf>,
    /// Next to the OpenWorship program, and the PATH.
    elsewhere: Vec<PathBuf>,
    /// What `--version` said, for the file as it was then: the program takes seconds to start.
    versions: Mutex<HashMap<PathBuf, (Option<SystemTime>, u64, String)>>,
}

impl Programs {
    pub fn here(home: PathBuf) -> Self {
        let chosen = std::env::var_os("OPENWORSHIP_YTDLP").filter(|p| !p.is_empty()).map(PathBuf::from);
        let mut elsewhere: Vec<PathBuf> = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())).into_iter().collect();
        // Unit tests use what they bring, not what this computer has.
        if !cfg!(test) {
            // Not a relative entry: that would be whatever folder OpenWorship was started in.
            elsewhere.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| d.is_absolute()));
            if cfg!(target_os = "macos") {
                // A program started from the Finder doesn't get the shell's PATH.
                elsewhere.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
            }
        }
        Self { home, chosen, elsewhere, versions: Mutex::default() }
    }

    /// For tests: these and no others.
    #[cfg(test)]
    pub fn only(home: PathBuf, chosen: PathBuf, elsewhere: Vec<PathBuf>) -> Self {
        Self { home, chosen: Some(chosen), elsewhere, versions: Mutex::default() }
    }

    /// What the operator chose (options.rs), kept beside the programs.
    pub fn settings(&self) -> PathBuf {
        self.home.join("settings.json")
    }

    fn own(&self, name: &str) -> PathBuf {
        self.home.join(file_name(name))
    }

    fn installed(&self, name: &str) -> Option<PathBuf> {
        self.elsewhere.iter().map(|d| d.join(file_name(name))).find(|p| p.is_file())
    }

    pub fn ytdlp(&self) -> Option<PathBuf> {
        let first = self.chosen.clone().into_iter().chain([self.own("yt-dlp")]).find(|p| p.is_file());
        first.or_else(|| if self.chosen.is_some() { None } else { self.installed("yt-dlp") })
    }

    /// Never fetched, only used when it is here (src/youtube/mod.rs, `put_together`).
    pub fn ffmpeg(&self) -> Option<PathBuf> {
        self.installed("ffmpeg")
    }

    /// For yt-dlp's `--js-runtimes`: those that are here; it takes the best of them that it supports.
    pub fn runtimes(&self) -> Vec<String> {
        let qjs = Some(self.own("qjs")).filter(|p| p.is_file()).or_else(|| self.installed("qjs"));
        let found = [("deno", self.installed("deno")), ("quickjs", qjs)];
        found.into_iter().filter_map(|(name, p)| Some(format!("{name}:{}", p?.display()))).collect()
    }

    pub async fn version(&self, program: &Path) -> Option<String> {
        let meta = std::fs::metadata(program).ok()?;
        let (time, len) = (meta.modified().ok(), meta.len());
        if let Some((t, l, v)) = self.versions.lock().unwrap().get(program) {
            if (*t, *l) == (time, len) {
                return Some(v.clone());
            }
        }
        let version = ask_version(program).await?;
        self.versions.lock().unwrap().insert(program.to_path_buf(), (time, len, version.clone()));
        Some(version)
    }
}

/// The first line a program prints.
async fn first_line(program: &Path, args: &[&str]) -> Option<String> {
    let mut said = None;
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    process::run(program, &args, program.parent()?, START, |line| {
        said.get_or_insert_with(|| String::from_utf8_lossy(line).trim().to_string());
        Ok(())
    })
    .await
    .map_err(|e| tracing::warn!("{}: {e:?}", program.display()))
    .ok()?;
    said
}

async fn ask_version(program: &Path) -> Option<String> {
    first_line(program, &["--ignore-config", "--version"]).await.filter(|v| parse_version(v).is_some())
}

// --- Getting them ---

/// Where from.
pub struct Source {
    api: String,
    files: String,
    qjs_sha256: String,
}

impl Source {
    /// OPENWORSHIP_YTDLP_RELEASES: another server than GitHub, with the runtime it has in
    /// OPENWORSHIP_QJS_SHA256; for the browser tests, and only in a program built for testing.
    pub fn here() -> Self {
        let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty() && cfg!(debug_assertions));
        let sum = set("OPENWORSHIP_QJS_SHA256").unwrap_or_else(|| WANTED.map_or("", |w| w.qjs_sha256).into());
        match set("OPENWORSHIP_YTDLP_RELEASES") {
            Some(at) => Self { api: at.clone(), files: at, qjs_sha256: sum },
            None => Self { api: API.into(), files: FILES.into(), qjs_sha256: sum },
        }
    }
}

#[cfg(test)]
impl Source {
    pub fn at(server: &str, qjs_sha256: &str) -> Self {
        Self { api: server.into(), files: server.into(), qjs_sha256: qjs_sha256.into() }
    }
}

#[cfg(test)]
pub fn asset_names() -> Option<(&'static str, &'static str)> {
    WANTED.map(|w| (w.ytdlp, w.qjs))
}

/// How much is fetched, for the button. None: there is nothing for this system.
pub fn megabytes() -> Option<u32> {
    WANTED.map(|w| w.megabytes)
}

fn why(e: reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "slow"
    } else if e.is_connect() || e.is_body() || e.is_decode() {
        "offline"
    } else {
        "bad_answer"
    }
}

fn disk(e: std::io::Error) -> &'static str {
    tracing::warn!("Could not save a program for YouTube: {e}");
    if e.kind() == std::io::ErrorKind::StorageFull { "disk_full" } else { "not_saved" }
}

/// GitHub sends a file from another address of its own; nobody else's is followed.
fn github(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    url.scheme() == "https" && (host == "github.com" || host == "api.github.com" || host.ends_with(".githubusercontent.com"))
}

fn client() -> Result<Client, &'static str> {
    Client::builder()
        .user_agent(concat!("OpenWorship/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|a| if a.previous().len() <= 5 && github(a.url()) { a.follow() } else { a.stop() }))
        .build()
        .map_err(|_| "bad_answer")
}

async fn open(client: &Client, url: &str) -> Result<reqwest::Response, &'static str> {
    let resp = client.get(url).send().await.map_err(why)?;
    match resp.status().as_u16() {
        200 => Ok(resp),
        403 | 429 => Err("rate_limited"),
        _ => Err("bad_answer"),
    }
}

async fn text(client: &Client, url: &str) -> Result<Vec<u8>, &'static str> {
    let mut resp = open(client, url).await?;
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(why)? {
        if body.len() + chunk.len() > MAX_TEXT {
            return Err("bad_answer");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// The SHA-256 of `name` in a SHA2-256SUMS file ("<hex>  <name>").
fn listed_sum(sums: &[u8], name: &str) -> Option<String> {
    let sum = std::str::from_utf8(sums).ok()?.lines().find_map(|l| {
        let (sum, file) = l.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then_some(sum)
    })?;
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sum.to_ascii_lowercase())
}

/// A file that is not in place yet; gone again unless it gets there.
struct New(PathBuf);
impl Drop for New {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Fetch `url` to `path`, which exists afterwards only if it is what `sum` says.
async fn fetch(client: &Client, url: &str, path: PathBuf, sum: &str, progress: &mut (dyn FnMut(u64, u64) + Send)) -> Result<New, &'static str> {
    let mut resp = open(client, url).await?;
    let total = resp.content_length().unwrap_or(0);
    let new = New(path);
    let mut file = std::fs::File::create(&new.0).map_err(disk)?;
    let (mut hash, mut got) = (Sha256::new(), 0u64);
    while let Some(chunk) = resp.chunk().await.map_err(why)? {
        got += chunk.len() as u64;
        if got > MAX_PROGRAM {
            return Err("bad_answer");
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(disk)?;
        progress(got, total);
    }
    file.sync_all().map_err(disk)?;
    if format!("{:x}", hash.finalize()) != sum {
        tracing::warn!("{url}: not what its checksum says");
        return Err("bad_checksum");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o755)).map_err(disk)?;
    }
    Ok(new)
}

fn same(path: &Path, sum: &str) -> bool {
    crate::db::media::sha256_file(path).is_ok_and(|s| s == sum)
}

fn put(new: New, place: &Path) -> Result<(), &'static str> {
    crate::atomic::rename_retrying(&new.0, place).map_err(disk)?;
    crate::atomic::sync_dir(place.parent().unwrap_or(place));
    Ok(())
}

impl Programs {
    /// Get the newest yt-dlp, and the runtime, where OpenWorship's own copies aren't those already.
    /// `progress`: the bytes so far of the one being fetched, and all of them.
    pub async fn get(&self, from: &Source, progress: &mut (dyn FnMut(u64, u64) + Send)) -> Result<(), &'static str> {
        #[derive(Deserialize)]
        struct Release {
            tag_name: String,
        }
        let wanted = WANTED.ok_or("unsupported")?;
        std::fs::create_dir_all(&self.home).map_err(disk)?;
        let client = client()?;

        let answer = text(&client, &format!("{}/repos/yt-dlp/yt-dlp/releases/latest", from.api)).await?;
        let tag = serde_json::from_slice::<Release>(&answer).map_err(|_| "bad_answer")?.tag_name;
        parse_version(&tag).ok_or("bad_answer")?;
        let release = format!("{}/yt-dlp/yt-dlp/releases/download/{tag}", from.files);
        let sum = listed_sum(&text(&client, &format!("{release}/SHA2-256SUMS")).await?, wanted.ytdlp).ok_or("bad_answer")?;
        let place = self.own("yt-dlp");
        if !same(&place, &sum) {
            let new = fetch(&client, &format!("{release}/{}", wanted.ytdlp), self.own("yt-dlp.new"), &sum, progress).await?;
            ask_version(&new.0).await.ok_or("cannot_run")?;
            put(new, &place)?;
        }

        let place = self.own("qjs");
        if !same(&place, &from.qjs_sha256) {
            let url = format!("{}/quickjs-ng/quickjs/releases/download/{QJS_VERSION}/{}", from.files, wanted.qjs);
            let new = fetch(&client, &url, self.own("qjs.new"), &from.qjs_sha256, progress).await?;
            first_line(&new.0, &["-e", "console.log(6*7)"]).await.filter(|said| said == "42").ok_or("cannot_run")?;
            put(new, &place)?;
        }
        Ok(())
    }
}
