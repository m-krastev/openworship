use anyhow::Result;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::model::{OpenLpTheme, ThemeSummary};

#[derive(Debug, Clone)]
struct LoadedTheme {
    theme: OpenLpTheme,
    bg_path: Option<PathBuf>,
    thumb_path: Option<PathBuf>,
}

pub struct ThemeStore {
    themes: Vec<LoadedTheme>,
    by_name: HashMap<String, usize>,
}

impl ThemeStore {
    pub fn open(themes_dir: &Path) -> Result<Self> {
        let mut themes = Vec::new();
        let mut by_name = HashMap::new();

        if themes_dir.exists() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(themes_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            entries.sort();

            for dir in entries {
                if let Some(loaded) = load_theme_dir(themes_dir, &dir) {
                    let key = loaded.theme.name.to_lowercase();
                    let idx = themes.len();
                    by_name.insert(key, idx);
                    themes.push(loaded);
                }
            }
        }

        Ok(Self { themes, by_name })
    }

    pub fn count(&self) -> usize {
        self.themes.len()
    }

    pub fn list(&self) -> Vec<ThemeSummary> {
        self.themes
            .iter()
            .map(|t| ThemeSummary {
                name: t.theme.name.clone(),
                background_type: t.theme.background_type.clone(),
                thumb_url: t.thumb_path.as_ref().map(|_| {
                    format!("/api/themes/{}/thumb", urlencoding_path(&t.theme.name))
                }),
                bg_url: t.theme.bg_url.clone(),
                background_color: t.theme.background_color.clone(),
            })
            .collect()
    }

    pub fn get(&self, name: &str) -> Option<OpenLpTheme> {
        self.by_name
            .get(&name.trim().to_lowercase())
            .map(|&idx| self.themes[idx].theme.clone())
    }

    pub fn thumb_path(&self, name: &str) -> Option<PathBuf> {
        self.by_name
            .get(&name.trim().to_lowercase())
            .and_then(|&idx| self.themes[idx].thumb_path.clone())
    }

    pub fn bg_path(&self, name: &str) -> Option<PathBuf> {
        self.by_name
            .get(&name.trim().to_lowercase())
            .and_then(|&idx| self.themes[idx].bg_path.clone())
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
        .map(|_| format!("/api/themes/{}/bg", urlencoding_path(&name)));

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
    };

    Some(LoadedTheme {
        theme,
        bg_path,
        thumb_path,
    })
}

fn extract_bg_path(themes_dir: &Path, dir: &Path, v: &Value) -> Option<PathBuf> {
    for key in ["background_filename", "background_source"] {
        let Some(field) = v.get(key) else {
            continue;
        };
        if let Some(parts) = field.get("parts").and_then(|p| p.as_array()) {
            let mut rel = PathBuf::new();
            for part in parts {
                if let Some(s) = part.as_str() {
                    if !s.is_empty() && s != "/" && s != "\\" {
                        rel.push(s);
                    }
                }
            }
            let cand1 = themes_dir.join(&rel);
            if cand1.is_file() {
                return Some(cand1);
            }
            if let Some(fname) = rel.file_name() {
                let cand2 = dir.join(fname);
                if cand2.is_file() {
                    return Some(cand2);
                }
            }
        } else if let Some(s) = field.as_str() {
            if !s.trim().is_empty() {
                let p = PathBuf::from(s);
                if p.is_file() {
                    return Some(p);
                }
                if let Some(fname) = p.file_name() {
                    let cand = dir.join(fname);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
    }
    None
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

fn i64_field(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| x.as_i64())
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
