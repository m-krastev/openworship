use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use crate::sync::RwLock;

use crate::model::{OpenLpTheme, ThemeSummary};

#[derive(Debug, Clone)]
struct LoadedTheme {
    theme: OpenLpTheme,
    /// The theme's folder inside `Data/themes` (its name can differ from the theme's in case).
    dir: PathBuf,
    bg_path: Option<PathBuf>,
    thumb_path: Option<PathBuf>,
}

struct ThemeCache {
    themes: Vec<LoadedTheme>,
    by_name: HashMap<String, usize>,
}

pub struct ThemeStore {
    themes_dir: PathBuf,
    cache: RwLock<ThemeCache>,
    /// Goes up when the themes are read again.
    version: std::sync::atomic::AtomicU64,
}

impl ThemeStore {
    pub fn open(themes_dir: &Path) -> Result<Self> {
        let store = Self {
            themes_dir: themes_dir.to_path_buf(),
            cache: RwLock::new(ThemeCache {
                themes: Vec::new(),
                by_name: HashMap::new(),
            }),
            version: Default::default(),
        };
        store.reload()?;
        Ok(store)
    }

    pub fn reload(&self) -> Result<()> {
        let mut themes = Vec::new();
        let mut by_name = HashMap::new();

        if self.themes_dir.exists() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(&self.themes_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            entries.sort();

            for dir in entries {
                if let Some(loaded) = load_theme_dir(&self.themes_dir, &dir) {
                    let key = loaded.theme.name.to_lowercase();
                    let idx = themes.len();
                    by_name.insert(key, idx);
                    themes.push(loaded);
                }
            }
        }

        let mut guard = self.cache.write().unwrap();
        guard.themes = themes;
        guard.by_name = by_name;
        self.version.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    pub fn version(&self) -> u64 {
        self.version.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn count(&self) -> usize {
        self.cache.read().unwrap().themes.len()
    }

    pub fn list(&self) -> Vec<ThemeSummary> {
        let guard = self.cache.read().unwrap();
        guard
            .themes
            .iter()
            .map(|t| ThemeSummary {
                name: t.theme.name.clone(),
                background_type: t.theme.background_type.clone(),
                // The file's age in the URL: a replaced theme (import, edit) gets a fresh
                // picture even though the browser may keep the old one for a day.
                thumb_url: t.thumb_path.as_ref().map(|p| {
                    format!("/api/themes/{}/thumb?v={}", urlencoding_path(&t.theme.name), mtime_secs(p))
                }),
                bg_url: t.theme.bg_url.clone(),
                // The colour of the swatch shown without a thumbnail: a gradient theme's own
                // background_color is usually OpenLP's unused black.
                background_color: if t.theme.background_type == "gradient" {
                    t.theme.background_start_color.clone()
                } else {
                    t.theme.background_color.clone()
                },
            })
            .collect()
    }

    pub fn get(&self, name: &str) -> Option<OpenLpTheme> {
        let guard = self.cache.read().unwrap();
        guard
            .by_name
            .get(&name.trim().to_lowercase())
            .map(|&idx| guard.themes[idx].theme.clone())
    }

    pub fn thumb_path(&self, name: &str) -> Option<PathBuf> {
        let guard = self.cache.read().unwrap();
        guard
            .by_name
            .get(&name.trim().to_lowercase())
            .and_then(|&idx| guard.themes[idx].thumb_path.clone())
    }

    /// The folder a theme lives in, as found on disk.
    pub fn theme_dir(&self, name: &str) -> Option<PathBuf> {
        let guard = self.cache.read().unwrap();
        guard
            .by_name
            .get(&name.trim().to_lowercase())
            .map(|&idx| guard.themes[idx].dir.clone())
    }

    pub fn themes_dir(&self) -> &Path {
        &self.themes_dir
    }

    pub fn bg_path(&self, name: &str) -> Option<PathBuf> {
        let guard = self.cache.read().unwrap();
        guard
            .by_name
            .get(&name.trim().to_lowercase())
            .and_then(|&idx| guard.themes[idx].bg_path.clone())
    }

    /// Save (create or update) an OpenLP-compatible theme JSON in `Data/themes/<name>/<name>.json`.
    ///
    /// The existing JSON is updated in place: only the fields the editor knows about are
    /// written, so transitions, border colour, footer/main background colours and anything a
    /// newer OpenLP adds are kept. The file is replaced atomically.
    pub fn save_theme(&self, theme: &OpenLpTheme) -> Result<OpenLpTheme> {
        crate::backup::before_write();
        let safe_name = sanitize_theme_name(&theme.name)?;
        let dir = self.themes_dir.join(&safe_name);
        std::fs::create_dir_all(&dir)?;
        let json_path = dir.join(format!("{}.json", safe_name));

        // The theme's fields in the order of its file (OpenLP's), so the file is written back
        // the way OpenLP writes it, and not at all when nothing changed.
        let original: Option<Vec<(String, Value)>> =
            std::fs::read(&json_path).ok().and_then(|raw| crate::otz::parse_ordered(&raw).ok());
        let existed = original.is_some();
        let mut doc: Vec<(String, Value)> =
            original.clone().unwrap_or_else(|| new_theme_template().into_iter().collect());
        let get = |doc: &[(String, Value)], k: &str| doc.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());

        let fields = theme_fields(theme, &safe_name);
        // What OpenWorship read from the file: a field missing from it that the editor sends
        // back unchanged (OpenWorship's default) is not added.
        let loaded = if existed { self.get(&safe_name).map(|t| theme_fields(&t, &safe_name)) } else { None };
        if let Value::Object(map) = fields {
            for (k, v) in map {
                // Don't add OpenWorship-only fields to an OpenLP theme unless they're actually used.
                let is_default = matches!(&v, Value::Null | Value::Bool(false))
                    || v.as_f64() == Some(0.0);
                let old = get(&doc, &k);
                let as_loaded = loaded.as_ref().and_then(|l| l.get(&k)) == Some(&v);
                if existed && old.is_none() && (is_default || as_loaded) {
                    continue;
                }
                // OpenLP's float (972.0) stays as it was when the editor didn't change it.
                let same_float = matches!((&old, v.as_i64()), (Some(Value::Number(old)), Some(new))
                    if old.as_i64().is_none() && old.as_f64().is_some_and(|f| f.round() as i64 == new));
                if same_float {
                    continue;
                }
                match doc.iter_mut().find(|(key, _)| *key == k) {
                    Some(slot) => slot.1 = v,
                    None => doc.push((k, v)),
                }
            }
        }

        if original.as_ref() != Some(&doc) {
            // Python's json.dumps, as OpenLP's Theme.export_theme writes it.
            write_atomic(&json_path, crate::otz::py_json_dumps(&doc).as_bytes())?;
        }
        self.reload()?;
        self.get(&safe_name)
            .ok_or_else(|| anyhow::anyhow!("Failed to reload saved theme"))
    }

    /// Rename a theme the way OpenLP does: move its folder, JSON and thumbnail and update the
    /// name inside the JSON. Callers update references (songs, settings) themselves.
    pub fn rename_theme(&self, old_name: &str, new_name: &str) -> Result<()> {
        crate::backup::before_write();
        let old_safe = sanitize_theme_name(old_name)?;
        let new_safe = sanitize_theme_name(new_name)?;
        if old_safe == new_safe {
            return Ok(());
        }
        let old_dir = self.themes_dir.join(&old_safe);
        let new_dir = self.themes_dir.join(&new_safe);
        if !old_dir.is_dir() {
            anyhow::bail!("Theme \"{}\" not found", old_safe);
        }
        if new_dir.exists() {
            anyhow::bail!("A theme called \"{}\" already exists", new_safe);
        }
        std::fs::rename(&old_dir, &new_dir)?;
        let old_json = new_dir.join(format!("{}.json", old_safe));
        let new_json = new_dir.join(format!("{}.json", new_safe));
        if old_json.exists() {
            std::fs::rename(&old_json, &new_json)?;
        }
        if let Ok(raw) = std::fs::read_to_string(&new_json) {
            if let Ok(Value::Object(mut doc)) = serde_json::from_str::<Value>(&raw) {
                doc.insert("theme_name".into(), Value::String(new_safe.clone()));
                // Background paths are stored as ["<theme folder>", "<file>"].
                for key in ["background_filename", "background_source"] {
                    if let Some(Value::Object(p)) = doc.get_mut(key) {
                        if let Some(Value::Array(parts)) = p.get_mut("parts") {
                            if parts.first().and_then(|v| v.as_str()) == Some(old_safe.as_str()) {
                                parts[0] = Value::String(new_safe.clone());
                            }
                        }
                    }
                }
                write_atomic(&new_json, serde_json::to_string_pretty(&Value::Object(doc))?.as_bytes())?;
            }
        }
        let old_png = self.themes_dir.join(format!("{}.png", old_safe));
        if old_png.exists() {
            let _ = std::fs::rename(&old_png, self.themes_dir.join(format!("{}.png", new_safe)));
        }
        self.reload()
    }

    /// Delete a theme the way OpenLP's Delete Theme does: its folder (JSON and background) and
    /// its thumbnails go. Today's backup is made first. Callers check that nothing uses it.
    pub fn delete_theme(&self, name: &str) -> Result<()> {
        let safe = sanitize_theme_name(name)?;
        let dir = self.themes_dir.join(&safe);
        if self.get(name).is_none() || !dir.is_dir() {
            anyhow::bail!("Theme \"{}\" not found", safe);
        }
        crate::backup::before_write();
        std::fs::remove_dir_all(&dir)?;
        let png = format!("{safe}.png");
        for p in [self.themes_dir.join(&png), self.themes_dir.join("thumbnails").join(&png)] {
            let _ = std::fs::remove_file(p);
        }
        self.reload()
    }

    /// Copy a theme under a new name: its whole JSON (every OpenLP field), background file and
    /// thumbnail, with the name and background path pointed at the new folder.
    pub fn duplicate_theme(&self, source_name: &str, new_name: &str) -> Result<OpenLpTheme> {
        if self.get(source_name).is_none() {
            anyhow::bail!("Source theme not found");
        }
        let src_safe = sanitize_theme_name(source_name)?;
        let safe_new = sanitize_theme_name(new_name)?;
        let dest_dir = self.themes_dir.join(&safe_new);
        if dest_dir.exists() {
            anyhow::bail!("A theme called \"{}\" already exists", safe_new);
        }
        std::fs::create_dir_all(&dest_dir)?;

        if let Some(src_bg) = self.bg_path(source_name) {
            if let Some(fname) = src_bg.file_name() {
                let _ = std::fs::copy(&src_bg, dest_dir.join(fname));
            }
        }
        if let Some(src_thumb) = self.thumb_path(source_name) {
            let _ = std::fs::copy(&src_thumb, self.themes_dir.join(format!("{}.png", safe_new)));
        }
        let src_json = self.themes_dir.join(&src_safe).join(format!("{}.json", src_safe));
        let mut doc = std::fs::read_to_string(&src_json)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_else(new_theme_template);
        doc.insert("theme_name".into(), Value::String(safe_new.clone()));
        for key in ["background_filename", "background_source"] {
            if let Some(Value::Object(p)) = doc.get_mut(key) {
                if let Some(Value::Array(parts)) = p.get_mut("parts") {
                    if parts.first().and_then(|v| v.as_str()) == Some(src_safe.as_str()) {
                        parts[0] = Value::String(safe_new.clone());
                    }
                }
            }
        }
        write_atomic(
            &dest_dir.join(format!("{}.json", safe_new)),
            serde_json::to_string_pretty(&Value::Object(doc))?.as_bytes(),
        )?;
        self.reload()?;
        self.get(&safe_new)
            .ok_or_else(|| anyhow::anyhow!("Failed to load duplicated theme"))
    }
}

/// A theme name that is safe as a folder name inside `Data/themes` on every system: no path
/// separators or characters Windows forbids, no leading/trailing dots or spaces (Windows drops
/// trailing ones, and "." / ".." are the folder itself and its parent), not OpenLP's own
/// `thumbnails` folder and not a Windows device name (CON, NUL, COM1, ...).
pub(crate) fn sanitize_theme_name(name: &str) -> Result<String> {
    let safe: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect();
    // Repeat: ". .. ." must not end up as "..".
    let safe = safe.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if safe.is_empty() {
        anyhow::bail!("Theme name cannot be empty");
    }
    if safe.eq_ignore_ascii_case("thumbnails") || is_windows_device_name(&safe) {
        anyhow::bail!("\"{safe}\" can't be used as a theme name");
    }
    Ok(safe)
}

/// Windows refuses these as file or folder names, with or without an extension.
fn is_windows_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        s if s.len() == 4 && (s.starts_with("COM") || s.starts_with("LPT")) => s.as_bytes()[3].is_ascii_digit(),
        s => {
            // COM¹, LPT² ...: Windows treats the superscript digits as device numbers too.
            let (head, tail) = s.split_at(s.char_indices().nth(3).map(|(i, _)| i).unwrap_or(s.len()));
            (head == "COM" || head == "LPT") && matches!(tail, "\u{b9}" | "\u{b2}" | "\u{b3}")
        }
    }
}

/// Write via a temporary file and rename, so a crash never leaves a half-written theme.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    crate::atomic::write(path, bytes)?;
    Ok(())
}

/// OpenLP 3 defaults for a brand-new theme (fields the editor doesn't expose).
fn new_theme_template() -> serde_json::Map<String, Value> {
    let v = json!({
        "background_border_color": "#000000",
        "background_filename": null,
        "background_source": null,
        "background_main_color": "#000000",
        "background_footer_color": "#000000",
        "background_video_color": "#000000",
        "display_slide_transition": false,
        "display_slide_transition_type": "fade",
        "display_slide_transition_direction": "horizontal",
        "display_slide_transition_reverse": false,
        "display_slide_transition_speed": "normal",
        "font_footer_line_adjustment": 0,
        "font_footer_letter_adjustment": 0
    });
    match v {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    }
}

fn load_theme_dir(themes_dir: &Path, dir: &Path) -> Option<LoadedTheme> {
    let dir_name = dir.file_name()?.to_str()?.to_string();
    let json_path = dir.join(format!("{}.json", dir_name));
    let json_file = if json_path.exists() {
        json_path
    } else {
        // Fallback: first .json inside dir
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))?
    };

    let raw = std::fs::read_to_string(&json_file).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;

    let name = str_field(&v, "theme_name").unwrap_or(dir_name);
    let background_type = str_field(&v, "background_type").unwrap_or_else(|| "solid".to_string());
    let background_color = str_field(&v, "background_color").unwrap_or_else(|| "#000000".to_string());
    let background_start_color =
        str_field(&v, "background_start_color").unwrap_or_else(|| "#000000".to_string());
    let background_end_color =
        str_field(&v, "background_end_color").unwrap_or_else(|| "#000000".to_string());
    let background_direction =
        str_field(&v, "background_direction").unwrap_or_else(|| "vertical".to_string());

    let bg_path = extract_bg_path(themes_dir, dir, &v);
    let thumb_candidate = themes_dir.join(format!("{}.png", name));
    let thumb_path = if thumb_candidate.exists() {
        Some(thumb_candidate)
    } else {
        None
    };

    let bg_url = bg_path
        .as_ref()
        .map(|p| format!("/api/themes/{}/bg?v={}", urlencoding_path(&name), mtime_secs(p)));

    let theme = OpenLpTheme {
        name,
        background_type,
        background_color,
        background_start_color,
        background_end_color,
        background_direction,
        bg_url,
        font_main_name: str_field(&v, "font_main_name").unwrap_or_else(|| "Arial".to_string()),
        font_main_size: i64_field(&v, "font_main_size").unwrap_or(48).max(0) as u16,
        font_main_color: str_field(&v, "font_main_color").unwrap_or_else(|| "#FFFFFF".to_string()),
        font_main_bold: bool_field(&v, "font_main_bold").unwrap_or(true),
        font_main_italics: bool_field(&v, "font_main_italics").unwrap_or(false),
        font_main_line_adjustment: i64_field(&v, "font_main_line_adjustment").unwrap_or(0) as i32,
        font_main_letter_adjustment: i64_field(&v, "font_main_letter_adjustment").unwrap_or(0) as i32,
        font_main_override: bool_field(&v, "font_main_override").unwrap_or(false),
        font_main_x: i64_field(&v, "font_main_x").unwrap_or(60) as i32,
        font_main_y: i64_field(&v, "font_main_y").unwrap_or(60) as i32,
        font_main_width: i64_field(&v, "font_main_width").unwrap_or(1800) as i32,
        font_main_height: i64_field(&v, "font_main_height").unwrap_or(960) as i32,
        font_main_outline: bool_field(&v, "font_main_outline").unwrap_or(true),
        font_main_outline_color: str_field(&v, "font_main_outline_color")
            .unwrap_or_else(|| "#000000".to_string()),
        font_main_outline_size: i64_field(&v, "font_main_outline_size").unwrap_or(1).max(0) as u16,
        font_main_shadow: bool_field(&v, "font_main_shadow").unwrap_or(true),
        font_main_shadow_color: str_field(&v, "font_main_shadow_color")
            .unwrap_or_else(|| "#000000".to_string()),
        font_main_shadow_size: i64_field(&v, "font_main_shadow_size").unwrap_or(3).max(0) as u16,
        font_footer_name: str_field(&v, "font_footer_name").unwrap_or_else(|| "Arial".to_string()),
        font_footer_size: i64_field(&v, "font_footer_size").unwrap_or(10).max(0) as u16,
        font_footer_color: str_field(&v, "font_footer_color")
            .unwrap_or_else(|| "#FFFFFF".to_string()),
        font_footer_bold: bool_field(&v, "font_footer_bold").unwrap_or(false),
        font_footer_italics: bool_field(&v, "font_footer_italics").unwrap_or(false),
        font_footer_override: bool_field(&v, "font_footer_override").unwrap_or(false),
        font_footer_x: i64_field(&v, "font_footer_x").unwrap_or(10) as i32,
        font_footer_y: i64_field(&v, "font_footer_y").unwrap_or(972) as i32,
        font_footer_width: i64_field(&v, "font_footer_width").unwrap_or(1900) as i32,
        font_footer_height: i64_field(&v, "font_footer_height").unwrap_or(90) as i32,
        font_footer_outline: bool_field(&v, "font_footer_outline").unwrap_or(false),
        font_footer_outline_color: str_field(&v, "font_footer_outline_color")
            .unwrap_or_else(|| "#000000".to_string()),
        font_footer_outline_size: i64_field(&v, "font_footer_outline_size").unwrap_or(2).max(0) as u16,
        font_footer_shadow: bool_field(&v, "font_footer_shadow").unwrap_or(true),
        font_footer_shadow_color: str_field(&v, "font_footer_shadow_color")
            .unwrap_or_else(|| "#000000".to_string()),
        font_footer_shadow_size: i64_field(&v, "font_footer_shadow_size").unwrap_or(5).max(0) as u16,
        horizontal_align: i64_field(&v, "display_horizontal_align").unwrap_or(2) as u8,
        vertical_align: i64_field(&v, "display_vertical_align").unwrap_or(1) as u8,
        // OpenLP 3.1's defaults (theme.json) when a theme predates the footer alignment.
        horizontal_align_footer: i64_field(&v, "display_horizontal_align_footer").unwrap_or(0).clamp(0, 3) as u8,
        vertical_align_footer: i64_field(&v, "display_vertical_align_footer").unwrap_or(0).clamp(0, 2) as u8,
    };

    Some(LoadedTheme {
        theme,
        dir: dir.to_path_buf(),
        bg_path,
        thumb_path,
    })
}

/// The theme's background file. Only a file inside the theme's own folder is used, the way
/// OpenLP itself draws a theme: it copies the picture or video into `themes/<name>/` and
/// `background_filename` points there (`["<name>", "<file>"]`, relative to the themes folder);
/// `background_source` is only where the operator once picked it from (often a path on another
/// computer) and is never drawn. A path that leads anywhere else (absolute, `..`, a link out of
/// the folder) would let a theme file make the server send any file, so it is ignored; only its
/// file name is looked for in the theme folder.
fn extract_bg_path(themes_dir: &Path, dir: &Path, v: &Value) -> Option<PathBuf> {
    let real_dir = std::fs::canonicalize(dir).ok()?;
    let inside = |p: PathBuf| -> Option<PathBuf> {
        let real = std::fs::canonicalize(&p).ok()?;
        (real.is_file() && real.parent() == Some(real_dir.as_path())).then_some(p)
    };
    for key in ["background_filename", "background_source"] {
        let Some(field) = v.get(key) else {
            continue;
        };
        let parts: Vec<&str> = match field.get("parts").and_then(|p| p.as_array()) {
            Some(parts) => parts.iter().filter_map(|p| p.as_str()).collect(),
            None => field.as_str().into_iter().collect(),
        };
        // The usual case: ["<theme folder>", "<file>"] relative to the themes folder.
        if let [folder, file] = parts.as_slice() {
            if plain_name(folder) && plain_name(file) {
                if let Some(p) = inside(themes_dir.join(folder).join(file)) {
                    return Some(p);
                }
            }
        }
        // Anything else (another computer's path, a renamed theme): the file name only.
        let last = parts.last().map(|s| s.trim()).unwrap_or("");
        let fname = last.rsplit(['/', '\\']).next().unwrap_or("");
        if plain_name(fname) {
            if let Some(p) = inside(dir.join(fname)) {
                return Some(p);
            }
        }
    }
    None
}

/// One ordinary file or folder name: not empty, `.`, `..`, and no separators or drive colon.
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0'])
}

fn mtime_secs(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

/// A whole number; OpenLP also writes floats for positions and sizes (972.0, 1037.5).
fn i64_field(v: &Value, key: &str) -> Option<i64> {
    let x = v.get(key)?;
    x.as_i64().or_else(|| x.as_f64().filter(|f| f.is_finite() && f.abs() < 1e12).map(|f| f.round() as i64))
}

fn bool_field(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| x.as_bool())
}

fn urlencoding_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_stay_inside_the_themes_folder() {
        for bad in [". .. .", ". . .", "..", ".", " . ", "", "thumbnails", "Thumbnails", "CON", "con.json", "Nul", "COM1", "lpt9", "COM\u{b9}", "AUX .txt"] {
            assert!(sanitize_theme_name(bad).is_err(), "{bad:?}");
        }
        assert_eq!(sanitize_theme_name("  Easter  ").unwrap(), "Easter");
        assert_eq!(sanitize_theme_name("Easter. . ").unwrap(), "Easter");
        assert_eq!(sanitize_theme_name("..Easter").unwrap(), "Easter");
        assert_eq!(sanitize_theme_name("a/b\\c:d").unwrap(), "a_b_c_d");
        assert_eq!(sanitize_theme_name("Console").unwrap(), "Console");
        assert_eq!(sanitize_theme_name("COM10").unwrap(), "COM10");
        assert_eq!(sanitize_theme_name("Пасха 2026").unwrap(), "Пасха 2026");
    }

    fn write_theme(themes: &Path, name: &str, doc: Value) -> PathBuf {
        let dir = themes.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.json")), serde_json::to_string(&doc).unwrap()).unwrap();
        dir
    }

    fn path_json(parts: &[&str]) -> Value {
        json!({ "parts": parts, "json_meta": { "class": "Path", "version": 1 } })
    }

    #[test]
    fn backgrounds_come_only_from_the_theme_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let themes = tmp.path().join("Data").join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        let secret = tmp.path().join("Data").join("openworship_pco.json");
        std::fs::write(&secret, "secret").unwrap();
        let secret_s = secret.to_string_lossy().to_string();

        // As OpenLP writes it.
        let ok = write_theme(&themes, "Ok", json!({ "theme_name": "Ok", "background_type": "image",
            "background_filename": path_json(&["Ok", "sky.jpg"]),
            "background_source": path_json(&["C:\\", "Users", "EPC", "Downloads", "sky.jpg"]) }));
        std::fs::write(ok.join("sky.jpg"), "jpg").unwrap();
        // Copied from another theme and renamed: the file name is found in its own folder.
        let copy = write_theme(&themes, "Copy", json!({ "theme_name": "Copy", "background_type": "image",
            "background_filename": path_json(&["Ok", "sky.jpg"]) }));
        std::fs::write(copy.join("sky.jpg"), "jpg2").unwrap();
        // Attempts to leave the folder.
        write_theme(&themes, "Dots", json!({ "theme_name": "Dots", "background_type": "image",
            "background_filename": path_json(&["..", "openworship_pco.json"]) }));
        write_theme(&themes, "Abs", json!({ "theme_name": "Abs", "background_type": "image",
            "background_filename": secret_s }));
        write_theme(&themes, "AbsParts", json!({ "theme_name": "AbsParts", "background_type": "image",
            "background_source": path_json(&secret_s.split('/').collect::<Vec<_>>()) }));
        write_theme(&themes, "Other", json!({ "theme_name": "Other", "background_type": "image",
            "background_filename": path_json(&["Ok", "sky.jpg"]) }));
        #[cfg(unix)]
        {
            let link = write_theme(&themes, "Link", json!({ "theme_name": "Link", "background_type": "image",
                "background_filename": path_json(&["Link", "bg.png"]) }));
            std::os::unix::fs::symlink(&secret, link.join("bg.png")).unwrap();
        }

        let store = ThemeStore::open(&themes).unwrap();
        assert_eq!(store.bg_path("Ok"), Some(themes.join("Ok").join("sky.jpg")));
        assert_eq!(store.bg_path("Copy"), Some(themes.join("Copy").join("sky.jpg")));
        for name in ["Dots", "Abs", "AbsParts", "Other", "Link"] {
            assert_eq!(store.bg_path(name), None, "{name}");
        }
    }

    #[test]
    fn float_positions_are_read_and_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let themes = tmp.path().join("themes");
        let raw = r#"{"theme_name": "Default", "background_type": "solid", "font_main_height": 972.0, "font_footer_y": 1037.6, "font_main_x": 10, "font_footer_size": 12}"#;
        std::fs::create_dir_all(themes.join("Default")).unwrap();
        std::fs::write(themes.join("Default").join("Default.json"), raw).unwrap();
        let store = ThemeStore::open(&themes).unwrap();
        let mut t = store.get("Default").unwrap();
        assert_eq!((t.font_main_height, t.font_footer_y), (972, 1038));

        // Saved from the editor with only the left edge changed: the floats stay floats.
        t.font_main_x = 20;
        store.save_theme(&t).unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(themes.join("Default").join("Default.json")).unwrap()).unwrap();
        assert_eq!(saved["font_main_height"], json!(972.0));
        assert_eq!(saved["font_footer_y"], json!(1037.6));
        assert_eq!(saved["font_main_x"], json!(20));
        // A changed float is written as the editor's whole number.
        t.font_main_height = 900;
        store.save_theme(&t).unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(themes.join("Default").join("Default.json")).unwrap()).unwrap();
        assert_eq!(saved["font_main_height"], json!(900));
    }

    #[test]
    fn footer_alignment_is_read_and_round_tripped() {
        let tmp = tempfile::tempdir().unwrap();
        let themes = tmp.path().join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        // OpenLP 3.1: both fields present (2 = centre, 2 = bottom).
        write_theme(&themes, "New", json!({ "theme_name": "New", "background_type": "solid",
            "display_horizontal_align": 2, "display_horizontal_align_footer": 2,
            "display_vertical_align": 1, "display_vertical_align_footer": 2 }));
        // OpenLP 3.0: neither field, so OpenLP's defaults apply (left, top).
        write_theme(&themes, "Old", json!({ "theme_name": "Old", "background_type": "solid",
            "display_horizontal_align": 2, "display_vertical_align": 1 }));
        let store = ThemeStore::open(&themes).unwrap();

        let new = store.get("New").unwrap();
        assert_eq!((new.horizontal_align_footer, new.vertical_align_footer), (2, 2));
        let mut old = store.get("Old").unwrap();
        assert_eq!((old.horizontal_align_footer, old.vertical_align_footer), (0, 0));

        let read = |name: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(themes.join(name).join(format!("{name}.json"))).unwrap()).unwrap()
        };
        // Saving an old theme unchanged doesn't add the 3.1 fields to it.
        store.save_theme(&old).unwrap();
        let saved = read("Old");
        assert!(saved.get("display_horizontal_align_footer").is_none());
        assert!(saved.get("display_vertical_align_footer").is_none());
        // Once the operator picks an alignment, it is written in OpenLP's own field names.
        old.horizontal_align_footer = 1;
        old.vertical_align_footer = 1;
        store.save_theme(&old).unwrap();
        let saved = read("Old");
        assert_eq!(saved["display_horizontal_align_footer"], json!(1));
        assert_eq!(saved["display_vertical_align_footer"], json!(1));
        assert_eq!(saved["display_horizontal_align"], json!(2));
        let again = store.get("Old").unwrap();
        assert_eq!((again.horizontal_align_footer, again.vertical_align_footer), (1, 1));

        // A theme from an older OpenWorship editor (no footer fields in the request) still saves.
        let mut body = serde_json::to_value(store.get("New").unwrap()).unwrap();
        body.as_object_mut().unwrap().remove("horizontal_align_footer");
        body.as_object_mut().unwrap().remove("vertical_align_footer");
        let parsed: OpenLpTheme = serde_json::from_value(body).unwrap();
        assert_eq!((parsed.horizontal_align_footer, parsed.vertical_align_footer), (0, 0));
    }

    #[test]
    fn a_deleted_theme_leaves_its_folder_and_thumbnails_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        let themes = tmp.path().join("themes");
        for name in ["Default", "Синя"] {
            std::fs::create_dir_all(themes.join(name)).unwrap();
            std::fs::write(themes.join(name).join(format!("{name}.json")), format!(r#"{{"theme_name": "{name}", "background_type": "solid"}}"#)).unwrap();
            std::fs::write(themes.join(format!("{name}.png")), b"png").unwrap();
        }
        std::fs::create_dir_all(themes.join("thumbnails")).unwrap();
        std::fs::write(themes.join("thumbnails").join("Синя.png"), b"png").unwrap();
        let store = ThemeStore::open(&themes).unwrap();
        store.delete_theme("Синя").unwrap();
        assert!(!themes.join("Синя").exists());
        assert!(!themes.join("Синя.png").exists());
        assert!(!themes.join("thumbnails").join("Синя.png").exists());
        assert!(store.get("Синя").is_none());
        assert!(themes.join("Default").join("Default.json").exists() && themes.join("Default.png").exists());
        // A name that isn't a theme, or that leaves the themes folder, deletes nothing.
        assert!(store.delete_theme("Синя").is_err());
        assert!(store.delete_theme("../themes").is_err());
        assert_eq!(store.count(), 1);
    }
}

/// The theme JSON fields OpenWorship's editor sets, from its theme.
fn theme_fields(theme: &OpenLpTheme, safe_name: &str) -> Value {
    json!({
        "theme_name": safe_name,
        "background_type": theme.background_type,
        "background_color": theme.background_color,
        "background_start_color": theme.background_start_color,
        "background_end_color": theme.background_end_color,
        "background_direction": theme.background_direction,
        "display_horizontal_align": theme.horizontal_align,
        "display_vertical_align": theme.vertical_align,
        "display_horizontal_align_footer": theme.horizontal_align_footer,
        "display_vertical_align_footer": theme.vertical_align_footer,
        "font_main_name": theme.font_main_name,
        "font_main_size": theme.font_main_size,
        "font_main_color": theme.font_main_color,
        "font_main_bold": theme.font_main_bold,
        "font_main_italics": theme.font_main_italics,
        "font_main_line_adjustment": theme.font_main_line_adjustment,
        "font_main_letter_adjustment": theme.font_main_letter_adjustment,
        "font_main_override": theme.font_main_override,
        "font_main_x": theme.font_main_x,
        "font_main_y": theme.font_main_y,
        "font_main_width": theme.font_main_width,
        "font_main_height": theme.font_main_height,
        "font_main_outline": theme.font_main_outline,
        "font_main_outline_color": theme.font_main_outline_color,
        "font_main_outline_size": theme.font_main_outline_size,
        "font_main_shadow": theme.font_main_shadow,
        "font_main_shadow_color": theme.font_main_shadow_color,
        "font_main_shadow_size": theme.font_main_shadow_size,
        "font_footer_name": theme.font_footer_name,
        "font_footer_size": theme.font_footer_size,
        "font_footer_color": theme.font_footer_color,
        "font_footer_bold": theme.font_footer_bold,
        "font_footer_italics": theme.font_footer_italics,
        "font_footer_override": theme.font_footer_override,
        "font_footer_x": theme.font_footer_x,
        "font_footer_y": theme.font_footer_y,
        "font_footer_width": theme.font_footer_width,
        "font_footer_height": theme.font_footer_height,
        "font_footer_outline": theme.font_footer_outline,
        "font_footer_outline_color": theme.font_footer_outline_color,
        "font_footer_outline_size": theme.font_footer_outline_size,
        "font_footer_shadow": theme.font_footer_shadow,
        "font_footer_shadow_color": theme.font_footer_shadow_color,
        "font_footer_shadow_size": theme.font_footer_shadow_size
    })
}
