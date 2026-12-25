//! OpenLP theme files (.otz): Theme Manager > Import Theme / Export Theme.
//!
//! An .otz is a zip of one theme folder, the way OpenLP 3's `ThemeManager._export_theme` writes
//! it: every file directly inside `Data/themes/<name>/` stored (not compressed) as
//! `<name>/<file>`, i.e. `<name>/<name>.json` plus the background picture or video. OpenLP 2
//! themes carry `<name>/<name>.xml` instead; on import that is converted to OpenLP 3 JSON the
//! way `ThemeManager.unzip_theme` + `Theme.parse_xml` + `save_theme` do it. The theme preview
//! (`themes/<name>.png`) and its thumbnail (`themes/thumbnails/<name>.png`) are written next to
//! it like OpenLP's `save_preview`, so OpenLP's Theme Manager shows an icon for it too.

use anyhow::{Context, Result, anyhow, bail};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::{Value, json};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::db::themes::{ThemeStore, sanitize_theme_name};

/// One import at a time: two files with the same theme must not race for its folder.
static IMPORT_LOCK: Mutex<()> = Mutex::new(());

/// What a theme file may hold. A theme is one JSON (or XML) plus its background picture or
/// video; uploads are capped at 1 GB, so nothing real comes near these.
const OTZ_LIMITS: crate::zip_limits::Limits =
    crate::zip_limits::Limits { max_entries: 1000, max_entry: 1024 * crate::zip_limits::MB, max_total: 1024 * crate::zip_limits::MB };
/// The theme's JSON/XML is read into memory.
const MAX_THEME_FILE: u64 = 4 * crate::zip_limits::MB;

// ---------------------------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------------------------

/// Zip a theme folder exactly like OpenLP 3: the folder's direct entries, stored, named
/// `<folder>/<file>` (sub-folders appear as bare directory entries, as Python's
/// `ZipFile.write` of a directory does), with each file's own modification time.
#[cfg(test)]
pub fn export_theme_dir(dir: &Path) -> Result<Vec<u8>> {
    Ok(export_theme_dir_to(dir, std::io::Cursor::new(Vec::new()))?.into_inner())
}

/// [`export_theme_dir`] into any file-like writer (the HTTP route uses a temporary file, so a
/// theme with a big video is never held in memory). Returns the writer.
pub fn export_theme_dir_to<W: std::io::Write + std::io::Seek>(dir: &Path, out: W) -> Result<W> {
    let folder = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Theme folder has no usable name"))?
        .to_string();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("Cannot read {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();

    let mut zip = zip::ZipWriter::new(out);
    for path in entries {
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name.ends_with(".tmp") {
            continue; // a save in progress (ThemeStore writes via a temporary file, src/atomic.rs)
        }
        let meta = std::fs::metadata(&path)?;
        let mut opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .large_file(meta.len() >= 0xFFFF_FFFF);
        if let Some(t) = meta.modified().ok().and_then(zip_time) {
            opts = opts.last_modified_time(t);
        }
        let arcname = format!("{folder}/{file_name}");
        if meta.is_dir() {
            zip.add_directory(arcname, opts.unix_permissions(0o755))?;
        } else {
            zip.start_file(arcname, opts.unix_permissions(0o644))?;
            let mut f = std::fs::File::open(&path)?;
            std::io::copy(&mut f, &mut zip)?;
        }
    }
    Ok(zip.finish()?)
}

fn zip_time(t: std::time::SystemTime) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let lt: chrono::DateTime<chrono::Local> = t.into();
    zip::DateTime::from_date_and_time(
        lt.year().clamp(1980, 2107) as u16,
        lt.month() as u8,
        lt.day() as u8,
        lt.hour() as u8,
        lt.minute() as u8,
        lt.second() as u8,
    )
    .ok()
}

// ---------------------------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------------------------

/// What to do when a theme with the same name is already there (OpenLP asks "Theme {name}
/// already exists. Do you want to replace it?").
#[derive(Debug, Clone, PartialEq)]
pub enum OnConflict {
    /// Import nothing yet; report the conflict so the operator can be asked.
    Ask,
    Replace,
    Skip,
    /// Import under this name instead.
    Rename(String),
}

impl OnConflict {
    pub fn parse(mode: Option<&str>, new_name: Option<&str>) -> Self {
        match mode.unwrap_or("ask") {
            "replace" => Self::Replace,
            "skip" => Self::Skip,
            "rename" => match new_name.map(str::trim).filter(|n| !n.is_empty()) {
                Some(n) => Self::Rename(n.to_string()),
                None => Self::Ask,
            },
            _ => Self::Ask,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Imported,
    Replaced,
    Conflict,
    Skipped,
    Error,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Outcome {
    pub status: Status,
    /// The theme's name as installed (or as found in the file, for conflicts/skips).
    pub theme: Option<String>,
    /// For a conflict: a free name to offer for "import under another name".
    pub suggested_name: Option<String>,
    pub error: Option<String>,
    /// OpenLP 2 (XML) theme that was converted to OpenLP 3 JSON.
    pub converted: bool,
}

impl Outcome {
    pub fn from_error(e: impl std::fmt::Display) -> Self {
        Self { status: Status::Error, theme: None, suggested_name: None, error: Some(e.to_string()), converted: false }
    }
}

/// Import one .otz into `store` (OpenLP's `Data/themes`). Never panics on bad input: any
/// problem comes back as an `Error` outcome and leaves the themes folder untouched.
pub fn import_otz<R: Read + Seek>(store: &ThemeStore, data_dir: &Path, reader: R, on_conflict: &OnConflict) -> Outcome {
    let _guard = IMPORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // A bug must not take the import (and the lock) down with it; everything that can fail on
    // bad input is checked before the themes folder is touched.
    let run = std::panic::AssertUnwindSafe(|| import_inner(store, data_dir, reader, on_conflict));
    match std::panic::catch_unwind(run) {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => Outcome::from_error(format!("{e:#}")),
        Err(_) => Outcome::from_error("The theme file could not be read (internal error)"),
    }
}

/// Removes the import's temporary folder however the import ends (error or panic).
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = std::fs::remove_dir_all(&self.0); // only our own temporary copy
        }
    }
}

/// The theme file inside the zip, read and checked.
enum Source {
    Json { doc: Vec<(String, Value)>, raw: Vec<u8> },
    Xml { doc: Vec<(String, Value)> },
}

struct Parsed {
    name: String,
    /// The zip folder holding the theme file ("" when it sits at the top of the zip).
    top: String,
    source: Source,
}

fn import_inner<R: Read + Seek>(store: &ThemeStore, data_dir: &Path, reader: R, on_conflict: &OnConflict) -> Result<Outcome> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|_| anyhow!("Not a valid theme file (not a zip archive)"))?;
    OTZ_LIMITS.check(&mut zip)?;

    // Refuse the whole file if any entry tries to leave the theme folder.
    let mut names = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let raw = zip.by_index_raw(i)?.name().to_string();
        let parts = safe_entry_parts(&raw).ok_or_else(|| anyhow!("Unsafe path in theme file: {raw:?}"))?;
        names.push((raw, parts));
    }
    let parsed = read_theme_file(&mut zip, &names)?;

    let themes_dir = store.themes_dir().to_path_buf();
    let exists = |n: &str| store.get(n).is_some() || themes_dir.join(n).exists();
    let mut name = parsed.name.clone();
    let mut replace = false;
    if exists(&name) {
        match on_conflict {
            OnConflict::Ask => {
                return Ok(Outcome {
                    status: Status::Conflict,
                    suggested_name: Some(free_name(&name, &exists)),
                    theme: Some(name),
                    error: None,
                    converted: matches!(parsed.source, Source::Xml { .. }),
                });
            }
            OnConflict::Skip => {
                return Ok(Outcome { status: Status::Skipped, theme: Some(name), suggested_name: None, error: None, converted: false });
            }
            OnConflict::Replace => replace = true,
            OnConflict::Rename(new_name) => {
                name = sanitize_theme_name(new_name)?;
                if exists(&name) {
                    return Ok(Outcome {
                        status: Status::Conflict,
                        suggested_name: Some(free_name(&name, &exists)),
                        theme: Some(name),
                        error: None,
                        converted: matches!(parsed.source, Source::Xml { .. }),
                    });
                }
            }
        }
    }

    // Unpack into a folder of our own first, so a broken file never leaves half a theme.
    let staging = Staging(data_dir.join(format!(".openworship-otz-{}", uuid::Uuid::new_v4().simple())));
    let staging_dir = staging.0.clone();
    std::fs::create_dir_all(&staging_dir).with_context(|| format!("Cannot create {}", staging_dir.display()))?;
    let result = (|| -> Result<Outcome> {
        let staging = staging_dir.as_path();
        let converted = matches!(parsed.source, Source::Xml { .. });
        let json_bytes = unpack(&mut zip, &names, &parsed, &name, staging)?;
        let json_path = staging.join(format!("{name}.json"));
        std::fs::write(&json_path, &json_bytes)?;
        // Everything else that reads the file (the JSON, colours, the background picture for
        // the previews) is done now, before OpenLP's themes folder is changed.
        let doc = parse_ordered(&json_bytes)?;
        let previews = render_previews(&doc, bg_file_in(staging, &doc).as_deref());

        let theme_dir = themes_dir.join(&name);
        let mut set_aside_to = None;
        if replace {
            let old_dir = store.theme_dir(&name).unwrap_or_else(|| theme_dir.clone());
            set_aside_to = Some((old_dir.clone(), set_aside(data_dir, &themes_dir, &old_dir, &name)?));
        }
        std::fs::create_dir_all(&themes_dir)?;
        if let Err(e) = move_dir(staging, &theme_dir) {
            // Put the old theme back rather than leave none.
            if let Some((old_dir, Some(moved))) = set_aside_to {
                let _ = std::fs::rename(moved, old_dir);
            }
            return Err(e);
        }

        // OpenLP's save_preview: the preview, then its thumbnail, both newer than the JSON.
        if let Err(e) = save_previews(&themes_dir, &name, &previews) {
            tracing::warn!("Theme preview for {name} not written: {e:#}");
        }
        Ok(Outcome {
            status: if replace { Status::Replaced } else { Status::Imported },
            theme: Some(name.clone()),
            suggested_name: None,
            error: None,
            converted,
        })
    })();
    drop(staging);
    let outcome = result?;
    store.reload()?;
    Ok(outcome)
}

/// Find and read the theme file the way OpenLP does: exactly one `.json`, otherwise exactly one
/// `.xml` with a `version` of at least 2.0.
fn read_theme_file<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, names: &[(String, Vec<String>)]) -> Result<Parsed> {
    let with_ext = |ext: &str| -> Vec<usize> {
        names
            .iter()
            .enumerate()
            .filter(|(_, (_, parts))| {
                parts.last().is_some_and(|f| f.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case(ext)))
            })
            .map(|(i, _)| i)
            .collect()
    };
    let json_files = with_ext("json");
    let (idx, is_json) = if json_files.len() == 1 {
        (json_files[0], true)
    } else {
        let xml_files = with_ext("xml");
        if xml_files.len() != 1 {
            bail!("Not a valid theme: it contains {} theme files", if json_files.is_empty() { xml_files.len() } else { json_files.len() });
        }
        (xml_files[0], false)
    };
    let parts = &names[idx].1;
    let top = if parts.len() > 1 { parts[0].clone() } else { String::new() };
    let mut entry = zip.by_index(idx)?;
    let declared = entry.size();
    let raw = crate::zip_limits::read_entry(&mut entry, declared, MAX_THEME_FILE)?;
    drop(entry);

    if is_json {
        let text = std::str::from_utf8(strip_bom(&raw)).context("The theme file is not UTF-8")?;
        let doc = parse_ordered(text.as_bytes()).context("The theme file is not valid JSON")?;
        let in_file = doc.iter().find(|(k, _)| k == "theme_name").and_then(|(_, v)| v.as_str()).unwrap_or("");
        let stem = parts.last().and_then(|f| f.rsplit_once('.')).map(|(s, _)| s).unwrap_or("");
        let name = sanitize_theme_name(if in_file.trim().is_empty() { stem } else { in_file })?;
        Ok(Parsed { name, top, source: Source::Json { doc, raw } })
    } else {
        let text = String::from_utf8_lossy(strip_bom(&raw)).into_owned();
        let (name, doc) = xml_theme_to_json(&text)?;
        Ok(Parsed { name, top, source: Source::Xml { doc } })
    }
}

fn strip_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)
}

/// Copy the theme's files into `staging` and return the JSON to write as `<name>.json`.
///
/// Like OpenLP, only files inside the theme's folder are taken (a file at the top of the zip
/// is a stray preview). Sub-folders are not part of an OpenLP theme and are left out.
fn unpack<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    names: &[(String, Vec<String>)],
    parsed: &Parsed,
    name: &str,
    staging: &Path,
) -> Result<Vec<u8>> {
    let mut extracted: Vec<String> = Vec::new();
    for (i, (raw, parts)) in names.iter().enumerate() {
        let in_folder = if parsed.top.is_empty() { parts.len() == 1 } else { parts.len() == 2 && parts[0] == parsed.top };
        if !in_folder || raw.ends_with('/') || raw.ends_with('\\') {
            continue;
        }
        let file = parts.last().unwrap();
        let ext = file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        if ext == "json" || ext == "xml" {
            continue; // the theme file itself is written below (OpenLP drops converted .xml)
        }
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let dest = staging.join(file);
        let mut out = std::fs::File::create(&dest).with_context(|| format!("Cannot write {file}"))?;
        let declared = entry.size();
        crate::zip_limits::copy_entry(&mut entry, declared, &mut out).with_context(|| format!("Cannot unpack {file}"))?;
        out.flush()?;
        extracted.push(file.clone());
    }

    let (mut doc, original) = match &parsed.source {
        Source::Json { doc, raw } => (doc.clone(), Some(raw)),
        Source::Xml { doc } => (doc.clone(), None),
    };
    let mut changed = original.is_none();
    if doc.iter().find(|(k, _)| k == "theme_name").and_then(|(_, v)| v.as_str()) != Some(name) {
        set_key(&mut doc, "theme_name", Value::String(name.to_string()));
        changed = true;
    }
    changed |= fix_background_paths(&mut doc, &parsed.name, name, &extracted);
    Ok(match original {
        Some(raw) if !changed => raw.clone(),
        _ => py_json_dumps(&doc).into_bytes(),
    })
}

/// Point the background at the file as installed: `["<theme>", "<file>"]` relative to the
/// themes folder, which is what OpenLP writes and resolves (`Theme.extend_image_filename`).
/// A path from another computer or from before a rename is corrected when the file it names
/// came along in the zip. Returns whether anything changed.
fn fix_background_paths(doc: &mut [(String, Value)], old_name: &str, new_name: &str, files: &[String]) -> bool {
    let mut changed = false;
    for key in ["background_filename", "background_source"] {
        let Some((_, v)) = doc.iter_mut().find(|(k, _)| k == key) else {
            continue;
        };
        let parts: Vec<String> = match &*v {
            Value::Object(o) => match o.get("parts").or_else(|| o.get("__Path__")).and_then(|p| p.as_array()) {
                Some(a) => a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect(),
                None => continue,
            },
            Value::String(s) if !s.trim().is_empty() && key == "background_filename" => vec![s.trim().to_string()],
            _ => continue,
        };
        let base = parts.last().map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p).to_string()).unwrap_or_default();
        let wanted = vec![new_name.to_string(), base.clone()];
        let fix = if key == "background_filename" {
            !base.is_empty() && files.contains(&base)
        } else {
            // The source is the file the operator once picked; only follow a rename.
            parts.len() == 2 && parts[0] == old_name && old_name != new_name
        };
        if fix && parts != wanted {
            *v = path_value(&wanted);
            changed = true;
        }
    }
    changed
}

/// OpenLP's JSON form of a `pathlib.Path`.
fn path_value(parts: &[String]) -> Value {
    json!({ "parts": parts, "json_meta": { "class": "Path", "version": 1 } })
}

/// The installed background file, if the theme has one in its folder.
fn bg_file_in(theme_dir: &Path, doc: &[(String, Value)]) -> Option<PathBuf> {
    let v = doc.iter().find(|(k, _)| k == "background_filename").map(|(_, v)| v)?;
    let last = match v {
        Value::Object(o) => o.get("parts")?.as_array()?.last()?.as_str()?.to_string(),
        Value::String(s) => s.clone(),
        _ => return None,
    };
    let base = last.rsplit(['/', '\\']).next().unwrap_or(&last).to_string();
    if base.is_empty() || base == ".." || base.contains(':') {
        return None;
    }
    let p = theme_dir.join(base);
    p.is_file().then_some(p)
}

/// Split a zip entry name into folder/file parts, or `None` when it is unsafe to unpack:
/// absolute, a drive or UNC path, `..`, NUL, or a Windows stream/drive colon.
pub fn safe_entry_parts(name: &str) -> Option<Vec<String>> {
    if name.is_empty() || name.contains('\0') || name.starts_with('/') || name.starts_with('\\') {
        return None;
    }
    let mut parts = Vec::new();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            p if p.contains(':') => return None,
            // Windows drops trailing dots/spaces, which can turn "x.. " into ".." or collide.
            p if p.trim_end_matches(['.', ' ']).is_empty() => return None,
            p => parts.push(p.to_string()),
        }
    }
    (!parts.is_empty()).then_some(parts)
}

/// "Name (2)", "Name (3)", ... the first one not taken.
fn free_name(name: &str, exists: &dyn Fn(&str) -> bool) -> String {
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|c| !exists(c))
        .unwrap_or_else(|| format!("{name} (copy)"))
}

/// Move a theme that is being replaced, with its preview and thumbnail, out of OpenLP's themes
/// folder into `Data/openworship_replaced_themes/<time> <name>/` instead of deleting it.
/// Returns where the old folder went.
fn set_aside(data_dir: &Path, themes_dir: &Path, old_dir: &Path, name: &str) -> Result<Option<PathBuf>> {
    let old_name = old_dir.file_name().and_then(|n| n.to_str()).unwrap_or(name).to_string();
    let backup = data_dir
        .join("openworship_replaced_themes")
        .join(format!("{} {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S"), old_name));
    std::fs::create_dir_all(backup.join("thumbnails"))?;
    let mut moved = None;
    if old_dir.exists() {
        // A plain rename (same disk), never copy-and-delete: if a file is in use (e.g. its
        // video is playing on Windows) the old theme must stay whole and the import fails.
        std::fs::rename(old_dir, backup.join(&old_name))
            .context("Cannot move the old theme aside (is its background in use?)")?;
        moved = Some(backup.join(&old_name));
    }
    for (from, to) in [
        (themes_dir.join(format!("{old_name}.png")), backup.join(format!("{old_name}.png"))),
        (themes_dir.join("thumbnails").join(format!("{old_name}.png")), backup.join("thumbnails").join(format!("{old_name}.png"))),
    ] {
        if from.is_file() {
            let _ = std::fs::rename(&from, &to).or_else(|_| std::fs::copy(&from, &to).and_then(|_| std::fs::remove_file(&from)));
        }
    }
    tracing::info!("Replaced theme {old_name}: old copy kept in {}", backup.display());
    Ok(moved)
}

/// Rename a folder, or copy it when it has to cross disks.
fn move_dir(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_file() {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    std::fs::remove_dir_all(from)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// OpenLP 2 XML -> OpenLP 3 JSON (openlp/core/lib/theme.py: Theme(), parse_xml, export_theme)
// ---------------------------------------------------------------------------------------------

const BOOLEAN_LIST: &[&str] = &["bold", "italics", "override", "outline", "shadow", "slide_transition", "slide_transition_reverse"];
const INTEGER_LIST: &[&str] = &[
    "size", "line_adjustment", "letter_adjustment", "x", "height", "y", "width", "shadow_size", "outline_size",
    "horizontal_align", "vertical_align", "wrap_style", "slide_transition_type", "slide_transition_speed",
    "slide_transition_direction",
];

/// A fresh OpenLP 3 `Theme()`: core/lib/json/theme.json flattened in file order, the header and
/// footer boxes set for a 1920x1080 screen (`set_default_header_footer`), then the
/// attributes `__init__` adds.
fn default_theme() -> Vec<(String, Value)> {
    vec![
        ("background_border_color".into(), json!("#000000")),
        ("background_color".into(), json!("#000000")),
        ("background_direction".into(), json!("vertical")),
        ("background_end_color".into(), json!("#000000")),
        ("background_filename".into(), Value::Null),
        ("background_start_color".into(), json!("#000000")),
        ("background_type".into(), json!("solid")),
        ("display_horizontal_align".into(), json!(0)),
        ("display_horizontal_align_footer".into(), json!(0)),
        ("display_slide_transition".into(), json!(false)),
        ("display_slide_transition_type".into(), json!(0)),
        ("display_slide_transition_speed".into(), json!(0)),
        ("display_slide_transition_direction".into(), json!(0)),
        ("display_slide_transition_reverse".into(), json!(false)),
        ("display_vertical_align".into(), json!(0)),
        ("display_vertical_align_footer".into(), json!(0)),
        ("font_footer_bold".into(), json!(false)),
        ("font_footer_color".into(), json!("#FFFFFF")),
        ("font_footer_height".into(), json!(108)),
        ("font_footer_italics".into(), json!(false)),
        ("font_footer_line_adjustment".into(), json!(0)),
        ("font_footer_letter_adjustment".into(), json!(0)),
        ("font_footer_location".into(), json!("")),
        ("font_footer_name".into(), json!("Arial")),
        ("font_footer_outline".into(), json!(false)),
        ("font_footer_outline_color".into(), json!("#000000")),
        ("font_footer_outline_size".into(), json!(2)),
        ("font_footer_override".into(), json!(false)),
        ("font_footer_shadow".into(), json!(true)),
        ("font_footer_shadow_color".into(), json!("#000000")),
        ("font_footer_shadow_size".into(), json!(5)),
        ("font_footer_size".into(), json!(12)),
        ("font_footer_width".into(), json!(1900)),
        ("font_footer_x".into(), json!(10)),
        ("font_footer_y".into(), json!(972)),
        ("font_main_bold".into(), json!(false)),
        ("font_main_color".into(), json!("#FFFFFF")),
        ("font_main_height".into(), json!(972)),
        ("font_main_italics".into(), json!(false)),
        ("font_main_line_adjustment".into(), json!(0)),
        ("font_main_letter_adjustment".into(), json!(0)),
        ("font_main_location".into(), json!("")),
        ("font_main_name".into(), json!("Arial")),
        ("font_main_outline".into(), json!(false)),
        ("font_main_outline_color".into(), json!("#000000")),
        ("font_main_outline_size".into(), json!(2)),
        ("font_main_override".into(), json!(false)),
        ("font_main_shadow".into(), json!(true)),
        ("font_main_shadow_color".into(), json!("#000000")),
        ("font_main_shadow_size".into(), json!(5)),
        ("font_main_size".into(), json!(40)),
        ("font_main_width".into(), json!(1900)),
        ("font_main_x".into(), json!(10)),
        ("font_main_y".into(), json!(0)),
        ("theme_name".into(), json!("")),
        ("background_source".into(), Value::Null),
        ("version".into(), json!(2)),
    ]
}

/// Convert an OpenLP 2 theme XML to the OpenLP 3 theme JSON fields, in the order OpenLP writes
/// them. Returns the theme's name and the fields.
pub fn xml_theme_to_json(xml: &str) -> Result<(String, Vec<(String, Value)>)> {
    let root = parse_xml_tree(xml)?;
    let version = root.attr("version").and_then(|v| v.trim().parse::<f64>().ok());
    if version.is_none_or(|v| v < 2.0) {
        bail!("Theme version is less than 2.0");
    }
    let name_el = root.children.iter().find(|c| c.tag == "name").ok_or_else(|| anyhow!("The theme has no name"))?;
    let name = sanitize_theme_name(name_el.text.as_deref().unwrap_or("")).map_err(|_| anyhow!("The theme has no name"))?;

    let mut doc = default_theme();
    visit(&mut doc, &root, None)?;
    set_key(&mut doc, "theme_name", Value::String(name.clone()));

    // extend_image_filename + export_theme(theme_path): Data/themes/<name>/<file> stored relative.
    let kind = doc.iter().find(|(k, _)| k == "background_type").and_then(|(_, v)| v.as_str()).unwrap_or("").to_string();
    if kind == "image" || kind == "video" {
        let file = doc.iter().find(|(k, _)| k == "background_filename").and_then(|(_, v)| v.as_str()).unwrap_or("").to_string();
        if !file.is_empty() {
            let mut parts = vec![name.clone()];
            parts.extend(file.split(['/', '\\']).filter(|p| !p.is_empty()).map(str::to_string));
            set_key(&mut doc, "background_filename", path_value(&parts));
        }
    }
    Ok((name, doc))
}

/// `Theme.parse_xml`'s walk over every element, in document order.
fn visit(doc: &mut Vec<(String, Value)>, el: &XNode, parent: Option<&XNode>) -> Result<()> {
    let text = el.text.as_deref();
    if el.tag == "background" {
        for (k, v) in &el.attrs {
            create_attr(doc, "background", k, Some(v))?;
        }
    }
    let mut master = String::new();
    if let Some(p) = parent {
        if p.tag == "font" {
            master = format!("font_{}", p.attr("type").ok_or_else(|| anyhow!("A <font> without a type"))?);
        }
        if p.tag == "display" {
            if el.tag.starts_with("shadow") || el.tag.starts_with("outline") {
                create_attr(doc, "font_main", &el.tag, text)?;
            }
            master = "display".into();
        }
        if p.tag == "background" {
            master = "background".into();
        }
    }
    if !master.is_empty() {
        create_attr(doc, &master, &el.tag, text)?;
        for (attr, value) in &el.attrs {
            let base = if (el.tag == "shadow" || el.tag == "outline") && !attr.starts_with(el.tag.as_str()) {
                format!("{}_{}", el.tag, attr)
            } else {
                attr.clone()
            };
            create_attr(doc, &master, &base, Some(value))?;
        }
    } else if el.tag == "name" {
        create_attr(doc, "theme", "name", text)?;
    }
    for child in &el.children {
        visit(doc, child, Some(el))?;
    }
    Ok(())
}

/// `Theme._translate_tags` + `Theme._create_attr`. A missing text is Python's `None`.
fn create_attr(doc: &mut Vec<(String, Value)>, master: &str, element: &str, value: Option<&str>) -> Result<()> {
    let mut master = master.trim().to_string();
    let mut element = element.trim().to_string();
    let value = value.unwrap_or("None").trim().to_string();
    if master == "display" {
        if element == "wrapStyle" {
            return Ok(());
        }
        if element.starts_with("shadow") || element.starts_with("outline") {
            master = "font_main".into();
        }
    }
    let mut bool_value = None;
    if element == "weight" {
        element = "bold".into();
        bool_value = Some(value != "Normal");
    }
    if element == "proportion" {
        element = "size".into();
    }
    let field = de_hump(&element);
    let tag = format!("{master}_{field}");
    let v = if BOOLEAN_LIST.contains(&field.as_str()) {
        Value::Bool(bool_value.unwrap_or_else(|| str_to_bool(&value)))
    } else if INTEGER_LIST.contains(&field.as_str()) {
        let n = match bool_value {
            Some(b) => b as i64,
            None => value.replace('_', "").parse::<i64>().map_err(|_| anyhow!("Invalid number {value:?} for {tag}"))?,
        };
        json!(n)
    } else {
        let s = match bool_value {
            Some(b) => if b { "True" } else { "False" }.to_string(),
            None if value == "None" => String::new(),
            None => value,
        };
        Value::String(s.trim().to_string())
    };
    set_key(doc, &tag, v);
    Ok(())
}

fn str_to_bool(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "true" | "yes" | "y")
}

/// openlp.core.common.de_hump: "horizontalAlign" -> "horizontal_align".
fn de_hump(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    // (.)([A-Z][a-z]+) -> \1_\2
    let mut first = String::new();
    let mut i = 0;
    while i < c.len() {
        if i + 2 < c.len() && c[i + 1].is_ascii_uppercase() && c.get(i + 2).is_some_and(|x| x.is_ascii_lowercase()) {
            first.push(c[i]);
            first.push('_');
            let mut j = i + 1;
            first.push(c[j]);
            j += 1;
            while j < c.len() && c[j].is_ascii_lowercase() {
                first.push(c[j]);
                j += 1;
            }
            i = j;
        } else {
            first.push(c[i]);
            i += 1;
        }
    }
    // ([a-z0-9])([A-Z]) -> \1_\2
    let c: Vec<char> = first.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if i + 1 < c.len() && (c[i].is_ascii_lowercase() || c[i].is_ascii_digit()) && c[i + 1].is_ascii_uppercase() {
            out.push(c[i]);
            out.push('_');
            out.push(c[i + 1]);
            i += 2;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out.to_lowercase()
}

fn set_key(doc: &mut Vec<(String, Value)>, key: &str, v: Value) {
    match doc.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = v,
        None => doc.push((key.to_string(), v)),
    }
}

/// A minimal element tree (what lxml.objectify gives OpenLP): tag, attributes in document
/// order, the text before the first child (blank text is `None`), children.
#[derive(Debug)]
struct XNode {
    tag: String,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    children: Vec<XNode>,
}

impl XNode {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
}

fn parse_xml_tree(xml: &str) -> Result<XNode> {
    use quick_xml::Reader;
    use quick_xml::events::{BytesStart, Event};

    const MAX_XML_DEPTH: usize = 64;
    const MAX_XML_ELEMENTS: usize = 10_000;

    fn start(e: &BytesStart) -> Result<XNode> {
        let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
        let mut attrs = Vec::new();
        for a in e.attributes() {
            let a = a.map_err(|e| anyhow!("Invalid theme XML: {e}"))?;
            let k = String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned();
            let v = a.unescape_value().map_err(|e| anyhow!("Invalid theme XML: {e}"))?.into_owned();
            attrs.push((k, v));
        }
        Ok(XNode { tag, attrs, text: None, children: Vec::new() })
    }

    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<XNode> = Vec::new();
    let mut root: Option<XNode> = None;
    let mut elements: usize = 0;
    loop {
        let ev = reader.read_event().map_err(|e| anyhow!("Invalid theme XML: {e}"))?;
        match ev {
            Event::Start(e) => {
                elements += 1;
                if elements > MAX_XML_ELEMENTS {
                    bail!("Invalid theme XML: too many elements");
                }
                if stack.len() >= MAX_XML_DEPTH {
                    bail!("Invalid theme XML: nesting too deep");
                }
                stack.push(start(&e)?);
            }
            Event::Empty(e) => {
                elements += 1;
                if elements > MAX_XML_ELEMENTS {
                    bail!("Invalid theme XML: too many elements");
                }
                if stack.len() >= MAX_XML_DEPTH {
                    bail!("Invalid theme XML: nesting too deep");
                }
                let node = start(&e)?;
                match stack.last_mut() {
                    Some(p) => p.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::Text(t) => {
                if let Some(cur) = stack.last_mut().filter(|c| c.children.is_empty()) {
                    let s = t.unescape().map_err(|e| anyhow!("Invalid theme XML: {e}"))?;
                    cur.text.get_or_insert_with(String::new).push_str(&s);
                }
            }
            Event::CData(t) => {
                if let Some(cur) = stack.last_mut().filter(|c| c.children.is_empty()) {
                    cur.text.get_or_insert_with(String::new).push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::End(_) => {
                let mut node = stack.pop().ok_or_else(|| anyhow!("Invalid theme XML"))?;
                if node.text.as_deref().is_some_and(|t| t.trim().is_empty()) {
                    node.text = None;
                }
                match stack.last_mut() {
                    Some(p) => p.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        bail!("Invalid theme XML: unclosed <{}>", stack.last().unwrap().tag);
    }
    root.ok_or_else(|| anyhow!("Invalid theme XML: empty document"))
}

// ---------------------------------------------------------------------------------------------
// JSON as OpenLP (Python's json.dumps) writes it
// ---------------------------------------------------------------------------------------------

/// A JSON object's top-level fields in file order (serde_json's own map is sorted here).
struct Ordered(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> std::result::Result<Ordered, A::Error> {
                let mut out: Vec<(String, Value)> = Vec::new();
                while let Some((k, v)) = m.next_entry::<String, Value>()? {
                    set_key(&mut out, &k, v);
                }
                Ok(Ordered(out))
            }
        }
        d.deserialize_map(V)
    }
}

pub(crate) fn parse_ordered(bytes: &[u8]) -> Result<Vec<(String, Value)>> {
    Ok(serde_json::from_slice::<Ordered>(strip_bom(bytes))?.0)
}

/// `json.dumps(obj)` with Python's defaults: ", " and ": " separators, non-ASCII escaped. A Path
/// object keeps OpenLP's key order ("parts" before "json_meta").
pub fn py_json_dumps(doc: &[(String, Value)]) -> String {
    let mut out = String::with_capacity(2048);
    out.push('{');
    for (i, (k, v)) in doc.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        py_str(k, &mut out);
        out.push_str(": ");
        py_value(v, &mut out);
    }
    out.push('}');
    out
}

/// The same for one value (a Path in a database column, say).
pub fn py_json_value(v: &Value) -> String {
    let mut out = String::new();
    py_value(v, &mut out);
    out
}

fn py_value(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(f) = n.as_f64().filter(|_| n.is_f64()) {
                let s = f.to_string();
                out.push_str(&s);
                if !s.contains(['.', 'e', 'E']) {
                    out.push_str(".0");
                }
            } else {
                out.push_str(&n.to_string());
            }
        }
        Value::String(s) => py_str(s, out),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                py_value(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by_key(|k| match k.as_str() {
                "parts" => 0,
                "json_meta" => 2,
                _ => 1,
            });
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                py_str(k, out);
                out.push_str(": ");
                py_value(&o[k.as_str()], out);
            }
            out.push('}');
        }
    }
}

fn py_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            ' '..='~' => out.push(ch),
            _ => {
                let mut buf = [0u16; 2];
                for unit in ch.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------------------------------------
// Preview and thumbnail
// ---------------------------------------------------------------------------------------------

/// Preview size: 16:9 like the display; OpenLP's thumbnail is that scaled to 88 pixels high.
const PREVIEW_W: u32 = 384;
const PREVIEW_H: u32 = 216;
const THUMB_H: u32 = 88;

/// The preview and thumbnail for `themes/<name>.png` and `themes/thumbnails/<name>.png`
/// (OpenLP's `save_preview` and `create_thumb`), drawn in memory. The picture is the theme's
/// background; OpenLP adds sample text when it renders its own previews and does so again
/// whenever the theme is edited there.
pub fn render_previews(doc: &[(String, Value)], bg: Option<&Path>) -> (image::RgbImage, image::RgbImage) {
    let img = render_background(doc, bg, PREVIEW_W, PREVIEW_H);
    let tw = (PREVIEW_W as f64 * THUMB_H as f64 / PREVIEW_H as f64).round() as u32;
    let thumb = image::imageops::resize(&img, tw, THUMB_H, image::imageops::FilterType::Triangle);
    (img, thumb)
}

fn save_previews(themes_dir: &Path, name: &str, (img, thumb): &(image::RgbImage, image::RgbImage)) -> Result<()> {
    let preview = themes_dir.join(format!("{name}.png"));
    save_png_atomic(&image::DynamicImage::ImageRgb8(img.clone()), &preview)?;
    let thumbs = themes_dir.join("thumbnails");
    std::fs::create_dir_all(&thumbs)?;
    save_png_atomic(&image::DynamicImage::ImageRgb8(thumb.clone()), &thumbs.join(format!("{name}.png")))?;
    Ok(())
}

fn save_png_atomic(img: &image::DynamicImage, path: &Path) -> Result<()> {
    let tmp = path.with_extension(format!("png.{}.tmp", std::process::id()));
    img.save_with_format(&tmp, image::ImageFormat::Png)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn render_background(doc: &[(String, Value)], bg: Option<&Path>, w: u32, h: u32) -> image::RgbImage {
    let get = |k: &str| doc.iter().find(|(key, _)| key == k).and_then(|(_, v)| v.as_str()).unwrap_or("");
    let kind = get("background_type");
    if kind == "image" {
        let picture = bg.and_then(|p| image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok());
        if let Some(pic) = picture {
            // Drawn to cover the slide, as the display does (background-size: cover).
            return pic.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgb8();
        }
        return image::RgbImage::from_pixel(w, h, parse_color(get("background_border_color")));
    }
    if kind == "gradient" {
        let a = parse_color(get("background_start_color"));
        let b = parse_color(get("background_end_color"));
        let dir = get("background_direction");
        return image::RgbImage::from_fn(w, h, |x, y| {
            let t = gradient_t(dir, x as f64 + 0.5, y as f64 + 0.5, w as f64, h as f64);
            image::Rgb([0, 1, 2].map(|i| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * t).round() as u8))
        });
    }
    image::RgbImage::from_pixel(w, h, parse_color(get("background_color")))
}

/// Position along the gradient, 0..1, matching the display's CSS: horizontal 90deg,
/// vertical 180deg, leftTop 135deg, leftBottom 45deg, circular a radial gradient.
fn gradient_t(dir: &str, x: f64, y: f64, w: f64, h: f64) -> f64 {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let t = if dir == "circular" {
        ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / (cx * cx + cy * cy).sqrt()
    } else {
        let deg: f64 = match dir {
            "horizontal" => 90.0,
            "leftTop" => 135.0,
            "leftBottom" => 45.0,
            _ => 180.0,
        };
        let (dx, dy) = (deg.to_radians().sin(), -deg.to_radians().cos());
        let len = (w * dx).abs() + (h * dy).abs();
        ((x - cx) * dx + (y - cy) * dy) / len + 0.5
    };
    t.clamp(0.0, 1.0)
}

fn parse_color(s: &str) -> image::Rgb<u8> {
    let hex = s.trim().trim_start_matches('#');
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return image::Rgb([0, 0, 0]); // also keeps the byte slicing below on char boundaries
    }
    let full: String = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex.to_string(),
        8 => hex[2..].to_string(), // Qt's #AARRGGBB
        _ => return image::Rgb([0, 0, 0]),
    };
    let p = |i: usize| u8::from_str_radix(&full[i..i + 2], 16).unwrap_or(0);
    image::Rgb([p(0), p(2), p(4)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const XML_IMAGE: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<theme version="2.0">
  <name>Blue Sky</name>
  <background type="image">
    <filename>sky.png</filename>
    <borderColor>#112233</borderColor>
  </background>
  <font type="main">
    <name>DejaVu Sans</name>
    <color>#FFFF00</color>
    <size>52</size>
    <bold>True</bold>
    <italics>False</italics>
    <line_adjustment>4</line_adjustment>
    <location override="True" x="20" y="30" width="1800" height="900"/>
    <shadow shadowColor="#101010" shadowSize="3">True</shadow>
    <outline outlineColor="#202020" outlineSize="1">False</outline>
  </font>
  <font type="footer">
    <name>Arial</name>
    <color>#FFFFFF</color>
    <size>14</size>
    <bold>False</bold>
    <italics>True</italics>
    <line_adjustment>0</line_adjustment>
    <location override="False" x="10" y="1000" width="1900" height="70"/>
    <shadow shadowColor="#000000" shadowSize="5">False</shadow>
    <outline outlineColor="#000000" outlineSize="2">False</outline>
  </font>
  <display>
    <horizontalAlign>2</horizontalAlign>
    <verticalAlign>1</verticalAlign>
    <slideTransition>True</slideTransition>
  </display>
</theme>"##;

    fn get<'a>(doc: &'a [(String, Value)], k: &str) -> &'a Value {
        &doc.iter().find(|(key, _)| key == k).unwrap_or_else(|| panic!("missing {k}")).1
    }

    #[test]
    fn converts_openlp2_xml_like_openlp() {
        let (name, doc) = xml_theme_to_json(XML_IMAGE).unwrap();
        assert_eq!(name, "Blue Sky");
        assert_eq!(get(&doc, "theme_name"), "Blue Sky");
        assert_eq!(get(&doc, "background_type"), "image");
        assert_eq!(get(&doc, "background_border_color"), "#112233");
        assert_eq!(get(&doc, "background_filename"), &path_value(&["Blue Sky".into(), "sky.png".into()]));
        assert_eq!(get(&doc, "font_main_name"), "DejaVu Sans");
        assert_eq!(get(&doc, "font_main_color"), "#FFFF00");
        assert_eq!(get(&doc, "font_main_size"), 52);
        assert_eq!(get(&doc, "font_main_bold"), true);
        assert_eq!(get(&doc, "font_main_line_adjustment"), 4);
        assert_eq!(get(&doc, "font_main_override"), true);
        assert_eq!((get(&doc, "font_main_x"), get(&doc, "font_main_y")), (&json!(20), &json!(30)));
        assert_eq!((get(&doc, "font_main_width"), get(&doc, "font_main_height")), (&json!(1800), &json!(900)));
        assert_eq!(get(&doc, "font_main_shadow"), true);
        assert_eq!(get(&doc, "font_main_shadow_color"), "#101010");
        assert_eq!(get(&doc, "font_main_shadow_size"), 3);
        assert_eq!(get(&doc, "font_main_outline"), false);
        assert_eq!(get(&doc, "font_main_outline_size"), 1);
        assert_eq!(get(&doc, "font_main_location"), "");
        assert_eq!(get(&doc, "font_footer_italics"), true);
        assert_eq!(get(&doc, "font_footer_y"), 1000);
        assert_eq!(get(&doc, "display_horizontal_align"), 2);
        assert_eq!(get(&doc, "display_vertical_align"), 1);
        assert_eq!(get(&doc, "display_slide_transition"), true);
        assert_eq!(get(&doc, "version"), 2);
        // OpenLP's attribute order: theme.json's fields, then background_source and version.
        let keys: Vec<&str> = doc.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys.first(), Some(&"background_border_color"));
        assert_eq!(&keys[keys.len() - 3..], &["theme_name", "background_source", "version"]);
        let text = py_json_dumps(&doc);
        assert!(text.starts_with(r##"{"background_border_color": "#112233", "background_color": "#000000", "##));
        assert!(text.contains(r#""background_filename": {"parts": ["Blue Sky", "sky.png"], "json_meta": {"class": "Path", "version": 1}}"#));
        // And it reads back as the theme OpenWorship shows.
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["font_main_size"], 52);
    }

    /// OpenLP 3.1.7's own conversion of this XML (Theme().parse + extend_image_filename +
    /// export_theme, run with lxml and a 1920x1080 screen), byte for byte.
    #[test]
    fn xml_conversion_is_byte_identical_to_openlp() {
        let xml = r##"<?xml version="1.0" encoding="utf-8"?>
<theme version="2.0"><name>Есенна гора</name><background type="image"><filename>autumn.jpg</filename><borderColor>#000000</borderColor></background><font type="main"><name>Arial</name><color>#FFFFFF</color><size>48</size><bold>True</bold><italics>False</italics><line_adjustment>2</line_adjustment><location override="False" x="10" y="10" width="1900" height="960"/><shadow shadowColor="#000000" shadowSize="5">True</shadow><outline outlineColor="#000000" outlineSize="2">True</outline></font><font type="footer"><name>Arial</name><color>#FFFFFF</color><size>12</size><bold>False</bold><italics>False</italics><line_adjustment>0</line_adjustment><location override="False" x="10" y="980" width="1900" height="90"/><shadow shadowColor="#000000" shadowSize="5">True</shadow><outline outlineColor="#000000" outlineSize="2">False</outline></font><display><horizontalAlign>2</horizontalAlign><verticalAlign>1</verticalAlign><slideTransition>False</slideTransition></display></theme>"##;
        let openlp = r##"{"background_border_color": "#000000", "background_color": "#000000", "background_direction": "vertical", "background_end_color": "#000000", "background_filename": {"parts": ["\u0415\u0441\u0435\u043d\u043d\u0430 \u0433\u043e\u0440\u0430", "autumn.jpg"], "json_meta": {"class": "Path", "version": 1}}, "background_start_color": "#000000", "background_type": "image", "display_horizontal_align": 2, "display_horizontal_align_footer": 0, "display_slide_transition": false, "display_slide_transition_type": 0, "display_slide_transition_speed": 0, "display_slide_transition_direction": 0, "display_slide_transition_reverse": false, "display_vertical_align": 1, "display_vertical_align_footer": 0, "font_footer_bold": false, "font_footer_color": "#FFFFFF", "font_footer_height": 90, "font_footer_italics": false, "font_footer_line_adjustment": 0, "font_footer_letter_adjustment": 0, "font_footer_location": "", "font_footer_name": "Arial", "font_footer_outline": false, "font_footer_outline_color": "#000000", "font_footer_outline_size": 2, "font_footer_override": false, "font_footer_shadow": true, "font_footer_shadow_color": "#000000", "font_footer_shadow_size": 5, "font_footer_size": 12, "font_footer_width": 1900, "font_footer_x": 10, "font_footer_y": 980, "font_main_bold": true, "font_main_color": "#FFFFFF", "font_main_height": 960, "font_main_italics": false, "font_main_line_adjustment": 2, "font_main_letter_adjustment": 0, "font_main_location": "", "font_main_name": "Arial", "font_main_outline": true, "font_main_outline_color": "#000000", "font_main_outline_size": 2, "font_main_override": false, "font_main_shadow": true, "font_main_shadow_color": "#000000", "font_main_shadow_size": 5, "font_main_size": 48, "font_main_width": 1900, "font_main_x": 10, "font_main_y": 10, "theme_name": "\u0415\u0441\u0435\u043d\u043d\u0430 \u0433\u043e\u0440\u0430", "background_source": null, "version": 2}"##;
        let (name, doc) = xml_theme_to_json(xml).unwrap();
        assert_eq!(name, "Есенна гора");
        assert_eq!(py_json_dumps(&doc), openlp);
    }

    #[test]
    fn converts_older_xml_variants() {
        // OpenLP 1.9-era tags: weight/proportion, shadow and outline under <display>, wrapStyle.
        let xml = r##"<theme version="2.0"><name> Old </name>
            <background type="gradient"><startColor>#000000</startColor><endColor>#0000ff</endColor><direction>horizontal</direction></background>
            <font type="main"><name>Tahoma</name><proportion>30</proportion><weight>Normal</weight></font>
            <display><shadow color="#333333" size="4">True</shadow><outline>True</outline><wrapStyle>0</wrapStyle><horizontalAlign>0</horizontalAlign></display>
        </theme>"##;
        let (name, doc) = xml_theme_to_json(xml).unwrap();
        assert_eq!(name, "Old");
        assert_eq!(get(&doc, "background_type"), "gradient");
        assert_eq!(get(&doc, "background_end_color"), "#0000ff");
        assert_eq!(get(&doc, "background_direction"), "horizontal");
        assert_eq!(get(&doc, "background_filename"), &Value::Null);
        assert_eq!(get(&doc, "font_main_size"), 30);
        assert_eq!(get(&doc, "font_main_bold"), false);
        assert_eq!(get(&doc, "font_main_shadow"), true);
        assert_eq!(get(&doc, "font_main_shadow_color"), "#333333");
        assert_eq!(get(&doc, "font_main_shadow_size"), 4);
        assert_eq!(get(&doc, "font_main_outline"), true);
        assert!(doc.iter().all(|(k, _)| !k.contains("wrap")));
    }

    #[test]
    fn rejects_old_or_nameless_xml() {
        assert!(xml_theme_to_json(r#"<theme version="1.0"><name>x</name></theme>"#).is_err());
        assert!(xml_theme_to_json(r#"<theme><name>x</name></theme>"#).is_err());
        assert!(xml_theme_to_json(r#"<theme version="2.0"></theme>"#).is_err());
        assert!(xml_theme_to_json(r#"<theme version="2.0"><name>x</name><font type="main"><size>big</size></font></theme>"#).is_err());
        assert!(xml_theme_to_json("not xml at all <").is_err());
    }

    #[test]
    fn de_hump_matches_openlp() {
        assert_eq!(de_hump("horizontalAlign"), "horizontal_align");
        assert_eq!(de_hump("shadowColor"), "shadow_color");
        assert_eq!(de_hump("line_adjustment"), "line_adjustment");
        assert_eq!(de_hump("slideTransition"), "slide_transition");
        assert_eq!(de_hump("x"), "x");
    }

    #[test]
    fn python_style_json() {
        let doc = vec![("a".to_string(), json!("Тема \"1\"")), ("b".to_string(), json!(0.0)), ("c".to_string(), json!([1, true, null]))];
        assert_eq!(py_json_dumps(&doc), r#"{"a": "\u0422\u0435\u043c\u0430 \"1\"", "b": 0.0, "c": [1, true, null]}"#);
        let back = parse_ordered(py_json_dumps(&doc).as_bytes()).unwrap();
        assert_eq!(back, doc);
    }

    #[test]
    fn zip_entry_safety() {
        assert_eq!(safe_entry_parts("Blue/Blue.json"), Some(vec!["Blue".into(), "Blue.json".into()]));
        assert_eq!(safe_entry_parts("Blue\\bg.jpg"), Some(vec!["Blue".into(), "bg.jpg".into()]));
        assert_eq!(safe_entry_parts("Blue/"), Some(vec!["Blue".into()]));
        for bad in [
            "../evil.json", "Blue/../../evil", "/etc/passwd", "\\\\server\\share\\x", "C:\\Windows\\x", "C:/x", "Blue/bg.jpg:stream",
            "..\\x", "Blue/.. /x", "", "a\0b",
        ] {
            assert_eq!(safe_entry_parts(bad), None, "{bad:?} should be refused");
        }
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            if name.ends_with('/') {
                z.add_directory(*name, zip::write::SimpleFileOptions::default()).unwrap();
            } else {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data).unwrap();
            }
        }
        z.finish().unwrap().into_inner()
    }

    fn png_bytes() -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(64, 36, image::Rgb([200, 100, 50]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn setup() -> (tempfile::TempDir, ThemeStore) {
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(data.path().join("themes")).unwrap();
        let store = ThemeStore::open(&data.path().join("themes")).unwrap();
        (data, store)
    }

    #[test]
    fn refuses_path_traversal_and_writes_nothing() {
        let (data, store) = setup();
        let json = br#"{"theme_name": "Evil", "background_type": "solid"}"#;
        let z = make_zip(&[("Evil/Evil.json", json), ("Evil/../../outside.txt", b"x")]);
        let o = import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Ask);
        assert_eq!(o.status, Status::Error);
        assert!(o.error.unwrap().contains("Unsafe path"));
        assert!(!data.path().join("themes/Evil").exists());
        assert!(!data.path().join("outside.txt").exists());
        assert!(!data.path().parent().unwrap().join("outside.txt").exists());
    }

    #[test]
    fn imports_json_theme_and_asks_before_replacing() {
        let (data, store) = setup();
        // A path from another computer: fixed to the theme folder because the file came along.
        let json = br#"{"background_type": "image", "background_filename": {"parts": ["C:\\", "Users", "x", "AppData", "openlp", "themes", "Sky", "photo.png"], "json_meta": {"class": "Path", "version": 1}}, "theme_name": "Sky", "font_main_size": 50}"#;
        let png = png_bytes();
        let z = make_zip(&[("Sky/", b""), ("Sky/Sky.json", json), ("Sky/photo.png", &png), ("Sky.png", &png)]);

        let o = import_otz(&store, data.path(), Cursor::new(z.clone()), &OnConflict::Ask);
        assert_eq!(o.status, Status::Imported, "{o:?}");
        let themes = data.path().join("themes");
        assert!(themes.join("Sky/photo.png").is_file());
        assert!(!themes.join("Sky/Sky.png").exists(), "top-level preview in the zip is not unpacked");
        assert!(themes.join("Sky.png").is_file(), "preview");
        assert!(themes.join("thumbnails/Sky.png").is_file(), "thumbnail");
        assert_eq!(image::image_dimensions(themes.join("thumbnails/Sky.png")).unwrap(), (156, 88));
        let doc = parse_ordered(&std::fs::read(themes.join("Sky/Sky.json")).unwrap()).unwrap();
        assert_eq!(get(&doc, "background_filename"), &path_value(&["Sky".into(), "photo.png".into()]));
        assert_eq!(doc[0].0, "background_type", "field order kept");
        assert!(store.get("Sky").is_some() && store.bg_path("Sky").is_some());

        // Same theme again: a conflict, nothing touched.
        let o = import_otz(&store, data.path(), Cursor::new(z.clone()), &OnConflict::Ask);
        assert_eq!(o.status, Status::Conflict);
        assert_eq!(o.suggested_name.as_deref(), Some("Sky (2)"));
        assert_eq!(import_otz(&store, data.path(), Cursor::new(z.clone()), &OnConflict::Skip).status, Status::Skipped);

        // Under another name: folder, JSON name and background path follow.
        let o = import_otz(&store, data.path(), Cursor::new(z.clone()), &OnConflict::Rename("Sky copy".into()));
        assert_eq!(o.status, Status::Imported);
        let doc = parse_ordered(&std::fs::read(themes.join("Sky copy/Sky copy.json")).unwrap()).unwrap();
        assert_eq!(get(&doc, "theme_name"), "Sky copy");
        assert_eq!(get(&doc, "background_filename"), &path_value(&["Sky copy".into(), "photo.png".into()]));
        assert!(store.bg_path("Sky copy").unwrap().ends_with("Sky copy/photo.png"));

        // Replace: the old one is moved aside, not deleted.
        let o = import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Replace);
        assert_eq!(o.status, Status::Replaced);
        assert!(themes.join("Sky/Sky.json").is_file());
        let backups: Vec<_> = std::fs::read_dir(data.path().join("openworship_replaced_themes")).unwrap().collect();
        assert_eq!(backups.len(), 1);
        let b = backups[0].as_ref().unwrap().path();
        assert!(b.join("Sky/Sky.json").is_file() && b.join("Sky.png").is_file() && b.join("thumbnails/Sky.png").is_file());
        assert_eq!(std::fs::read_dir(data.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(".openworship-otz")).count(), 0);
    }

    #[test]
    fn bad_colour_or_name_never_half_installs() {
        let (data, store) = setup();
        let themes = data.path().join("themes");
        let ok = br##"{"theme_name": "Bad", "background_type": "solid", "background_color": "#112233"}"##;
        assert_eq!(import_otz(&store, data.path(), Cursor::new(make_zip(&[("Bad/Bad.json", ok)])), &OnConflict::Ask).status, Status::Imported);
        // "#a\u{e9}\u{e9}b" is 6 bytes: slicing it as hex used to panic after the folder was replaced.
        let bad = "{\"theme_name\": \"Bad\", \"background_type\": \"gradient\", \"background_start_color\": \"#a\u{e9}\u{e9}b\", \"background_end_color\": \"#FF\u{e9}\"}";
        let o = import_otz(&store, data.path(), Cursor::new(make_zip(&[("Bad/Bad.json", bad.as_bytes())])), &OnConflict::Replace);
        assert_eq!(o.status, Status::Replaced, "{o:?}");
        assert!(themes.join("Bad.png").is_file() && store.get("Bad").is_some());
        assert_eq!(parse_color("#a\u{e9}\u{e9}b"), image::Rgb([0, 0, 0]));
        assert_eq!(parse_color("#FF8000"), image::Rgb([255, 128, 0]));

        // Names that would be the themes folder itself, its parent or OpenLP's thumbnails.
        std::fs::create_dir_all(themes.join("thumbnails")).unwrap();
        std::fs::write(themes.join("thumbnails").join("Bad.png"), b"x").unwrap();
        let fine = make_zip(&[("x/x.json", b"{\"theme_name\": \"Fine\"}")]);
        assert_eq!(import_otz(&store, data.path(), Cursor::new(fine.clone()), &OnConflict::Ask).status, Status::Imported);
        for name in [". .. .", ". . .", "thumbnails", "CON"] {
            let json = format!("{{\"theme_name\": \"{name}\", \"background_type\": \"solid\"}}");
            for mode in [OnConflict::Ask, OnConflict::Replace] {
                let o = import_otz(&store, data.path(), Cursor::new(make_zip(&[("x/x.json", json.as_bytes())])), &mode);
                assert_eq!(o.status, Status::Error, "{name}: {o:?}");
            }
            let o = import_otz(&store, data.path(), Cursor::new(fine.clone()), &OnConflict::Rename(name.into()));
            assert_eq!(o.status, Status::Error, "rename to {name}: {o:?}");
        }
        assert!(themes.join("thumbnails").join("Bad.png").is_file());
        assert!(themes.join("Bad").join("Bad.json").is_file());
        assert!(!data.path().join("openworship_replaced_themes").join("thumbnails").exists());
        let leftovers = std::fs::read_dir(data.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(".openworship-otz")).count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn refuses_zip_bombs() {
        let (data, store) = setup();
        let themes = data.path().join("themes");
        let json = br#"{"theme_name": "Bomb", "background_type": "image", "background_filename": {"parts": ["Bomb", "bg.png"]}}"#;
        // An entry that says it is 2 GB when unpacked.
        let mut z = crate::zip_limits::tests::zeros_zip("Bomb/bg.png", 1024 * 1024);
        crate::zip_limits::tests::fake_size(&mut z, 0x8000_0000);
        let mut zip = zip::ZipWriter::new_append(Cursor::new(z)).unwrap();
        zip.start_file("Bomb/Bomb.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(json).unwrap();
        let z = zip.finish().unwrap().into_inner();
        let o = import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Ask);
        assert_eq!(o.status, Status::Error);
        assert!(o.error.as_deref().unwrap().contains("too big when unpacked"), "{o:?}");

        // One that says 1 KB but unpacks to 1 MB.
        let mut z = crate::zip_limits::tests::zeros_zip("Bomb/bg.png", 1024 * 1024);
        crate::zip_limits::tests::fake_size(&mut z, 1024);
        let mut zip = zip::ZipWriter::new_append(Cursor::new(z)).unwrap();
        zip.start_file("Bomb/Bomb.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(json).unwrap();
        let z = zip.finish().unwrap().into_inner();
        let o = import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Ask);
        assert_eq!(o.status, Status::Error);
        assert!(o.error.as_deref().unwrap().contains("more than it says"), "{o:?}");

        // Too many entries.
        let many: Vec<(String, Vec<u8>)> = (0..1001).map(|i| (format!("Bomb/{i}.txt"), Vec::new())).collect();
        let mut entries: Vec<(&str, &[u8])> = many.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
        entries.push(("Bomb/Bomb.json", json));
        let o = import_otz(&store, data.path(), Cursor::new(make_zip(&entries)), &OnConflict::Ask);
        assert!(o.error.as_deref().unwrap_or("").contains("too many files"), "{o:?}");
        assert!(!themes.join("Bomb").exists());
    }

    #[test]
    fn imports_openlp2_xml_theme() {
        let (data, store) = setup();
        let png = png_bytes();
        let z = make_zip(&[("Blue Sky/Blue Sky.xml", XML_IMAGE.as_bytes()), ("Blue Sky/sky.png", &png)]);
        let o = import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Ask);
        assert_eq!(o.status, Status::Imported, "{o:?}");
        assert!(o.converted);
        let dir = data.path().join("themes/Blue Sky");
        assert!(dir.join("Blue Sky.json").is_file());
        assert!(!dir.join("Blue Sky.xml").exists(), "OpenLP removes the converted xml");
        let t = store.get("Blue Sky").unwrap();
        assert_eq!(t.font_main_size, 52);
        assert_eq!(t.font_main_color, "#FFFF00");
        assert!(store.bg_path("Blue Sky").is_some());
    }

    #[test]
    fn rejects_bad_files() {
        let (data, store) = setup();
        let o = import_otz(&store, data.path(), Cursor::new(b"not a zip".to_vec()), &OnConflict::Ask);
        assert_eq!(o.status, Status::Error);
        let z = make_zip(&[("A/A.json", b"{}"), ("A/B.json", b"{}")]);
        // Two json and no xml: "contains 0 theme files" in OpenLP's terms; either way an error.
        assert_eq!(import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Ask).status, Status::Error);
        let z = make_zip(&[("A/A.json", b"{not json")]);
        assert_eq!(import_otz(&store, data.path(), Cursor::new(z), &OnConflict::Ask).status, Status::Error);
        assert_eq!(std::fs::read_dir(data.path().join("themes")).unwrap().count(), 0);
    }

    #[test]
    fn export_matches_openlp_layout() {
        let (data, store) = setup();
        let dir = data.path().join("themes/Grad");
        std::fs::create_dir_all(&dir).unwrap();
        let json = br#"{"theme_name": "Grad", "background_type": "gradient"}"#;
        std::fs::write(dir.join("Grad.json"), json).unwrap();
        std::fs::write(dir.join("bg.jpg"), b"jpg").unwrap();
        let bytes = export_theme_dir(&dir).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert_eq!(names, ["Grad/Grad.json", "Grad/bg.jpg"]);
        for i in 0..z.len() {
            assert_eq!(z.by_index(i).unwrap().compression(), zip::CompressionMethod::Stored);
        }
        let mut s = String::new();
        z.by_name("Grad/Grad.json").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s.as_bytes(), json);
        // And it imports back under a new name.
        store.reload().unwrap();
        let o = import_otz(&store, data.path(), Cursor::new(bytes), &OnConflict::Ask);
        assert_eq!(o.status, Status::Conflict);
    }

    #[test]
    fn gradient_preview_directions() {
        let doc = vec![
            ("background_type".to_string(), json!("gradient")),
            ("background_start_color".to_string(), json!("#000000")),
            ("background_end_color".to_string(), json!("#ffffff")),
            ("background_direction".to_string(), json!("horizontal")),
        ];
        let img = render_background(&doc, None, 100, 50);
        assert!(img.get_pixel(0, 25)[0] < 10 && img.get_pixel(99, 25)[0] > 245);
        assert_eq!(parse_color("#FF8000"), image::Rgb([255, 128, 0]));
        assert_eq!(parse_color("#fff"), image::Rgb([255, 255, 255]));
    }

    #[test]
    fn xml_deep_nesting_rejected() {
        let depth = 200;
        let xml = format!("{}<name>Deep</name>{}", "<a>".repeat(depth), "</a>".repeat(depth));
        let err = parse_xml_tree(&xml).unwrap_err();
        assert!(err.to_string().contains("nesting too deep"), "{err}");
    }
}
