//! Making one backup file: what goes in, consistent copies of the databases, and writing the
//! zip so that a sync client never sees half of it.
//!
//! The zip mirrors OpenLP's Data folder (`songs/songs.sqlite`, `themes/<name>/<name>.json`, …),
//! so it can also be unpacked by hand into a Data folder. `manifest.json` says what is in it.
//!
//! Bibles, song audio and theme pictures/videos are big and rarely change: a backup holds them
//! only when they changed since the previous backup (or the backup that held them is gone).
//! Otherwise the manifest names the backup that holds them (`stored_in`), and pruning keeps
//! that one.

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The parts of the Data folder a backup holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// songs/songs.sqlite, openworship_arrangements.json, openworship_pco_links.json,
    /// openworship_slide_items.json
    /// openworship_favourites.json, openworship_slide_notes.json
    Songs,
    /// songs/audio/** (songs' linked audio files)
    SongAudio,
    /// custom/custom.sqlite
    Custom,
    /// themes/<name>/<name>.json (or .xml): the theme definitions
    Themes,
    /// themes/<name>/<pictures, videos> and themes/<name>.png
    ThemeFiles,
    /// bibles/*.sqlite
    Bibles,
    /// openworship_settings.json, openworship_state.json, openworship_overlays.json,
    /// openworship_outputs.json, openworship_playlists.json, OpenLP's *.conf,
    /// openworship_service_templates/*.osz
    Settings,
    /// alerts, images, media, presentations, projector, songusage databases
    Other,
}

impl Part {
    /// Big and rarely changed: kept in a backup only when changed.
    pub fn heavy(self) -> bool {
        matches!(self, Part::SongAudio | Part::ThemeFiles | Part::Bibles)
    }
}

/// The databases of the "other" part (OpenLP plugin databases).
pub const OTHER_DBS: [&str; 6] = ["alerts", "images", "media", "presentations", "projector", "songusage"];
/// OpenWorship's files that go with the songs.
pub const SONG_FILES: [&str; 5] = [
    "openworship_arrangements.json",
    "openworship_pco_links.json",
    crate::overlays::SLIDE_ITEMS_FILE,
    "openworship_favourites.json",
    // Team notes on slides: songs' verses, custom slides and service items in one file.
    "openworship_slide_notes.json",
];
/// OpenWorship's settings files. `openworship_pco.json` (Planning Center credentials) is left
/// out on purpose: a backup in a cloud folder should not carry passwords.
pub const SETTINGS_FILES: [&str; 5] = [
    "openworship_settings.json",
    "openworship_state.json",
    crate::overlays::OVERLAYS_FILE,
    crate::outputs::OUTPUTS_FILE,
    crate::db::playlists::FILE_NAME,
];
/// Folders in themes/ that are not themes (OpenLP's thumbnails and temporary files).
pub const THEME_SKIP_DIRS: [&str; 2] = ["thumbnails", "temp"];
/// Changes in these files alone don't make a new backup (they change at every service).
const NOT_A_CHANGE: [&str; 2] = ["openworship_state.json", "songusage/songusage.sqlite"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An SQLite database: copied with SQLite's backup API, never as a raw file.
    Db,
    File,
}

#[derive(Debug, Clone)]
pub struct Source {
    /// Path in the zip and under the Data folder, with '/'.
    pub rel: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub mtime: Option<SystemTime>,
    /// Size and time of the database's -wal file, if any (changes there are changes too).
    pub wal: Option<(u64, Option<SystemTime>)>,
}

fn regular_file(path: &Path) -> Option<std::fs::Metadata> {
    let m = std::fs::symlink_metadata(path).ok()?;
    m.file_type().is_file().then_some(m)
}

fn source(data_dir: &Path, rel: &str, kind: Kind) -> Option<Source> {
    let path = rel.split('/').fold(data_dir.to_path_buf(), |p, c| p.join(c));
    let m = regular_file(&path)?;
    let wal = match kind {
        Kind::Db => {
            let mut w = path.clone().into_os_string();
            w.push("-wal");
            regular_file(Path::new(&w)).map(|m| (m.len(), m.modified().ok()))
        }
        Kind::File => None,
    };
    Some(Source { rel: rel.to_string(), path, kind, size: m.len(), mtime: m.modified().ok(), wal })
}

/// Names of the regular files (or folders) directly in `dir`, sorted.
fn list(dir: &Path, dirs: bool) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| if dirs { t.is_dir() } else { t.is_file() }))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| super::restore::safe_component(n))
        .collect();
    out.sort();
    out
}

fn ext_is(name: &str, exts: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The folder with the service templates.
pub const TEMPLATES: &str = crate::service_templates::DIR_NAME;

/// Is this a service template (and not one half written)?
pub fn is_template(name: &str) -> bool {
    ext_is(name, &["osz"]) && !name.starts_with('.')
}

/// Is this a theme definition file in `themes/<dir>/`?
pub fn is_theme_definition(name: &str) -> bool {
    ext_is(name, &["json", "xml"])
}

/// What would go into a backup now, by part.
pub fn collect(data_dir: &Path, theme_files: bool) -> BTreeMap<Part, Vec<Source>> {
    let mut parts: BTreeMap<Part, Vec<Source>> = BTreeMap::new();
    let mut add = |part: Part, s: Option<Source>| {
        if let Some(s) = s {
            parts.entry(part).or_default().push(s);
        }
    };
    add(Part::Songs, source(data_dir, "songs/songs.sqlite", Kind::Db));
    for f in SONG_FILES {
        add(Part::Songs, source(data_dir, f, Kind::File));
    }
    // songs/audio/<song id>/<file> (one more level allowed)
    let audio = data_dir.join("songs").join("audio");
    for a in list(&audio, true) {
        for f in list(&audio.join(&a), false) {
            add(Part::SongAudio, source(data_dir, &format!("songs/audio/{a}/{f}"), Kind::File));
        }
        for b in list(&audio.join(&a), true) {
            for f in list(&audio.join(&a).join(&b), false) {
                add(Part::SongAudio, source(data_dir, &format!("songs/audio/{a}/{b}/{f}"), Kind::File));
            }
        }
    }
    add(Part::Custom, source(data_dir, "custom/custom.sqlite", Kind::Db));
    let themes = data_dir.join("themes");
    for d in list(&themes, true) {
        if THEME_SKIP_DIRS.iter().any(|s| d.eq_ignore_ascii_case(s)) {
            continue;
        }
        for f in list(&themes.join(&d), false) {
            let part = if is_theme_definition(&f) { Part::Themes } else { Part::ThemeFiles };
            if part == Part::ThemeFiles && !theme_files {
                continue;
            }
            add(part, source(data_dir, &format!("themes/{d}/{f}"), Kind::File));
        }
    }
    if theme_files {
        for f in list(&themes, false) {
            if ext_is(&f, &["png"]) {
                add(Part::ThemeFiles, source(data_dir, &format!("themes/{f}"), Kind::File));
            }
        }
    }
    for f in list(&data_dir.join("bibles"), false) {
        if ext_is(&f, &["sqlite"]) {
            add(Part::Bibles, source(data_dir, &format!("bibles/{f}"), Kind::Db));
        }
    }
    for f in SETTINGS_FILES {
        add(Part::Settings, source(data_dir, f, Kind::File));
    }
    for f in list(data_dir, false) {
        if ext_is(&f, &["conf"]) {
            add(Part::Settings, source(data_dir, &f, Kind::File));
        }
    }
    for f in list(&data_dir.join(TEMPLATES), false) {
        if is_template(&f) {
            add(Part::Settings, source(data_dir, &format!("{TEMPLATES}/{f}"), Kind::File));
        }
    }
    for db in OTHER_DBS {
        add(Part::Other, source(data_dir, &format!("{db}/{db}.sqlite"), Kind::Db));
    }
    parts
}

fn stamp(t: Option<SystemTime>) -> i128 {
    t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i128).unwrap_or(-1)
}

fn hash_sources<'a>(sources: impl IntoIterator<Item = &'a Source>) -> String {
    let mut h = Sha256::new();
    for s in sources {
        h.update(s.rel.as_bytes());
        h.update(format!("\0{}\0{}", s.size, stamp(s.mtime)).as_bytes());
        if let Some((size, t)) = s.wal {
            h.update(format!("\0wal{size}\0{}", stamp(t)).as_bytes());
        }
        h.update(b"\n");
    }
    h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// A cheap fingerprint of a part: names, sizes and modification times of its files.
pub fn fingerprint(sources: &[Source]) -> String {
    hash_sources(sources)
}

/// The fingerprint that decides whether anything changed since the last backup (the service
/// state and song usage log, which change at every service, don't count).
pub fn change_fingerprint(parts: &BTreeMap<Part, Vec<Source>>) -> String {
    hash_sources(parts.values().flatten().filter(|s| !NOT_A_CHANGE.contains(&s.rel.as_str())))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PartInfo {
    pub fingerprint: String,
    pub files: u64,
    /// Size of the files in the Data folder.
    pub bytes: u64,
    /// Not in this file: the backup that holds this part (it was unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_in: Option<String>,
    /// Songs, custom slides, themes or Bibles in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub app: String,
    pub app_version: String,
    /// RFC 3339, local time.
    pub created: String,
    /// startup, scheduled, before_write, manual, before_restore
    pub reason: String,
    pub data_dir: String,
    pub change_fingerprint: String,
    pub parts: BTreeMap<Part, PartInfo>,
}

pub const MANIFEST: &str = "manifest.json";
const README: &str = "README.txt";
pub const FORMAT: u32 = 1;

const README_TEXT: &str = "OpenWorship backup of an OpenLP Data folder.\r\n\
\r\n\
Restore it from OpenWorship: Tools > Backups... > Restore.\r\n\
By hand: close OpenLP and OpenWorship, then copy the folders and files in this zip\r\n\
into OpenLP's Data folder (Windows: %APPDATA%\\openlp\\data).\r\n\
\r\n\
manifest.json lists what is in this file. Bibles, song audio and theme pictures that\r\n\
had not changed are not repeated in every backup: manifest.json names the backup file\r\n\
that holds them (\"stored_in\").\r\n";

/// The holder of a part that the previous backup had: itself, or the one it pointed to.
pub fn holder_of(prev_name: &str, prev: &Manifest, part: Part) -> Option<(String, String)> {
    let info = prev.parts.get(&part)?;
    Some((info.stored_in.clone().unwrap_or_else(|| prev_name.to_string()), info.fingerprint.clone()))
}

/// Make a consistent copy of an SQLite database that may be open (and being written) in
/// OpenLP or OpenWorship, with SQLite's online backup API: all pages in one step under one read
/// lock, so the copy is one moment's state of the database.
pub fn snapshot_db(src: &Path, dst: &Path) -> Result<()> {
    let from = Connection::open_with_flags(src, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .or_else(|_| Connection::open_with_flags(src, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX))
        .with_context(|| format!("{} could not be opened", src.display()))?;
    from.busy_timeout(Duration::from_secs(5))?;
    let mut to = Connection::open(dst)?;
    copy_pages(&from, &mut to).with_context(|| format!("{} could not be copied", src.display()))
}

/// All pages of `from` into `to` (one step; waits while another program holds a lock).
pub fn copy_pages(from: &Connection, to: &mut Connection) -> Result<()> {
    use rusqlite::backup::{Backup, StepResult};
    let b = Backup::new(from, to)?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match b.step(-1)? {
            StepResult::Done => return Ok(()),
            StepResult::More => continue,
            _ => {
                if Instant::now() > deadline {
                    bail!("the database stayed locked by another program");
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// Already compressed: stored as they are (deflating them only costs time).
fn compressed_already(name: &str) -> bool {
    ext_is(
        name,
        &[
            "jpg", "jpeg", "png", "gif", "webp", "mp4", "m4v", "mov", "mkv", "avi", "wmv", "webm", "mpg", "mpeg", "mp3", "m4a",
            "aac", "ogg", "oga", "opus", "flac", "wma", "zip", "7z", "otz", "osz", "pdf", "pptx", "docx",
        ],
    )
}

fn zip_time(t: Option<SystemTime>) -> zip::DateTime {
    use chrono::{Datelike, Timelike};
    t.map(chrono::DateTime::<chrono::Local>::from)
        .and_then(|d| {
            zip::DateTime::from_date_and_time(
                d.year().clamp(1980, 2107) as u16,
                d.month() as u8,
                d.day() as u8,
                d.hour() as u8,
                d.minute() as u8,
                d.second().min(59) as u8,
            )
            .ok()
        })
        .unwrap_or_default()
}

fn options(name: &str, size: u64, t: Option<SystemTime>) -> zip::write::SimpleFileOptions {
    let o = zip::write::SimpleFileOptions::default().last_modified_time(zip_time(t)).large_file(size >= 0xF000_0000);
    if compressed_already(name) {
        o.compression_method(zip::CompressionMethod::Stored)
    } else {
        // Level 1: on a Core 2 Duo the default level costs about 3 times the time for a
        // few percent smaller files.
        o.compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1))
    }
}

/// A scratch folder for database copies, removed when dropped.
struct ScratchDir(PathBuf);
impl ScratchDir {
    fn new() -> Result<Self> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let p = std::env::temp_dir().join(format!("openworship-backup-{}-{nanos}-{seq}", std::process::id()));
        std::fs::create_dir_all(&p)?;
        Ok(Self(p))
    }
}
impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A file being written under its temporary name: removed if not finished.
struct TempFile(Option<PathBuf>);
impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub struct Plan<'a> {
    pub data_dir: &'a Path,
    pub folder: &'a Path,
    pub final_name: String,
    pub reason: &'a str,
    pub theme_files: bool,
    /// The newest backup in the folder and its manifest.
    pub previous: Option<(String, Manifest)>,
    /// Does a backup with this name exist in the folder (for holders of unchanged parts)?
    pub exists: &'a dyn Fn(&str) -> bool,
    /// Called once the small parts (songs, custom slides, themes, settings, other databases)
    /// are copied, before the big ones are read: from then on the backup has them as they
    /// were, and writes to them may go on (see `super::before_write`).
    pub captured: &'a dyn Fn(),
}

pub struct Written {
    pub name: String,
    pub size: u64,
    #[allow(dead_code)] // for callers that want to show what went in
    pub manifest: Manifest,
}

fn count_rows(db: &Path, table: &str) -> Option<u64> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).ok().map(|n| n as u64)
}

/// Write one backup into the folder: under a temporary name, flushed to disk, then renamed.
pub fn write_backup(plan: &Plan) -> Result<Written> {
    let parts = collect(plan.data_dir, plan.theme_files);
    if !parts.contains_key(&Part::Songs) && !parts.contains_key(&Part::Bibles) && !parts.contains_key(&Part::Themes) {
        bail!("{} holds no OpenLP data (no songs, Bibles or themes)", plan.data_dir.display());
    }
    let mut manifest = Manifest {
        format: FORMAT,
        app: "OpenWorship".into(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        created: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        reason: plan.reason.to_string(),
        data_dir: plan.data_dir.display().to_string(),
        change_fingerprint: change_fingerprint(&parts),
        parts: BTreeMap::new(),
    };
    let scratch = ScratchDir::new()?;
    let temp_path = plan.folder.join(super::names::temp_name(&plan.final_name));
    let final_path = plan.folder.join(&plan.final_name);
    if final_path.exists() {
        bail!("{} exists already", final_path.display());
    }
    let mut guard = TempFile(Some(temp_path.clone()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .with_context(|| format!("{} could not be created", temp_path.display()))?;
    let mut zip = zip::ZipWriter::new(BufWriter::with_capacity(256 * 1024, file));
    zip.start_file(README, zip::write::SimpleFileOptions::default())?;
    zip.write_all(README_TEXT.as_bytes())?;

    // The small parts first, all copied to the scratch folder in one go (databases through
    // SQLite's backup API): a save waiting for this backup may go on as soon as they are
    // copied, while the big parts are still being packed. rel -> the copy (None: it was
    // deleted since it was listed, so it isn't part of this backup).
    let mut copies: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();
    for sources in parts.iter().filter(|(p, _)| !p.heavy()).map(|(_, s)| s) {
        for s in sources {
            let copy = scratch.0.join(format!("{}.copy", copies.len()));
            let kept = match s.kind {
                Kind::Db => {
                    snapshot_db(&s.path, &copy)?;
                    Some(copy)
                }
                Kind::File => match std::fs::copy(&s.path, &copy) {
                    Ok(_) => Some(copy),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(anyhow!("{}: {e}", s.path.display())),
                },
            };
            copies.insert(s.rel.clone(), kept);
        }
    }
    (plan.captured)();

    let mut buf = vec![0u8; 256 * 1024];
    for (part, sources) in &parts {
        let fp = fingerprint(sources);
        let mut info = PartInfo {
            fingerprint: fp.clone(),
            files: sources.len() as u64,
            bytes: sources.iter().map(|s| s.size).sum(),
            stored_in: None,
            count: None,
        };
        if part.heavy() {
            if let Some((holder, held_fp)) = plan.previous.as_ref().and_then(|(n, m)| holder_of(n, m, *part)) {
                if held_fp == fp && (plan.exists)(&holder) {
                    info.stored_in = Some(holder);
                    if let Some(prev) = plan.previous.as_ref().and_then(|(_, m)| m.parts.get(part)) {
                        info.count = prev.count;
                    }
                    if *part == Part::Bibles {
                        info.count = Some(sources.len() as u64);
                    }
                    manifest.parts.insert(*part, info);
                    continue;
                }
            }
        }
        let mut count = 0u64;
        for s in sources {
            let copied = copies.get(&s.rel);
            if matches!(copied, Some(None)) {
                continue;
            }
            let copied = copied.cloned().flatten();
            match s.kind {
                Kind::Db => {
                    let copy = match &copied {
                        Some(c) => c.clone(),
                        None => {
                            let copy = scratch.0.join("db.sqlite");
                            let _ = std::fs::remove_file(&copy);
                            snapshot_db(&s.path, &copy)?;
                            copy
                        }
                    };
                    let table = match s.rel.as_str() {
                        "songs/songs.sqlite" => Some("songs"),
                        "custom/custom.sqlite" => Some("custom_slide"),
                        _ => None,
                    };
                    if let Some(t) = table {
                        info.count = count_rows(&copy, t);
                    }
                    let mut f = std::fs::File::open(&copy)?;
                    let len = f.metadata()?.len();
                    zip.start_file(s.rel.as_str(), options(&s.rel, len, s.mtime))?;
                    copy_stream(&mut f, &mut zip, &mut buf)?;
                    drop(f);
                    let _ = std::fs::remove_file(&copy);
                }
                Kind::File => {
                    let mut f = match std::fs::File::open(copied.as_deref().unwrap_or(&s.path)) {
                        Ok(f) => f,
                        // Deleted since it was listed: not part of this backup then.
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(e) => return Err(anyhow!("{}: {e}", s.path.display())),
                    };
                    let len = f.metadata().map(|m| m.len()).unwrap_or(s.size);
                    zip.start_file(s.rel.as_str(), options(&s.rel, len, s.mtime))?;
                    copy_stream(&mut f, &mut zip, &mut buf).with_context(|| s.path.display().to_string())?;
                }
            }
            if *part == Part::Themes || *part == Part::Bibles {
                count += 1;
            }
        }
        if *part == Part::Themes || *part == Part::Bibles {
            info.count = Some(count);
        }
        manifest.parts.insert(*part, info);
    }
    zip.start_file(MANIFEST, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated))?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
    let writer = zip.finish()?;
    let file = writer.into_inner().map_err(|e| anyhow!("{}: {}", temp_path.display(), e.error()))?;
    // On disk before it gets its final name: a sync client (or a power cut) never sees a
    // backup that is only partly there.
    file.sync_all().with_context(|| format!("{} could not be written to disk", temp_path.display()))?;
    let size = file.metadata()?.len();
    drop(file);
    crate::atomic::rename_retrying(&temp_path, &final_path).with_context(|| format!("{} could not be renamed", temp_path.display()))?;
    guard.0 = None;
    crate::atomic::sync_dir(plan.folder);
    Ok(Written { name: plan.final_name.clone(), size, manifest })
}

fn copy_stream(from: &mut dyn Read, to: &mut dyn Write, buf: &mut [u8]) -> Result<()> {
    loop {
        let n = from.read(buf)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n])?;
    }
}
