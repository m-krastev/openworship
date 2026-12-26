//! Network access: an optional password for the other devices on the church network.
//!
//! With no password set everything works as before (any device on the Wi-Fi may control
//! OpenWorship). With a password, a phone, tablet or other computer types it once and is then
//! remembered: the server gives it a random device token in a cookie that lasts until the
//! operator removes the device. The computer running OpenWorship (loopback) is never asked.
//!
//! What is kept, in `auth.json` in OpenWorship's own app-data folder (`%LOCALAPPDATA%\OpenWorship`
//! on Windows, never the OpenLP Data folder, which gets copied to other computers):
//! - the password as an Argon2id hash with a random salt (never the password itself);
//! - per device: a SHA-256 of its token (never the token), a label, created / last-seen times.
//!
//! Also here: one-time pairing codes for the console's QR code, the per-address limit on login
//! attempts, and the Host / Origin rules that stop other websites (and DNS rebinding) from using
//! the trust the server gives to this computer.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use crate::sync::Mutex;
use std::time::{Duration, Instant};

/// The device cookie's name.
pub const COOKIE: &str = "ow_device";
/// How long a pairing code from the console's QR code works.
pub const PAIR_TTL: Duration = Duration::from_secs(5 * 60);
/// Codes waiting to be used at once (each QR shown makes one; older ones are dropped).
const PAIR_MAX: usize = 8;
/// Failed logins from one address before it has to wait.
const FREE_FAILURES: u32 = 5;
/// The longest wait after many failed logins.
const MAX_LOCKOUT: Duration = Duration::from_secs(15 * 60);
/// Failed logins are forgotten this long after the last one.
const FAILURE_MEMORY: Duration = Duration::from_secs(60 * 60);
/// Last-seen times are saved at most this often per device (they change on every request).
const SEEN_SAVE_EVERY: chrono::TimeDelta = chrono::TimeDelta::seconds(60);

pub const MIN_PASSWORD: usize = 6;
pub const MAX_PASSWORD: usize = 200;
const MAX_LABEL: usize = 60;

/// Argon2id settings: OWASP's baseline (19 MiB, 2 passes, 1 lane). One check takes about 21 ms
/// on an Apple M5 Pro (release build); an old Core 2 Duo laptop needs roughly 10–20× that
/// (0.2–0.4 s), still well under a second.
const ARGON_M_KIB: u32 = 19 * 1024;
const ARGON_T: u32 = 2;
const ARGON_P: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug)]
struct PasswordHash {
    alg: String,
    m_kib: u32,
    t: u32,
    p: u32,
    salt: String,
    hash: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Device {
    pub id: String,
    pub label: String,
    /// SHA-256 of the device token, hex. The token itself is only in the device's cookie.
    #[serde(rename = "token_sha256")]
    token_hash: String,
    pub created: String,
    pub last_seen: String,
    #[serde(default)]
    pub last_ip: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Store {
    #[serde(default)]
    password: Option<PasswordHash>,
    /// Display, stage, OBS and chord pages open without logging in (read-only).
    #[serde(default = "yes")]
    allow_viewers: bool,
    /// The public page /lyrics is on (src/lyrics.rs).
    #[serde(default)]
    lyrics: bool,
    #[serde(default)]
    devices: Vec<Device>,
}

impl Default for Store {
    fn default() -> Self {
        Store { password: None, allow_viewers: true, lyrics: false, devices: Vec::new() }
    }
}

struct PairCode {
    hash: [u8; 32],
    expires: Instant,
}

struct Failures {
    count: u32,
    last: Instant,
    locked_until: Option<Instant>,
}

/// Who is asking, as far as network access goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    /// The computer running OpenWorship.
    Local,
    /// No password is set: the network is open, as before.
    Open,
    /// A logged-in device (its id).
    Device(String),
    /// A read-only screen (display, stage, OBS, chords) opened without logging in, while
    /// "Allow viewing screens without login" is on. Never allowed to change anything.
    Viewer,
    /// Nobody: a password is set and this request has no valid device cookie.
    None,
}

impl Access {
    pub fn allowed(&self) -> bool {
        !matches!(self, Access::None | Access::Viewer)
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Access::Local => "local",
            Access::Open => "open",
            Access::Device(_) => "device",
            Access::Viewer => "viewer",
            Access::None => "none",
        }
    }
}

pub struct Auth {
    path: Option<PathBuf>,
    store: Mutex<Store>,
    /// The file was there but could not be read: no device can log in until a new password is
    /// set on this computer (failing open would quietly unlock the network).
    unreadable: Mutex<bool>,
    pairing: Mutex<Vec<PairCode>>,
    failures: Mutex<HashMap<IpAddr, Failures>>,
    /// One password check at a time (each takes ~19 MiB and a CPU core for a moment; an old
    /// Core 2 Duo has only two cores, and the slides must go on).
    pub hashing: tokio::sync::Semaphore,
    /// Bumped whenever access may have been taken away (device removed, password set, viewing
    /// switched off): open WebSockets check again and close if they lost access.
    changed: tokio::sync::watch::Sender<u64>,
    writer: std::sync::Arc<Writer>,
    /// This computer's own names, lower case, for the Host check.
    own_names: Vec<String>,
}

/// OpenWorship's app-data folder: `%LOCALAPPDATA%\OpenWorship` on Windows,
/// `~/Library/Application Support/OpenWorship` on macOS. `OPENWORSHIP_APP_DATA_DIR` overrides it
/// (tests and trial runs use a scratch folder).
pub fn app_data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("OPENWORSHIP_APP_DATA_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    dirs::data_local_dir().map(|d| d.join("OpenWorship"))
}

/// Where the password and devices are kept. Unit tests keep them in memory unless the override
/// is set, so `cargo test` never writes into the real app-data folder.
pub fn default_store_path() -> Option<PathBuf> {
    if cfg!(test) && std::env::var_os("OPENWORSHIP_APP_DATA_DIR").is_none() {
        return None;
    }
    app_data_dir().map(|d| d.join("auth.json"))
}

fn now_text() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("the system's random number source failed");
    b
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Equal bytes, taking the same time wherever they differ.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn argon(m_kib: u32, t: u32, p: u32) -> Option<argon2::Argon2<'static>> {
    let params = argon2::Params::new(m_kib, t, p, Some(32)).ok()?;
    Some(argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params))
}

fn hash_password(password: &str) -> PasswordHash {
    let salt: [u8; 16] = random();
    let mut out = [0u8; 32];
    argon(ARGON_M_KIB, ARGON_T, ARGON_P)
        .expect("fixed Argon2 settings are valid")
        .hash_password_into(password.as_bytes(), &salt, &mut out)
        .expect("Argon2 accepts a 16-byte salt");
    PasswordHash {
        alg: "argon2id".into(),
        m_kib: ARGON_M_KIB,
        t: ARGON_T,
        p: ARGON_P,
        salt: STANDARD.encode(salt),
        hash: STANDARD.encode(out),
    }
}

fn verify_password(stored: &PasswordHash, password: &str) -> bool {
    if stored.alg != "argon2id" {
        return false;
    }
    let (Ok(salt), Ok(want)) = (STANDARD.decode(&stored.salt), STANDARD.decode(&stored.hash)) else {
        return false;
    };
    // Refuse settings that would make one check slow (a tampered file must not hang the server).
    if want.len() != 32 || stored.m_kib > 256 * 1024 || stored.t > 16 || stored.p > 8 {
        return false;
    }
    let Some(a) = argon(stored.m_kib, stored.t, stored.p) else {
        return false;
    };
    let mut out = [0u8; 32];
    if a.hash_password_into(password.as_bytes(), &salt, &mut out).is_err() {
        return false;
    }
    ct_eq(&out, &want)
}

/// A readable name for a device from its browser's User-Agent ("Android phone · Chrome").
pub fn device_label(ua: &str) -> String {
    let has = |s: &str| ua.contains(s);
    let what = if has("OBS/") {
        "OBS"
    } else if has("iPhone") {
        "iPhone"
    } else if has("iPad") {
        "iPad"
    } else if has("Android") {
        if has("Mobile") { "Android phone" } else { "Android tablet" }
    } else if has("Windows") {
        "Windows PC"
    } else if has("CrOS") {
        "Chromebook"
    } else if has("Macintosh") || has("Mac OS X") {
        "Mac"
    } else if has("Linux") {
        "Linux PC"
    } else {
        "Device"
    };
    let browser = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        Some("Edge")
    } else if has("OPR/") {
        Some("Opera")
    } else if has("SamsungBrowser") {
        Some("Samsung Internet")
    } else if has("Firefox/") || has("FxiOS/") {
        Some("Firefox")
    } else if has("CriOS/") || has("Chrome/") {
        Some("Chrome")
    } else if has("Safari/") {
        Some("Safari")
    } else {
        None
    };
    match browser {
        Some(b) if what != "OBS" => format!("{what} · {b}"),
        _ => what.to_string(),
    }
}

/// A label as typed by the operator: trimmed, one line, not too long.
pub fn clean_label(s: &str) -> String {
    let one_line: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    one_line.trim().chars().take(MAX_LABEL).collect()
}

/// The device token in a request's Cookie header.
pub fn token_from_cookies(cookie_headers: &[&str]) -> Option<String> {
    cookie_headers
        .iter()
        .flat_map(|h| h.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// The Set-Cookie value for a new device token: permanent until the device is removed.
pub fn set_cookie(token: &str) -> String {
    // Ten years asked; Chrome keeps it 400 days, and the guard sends it again on every page a
    // logged-in device opens (src/auth_api.rs). HttpOnly: page scripts can't read it; SameSite=Strict: other sites' pages
    // can't make the browser send it. No `Secure`: OpenWorship is served over plain http.
    format!("{COOKIE}={token}; Path=/; Max-Age=315360000; HttpOnly; SameSite=Strict")
}

/// The Set-Cookie value that removes the device cookie.
pub fn clear_cookie() -> String {
    format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict")
}

/// The computer itself (also as an IPv4-mapped IPv6 address).
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback()),
    }
}

fn own_names() -> Vec<String> {
    let mut names = Vec::new();
    let mut add = |n: &str| {
        let n = n.trim().trim_end_matches('.').to_ascii_lowercase();
        if !n.is_empty() && !names.contains(&n) {
            names.push(n);
        }
    };
    let host = machine_name();
    if let Some(h) = host.as_deref() {
        add(h);
        let short = h.split('.').next().unwrap_or(h).to_string();
        add(&short);
        add(&format!("{short}.local"));
    }
    // Other names this computer is reached by (e.g. a name set up in the router), comma separated.
    if let Ok(extra) = std::env::var("OPENWORSHIP_ALLOWED_HOSTS") {
        for n in extra.split(',') {
            add(n);
        }
    }
    names
}

#[cfg(windows)]
fn machine_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(unix)]
fn machine_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname writes at most that many bytes.
    let r = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if r != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8(buf[..end].to_vec()).ok()
}

#[cfg(not(any(unix, windows)))]
fn machine_name() -> Option<String> {
    None
}

/// The host part of a Host header value (`[::1]:4317` → `::1`, `pc.local:4317` → `pc.local`).
fn host_part(host: &str) -> &str {
    let host = host.trim();
    if let Some(rest) = host.strip_prefix('[') {
        return rest.split(']').next().unwrap_or("");
    }
    match host.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    }
}

/// `scheme://host[:port]` of an Origin header, without a default port; None for "null" or junk.
fn origin_authority(origin: &str) -> Option<String> {
    let origin = origin.trim().to_ascii_lowercase();
    let (scheme, rest) = origin.split_once("://")?;
    if rest.is_empty() || rest.contains('/') {
        return None;
    }
    let default = match scheme {
        "http" => ":80",
        "https" => ":443",
        _ => return None,
    };
    Some(rest.strip_suffix(default).unwrap_or(rest).to_string())
}

fn strip_default_port(host: &str) -> String {
    let h = host.trim().to_ascii_lowercase();
    h.strip_suffix(":80").map(str::to_string).unwrap_or(h)
}

/// Writes auth.json: one write at a time, and an older copy never replaces a newer one.
struct Writer {
    path: Option<PathBuf>,
    /// The newest copy written so far.
    done: Mutex<u64>,
    seq: std::sync::atomic::AtomicU64,
}

impl Writer {
    fn write(&self, (seq, json): (u64, String)) -> std::io::Result<()> {
        let Some(path) = self.path.as_ref() else { return Ok(()) };
        let mut done = self.done.lock().unwrap();
        if seq <= *done {
            return Ok(());
        }
        // Temporary file (only for this user on Unix), fsync, rename tried again while a virus
        // scanner has the file open (src/atomic.rs).
        crate::atomic::write_private(path, json.as_bytes())?;
        *done = seq;
        Ok(())
    }
}

impl Auth {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut unreadable = false;
        let store = match path.as_ref().map(std::fs::read_to_string) {
            Some(Ok(text)) => match serde_json::from_str::<Store>(&text) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(
                        "Network access settings ({}) cannot be read ({e}): other devices cannot log in until a new password is set on this computer",
                        path.as_ref().unwrap().display()
                    );
                    unreadable = true;
                    Store { allow_viewers: false, ..Store::default() }
                }
            },
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!("Network access settings cannot be read ({e}): other devices cannot log in until a new password is set on this computer");
                unreadable = true;
                Store { allow_viewers: false, ..Store::default() }
            }
            _ => Store::default(),
        };
        let (changed, _) = tokio::sync::watch::channel(0);
        let path_for_writer = path.clone();
        Auth {
            path,
            store: Mutex::new(store),
            unreadable: Mutex::new(unreadable),
            pairing: Mutex::new(Vec::new()),
            failures: Mutex::new(HashMap::new()),
            hashing: tokio::sync::Semaphore::new(1),
            changed,
            writer: std::sync::Arc::new(Writer { path: path_for_writer, done: Mutex::new(0), seq: Default::default() }),
            own_names: own_names(),
        }
    }

    pub fn store_path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    pub fn password_set(&self) -> bool {
        *self.unreadable.lock().unwrap() || self.store.lock().unwrap().password.is_some()
    }

    /// auth.json was there but could not be read (see `open`).
    pub fn unreadable(&self) -> bool {
        *self.unreadable.lock().unwrap()
    }

    pub fn allow_viewers(&self) -> bool {
        self.store.lock().unwrap().allow_viewers
    }

    /// The public page /lyrics is on.
    pub fn lyrics(&self) -> bool {
        self.store.lock().unwrap().lyrics
    }

    pub fn set_lyrics(&self, on: bool) -> Result<(), String> {
        self.commit(false, |store| store.lyrics = on)
    }

    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn bump(&self) {
        self.changed.send_modify(|v| *v += 1);
    }

    /// What a request from `ip` with this device token may do.
    pub fn access(&self, ip: IpAddr, token: Option<&str>) -> Access {
        if is_local(ip) {
            return Access::Local;
        }
        if !self.password_set() {
            return Access::Open;
        }
        match token.and_then(|t| self.device_for(t, ip)) {
            Some(id) => Access::Device(id),
            None => Access::None,
        }
    }

    /// Does this device still have access (for open WebSockets after a change)?
    pub fn still_allowed(&self, access: &Access) -> bool {
        match access {
            Access::Local => true,
            Access::Open => !self.password_set(),
            Access::Device(id) => !self.password_set() || self.store.lock().unwrap().devices.iter().any(|d| &d.id == id),
            Access::Viewer => !self.password_set() || self.allow_viewers(),
            Access::None => !self.password_set(),
        }
    }

    /// The device a token belongs to; notes when it was last seen.
    fn device_for(&self, token: &str, ip: IpAddr) -> Option<String> {
        let raw = URL_SAFE_NO_PAD.decode(token).ok().filter(|b| b.len() == 32)?;
        let want = hex(&sha256(&raw));
        let mut store = self.store.lock().unwrap();
        // Compare with every device in constant time (no early exit).
        let mut found = None;
        for (i, d) in store.devices.iter().enumerate() {
            if ct_eq(d.token_hash.as_bytes(), want.as_bytes()) {
                found = Some(i);
            }
        }
        let d = &mut store.devices[found?];
        let now = chrono::Utc::now();
        let stale = chrono::DateTime::parse_from_rfc3339(&d.last_seen)
            .map(|t| now.signed_duration_since(t) > SEEN_SAVE_EVERY)
            .unwrap_or(true);
        let ip_text = ip.to_string();
        let id = d.id.clone();
        if stale || d.last_ip.as_deref() != Some(ip_text.as_str()) {
            d.last_seen = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            d.last_ip = Some(ip_text);
            let job = self.snapshot_for_writing(&store);
            drop(store);
            // Last-seen times are written on a blocking thread: a slow disk (or antivirus)
            // must not hold up the request.
            if let (Some(job), Ok(rt)) = (job, tokio::runtime::Handle::try_current()) {
                let writer = std::sync::Arc::clone(&self.writer);
                rt.spawn_blocking(move || {
                    if let Err(e) = writer.write(job) {
                        tracing::warn!("Cannot save network access settings: {e}");
                    }
                });
            }
        }
        Some(id)
    }

    fn snapshot_for_writing(&self, store: &Store) -> Option<(u64, String)> {
        self.path.as_ref()?;
        let seq = self.writer.seq.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        serde_json::to_string_pretty(store).ok().map(|json| (seq, json))
    }

    /// Change the stored settings and save them. The change is kept only when it reached the
    /// disk: a failed save (full disk, file locked) leaves memory as the file is, so a restart
    /// never quietly undoes what the operator was told had happened.
    ///
    /// While auth.json can't be read only a new password may replace it (`replace_unreadable`):
    /// anything else would overwrite the operator's password with an empty one and open the
    /// network. The unreadable file is copied aside first, never deleted.
    fn commit<R>(&self, replace_unreadable: bool, change: impl FnOnce(&mut Store) -> R) -> Result<R, String> {
        // Held across the write: no other change (or last-seen copy) can slip in between.
        let mut store = self.store.lock().unwrap();
        let unreadable = *self.unreadable.lock().unwrap();
        if unreadable && !replace_unreadable {
            return Err("The network access settings file cannot be read: set a new password first".into());
        }
        let mut next = store.clone();
        if unreadable {
            // Starting again from a file that could not be read: viewing stays on by default.
            next.allow_viewers = true;
        }
        let r = change(&mut next);
        if let Some(path) = self.path.as_ref() {
            if unreadable && path.exists() {
                let aside = path.with_extension(format!("broken-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S")));
                std::fs::copy(path, &aside).map_err(|e| format!("Cannot keep the unreadable file aside: {e}"))?;
            }
            if let Some(job) = self.snapshot_for_writing(&next) {
                self.writer.write(job).map_err(|e| format!("Cannot save: {e}"))?;
            }
        }
        *store = next;
        // A new password also ends the "file unreadable" lock-out.
        *self.unreadable.lock().unwrap() = false;
        Ok(r)
    }

    /// Sets (Some) or removes (None) the password. Devices stay logged in unless `logout_all`.
    /// Slow (Argon2): call from a blocking thread.
    pub fn set_password(&self, password: Option<&str>, logout_all: bool) -> Result<(), String> {
        let hash = match password {
            Some(p) => {
                let n = p.chars().count();
                if n < MIN_PASSWORD {
                    return Err(format!("The password needs at least {MIN_PASSWORD} characters"));
                }
                if n > MAX_PASSWORD {
                    return Err("The password is too long".into());
                }
                Some(hash_password(p))
            }
            None => None,
        };
        self.commit(true, |store| {
            store.password = hash;
            if logout_all {
                store.devices.clear();
            }
        })?;
        self.pairing.lock().unwrap().clear();
        self.bump();
        Ok(())
    }

    /// Checks the password (slow: Argon2; call from a blocking thread).
    pub fn check_password(&self, password: &str) -> bool {
        if *self.unreadable.lock().unwrap() {
            return false;
        }
        let stored = self.store.lock().unwrap().password.clone();
        match stored {
            Some(h) => verify_password(&h, password),
            None => false,
        }
    }

    /// A new logged-in device; returns its token (for the cookie only, never kept here).
    pub fn add_device(&self, label: &str, ip: IpAddr) -> Result<String, String> {
        let token: [u8; 32] = random();
        let now = now_text();
        let device = Device {
            id: uuid::Uuid::new_v4().to_string(),
            label: clean_label(label),
            token_hash: hex(&sha256(&token)),
            created: now.clone(),
            last_seen: now,
            last_ip: Some(ip.to_string()),
        };
        self.commit(false, |store| store.devices.push(device))?;
        Ok(URL_SAFE_NO_PAD.encode(token))
    }

    pub fn devices(&self) -> Vec<Device> {
        self.store.lock().unwrap().devices.clone()
    }

    pub fn rename_device(&self, id: &str, label: &str) -> Result<bool, String> {
        let label = clean_label(label);
        if label.is_empty() {
            return Err("The name is empty".into());
        }
        if !self.store.lock().unwrap().devices.iter().any(|d| d.id == id) {
            return Ok(false);
        }
        self.commit(false, |store| {
            if let Some(d) = store.devices.iter_mut().find(|d| d.id == id) {
                d.label = label;
            }
        })?;
        Ok(true)
    }

    /// Removes one device (Some(id)) or all of them (None). Their cookies stop working at once.
    pub fn remove_devices(&self, id: Option<&str>) -> Result<usize, String> {
        let gone = |store: &Store| store.devices.iter().filter(|d| id.is_none_or(|id| d.id == id)).count();
        if gone(&self.store.lock().unwrap()) == 0 {
            return Ok(0);
        }
        let removed = self.commit(false, |store| {
            let n = gone(store);
            store.devices.retain(|d| id.is_some_and(|id| d.id != id));
            n
        })?;
        self.bump();
        Ok(removed)
    }

    pub fn set_allow_viewers(&self, allow: bool) -> Result<(), String> {
        self.commit(false, |store| store.allow_viewers = allow)?;
        self.bump();
        Ok(())
    }

    /// A one-time code for the console's QR code (works once, for PAIR_TTL).
    pub fn new_pair_code(&self) -> String {
        let code: [u8; 16] = random();
        let mut codes = self.pairing.lock().unwrap();
        let now = Instant::now();
        codes.retain(|c| c.expires > now);
        while codes.len() >= PAIR_MAX {
            codes.remove(0);
        }
        codes.push(PairCode { hash: sha256(&code), expires: now + PAIR_TTL });
        URL_SAFE_NO_PAD.encode(code)
    }

    /// Uses up a pairing code: true once, for a code that is still valid.
    pub fn redeem_pair_code(&self, code: &str) -> bool {
        let Ok(raw) = URL_SAFE_NO_PAD.decode(code.trim()) else { return false };
        let h = sha256(&raw);
        let mut codes = self.pairing.lock().unwrap();
        let now = Instant::now();
        codes.retain(|c| c.expires > now);
        let mut hit = None;
        for (i, c) in codes.iter().enumerate() {
            if ct_eq(&c.hash, &h) {
                hit = Some(i);
            }
        }
        match hit {
            Some(i) => {
                codes.remove(i);
                true
            }
            None => false,
        }
    }

    #[cfg(test)]
    pub fn expire_pair_codes(&self) {
        for c in self.pairing.lock().unwrap().iter_mut() {
            c.expires = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Err(seconds to wait) when this address has failed too often.
    pub fn login_allowed(&self, ip: IpAddr) -> Result<(), u64> {
        let mut map = self.failures.lock().unwrap();
        let now = Instant::now();
        map.retain(|_, f| now.duration_since(f.last) < FAILURE_MEMORY);
        match map.get(&ip).and_then(|f| f.locked_until) {
            Some(until) if until > now => Err((until - now).as_secs().max(1)),
            _ => Ok(()),
        }
    }

    /// A wrong password from this address: after FREE_FAILURES, waits that double each time
    /// (1 s, 2 s, 4 s … up to 15 minutes).
    pub fn login_failed(&self, ip: IpAddr) -> Option<u64> {
        let mut map = self.failures.lock().unwrap();
        let now = Instant::now();
        if map.len() > 4096 {
            map.retain(|_, f| now.duration_since(f.last) < FAILURE_MEMORY);
        }
        let f = map.entry(ip).or_insert(Failures { count: 0, last: now, locked_until: None });
        f.count += 1;
        f.last = now;
        if f.count >= FREE_FAILURES {
            let exp = (f.count - FREE_FAILURES).min(20);
            let wait = Duration::from_secs(1u64 << exp).min(MAX_LOCKOUT);
            f.locked_until = Some(now + wait);
            Some(wait.as_secs())
        } else {
            None
        }
    }

    pub fn login_succeeded(&self, ip: IpAddr) {
        self.failures.lock().unwrap().remove(&ip);
    }

    /// Host header rule: an IP address, `localhost`, or this computer's own name. Anything else
    /// is a name some other DNS server chose to point here (DNS rebinding).
    pub fn host_allowed(&self, host: &str) -> bool {
        let h = host_part(host).to_ascii_lowercase();
        let h = h.trim_end_matches('.');
        if h.parse::<IpAddr>().is_ok() || h == "localhost" {
            return true;
        }
        self.own_names.iter().any(|n| n == h)
    }

    /// The names this computer answers to, beside its addresses and `localhost`.
    pub fn own_names(&self) -> &[String] {
        &self.own_names
    }

    /// Origin rule for state-changing requests: the page that sent it must come from this very
    /// address (same host and port as the request's Host).
    pub fn origin_matches(origin: &str, host: &str) -> bool {
        match origin_authority(origin) {
            Some(a) => a == strip_default_port(host),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_round_trip_and_timing() {
        let t0 = Instant::now();
        let h = hash_password("hallelujah");
        let hash_ms = t0.elapsed().as_millis();
        let t1 = Instant::now();
        assert!(verify_password(&h, "hallelujah"));
        let verify_ms = t1.elapsed().as_millis();
        assert!(!verify_password(&h, "Hallelujah"));
        assert_ne!(h.salt, hash_password("hallelujah").salt, "a new salt every time");
        eprintln!("argon2id hash {hash_ms} ms, verify {verify_ms} ms (debug builds are much slower)");
    }

    #[test]
    fn stored_file_keeps_only_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("auth.json");
        let a = Auth::open(Some(path.clone()));
        a.set_password(Some("secret-pass"), false).unwrap();
        let ip: IpAddr = "192.168.1.20".parse().unwrap();
        let token = a.add_device("iPhone · Safari", ip).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("secret-pass"));
        assert!(!text.contains(&token));
        // Reopened (a restart): the device is still logged in, the password still works.
        let b = Auth::open(Some(path.clone()));
        assert!(matches!(b.access(ip, Some(&token)), Access::Device(_)));
        assert!(b.check_password("secret-pass"));
        assert!(!b.check_password("wrong"));
    }

    #[test]
    fn unreadable_file_fails_closed_and_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.json");
        std::fs::write(&path, "{ not json").unwrap();
        let a = Auth::open(Some(path.clone()));
        let ip: IpAddr = "192.168.1.20".parse().unwrap();
        assert!(a.password_set());
        assert_eq!(a.access(ip, None), Access::None);
        assert!(!a.allow_viewers());
        a.set_password(Some("new-password"), false).unwrap();
        let aside: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("broken"))
            .collect();
        assert_eq!(aside.len(), 1, "the unreadable file was moved aside, not deleted");
        assert!(a.allow_viewers());
    }

    #[test]
    fn a_change_that_could_not_be_saved_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.json");
        let a = Auth::open(Some(path.clone()));
        a.set_password(Some("secret-pass"), false).unwrap();
        let ip: IpAddr = "192.168.1.20".parse().unwrap();
        let kept = a.add_device("Phone", ip).unwrap();
        // The file can't be replaced (here: a folder took its place; on Windows a sync client
        // holding it): every change fails and memory stays as the file was.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(path.join("blocked")).unwrap();
        assert!(a.add_device("Tablet", ip).is_err());
        assert_eq!(a.devices().len(), 1);
        assert!(a.set_allow_viewers(false).is_err());
        assert!(a.allow_viewers());
        let id = a.devices()[0].id.clone();
        assert!(a.rename_device(&id, "Renamed").is_err());
        assert_eq!(a.devices()[0].label, "Phone");
        assert!(a.remove_devices(None).is_err());
        assert!(matches!(a.access(ip, Some(&kept)), Access::Device(_)), "still logged in");
        assert!(a.set_password(Some("another-pass"), false).is_err());
        assert!(a.check_password("secret-pass") && !a.check_password("another-pass"));
        assert!(a.set_password(None, false).is_err());
        assert!(a.password_set());
    }

    #[test]
    fn only_a_new_password_replaces_an_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.json");
        std::fs::write(&path, "{ not json").unwrap();
        let a = Auth::open(Some(path.clone()));
        // Switching viewing on (or anything else) would save an empty store over the
        // operator's password and open the network.
        assert!(a.set_allow_viewers(true).is_err());
        assert!(a.password_set());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn labels_from_user_agents() {
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
        assert_eq!(device_label(iphone), "iPhone · Safari");
        let android = "Mozilla/5.0 (Linux; Android 14; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Mobile Safari/537.36";
        assert_eq!(device_label(android), "Android phone · Chrome");
        let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36 Edg/120.0";
        assert_eq!(device_label(edge), "Windows PC · Edge");
        assert_eq!(device_label(""), "Device");
        assert_eq!(clean_label("  a\nb  "), "a b");
    }

    #[test]
    fn host_and_origin_rules() {
        let a = Auth::open(None);
        for ok in ["127.0.0.1:4317", "192.168.88.10:4317", "[::1]:4317", "localhost:4317", "LOCALHOST", "10.0.0.5"] {
            assert!(a.host_allowed(ok), "{ok}");
        }
        for bad in ["evil.example.com:4317", "127.0.0.1.nip.io:4317", "attacker.localhost.com"] {
            assert!(!a.host_allowed(bad), "{bad}");
        }
        if let Some(n) = machine_name() {
            assert!(a.host_allowed(&format!("{n}:4317")));
        }
        assert!(Auth::origin_matches("http://127.0.0.1:4317", "127.0.0.1:4317"));
        assert!(Auth::origin_matches("http://192.168.88.10:4317", "192.168.88.10:4317"));
        assert!(Auth::origin_matches("http://PC.local", "pc.local:80"));
        assert!(!Auth::origin_matches("http://localhost:4317", "127.0.0.1:4317"));
        assert!(!Auth::origin_matches("http://127.0.0.1:5173", "127.0.0.1:4317"));
        assert!(!Auth::origin_matches("https://evil.example.com", "127.0.0.1:4317"));
        assert!(!Auth::origin_matches("null", "127.0.0.1:4317"));
        assert!(!Auth::origin_matches("file://", "127.0.0.1:4317"));
    }

    #[test]
    fn cookies() {
        assert_eq!(token_from_cookies(&["a=1; ow_device=abc; b=2"]).as_deref(), Some("abc"));
        assert_eq!(token_from_cookies(&["x=1", "ow_device=zz"]).as_deref(), Some("zz"));
        assert_eq!(token_from_cookies(&["ow_device="]), None);
        assert!(set_cookie("t").contains("HttpOnly") && set_cookie("t").contains("SameSite=Strict"));
    }
}
