//! Reading backups back: listing what is in one, checking it, and putting chosen parts back
//! into the Data folder.
//!
//! A backup folder in a sync folder is input from outside like any downloaded zip: entry
//! names are checked (no `..`, no absolute or drive paths, only the Data folder layout a backup
//! has), sizes are checked against limits before anything is unpacked, every database is
//! unpacked to a scratch folder and must open and pass `PRAGMA integrity_check` (and have the
//! tables OpenLP needs) before anything in the Data folder is replaced.

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

use super::archive::{self, Manifest, Part};
use crate::zip_limits::{self, Limits, MB};

/// Backups are ours, but may have been changed by anyone with access to the sync folder.
pub const LIMITS: Limits = Limits { max_entries: 100_000, max_entry: 4096 * MB, max_total: 32 * 1024 * MB };
const MANIFEST_MAX: u64 = 8 * MB;

/// One name in a path: no separators, no `.`/`..`, nothing Windows would read differently
/// (drive letters and streams `:`, trailing dots or spaces, device names like `CON`).
pub fn safe_component(c: &str) -> bool {
    if c.is_empty() || c == "." || c == ".." || c.len() > 255 {
        return false;
    }
    if c.chars().any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return false;
    }
    if c.ends_with('.') || c.ends_with(' ') {
        return false;
    }
    let stem = c.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
    !device
}

/// What an entry of a backup zip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// manifest.json, README.txt
    Meta,
    Part(Part),
    /// A safe name this version doesn't know: left alone.
    Unknown,
}

/// Classify a zip entry name; Err for a name that could point outside the Data folder.
pub fn classify(name: &str) -> Result<Entry> {
    if name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        bail!("unsafe name in the backup: {name:?}");
    }
    // A folder entry ("themes/Blue/"): checked like a file name, never unpacked.
    let (name, folder) = match name.strip_suffix('/') {
        Some(n) => (n, true),
        None => (name, false),
    };
    let parts: Vec<&str> = name.split('/').collect();
    if parts.iter().any(|c| !safe_component(c)) {
        bail!("unsafe name in the backup: {name:?}");
    }
    if folder {
        return Ok(Entry::Unknown);
    }
    let lower = |s: &str| s.to_ascii_lowercase();
    Ok(match parts.as_slice() {
        [f] if *f == archive::MANIFEST || *f == "README.txt" => Entry::Meta,
        [f] if archive::SONG_FILES.contains(f) => Entry::Part(Part::Songs),
        [f] if archive::SETTINGS_FILES.contains(f) => Entry::Part(Part::Settings),
        [f] if lower(f).ends_with(".conf") => Entry::Part(Part::Settings),
        [archive::TEMPLATES, f] if archive::is_template(f) => Entry::Part(Part::Settings),
        ["songs", "songs.sqlite"] => Entry::Part(Part::Songs),
        ["songs", "audio", _, _] | ["songs", "audio", _, _, _] => Entry::Part(Part::SongAudio),
        ["custom", "custom.sqlite"] => Entry::Part(Part::Custom),
        ["bibles", f] if lower(f).ends_with(".sqlite") => Entry::Part(Part::Bibles),
        ["themes", f] if lower(f).ends_with(".png") => Entry::Part(Part::ThemeFiles),
        ["themes", d, _] if archive::THEME_SKIP_DIRS.iter().any(|s| d.eq_ignore_ascii_case(s)) => Entry::Unknown,
        ["themes", _, f] if archive::is_theme_definition(f) => Entry::Part(Part::Themes),
        ["themes", _, _] => Entry::Part(Part::ThemeFiles),
        [d, f] if archive::OTHER_DBS.contains(d) && *f == format!("{d}.sqlite") => Entry::Part(Part::Other),
        _ => Entry::Unknown,
    })
}

/// Open a backup and check it: sizes, every entry name, and its manifest.
pub fn open(path: &Path) -> Result<(zip::ZipArchive<std::fs::File>, Manifest)> {
    let file = std::fs::File::open(path).with_context(|| format!("{} could not be opened", path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| anyhow!("{} is not a readable zip file ({e})", path.display()))?;
    LIMITS.check(&mut zip)?;
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i)?;
        classify(f.name())?;
    }
    let manifest: Manifest = {
        let mut f = zip.by_name(archive::MANIFEST).map_err(|_| anyhow!("{} is not an OpenWorship backup (no manifest.json)", path.display()))?;
        let declared = f.size();
        let bytes = zip_limits::read_entry(&mut f, declared, MANIFEST_MAX)?;
        serde_json::from_slice(&bytes).map_err(|e| anyhow!("{}: manifest.json is damaged ({e})", path.display()))?
    };
    if manifest.format > archive::FORMAT {
        bail!("{} was made by a newer OpenWorship", path.display());
    }
    Ok((zip, manifest))
}

/// What can be restored, as the operator chooses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Songs,
    Custom,
    Themes,
    Bibles,
    Settings,
    Other,
}

impl Group {
    pub fn parts(self) -> &'static [Part] {
        match self {
            Group::Songs => &[Part::Songs, Part::SongAudio],
            Group::Custom => &[Part::Custom],
            Group::Themes => &[Part::Themes, Part::ThemeFiles],
            Group::Bibles => &[Part::Bibles],
            Group::Settings => &[Part::Settings],
            Group::Other => &[Part::Other],
        }
    }
}

/// Tables a database must have to be put back.
fn required_tables(rel: &str) -> &'static [&'static str] {
    match rel {
        "songs/songs.sqlite" => &["songs", "authors", "authors_songs"],
        "custom/custom.sqlite" => &["custom_slide"],
        r if r.starts_with("bibles/") && !r.eq_ignore_ascii_case("bibles/alternative_book_names.sqlite") => &["metadata", "book", "verse"],
        _ => &[],
    }
}

/// Does this file open as an SQLite database, pass `PRAGMA integrity_check` and have the
/// tables OpenLP needs?
pub fn check_database(path: &Path, rel: &str) -> Result<()> {
    let mut head = [0u8; 16];
    std::fs::File::open(path)?.read_exact(&mut head).map_err(|_| anyhow!("{rel} is not an SQLite database"))?;
    if &head != b"SQLite format 3\0" {
        bail!("{rel} is not an SQLite database");
    }
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| anyhow!("{rel} could not be opened ({e})"))?;
    let result: String = c
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| anyhow!("{rel} is damaged ({e})"))?;
    if result != "ok" {
        bail!("{rel} is damaged ({result})");
    }
    for t in required_tables(rel) {
        let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [t], |r| r.get(0))?;
        if n == 0 {
            bail!("{rel} has no {t} table: not an OpenLP database");
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct StagedFile {
    pub rel: String,
    pub staged: PathBuf,
    pub part: Part,
}

/// Parts unpacked and checked, waiting to be put in place. The scratch folder is removed when
/// this is dropped.
pub struct Staged {
    dir: PathBuf,
    pub files: Vec<StagedFile>,
    /// The restored openworship_settings.json, applied through the app state (not as a file).
    pub settings: Option<crate::model::AppSettings>,
    pub warnings: Vec<Warning>,
}

/// A part that could not be restored because the backup holding it is gone or different.
#[derive(Debug, Clone, Serialize)]
pub struct Warning {
    pub part: Part,
    pub holder: String,
    /// "missing" or "different"
    pub reason: &'static str,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rel_path(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, c| p.join(c))
}

/// The scratch folder for a restore: in the Data folder, so files can be renamed into place.
pub fn staging_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(".openworship-restore")
}

/// Unpack the chosen parts of backup `name` (in `folder`) and check them. Nothing in the Data
/// folder changes.
pub fn prepare(data_dir: &Path, folder: &Path, name: &str, groups: &[Group]) -> Result<Staged> {
    if super::names::parse(name).is_none() {
        bail!("{name:?} is not an OpenWorship backup name");
    }
    let path = folder.join(name);
    let (mut zip, manifest) = open(&path)?;
    let dir = staging_dir(data_dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).with_context(|| format!("{} could not be created", dir.display()))?;
    let mut staged = Staged { dir: dir.clone(), files: Vec::new(), settings: None, warnings: Vec::new() };

    let wanted: Vec<Part> = groups.iter().flat_map(|g| g.parts().iter().copied()).collect();
    // Parts held in this file, and parts held by other backups (unchanged since then).
    let mut elsewhere: Vec<(Part, String, String)> = Vec::new();
    for part in &wanted {
        if let Some(info) = manifest.parts.get(part) {
            if let Some(holder) = &info.stored_in {
                elsewhere.push((*part, holder.clone(), info.fingerprint.clone()));
            }
        }
    }
    let here: Vec<Part> = wanted.iter().copied().filter(|p| manifest.parts.get(p).is_some_and(|i| i.stored_in.is_none())).collect();
    unpack(&mut zip, &here, &dir, &mut staged)?;
    for (part, holder, fp) in elsewhere {
        let what = part_label(part);
        if super::names::parse(&holder).is_none() {
            bail!("{name}: the {what} point to {holder:?}, which is not a backup name");
        }
        let hp = folder.join(&holder);
        if !hp.exists() {
            staged.warnings.push(Warning { part, holder, reason: "missing" });
            continue;
        }
        let (mut hz, hm) = open(&hp)?;
        match hm.parts.get(&part) {
            Some(i) if i.stored_in.is_none() && i.fingerprint == fp => unpack(&mut hz, &[part], &dir, &mut staged)?,
            _ => staged.warnings.push(Warning { part, holder, reason: "different" }),
        }
    }

    // Check everything before anything is replaced.
    for f in &staged.files {
        if f.rel.to_ascii_lowercase().ends_with(".sqlite") {
            check_database(&f.staged, &f.rel)?;
        } else if f.rel.ends_with(".json") && !f.rel.starts_with("themes/") {
            let bytes = std::fs::read(&f.staged)?;
            serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|e| anyhow!("{} is damaged ({e})", f.rel))?;
        }
    }
    if let Some(i) = staged.files.iter().position(|f| f.rel == "openworship_settings.json") {
        let f = staged.files.remove(i);
        let bytes = std::fs::read(&f.staged)?;
        staged.settings = Some(serde_json::from_slice(&bytes).map_err(|e| anyhow!("openworship_settings.json is damaged ({e})"))?);
    }
    if staged.files.is_empty() && staged.settings.is_none() {
        bail!("This backup holds nothing of what was chosen");
    }
    Ok(staged)
}

fn unpack(zip: &mut zip::ZipArchive<std::fs::File>, parts: &[Part], dir: &Path, staged: &mut Staged) -> Result<()> {
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let Entry::Part(part) = classify(&name)? else { continue };
        if !parts.contains(&part) {
            continue;
        }
        // The service state (the open service) is in the backup for recovery by hand, but not
        // put back over the running one.
        if name == "openworship_state.json" {
            continue;
        }
        let out = rel_path(dir, &name);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let declared = f.size();
        let mut w = std::fs::File::create(&out)?;
        zip_limits::copy_entry(&mut f, declared, &mut w).with_context(|| name.clone())?;
        staged.files.push(StagedFile { rel: name, staged: out, part });
    }
    Ok(())
}

pub fn part_label(p: Part) -> &'static str {
    match p {
        Part::Songs => "songs",
        Part::SongAudio => "song audio files",
        Part::Custom => "custom slides",
        Part::Themes => "themes",
        Part::ThemeFiles => "theme pictures and videos",
        Part::Bibles => "Bibles",
        Part::Settings => "settings",
        Part::Other => "other libraries",
    }
}

/// Put staged files in place. Databases that exist are overwritten through SQLite's backup
/// API (works while other connections have them open, and they see the new contents); other
/// files are renamed over the old ones. Returns the parts changed, per-file errors, and the
/// files that were not there before.
pub fn apply(data_dir: &Path, staged: &Staged) -> (Vec<Part>, Vec<String>, Vec<String>) {
    let mut changed: Vec<Part> = Vec::new();
    let mut errors = Vec::new();
    let mut added = Vec::new();
    for f in &staged.files {
        let target = rel_path(data_dir, &f.rel);
        let existed = target.exists();
        let res = (|| -> Result<()> {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if f.rel.to_ascii_lowercase().ends_with(".sqlite") && target.exists() {
                let from = Connection::open_with_flags(&f.staged, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                let mut to = Connection::open_with_flags(&target, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
                to.busy_timeout(std::time::Duration::from_secs(5))?;
                archive::copy_pages(&from, &mut to)?;
            } else {
                // Renamed over the old file (tried again while a virus scanner has it open).
                crate::atomic::move_into_place(&f.staged, &target)?;
            }
            Ok(())
        })();
        match res {
            Ok(()) => {
                if !existed {
                    added.push(f.rel.clone());
                }
                if !changed.contains(&f.part) {
                    changed.push(f.part);
                }
            }
            Err(e) => errors.push(format!("{}: {e:#}", f.rel)),
        }
    }
    (changed, errors, added)
}

/// Is OpenLP running on this computer? `None` when that can't be told cheaply.
pub fn openlp_running() -> Option<bool> {
    let out = if cfg!(windows) {
        let mut c = std::process::Command::new("tasklist");
        c.args(["/FI", "IMAGENAME eq OpenLP.exe", "/NH", "/FO", "CSV"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c.output().ok()?
    } else {
        std::process::Command::new("pgrep").args(["-i", "-x", "openlp"]).output().ok()?
    };
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    if cfg!(windows) {
        Some(text.contains("openlp.exe"))
    } else {
        Some(out.status.success() && !text.trim().is_empty())
    }
}
