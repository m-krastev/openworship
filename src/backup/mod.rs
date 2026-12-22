//! Automatic daily backups of the OpenLP Data folder, into a folder chosen on this computer
//! (a MEGA, Dropbox or OneDrive folder carries them off the PC).
//!
//! When: once a day, at startup (after a short pause) if today's backup isn't there yet, every
//! 15 minutes after that (OpenWorship left running past midnight), and before OpenWorship's
//! first write to the songs, custom slides or themes each day ([`before_write`], called from
//! the stores). Nothing is written when nothing changed since the newest backup. "Back up now"
//! always writes one.
//!
//! The first write of the day waits only until today's backup has copied the small parts
//! (songs, custom slides, themes, settings: a second or two even on an old laptop), not for the
//! whole backup: the big parts (Bibles, song audio, theme pictures), which the console never
//! writes, are packed afterwards while the save goes on. So the backup always has the library
//! as it was before the day's first change, and a first-ever backup of a few hundred MB doesn't
//! hold a song save for its whole length.
//!
//! Backups run on a blocking thread (on Windows in background mode: low CPU and disk
//! priority), never on the async runtime, so the console and slides go on.

pub mod archive;
pub mod names;
pub mod restore;

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use crate::sync::Mutex;
use std::sync::{Arc, Condvar, OnceLock};
use std::time::{Duration, Instant};

use archive::{Manifest, Part};
use names::BackupName;

fn yes() -> bool {
    true
}
fn default_keep() -> u32 {
    30
}

/// The backup settings (part of AppSettings, changed only from the console on this computer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSettings {
    /// Automatic daily backups.
    #[serde(default = "yes")]
    pub auto: bool,
    /// Where they go; `None` = the default folder ([`default_folder`]).
    #[serde(default)]
    pub folder: Option<String>,
    /// How many of the newest backups to keep.
    #[serde(default = "default_keep")]
    pub keep: u32,
    /// Also keep the newest backup of each of the last 12 months.
    #[serde(default = "yes")]
    pub keep_monthly: bool,
    /// Include the themes' pictures and videos (big; only when they changed).
    #[serde(default = "yes")]
    pub theme_files: bool,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self { auto: true, folder: None, keep: default_keep(), keep_monthly: true, theme_files: true }
    }
}

pub const MAX_KEEP: u32 = 999;

/// `%LOCALAPPDATA%\OpenWorship\backups` on Windows, `~/Library/Application Support/OpenWorship/backups`
/// on macOS. `OPENWORSHIP_APP_DATA_DIR` replaces the OpenWorship app-data folder (tests).
pub fn default_folder() -> PathBuf {
    app_data_dir().join("backups")
}

fn app_data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("OPENWORSHIP_APP_DATA_DIR").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("OpenWorship")
}

/// The folder backups go to with these settings, and whether it is the default one.
pub fn folder_for(settings: &BackupSettings) -> (PathBuf, bool) {
    match settings.folder.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        Some(f) => {
            let p = PathBuf::from(f);
            let default = p == default_folder();
            (p, default)
        }
        None => (default_folder(), true),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LastResult {
    /// RFC 3339
    pub at: String,
    pub reason: String,
    /// "written", "unchanged", "exists", "failed"
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A known kind of failure the console can explain in the operator's language:
    /// "folder_missing", "disk_full".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pruned: Vec<String>,
}

#[derive(Default)]
struct Status {
    running: Option<String>,
    last: Option<LastResult>,
    /// The last automatic attempt failed (shown as a notice in the console).
    auto_error: Option<LastResult>,
    /// Today's backup is done (or nothing changed): nothing more to do until tomorrow.
    done_day: Option<NaiveDate>,
    /// After a failed automatic backup, don't try again before this (a missing MEGA folder
    /// must not slow every song save).
    retry_after: Option<DateTime<Local>>,
    /// A backup running today has copied the small parts already (see [`before_write`]).
    captured_day: Option<NaiveDate>,
}

/// What a backup run did.
#[derive(Debug, Clone)]
pub enum Outcome {
    Written { name: String, size: u64, seconds: f64, pruned: Vec<String> },
    /// Nothing changed since the newest backup.
    Unchanged,
    /// Today's backup is there already.
    Exists,
}

pub struct BackupService {
    data_dir: PathBuf,
    settings: Mutex<BackupSettings>,
    /// One backup or restore at a time.
    job: Mutex<()>,
    status: Mutex<Status>,
    /// Signalled when a backup has copied the small parts and when it ends.
    progress: Condvar,
}

/// One backup in the folder.
#[derive(Debug, Clone)]
pub struct Listed {
    pub name: BackupName,
    pub size: u64,
}

const RETRY_MINUTES: i64 = 30;

impl BackupService {
    pub fn new(data_dir: PathBuf, settings: BackupSettings) -> Arc<Self> {
        Arc::new(Self { data_dir, settings: Mutex::new(settings), job: Mutex::new(()), status: Mutex::default(), progress: Condvar::new() })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn settings(&self) -> BackupSettings {
        self.settings.lock().unwrap().clone()
    }

    pub fn set_settings(&self, s: BackupSettings) {
        let mut cur = self.settings.lock().unwrap();
        if cur.folder != s.folder || (!cur.auto && s.auto) {
            // A new folder (or backups switched back on): check it again now.
            let mut st = self.status.lock().unwrap();
            st.done_day = None;
            // Today's copy of the small parts is in the old folder: the next write backs up again.
            st.captured_day = None;
            st.retry_after = None;
            st.auto_error = None;
        }
        *cur = s;
    }

    pub fn is_running(&self) -> Option<String> {
        self.status.lock().unwrap().running.clone()
    }

    pub fn last_result(&self) -> Option<LastResult> {
        self.status.lock().unwrap().last.clone()
    }

    /// The failed automatic backup to tell the operator about, if any.
    pub fn notice(&self) -> Option<LastResult> {
        if !self.settings().auto {
            return None;
        }
        self.status.lock().unwrap().auto_error.clone()
    }

    pub fn retry_after(&self) -> Option<DateTime<Local>> {
        self.status.lock().unwrap().retry_after
    }

    pub fn done_today(&self) -> bool {
        self.status.lock().unwrap().done_day == Some(Local::now().date_naive())
    }

    /// The backups in `folder`, oldest first. Only names of our own pattern.
    pub fn list(folder: &Path) -> Result<Vec<Listed>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(folder).with_context(|| format!("{} could not be read", folder.display()))? {
            let Ok(e) = e else { continue };
            let Some(name) = e.file_name().to_str().and_then(names::parse) else { continue };
            let Ok(m) = e.metadata() else { continue };
            if m.is_file() {
                out.push(Listed { name, size: m.len() });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// The folder, ready to write to (the default one is created; a chosen one must be there:
    /// a missing MEGA folder or unplugged drive is an error, not a new empty folder).
    fn ready_folder(settings: &BackupSettings) -> Result<PathBuf> {
        let (folder, is_default) = folder_for(settings);
        if !folder.is_dir() {
            if is_default {
                std::fs::create_dir_all(&folder).with_context(|| format!("{} could not be created", folder.display()))?;
            } else {
                return Err(anyhow::Error::new(FolderMissing(folder)));
            }
        }
        Ok(folder)
    }

    /// A new installation: nothing to back up, and never was. (An empty library with backups in
    /// the folder is another matter: something is wrong, and the failure says so.)
    fn nothing_yet(&self, settings: &BackupSettings) -> bool {
        let parts = archive::collect(&self.data_dir, settings.theme_files);
        let empty = ![Part::Songs, Part::Bibles, Part::Themes].iter().any(|p| parts.contains_key(p));
        empty && Self::list(&folder_for(settings).0).map_or(true, |l| l.is_empty())
    }

    /// Run an automatic backup if today's is due. Returns at once when it isn't.
    pub fn ensure_today(&self, reason: &str) {
        let today = Local::now().date_naive();
        {
            let st = self.status.lock().unwrap();
            if st.done_day == Some(today) || st.retry_after.is_some_and(|t| Local::now() < t) {
                return;
            }
        }
        let settings = self.settings();
        if !settings.auto || self.nothing_yet(&settings) {
            return;
        }
        let _ = self.run(reason, false);
    }

    /// Back up now. `force`: even when nothing changed or today's backup exists (the button,
    /// the safety copy before a restore).
    pub fn run(&self, reason: &str, force: bool) -> Result<Outcome> {
        let _job = self.job.lock().unwrap_or_else(|e| e.into_inner());
        self.run_job(reason, force)
    }

    /// [`run`](Self::run) for a caller that holds `self.job` already.
    fn run_job(&self, reason: &str, force: bool) -> Result<Outcome> {
        let today = Local::now().date_naive();
        if !force && self.status.lock().unwrap().done_day == Some(today) {
            return Ok(Outcome::Exists);
        }
        self.status.lock().unwrap().running = Some(reason.to_string());
        let started = Instant::now();
        let result = self.run_locked(reason, force);
        let mut st = self.status.lock().unwrap();
        st.running = None;
        let now = Local::now();
        let mut last = LastResult {
            at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            reason: reason.to_string(),
            outcome: "failed",
            name: None,
            size: None,
            seconds: Some((started.elapsed().as_secs_f64() * 100.0).round() / 100.0),
            error: None,
            code: None,
            pruned: Vec::new(),
        };
        match &result {
            Ok(o) => {
                st.done_day = Some(today);
                st.retry_after = None;
                st.auto_error = None;
                match o {
                    Outcome::Written { name, size, pruned, .. } => {
                        last.outcome = "written";
                        last.name = Some(name.clone());
                        last.size = Some(*size);
                        last.pruned = pruned.clone();
                        tracing::info!("Backup written: {name} ({} KB, {:?})", size / 1024, started.elapsed());
                    }
                    Outcome::Unchanged => last.outcome = "unchanged",
                    Outcome::Exists => last.outcome = "exists",
                }
            }
            Err(e) => {
                // What it copied is not in any backup.
                st.captured_day = None;
                last.error = Some(format!("{e:#}"));
                last.code = error_code(e);
                tracing::warn!("Backup failed: {e:#}");
                if !force {
                    st.retry_after = Some(now + chrono::Duration::minutes(RETRY_MINUTES));
                    st.auto_error = Some(last.clone());
                }
            }
        }
        st.last = Some(last);
        drop(st);
        self.progress.notify_all();
        result
    }

    /// The small parts are copied: writes waiting in [`before_write`] may go on.
    fn mark_captured(&self) {
        self.status.lock().unwrap().captured_day = Some(Local::now().date_naive());
        self.progress.notify_all();
    }

    /// Nothing to wait for before a write: today's backup is done, or has the small parts
    /// already, or failed a moment ago (the write isn't held up by a missing backup folder).
    fn write_may_go_on(st: &Status) -> bool {
        let today = Local::now().date_naive();
        st.done_day == Some(today) || st.captured_day == Some(today) || st.retry_after.is_some_and(|t| Local::now() < t)
    }

    /// Wait (at most `limit`) until today's backup has the small parts as they are now,
    /// starting it on a background thread when none is running. See [`before_write`].
    pub fn before_write_wait(self: &Arc<Self>, limit: Duration) {
        if Self::write_may_go_on(&self.status.lock().unwrap()) || !self.settings().auto {
            return;
        }
        let mut st = self.status.lock().unwrap();
        // Set when the backup started here has ended.
        let mut ours: Option<Arc<std::sync::atomic::AtomicBool>> = None;
        let deadline = Instant::now() + limit;
        while !Self::write_may_go_on(&st) {
            if ours.as_ref().is_some_and(|d| d.load(std::sync::atomic::Ordering::SeqCst)) {
                // It ended without a backup (switched off meanwhile): nothing more to wait for.
                return;
            }
            if st.running.is_none() && ours.is_none() {
                // None running: the startup check hasn't come yet, or a "Back up now" failed.
                let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
                ours = Some(Arc::clone(&done));
                let svc = Arc::clone(self);
                std::thread::spawn(move || {
                    background_mode(true);
                    svc.ensure_today("before_write");
                    background_mode(false);
                    done.store(true, std::sync::atomic::Ordering::SeqCst);
                    svc.progress.notify_all();
                });
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::warn!("Today's backup is taking long: the change is saved without waiting for it");
                return;
            }
            st = self.progress.wait_timeout(st, left.min(Duration::from_secs(1))).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    fn run_locked(&self, reason: &str, force: bool) -> Result<Outcome> {
        let settings = self.settings();
        let folder = Self::ready_folder(&settings)?;
        remove_stale_temps(&folder);
        let backups = Self::list(&folder)?;
        let today = Local::now().date_naive();
        if !force && backups.iter().any(|b| b.name.date() == today) {
            return Ok(Outcome::Exists);
        }
        let previous = newest_manifest(&folder, &backups);
        if !force {
            if let Some((_, m)) = &previous {
                let parts = archive::collect(&self.data_dir, settings.theme_files);
                if archive::change_fingerprint(&parts) == m.change_fingerprint {
                    return Ok(Outcome::Unchanged);
                }
            }
        }
        let started = Instant::now();
        let taken: BTreeSet<String> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        let name = names::next_name(Local::now().naive_local(), &|n| taken.contains(n));
        let exists = |n: &str| names::parse(n).is_some() && folder.join(n).is_file();
        let written = archive::write_backup(&archive::Plan {
            data_dir: &self.data_dir,
            folder: &folder,
            final_name: name.file_name(),
            reason,
            theme_files: settings.theme_files,
            previous,
            exists: &exists,
            captured: &|| self.mark_captured(),
        })?;
        // Not right after the safety copy of a restore: the backup being restored stays.
        let pruned = if reason == "before_restore" {
            Vec::new()
        } else {
            prune(&folder, &settings).unwrap_or_else(|e| {
                tracing::warn!("{e:#}");
                Vec::new()
            })
        };
        Ok(Outcome::Written { name: written.name, size: written.size, seconds: started.elapsed().as_secs_f64(), pruned })
    }

    /// Restore `groups` from backup `name`: check it, make a safety backup of the current data,
    /// then put the parts back. Returns what changed (the caller reloads caches and settings).
    ///
    /// One job from start to end: no other restore (they share the scratch folder) and no
    /// backup runs in between, so the safety backup has exactly what the restore replaces.
    pub fn restore(&self, name: &str, groups: &[restore::Group]) -> Result<RestoreResult> {
        let _job = self.job.lock().unwrap_or_else(|e| e.into_inner());
        let settings = self.settings();
        let (folder, _) = folder_for(&settings);
        // Checked first: a damaged backup changes nothing, not even a safety copy.
        let staged = restore::prepare(&self.data_dir, &folder, name, groups)?;
        let safety = match self.run_job("before_restore", true)? {
            Outcome::Written { name, .. } => name,
            _ => return Err(anyhow!("The safety backup was not made")),
        };
        let (changed, errors, added) = restore::apply(&self.data_dir, &staged);
        let result = RestoreResult { safety_backup: safety, changed, errors, added, warnings: staged.warnings.clone(), settings: staged.settings.clone() };
        // The scratch folder goes while the job is still held.
        drop(staged);
        Ok(result)
    }
}

#[derive(Debug)]
pub struct RestoreResult {
    pub safety_backup: String,
    pub changed: Vec<Part>,
    pub errors: Vec<String>,
    /// Files that were not in the Data folder before.
    pub added: Vec<String>,
    pub warnings: Vec<restore::Warning>,
    pub settings: Option<crate::model::AppSettings>,
}

/// The chosen backup folder is not there (MEGA not running, drive unplugged).
#[derive(Debug)]
pub struct FolderMissing(pub PathBuf);
impl std::fmt::Display for FolderMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The backup folder {} is not there (is the drive connected, or the sync program running?)", self.0.display())
    }
}
impl std::error::Error for FolderMissing {}

fn error_code(e: &anyhow::Error) -> Option<&'static str> {
    if e.downcast_ref::<FolderMissing>().is_some() {
        return Some("folder_missing");
    }
    let full = e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(|io| {
        io.kind() == std::io::ErrorKind::StorageFull
            || matches!(io.raw_os_error(), Some(28) if cfg!(unix))
            || matches!(io.raw_os_error(), Some(39 | 112) if cfg!(windows))
    });
    full.then_some("disk_full")
}

/// The newest readable backup's manifest (a damaged newest one is passed over).
fn newest_manifest(folder: &Path, backups: &[Listed]) -> Option<(String, Manifest)> {
    backups.iter().rev().take(5).find_map(|b| {
        let n = b.name.file_name();
        restore::open(&folder.join(&n)).ok().map(|(_, m)| (n, m))
    })
}

/// Our own unfinished backups older than an hour (left by a crash): removed.
fn remove_stale_temps(folder: &Path) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
        if !names::is_own_temp(&n) {
            continue;
        }
        let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Delete backups beyond the retention rule: only files with our own name pattern, oldest
/// first, never one that a kept backup points to for its Bibles, song audio or theme pictures,
/// directly or through another backup it points to.
///
/// Nothing is deleted when any backup that stays (or that one that stays points to) can't be
/// read right now: a sync client or virus scanner holding it open must not make its holder
/// look unneeded. Pruning tries again after the next backup.
pub fn prune(folder: &Path, settings: &BackupSettings) -> Result<Vec<String>> {
    let backups = BackupService::list(folder)?;
    let names: Vec<BackupName> = backups.iter().map(|b| b.name.clone()).collect();
    let rule = names::Retention { keep: settings.keep.clamp(1, MAX_KEEP) as usize, monthly: settings.keep_monthly };
    let today = Local::now().date_naive();
    let protected = protected_holders(folder, &names, rule, today, &mut |p| restore::open(p).map(|(_, m)| m))?;
    let mut removed = Vec::new();
    for b in names::to_prune(&names, rule, today, &protected) {
        let n = b.file_name();
        debug_assert!(names::parse(&n).is_some());
        match std::fs::remove_file(folder.join(&n)) {
            Ok(()) => removed.push(n),
            Err(e) => tracing::warn!("Old backup {n} could not be deleted: {e}"),
        }
    }
    Ok(removed)
}

/// The backups that the kept ones need: every backup a kept one points to (`stored_in`), and
/// every one those point to, until nothing new turns up. Err when one of them can't be read.
fn protected_holders(
    folder: &Path,
    names: &[BackupName],
    rule: names::Retention,
    today: NaiveDate,
    read: &mut dyn FnMut(&Path) -> Result<Manifest>,
) -> Result<BTreeSet<String>> {
    let first = names::to_prune(names, rule, today, &BTreeSet::new());
    let existing: BTreeSet<String> = names.iter().map(BackupName::file_name).collect();
    let mut todo: Vec<String> = names.iter().filter(|n| !first.contains(n)).map(BackupName::file_name).collect();
    let mut seen: BTreeSet<String> = todo.iter().cloned().collect();
    let mut protected = BTreeSet::new();
    while let Some(n) = todo.pop() {
        let m = read(&folder.join(&n)).with_context(|| format!("old backups were not deleted: {n} could not be read"))?;
        for holder in m.parts.values().filter_map(|p| p.stored_in.clone()) {
            protected.insert(holder.clone());
            // A holder that is gone protects nothing further (a restore warns about it).
            if existing.contains(&holder) && seen.insert(holder.clone()) {
                todo.push(holder);
            }
        }
    }
    Ok(protected)
}

static HOOK: OnceLock<Arc<BackupService>> = OnceLock::new();

/// Make [`before_write`] back up through this service (once, at startup; tests never do).
pub fn install_hook(service: Arc<BackupService>) {
    let _ = HOOK.set(service);
}

/// Called before OpenWorship writes to the songs, custom slides or themes: the first write of
/// the day waits until today's backup has copied them as they are (a backup already running,
/// the startup one, or one started now on a background thread), so the backup has the library
/// as it was before the change. The big parts of that backup are packed after the write goes
/// on. Returns at once when today's backup is done or has them (every later write).
pub fn before_write() {
    let Some(s) = HOOK.get() else { return };
    let wait = || s.before_write_wait(Duration::from_secs(120));
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(wait),
        _ => wait(),
    }
}

/// Lower this thread's CPU and disk priority while a backup runs (Windows background mode).
#[cfg(windows)]
fn background_mode(on: bool) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const BEGIN: i32 = 0x0001_0000; // THREAD_MODE_BACKGROUND_BEGIN
    const END: i32 = 0x0002_0000; // THREAD_MODE_BACKGROUND_END
    unsafe {
        SetThreadPriority(GetCurrentThread(), if on { BEGIN } else { END });
    }
}
#[cfg(not(windows))]
fn background_mode(_on: bool) {}

/// Run a backup job on a blocking thread in background mode.
pub async fn run_in_background<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(move || {
        background_mode(true);
        let r = f();
        background_mode(false);
        r
    })
    .await
    .expect("backup thread")
}

/// Start the daily schedule (main only): a first check shortly after startup, then every 15
/// minutes.
pub fn start(service: Arc<BackupService>) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let mut reason = "startup";
        loop {
            let s = Arc::clone(&service);
            run_in_background(move || s.ensure_today(reason)).await;
            reason = "scheduled";
            tokio::time::sleep(std::time::Duration::from_secs(15 * 60)).await;
        }
    });
}

#[cfg(test)]
mod tests;
