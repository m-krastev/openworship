//! Named outputs: more than one look of the live picture, each a page at `/display/<id>`.
//!
//! The projector is the output `main`, at plain `/display` (and `/display/main`). Others (a
//! livestream lower third on a transparent or green background, a lobby TV that shows only the
//! overlays, a second screen with another theme) are opened in any browser: on this computer,
//! on a TV's browser, on a cheap PC in the lobby. Each has:
//!
//! - a theme that replaces the live theme for text slides (pictures keep their own look);
//! - an aspect / resolution hint (the page letterboxes to that shape; the console opens a
//!   window of that size);
//! - which layers it shows: slides, footer, alerts, overlays;
//! - a mode: the full picture, or the slide's words only as a lower third (like /obs);
//! - a background: the theme's, transparent (for OBS) or a solid colour (a chroma key).
//!
//! Which outputs each overlay ("prop": banner, nursery callout, logo bug) shows on is kept here
//! too, by overlay id: an overlay that names no outputs shows on every output that shows
//! overlays, as before. The overlay library itself stays in src/overlays.rs.
//!
//! Everything is in `openworship_outputs.json` in the Data folder, which OpenLP ignores. A
//! missing or damaged file means only the projector, exactly as before this file existed.
//!
//! The pages get their output's settings with the state snapshot: the WebSocket of a
//! `/display/<id>` page sends `role=display&output=<id>`, and [`frame`] tailors each snapshot
//! for it on the server (theme swapped, hidden layers taken out), so the page does no extra work.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::model::{AppSnapshot, ServiceItemKind};

pub const OUTPUTS_FILE: &str = "openworship_outputs.json";
/// The projector: plain /display.
pub const MAIN: &str = "main";
pub const MAX_OUTPUTS: usize = 12;
const MAX_NAME: usize = 60;
const MAX_THEME_NAME: usize = 200;
/// Overlays whose outputs are remembered (the overlay library's own limit).
const MAX_TARGETS: usize = crate::overlays::MAX_OVERLAYS;

pub const MODES: [&str; 2] = ["full", "lower_third"];
pub const BACKGROUNDS: [&str; 3] = ["theme", "transparent", "color"];
pub const ASPECTS: [&str; 4] = ["auto", "16:9", "16:10", "4:3"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LowerThird {
    /// bottom | top | middle
    pub pos: String,
    /// center | left | right
    pub align: String,
    /// Text height in % of the page height; 0 = the page's default.
    pub size: f64,
    /// A dark band behind the words (else an outline).
    #[serde(rename = "box")]
    pub band: bool,
    /// The Bible reference above the verse.
    #[serde(rename = "ref")]
    pub reference: bool,
    /// At most this many lines (0 = as many as the slide has).
    pub lines: u32,
}

impl Default for LowerThird {
    fn default() -> Self {
        Self { pos: "bottom".into(), align: "center".into(), size: 0.0, band: false, reference: true, lines: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    pub id: String,
    pub name: String,
    /// Theme for text slides instead of the live one; None = the projector's.
    pub theme: Option<String>,
    /// auto (fill the window) | 16:9 | 16:10 | 4:3
    pub aspect: String,
    /// "1920x1080", or empty: the size of the window the console opens.
    pub resolution: String,
    /// full | lower_third
    pub mode: String,
    /// theme | transparent | color
    pub background: String,
    /// The colour for background "color" (a chroma green by default).
    pub background_color: String,
    pub slides: bool,
    pub footer: bool,
    pub alerts: bool,
    pub overlays: bool,
    pub lower_third: LowerThird,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            theme: None,
            aspect: "auto".into(),
            resolution: String::new(),
            mode: "full".into(),
            background: "theme".into(),
            background_color: "#00b140".into(),
            slides: true,
            footer: true,
            alerts: true,
            overlays: true,
            lower_third: LowerThird::default(),
        }
    }
}

impl Output {
    /// The projector as it was before outputs existed. No name of its own: the console calls
    /// it "Projector" in the operator's language.
    pub fn main() -> Self {
        Self { id: MAIN.into(), ..Self::default() }
    }
}

// --- Normalising ---

fn one_of(v: &str, allowed: &[&str], default: &str) -> String {
    if allowed.contains(&v) { v.to_string() } else { default.to_string() }
}

fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

/// Output ids are part of the page's address: lower-case letters, digits and "-".
pub fn valid_id(id: &str) -> bool {
    (1..=24).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
}

/// "1920x1080" (or "1920×1080", spaces allowed) -> "1920x1080"; anything else -> "".
pub fn normalize_resolution(s: &str) -> String {
    let s = s.trim().to_ascii_lowercase().replace('×', "x").replace(' ', "");
    let Some((w, h)) = s.split_once('x') else { return String::new() };
    match (w.parse::<u32>(), h.parse::<u32>()) {
        (Ok(w), Ok(h)) if (160..=7680).contains(&w) && (120..=4320).contains(&h) => format!("{w}x{h}"),
        _ => String::new(),
    }
}

pub fn normalize(o: Output) -> Result<Output, String> {
    if !valid_id(&o.id) {
        return Err("An output's id is 1-24 lower-case letters, digits and -".into());
    }
    if o.id == MAIN {
        // The projector shows what the console's Live picture shows: only its name and its
        // shape/size hints are its own (its theme is the theme level's, as in OpenLP).
        return Ok(Output {
            name: cut(o.name.trim(), MAX_NAME),
            aspect: one_of(&o.aspect, &ASPECTS, "auto"),
            resolution: normalize_resolution(&o.resolution),
            ..Output::main()
        });
    }
    let d = Output::default();
    let lt = o.lower_third;
    let dl = LowerThird::default();
    let theme = o.theme.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).map(|t| cut(&t, MAX_THEME_NAME));
    let name = cut(o.name.trim(), MAX_NAME);
    Ok(Output {
        name: if name.is_empty() { o.id.clone() } else { name },
        theme,
        aspect: one_of(&o.aspect, &ASPECTS, &d.aspect),
        resolution: normalize_resolution(&o.resolution),
        mode: one_of(&o.mode, &MODES, &d.mode),
        background: one_of(&o.background, &BACKGROUNDS, &d.background),
        background_color: if crate::overlays::valid_color(&o.background_color) { o.background_color } else { d.background_color },
        slides: o.slides,
        footer: o.footer,
        alerts: o.alerts,
        overlays: o.overlays,
        lower_third: LowerThird {
            pos: one_of(&lt.pos, &["bottom", "top", "middle"], &dl.pos),
            align: one_of(&lt.align, &["center", "left", "right"], &dl.align),
            size: if lt.size.is_finite() && lt.size > 0.0 { (lt.size.clamp(1.0, 25.0) * 10.0).round() / 10.0 } else { 0.0 },
            band: lt.band,
            reference: lt.reference,
            lines: lt.lines.min(12),
        },
        id: o.id,
    })
}

/// Output ids an overlay shows on: known ones only, each once, in the order of the outputs.
fn clean_targets(ids: &[String], outputs: &[Output]) -> Vec<String> {
    outputs.iter().map(|o| o.id.clone()).filter(|id| ids.contains(id)).collect()
}

// --- File ---

#[derive(Debug, Serialize)]
struct OutputsFile<'a> {
    version: u32,
    outputs: &'a [Output],
    /// Overlay id -> the outputs it shows on (absent: all of them).
    prop_targets: &'a BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Default)]
struct Inner {
    outputs: Vec<Output>,
    targets: BTreeMap<String, Vec<String>>,
    /// The file was there but could not be read: nothing is saved over it until it can be.
    failed: bool,
    /// Bumped at every change (the snapshot's `outputs_version`).
    version: u64,
}

/// The outputs in a file (or none): the projector first, always there; the readable rest.
fn parse(v: Option<&Value>) -> (Vec<Output>, BTreeMap<String, Vec<String>>) {
    let mut outputs = vec![Output::main()];
    if let Some(list) = v.and_then(|v| v.get("outputs")).and_then(Value::as_array) {
        for o in list {
            let Ok(o) = serde_json::from_value::<Output>(o.clone()) else { continue };
            let Ok(o) = normalize(o) else { continue };
            if o.id == MAIN {
                outputs[0] = o;
            } else if !outputs.iter().any(|x| x.id == o.id) && outputs.len() < MAX_OUTPUTS {
                outputs.push(o);
            }
        }
    }
    let mut targets = BTreeMap::new();
    if let Some(map) = v.and_then(|v| v.get("prop_targets")).and_then(Value::as_object) {
        for (id, list) in map.iter().take(MAX_TARGETS) {
            if !crate::overlays::valid_id(id) {
                continue;
            }
            let ids: Vec<String> = list.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            let ids = clean_targets(&ids, &outputs);
            if !ids.is_empty() {
                targets.insert(id.clone(), ids);
            }
        }
    }
    (outputs, targets)
}

fn load(path: &Path) -> Inner {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let (outputs, targets) = parse(None);
            return Inner { outputs, targets, failed: false, version: 0 };
        }
        Err(e) => {
            tracing::warn!("{}: {e}; not saving until it can be read", path.display());
            let (outputs, targets) = parse(None);
            return Inner { outputs, targets, failed: true, version: 0 };
        }
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) => {
            let (outputs, targets) = parse(Some(&v));
            Inner { outputs, targets, failed: false, version: 0 }
        }
        Err(e) => {
            // Keep the damaged file (renamed) instead of overwriting it at the next save.
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let aside = path.with_file_name(format!("{OUTPUTS_FILE}.unreadable-{stamp}"));
            tracing::warn!("{}: {e}; kept as {}", path.display(), aside.display());
            let failed = std::fs::rename(path, &aside).is_err();
            let (outputs, targets) = parse(None);
            Inner { outputs, targets, failed, version: 0 }
        }
    }
}

/// Over a limit: the request's fault (400).
#[derive(Debug)]
pub struct TooMany(pub String);
impl std::fmt::Display for TooMany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for TooMany {}

pub struct Outputs {
    path: PathBuf,
    inner: Mutex<Inner>,
}

impl Outputs {
    pub fn open(data_dir: &Path) -> Self {
        let path = data_dir.join(OUTPUTS_FILE);
        let inner = load(&path);
        Self { path, inner: Mutex::new(inner) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Read the file again (after a restore put another one in place).
    pub fn reload(&self) {
        let mut st = self.lock();
        let version = st.version + 1;
        *st = Inner { version, ..load(&self.path) };
    }

    pub fn version(&self) -> u64 {
        self.lock().version
    }

    pub fn list(&self) -> Vec<Output> {
        self.lock().outputs.clone()
    }

    /// The output with this id; an unknown id (an output deleted while its page is open) gets
    /// None, and the page shows the projector's picture.
    pub fn get(&self, id: &str) -> Option<Output> {
        self.lock().outputs.iter().find(|o| o.id == id).cloned()
    }

    pub fn targets(&self) -> BTreeMap<String, Vec<String>> {
        self.lock().targets.clone()
    }

    fn ready(&self, st: &mut Inner) -> Result<()> {
        if st.failed {
            let again = load(&self.path);
            if again.failed {
                anyhow::bail!("{} could not be read; nothing was saved so nothing is lost", self.path.display());
            }
            *st = Inner { version: st.version, ..again };
        }
        Ok(())
    }

    fn save(&self, outputs: &[Output], targets: &BTreeMap<String, Vec<String>>) -> Result<()> {
        let json = serde_json::to_string_pretty(&OutputsFile { version: 1, outputs, prop_targets: targets })?;
        crate::atomic::write(&self.path, json.as_bytes())?;
        Ok(())
    }

    /// Add or replace an output (already normalised).
    pub fn put(&self, o: Output) -> Result<()> {
        let mut st = self.lock();
        self.ready(&mut st)?;
        let mut next = st.outputs.clone();
        if let Some(pos) = next.iter().position(|x| x.id == o.id) {
            next[pos] = o;
        } else if next.len() >= MAX_OUTPUTS {
            return Err(TooMany(format!("At most {MAX_OUTPUTS} outputs")).into());
        } else {
            next.push(o);
        }
        self.save(&next, &st.targets)?;
        st.outputs = next;
        st.version += 1;
        Ok(())
    }

    /// Delete an output (not the projector). Overlays that showed only there show nowhere
    /// else by themselves: they go back to every output. Returns whether there was one.
    pub fn delete(&self, id: &str) -> Result<bool> {
        if id == MAIN {
            return Ok(false);
        }
        let mut st = self.lock();
        self.ready(&mut st)?;
        if !st.outputs.iter().any(|o| o.id == id) {
            return Ok(false);
        }
        let next: Vec<Output> = st.outputs.iter().filter(|o| o.id != id).cloned().collect();
        let mut targets = st.targets.clone();
        for ids in targets.values_mut() {
            ids.retain(|x| x != id);
        }
        targets.retain(|_, ids| !ids.is_empty());
        self.save(&next, &targets)?;
        st.outputs = next;
        st.targets = targets;
        st.version += 1;
        Ok(true)
    }

    /// The outputs an overlay shows on; empty (or all of them) = every output.
    pub fn set_targets(&self, overlay_id: &str, ids: &[String]) -> Result<Vec<String>> {
        let mut st = self.lock();
        self.ready(&mut st)?;
        let mut ids = clean_targets(ids, &st.outputs);
        if ids.len() == st.outputs.len() {
            ids.clear();
        }
        let mut targets = st.targets.clone();
        if ids.is_empty() {
            targets.remove(overlay_id);
        } else {
            if !targets.contains_key(overlay_id) && targets.len() >= MAX_TARGETS {
                return Err(TooMany(format!("At most {MAX_TARGETS} overlays")).into());
            }
            targets.insert(overlay_id.to_string(), ids.clone());
        }
        self.save(&st.outputs, &targets)?;
        st.targets = targets;
        st.version += 1;
        Ok(ids)
    }

    /// Forget a deleted overlay's outputs.
    pub fn forget_overlay(&self, overlay_id: &str) {
        let mut st = self.lock();
        if st.failed || !st.targets.contains_key(overlay_id) {
            return;
        }
        let mut targets = st.targets.clone();
        targets.remove(overlay_id);
        if self.save(&st.outputs, &targets).is_ok() {
            st.targets = targets;
            st.version += 1;
        }
    }
}

// --- Tailoring the snapshot for one output ---

/// What a page of an output gets beside the snapshot (`output` in its frames).
#[derive(Debug, Serialize)]
struct Frame<'a> {
    #[serde(flatten)]
    snap: &'a AppSnapshot,
    output: &'a Output,
}

/// Take out of the snapshot what this output doesn't show, and put its theme in. `theme` is
/// the output's theme looked up by name (None: not set, or no such theme any more);
/// `default_theme` the global default theme (for an output that doesn't show slides).
pub fn tailor(
    snap: &mut AppSnapshot,
    out: &Output,
    targets: &BTreeMap<String, Vec<String>>,
    theme: Option<crate::model::OpenLpTheme>,
    default_theme: impl FnOnce() -> Option<crate::model::OpenLpTheme>,
) {
    let picture = snap
        .layers
        .slide
        .item
        .as_ref()
        .is_some_and(|i| matches!(i.kind, ServiceItemKind::Image | ServiceItemKind::Presentation));
    // A picture in place of the live background is for pages that draw the live theme's: not for a
    // lower third, a transparent or coloured output, or one given a theme of its own.
    if !out.slides || out.mode != "full" || out.background != "theme" || theme.is_some() {
        snap.layers.slide.background = None;
    }
    if !out.slides {
        // The background without the words: the output's theme, else the default theme (not
        // the live item's, which would change the lobby screen at every song).
        snap.layers.slide.item = None;
        snap.layers.slide.slide_index = 0;
        snap.overlays.live_items.clear();
        snap.live_theme = theme.or_else(default_theme);
    } else if let (Some(t), false) = (theme, picture) {
        snap.live_theme = Some(t);
    }
    if !out.alerts {
        snap.layers.props.alert_text = None;
    }
    if out.overlays {
        snap.overlays.active.retain(|o| targets.get(&o.id).is_none_or(|ids| ids.iter().any(|x| x == &out.id)));
    } else {
        snap.overlays.active.clear();
    }
    // Nothing for the operators on a screen for everybody.
    snap.overlays.preview_items.clear();
    snap.next_preload_media = snap.next_preload_media.take().filter(|_| out.slides);
}

/// The JSON frame for a page of output `id` (None: not a display page, the snapshot as is).
pub fn frame(state: &crate::state::AppState, mut snap: AppSnapshot, id: Option<&str>) -> serde_json::Result<String> {
    let Some(id) = id else { return serde_json::to_string(&snap) };
    let out = state.outputs.get(id).unwrap_or_else(Output::main);
    let targets = state.outputs.targets();
    let theme = out.theme.as_deref().and_then(|n| state.db.themes.get(n));
    let default_name = snap.settings.default_theme.clone();
    tailor(&mut snap, &out, &targets, theme, || default_name.as_deref().and_then(|n| state.db.themes.get(n)));
    serde_json::to_string(&Frame { snap: &snap, output: &out })
}

/// The output a display page's WebSocket asks for: its own id, the projector when it names
/// none, or None for a page that isn't a display.
pub fn for_role(role: Option<&str>, output: Option<&str>) -> Option<String> {
    (role == Some("display")).then(|| output.filter(|o| valid_id(o)).unwrap_or(MAIN).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlays::ActiveOverlay;
    use serde_json::json;

    fn out(v: Value) -> Output {
        normalize(serde_json::from_value(v).unwrap()).unwrap()
    }

    #[test]
    fn outputs_are_normalised() {
        let o = out(json!({ "id": "stream", "name": "  Livestream  ", "mode": "hologram", "background": "color",
                             "background_color": "red", "aspect": "21:9", "resolution": " 1280 × 720 ",
                             "lower_third": { "pos": "side", "size": 99, "lines": 40, "box": true } }));
        assert_eq!(o.name, "Livestream");
        assert_eq!(o.mode, "full");
        assert_eq!(o.background, "color");
        assert_eq!(o.background_color, "#00b140");
        assert_eq!(o.aspect, "auto");
        assert_eq!(o.resolution, "1280x720");
        assert_eq!(o.lower_third.pos, "bottom");
        assert_eq!(o.lower_third.size, 25.0);
        assert_eq!(o.lower_third.lines, 12);
        assert!(o.lower_third.band);
        assert!(o.slides && o.footer && o.alerts && o.overlays, "missing switches are on");
        assert_eq!(normalize_resolution("wide"), "");
        assert_eq!(normalize_resolution("10x10"), "");
        for bad in ["", "Lobby", "a b", "-x", "../x", "abcdefghijklmnopqrstuvwxyz"] {
            assert!(normalize(Output { id: bad.into(), ..Output::default() }).is_err(), "{bad:?}");
        }
        assert_eq!(out(json!({ "id": "x", "theme": "  " })).theme, None);
        assert_eq!(out(json!({ "id": "x", "name": "" })).name, "x");
    }

    #[test]
    fn the_projector_is_always_there_and_plain_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let s = Outputs::open(dir.path());
        assert_eq!(s.list().len(), 1);
        assert_eq!(s.get(MAIN).unwrap(), Output::main(), "the projector as before outputs existed");
        assert!(!dir.path().join(OUTPUTS_FILE).exists(), "no file until something is saved");
        assert!(!s.delete(MAIN).unwrap());
        s.put(out(json!({ "id": "lobby", "name": "Lobby", "slides": false }))).unwrap();
        s.put(out(json!({ "id": "main", "name": "Проектор", "theme": "Blue", "slides": false, "mode": "lower_third", "aspect": "4:3" }))).unwrap();
        let again = Outputs::open(dir.path());
        let list = again.list();
        assert_eq!(list.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["main", "lobby"]);
        // The projector keeps showing what the console's Live picture shows.
        assert_eq!(list[0], Output { name: "Проектор".into(), aspect: "4:3".into(), ..Output::main() });
        assert!(!list[1].slides);
    }

    #[test]
    fn overlay_targets_name_known_outputs_and_follow_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let s = Outputs::open(dir.path());
        s.put(out(json!({ "id": "lobby" }))).unwrap();
        s.put(out(json!({ "id": "stream" }))).unwrap();
        assert_eq!(s.set_targets("o1", &["stream".into(), "nope".into(), "lobby".into()]).unwrap(), ["lobby", "stream"]);
        assert_eq!(s.set_targets("o2", &["main".into(), "lobby".into(), "stream".into()]).unwrap(), Vec::<String>::new(), "all = everywhere");
        assert!(!s.targets().contains_key("o2"));
        assert!(s.delete("lobby").unwrap());
        assert_eq!(s.targets()["o1"], ["stream"]);
        assert!(s.delete("stream").unwrap());
        assert!(s.targets().is_empty(), "an overlay left with no outputs shows everywhere again");
        s.put(out(json!({ "id": "lobby" }))).unwrap();
        let v = s.version();
        s.set_targets("o3", &["main".into()]).unwrap();
        s.forget_overlay("o3");
        assert_eq!(s.version(), v + 2, "every change bumps the version");
        assert!(Outputs::open(dir.path()).targets().is_empty());
    }

    #[test]
    fn at_most_max_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let s = Outputs::open(dir.path());
        for i in 1..MAX_OUTPUTS {
            s.put(out(json!({ "id": format!("o{i}") }))).unwrap();
        }
        let err = s.put(out(json!({ "id": "one-more" }))).unwrap_err();
        assert!(err.downcast_ref::<TooMany>().is_some());
        s.put(out(json!({ "id": "o1", "name": "edit" }))).unwrap();
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(OUTPUTS_FILE), b"{ not json").unwrap();
        let s = Outputs::open(dir.path());
        assert_eq!(s.list().len(), 1);
        let kept = std::fs::read_dir(dir.path()).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().contains(".unreadable-"));
        assert!(kept);
        // Bad entries are skipped, the good ones kept.
        std::fs::write(
            dir.path().join(OUTPUTS_FILE),
            json!({ "outputs": [{ "id": "BAD" }, { "id": "ok", "mode": "lower_third" }, 7], "prop_targets": { "o1": ["ok", "x"], "bad id": ["ok"] } }).to_string(),
        )
        .unwrap();
        let s = Outputs::open(dir.path());
        assert_eq!(s.list().len(), 2);
        assert_eq!(s.list()[1].mode, "lower_third");
        assert_eq!(s.targets().len(), 1);
        assert_eq!(s.targets()["o1"], ["ok"]);
    }

    struct Env {
        _dir: tempfile::TempDir,
        state: std::sync::Arc<crate::state::AppState>,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        for name in ["Default", "Big"] {
            let d = data.join("themes").join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(format!("{name}.json")), json!({ "theme_name": name }).to_string()).unwrap();
        }
        let db = std::sync::Arc::new(crate::db::Database::open(data).unwrap());
        let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
        Env { _dir: dir, state }
    }

    fn snapshot_with(e: &Env, kind: &str) -> AppSnapshot {
        let mut snap = e.state.snapshot();
        let item = json!({ "id": "it1", "kind": kind, "title": "Song", "subtitle": null, "theme_name": null, "source_id": null,
                           "authors": null, "copyright": null, "ccli_number": null, "media_path": null, "macro_id": null,
                           "slides": [{ "id": "s1", "tag": "V1", "openlp_key": "v1", "section_type": "verse", "text": "Words",
                                        "raw_text": "Words", "footer": "Song", "verse_ref": null, "bible_meta": null }] });
        snap.layers.slide.item = Some(serde_json::from_value(item).unwrap());
        snap.live_theme = None;
        snap.next_preload_media = Some("x.mp4".into());
        snap.layers.props.alert_text = Some("Car".into());
        snap.overlays.active = ["o1", "o2"].iter().map(|id| ActiveOverlay { id: id.to_string(), ..Default::default() }).collect();
        snap
    }

    #[test]
    fn tailoring_takes_out_hidden_layers_and_swaps_the_theme() {
        let e = env();
        let theme = |n: &str| e.state.db.themes.get(n);
        assert!(theme("Big").is_some(), "fixture theme");
        let targets: BTreeMap<String, Vec<String>> = [("o2".to_string(), vec!["lobby".to_string()])].into();
        // The projector by default: unchanged but for o2, which is the lobby's only.
        let mut snap = snapshot_with(&e, "song");
        tailor(&mut snap, &Output::main(), &targets, None, || None);
        assert!(snap.layers.slide.item.is_some());
        assert_eq!(snap.layers.props.alert_text.as_deref(), Some("Car"));
        assert_eq!(snap.overlays.active.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["o1"]);
        assert!(snap.next_preload_media.is_some());

        let lobby = out(json!({ "id": "lobby", "slides": false, "alerts": false, "theme": "Nope" }));
        let mut snap = snapshot_with(&e, "song");
        tailor(&mut snap, &lobby, &targets, None, || theme("Default"));
        assert!(snap.layers.slide.item.is_none());
        assert_eq!(snap.live_theme.as_ref().map(|t| t.name.as_str()), Some("Default"), "no such theme: the default one");
        assert!(snap.layers.props.alert_text.is_none());
        assert_eq!(snap.overlays.active.len(), 2);
        assert!(snap.next_preload_media.is_none());

        let second = out(json!({ "id": "second", "theme": "Big", "overlays": false }));
        let mut snap = snapshot_with(&e, "song");
        tailor(&mut snap, &second, &targets, theme("Big"), || None);
        assert_eq!(snap.live_theme.as_ref().map(|t| t.name.as_str()), Some("Big"));
        assert!(snap.overlays.active.is_empty());
        // Pictures keep their own look.
        let mut snap = snapshot_with(&e, "image");
        tailor(&mut snap, &second, &targets, theme("Big"), || None);
        assert!(snap.live_theme.is_none());
    }

    #[test]
    fn frames_carry_the_output_and_plain_pages_get_the_snapshot_as_is() {
        let e = env();
        e.state.outputs.put(out(json!({ "id": "stream", "mode": "lower_third", "background": "transparent" }))).unwrap();
        let plain: Value = serde_json::from_str(&frame(&e.state, e.state.snapshot(), None).unwrap()).unwrap();
        assert!(plain.get("output").is_none());
        assert!(plain.get("layers").is_some());
        let f: Value = serde_json::from_str(&frame(&e.state, e.state.snapshot(), Some("stream")).unwrap()).unwrap();
        assert_eq!(f["output"]["mode"], "lower_third");
        assert!(f.get("layers").is_some(), "the snapshot's fields stay at the top");
        let gone: Value = serde_json::from_str(&frame(&e.state, e.state.snapshot(), Some("deleted")).unwrap()).unwrap();
        assert_eq!(gone["output"]["id"], MAIN, "a deleted output's page shows the projector");
    }

    #[test]
    fn only_display_pages_get_an_output() {
        assert_eq!(for_role(Some("display"), None).as_deref(), Some(MAIN));
        assert_eq!(for_role(Some("display"), Some("lobby")).as_deref(), Some("lobby"));
        assert_eq!(for_role(Some("display"), Some("../x")).as_deref(), Some(MAIN));
        assert_eq!(for_role(Some("stage"), Some("lobby")), None);
        assert_eq!(for_role(None, None), None);
    }
}
