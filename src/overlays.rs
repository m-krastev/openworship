//! Positioned items drawn over the projector picture (text, countdown, clock, picture,
//! ticker), in two places:
//!
//! - **Overlays**: named sets of items in a library, each switched on and off live from the
//!   console, several at once. They are independent of the slides: Clear keeps them up, Black
//!   (and Desktop, which is black on the projector) hides them with everything else.
//! - **Slide items**: items attached to one slide, by song id + OpenLP verse key (so they show
//!   wherever that verse is shown, in any verse order) or by custom slide id + slide index.
//!
//! Both are OpenWorship's own files in the Data folder, which OpenLP ignores:
//! `openworship_overlays.json` and `openworship_slide_items.json`. Songs' lyrics XML and
//! OpenLP's databases are never touched. Which overlays are on is kept in memory only, so after
//! a restart nothing comes up on the projector by itself.
//!
//! Everything stored is normalised first (numbers clamped, colours and choices checked, text
//! and counts capped, unknown item types refused); web/src/lib/layoutItems.js does the same on
//! the console. Geometry is in percent of a 16:9 canvas; font size, padding and corner radius
//! in percent of its height.

use anyhow::Result;
use chrono::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::model::{ServiceItem, ServiceItemKind};

pub const OVERLAYS_FILE: &str = "openworship_overlays.json";
pub const SLIDE_ITEMS_FILE: &str = "openworship_slide_items.json";

/// Items in one overlay or on one slide.
pub const MAX_ITEMS: usize = 40;
/// Overlays in the library.
pub const MAX_OVERLAYS: usize = 100;
/// Slides that have items, songs and custom slides together.
pub const MAX_SLIDE_ENTRIES: usize = 5000;
/// Characters of an item's text (and of a countdown's text at zero).
pub const MAX_TEXT: usize = 2000;
pub const MAX_NAME: usize = 80;
pub const MAX_PATH: usize = 1024;
/// Longest countdown (seconds).
pub const MAX_DURATION: f64 = 24.0 * 3600.0;
/// A countdown's time of day this long before it starts means that time the next day.
const TOMORROW_AFTER_MS: i64 = 12 * 3600 * 1000;
#[cfg(test)]
const DAY_MS: i64 = 24 * 3600 * 1000;

pub const ITEM_TYPES: [&str; 5] = ["text", "countdown", "clock", "image", "ticker"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub id: String,
    /// text | countdown | clock | image | ticker
    #[serde(rename = "type")]
    pub kind: String,
    /// Position and size in percent of the canvas.
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_w")]
    pub w: f64,
    #[serde(default = "default_h")]
    pub h: f64,
    #[serde(default)]
    pub style: Style,
    /// Text, ticker text, or a countdown's / clock's text with a {time} placeholder.
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown: Option<Countdown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<Clock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticker: Option<Ticker>,
}

fn default_w() -> f64 {
    30.0
}
fn default_h() -> f64 {
    15.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    /// Percent of the canvas height.
    pub font_size: f64,
    pub color: String,
    pub background: String,
    /// 0 = no background box.
    pub background_opacity: f64,
    /// left | center | right
    pub align: String,
    /// CSS font weight, 100..900.
    pub weight: f64,
    /// Percent of the canvas height.
    pub padding: f64,
    /// Percent of the canvas height.
    pub radius: f64,
    pub opacity: f64,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            font_size: 6.0,
            color: "#ffffff".into(),
            background: "#000000".into(),
            background_opacity: 0.0,
            align: "center".into(),
            weight: 700.0,
            padding: 1.0,
            radius: 0.0,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Countdown {
    /// time (to a time of day) | duration (started when shown)
    pub mode: String,
    /// "10:00" or "10:00:30", local time.
    pub time: String,
    /// Seconds.
    pub duration: f64,
    /// mm:ss | h:mm:ss
    pub format: String,
    /// What it shows at zero: hide | zero ("00:00") | text (`zero_text`).
    pub at_zero: String,
    pub zero_text: String,
}

impl Default for Countdown {
    fn default() -> Self {
        Self {
            mode: "duration".into(),
            time: "10:00".into(),
            duration: 300.0,
            format: "mm:ss".into(),
            at_zero: "zero".into(),
            zero_text: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    /// 24-hour clock; seconds shown or not.
    pub seconds: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageSpec {
    /// A picture on this computer (shown scaled through /api/pictures/file). Empty: not chosen yet.
    pub path: String,
    /// contain | cover
    pub fit: String,
}

impl Default for ImageSpec {
    fn default() -> Self {
        Self { path: String::new(), fit: "contain".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ticker {
    /// Percent of the canvas width per second.
    pub speed: f64,
    #[serde(rename = "loop")]
    pub repeat: bool,
}

impl Default for Ticker {
    fn default() -> Self {
        Self { speed: 8.0, repeat: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub items: Vec<Item>,
    /// Also drawn on /obs (the stream).
    #[serde(default)]
    pub obs: bool,
    /// Switches itself off when its countdowns have all reached zero.
    #[serde(default)]
    pub hide_when_done: bool,
}

// --- Normalising ---

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn clamp(v: f64, lo: f64, hi: f64, default: f64) -> f64 {
    if v.is_finite() { round2(v.clamp(lo, hi)) } else { default }
}

fn one_of(v: &str, allowed: &[&str], default: &str) -> String {
    if allowed.contains(&v) { v.to_string() } else { default.to_string() }
}

/// #rgb, #rgba, #rrggbb or #rrggbbaa (the only colours that reach the pages' inline styles).
pub fn valid_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else { return false };
    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// At most `max` characters.
fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}{}", &uuid::Uuid::new_v4().simple().to_string()[..16])
}

/// "10:00", "9:30" or "18:45:30" -> (h, m, s).
pub fn parse_time_of_day(s: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let num = |p: &str, max_len: usize| -> Option<u32> {
        (!p.is_empty() && p.len() <= max_len && p.chars().all(|c| c.is_ascii_digit())).then(|| p.parse().ok()).flatten()
    };
    let h = num(parts[0], 2)?;
    if parts[1].len() != 2 || parts.get(2).is_some_and(|s| s.len() != 2) {
        return None;
    }
    let m = num(parts[1], 2)?;
    let sec = match parts.get(2) {
        Some(p) => num(*p, 2)?,
        None => 0,
    };
    (h <= 23 && m <= 59 && sec <= 59).then_some((h, m, sec))
}

fn normalize_style(s: Style) -> Style {
    let d = Style::default();
    Style {
        font_size: clamp(s.font_size, 0.5, 50.0, d.font_size),
        color: if valid_color(&s.color) { s.color } else { d.color },
        background: if valid_color(&s.background) { s.background } else { d.background },
        background_opacity: clamp(s.background_opacity, 0.0, 1.0, d.background_opacity),
        align: one_of(&s.align, &["left", "center", "right"], &d.align),
        weight: (clamp(s.weight, 100.0, 900.0, d.weight) / 100.0).round() * 100.0,
        padding: clamp(s.padding, 0.0, 20.0, d.padding),
        radius: clamp(s.radius, 0.0, 50.0, d.radius),
        opacity: clamp(s.opacity, 0.0, 1.0, d.opacity),
    }
}

/// An item as it is stored: numbers clamped, colours and choices checked, text cut, only the
/// settings of its own type kept. Err for an unknown type or a picture path that isn't one.
pub fn normalize_item(it: Item) -> Result<Item, String> {
    let kind = it.kind.trim().to_ascii_lowercase();
    if !ITEM_TYPES.contains(&kind.as_str()) {
        return Err(format!("Unknown item type {:?}", it.kind));
    }
    let w = clamp(it.w, 1.0, 100.0, default_w());
    let h = clamp(it.h, 1.0, 100.0, default_h());
    let mut out = Item {
        id: if valid_id(&it.id) { it.id } else { new_id("i") },
        x: clamp(it.x, 0.0, round2(100.0 - w), 0.0),
        y: clamp(it.y, 0.0, round2(100.0 - h), 0.0),
        w,
        h,
        style: normalize_style(it.style),
        text: cut(&it.text, MAX_TEXT),
        countdown: None,
        clock: None,
        image: None,
        ticker: None,
        kind,
    };
    match out.kind.as_str() {
        "countdown" => {
            let c = it.countdown.unwrap_or_default();
            let d = Countdown::default();
            out.countdown = Some(Countdown {
                mode: one_of(&c.mode, &["time", "duration"], &d.mode),
                time: if parse_time_of_day(&c.time).is_some() { c.time.trim().to_string() } else { d.time },
                duration: clamp(c.duration, 1.0, MAX_DURATION, d.duration).round(),
                format: one_of(&c.format, &["mm:ss", "h:mm:ss"], &d.format),
                at_zero: one_of(&c.at_zero, &["hide", "zero", "text"], &d.at_zero),
                zero_text: cut(&c.zero_text, MAX_TEXT),
            });
        }
        "clock" => out.clock = Some(it.clock.unwrap_or_default()),
        "image" => {
            let i = it.image.unwrap_or_default();
            if i.path.len() > MAX_PATH {
                return Err("The picture's path is too long".into());
            }
            if !i.path.is_empty() && !crate::pictures::is_picture(Path::new(&i.path)) {
                return Err(format!("{} is not a picture", i.path));
            }
            out.image = Some(ImageSpec { path: i.path, fit: one_of(&i.fit, &["contain", "cover"], "contain") });
        }
        "ticker" => {
            let t = it.ticker.unwrap_or_default();
            out.ticker = Some(Ticker { speed: clamp(t.speed, 1.0, 50.0, 8.0), repeat: t.repeat });
        }
        _ => {}
    }
    Ok(out)
}

/// A list of items: at most MAX_ITEMS, each normalised, ids unique.
pub fn normalize_items(items: Vec<Item>) -> Result<Vec<Item>, String> {
    if items.len() > MAX_ITEMS {
        return Err(format!("At most {MAX_ITEMS} items"));
    }
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    for it in items {
        let mut it = normalize_item(it)?;
        if out.iter().any(|o| o.id == it.id) {
            it.id = new_id("i");
        }
        out.push(it);
    }
    Ok(out)
}

pub fn normalize_overlay(o: Overlay) -> Result<Overlay, String> {
    Ok(Overlay {
        id: if valid_id(&o.id) { o.id } else { new_id("o") },
        name: cut(o.name.trim(), MAX_NAME),
        items: normalize_items(o.items)?,
        obs: o.obs,
        hide_when_done: o.hide_when_done,
    })
}

/// Items read from a file: the readable ones (a newer OpenWorship's unknown types are left out).
fn lenient_items(v: &Value) -> Vec<Item> {
    let Some(list) = v.as_array() else { return Vec::new() };
    let items: Vec<Item> = list
        .iter()
        .filter_map(|i| serde_json::from_value::<Item>(i.clone()).ok())
        .filter_map(|i| normalize_item(i).ok())
        .take(MAX_ITEMS)
        .collect();
    normalize_items(items).unwrap_or_default()
}

// --- Countdown times (for "hide when the countdown ends") ---

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The moment (ms) a time of day means for a countdown started at `since_ms`: that time on the
/// same (local) day, or the next day when that was over 12 hours earlier.
pub fn time_of_day_ms(time: &str, since_ms: i64) -> Option<i64> {
    time_of_day_in(&chrono::Local, time, since_ms)
}

/// [`time_of_day_ms`] in time zone `tz`. "The next day" is the next calendar day at that time,
/// 23 or 25 hours later across a daylight-saving change, not 24. A time the clocks skip that
/// day (02:30 when they go from 02:00 to 03:00) counts as one hour later, as browsers count
/// it; a time that comes twice (when they go back) is the first one.
fn time_of_day_in<Tz: TimeZone>(tz: &Tz, time: &str, since_ms: i64) -> Option<i64> {
    let (h, m, s) = parse_time_of_day(time)?;
    let since = tz.timestamp_millis_opt(since_ms).single()?;
    let at = |day: chrono::NaiveDate| -> Option<i64> {
        let naive = day.and_hms_opt(h, m, s)?;
        let t = tz.from_local_datetime(&naive).earliest().or_else(|| tz.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest())?;
        Some(t.timestamp_millis())
    };
    let day = since.date_naive();
    let target = at(day)?;
    if target < since_ms - TOMORROW_AFTER_MS { at(day.succ_opt()?) } else { Some(target) }
}

pub fn countdown_end_ms(c: &Countdown, since_ms: i64) -> Option<i64> {
    if c.mode == "time" {
        time_of_day_ms(&c.time, since_ms)
    } else {
        Some(since_ms + (c.duration.max(1.0) * 1000.0) as i64)
    }
}

/// When the last countdown of these items reaches zero.
pub fn items_end_ms(items: &[Item], since_ms: i64) -> Option<i64> {
    items.iter().filter_map(|i| i.countdown.as_ref()).filter_map(|c| countdown_end_ms(c, since_ms)).max()
}

// --- Which slide items belong to ---

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlideRef {
    /// Song id, OpenLP verse key ("v1", "c1").
    Song(i64, String),
    /// Custom slide id, slide index.
    Custom(i64, usize),
}

/// An OpenLP verse key: letters and digits, lower case ("v1", "c", "o2").
pub fn verse_key(k: &str) -> Option<String> {
    let k = k.trim().to_ascii_lowercase();
    ((1..=16).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric())).then_some(k)
}

/// The library slide a slide of a service item is, if it can carry items: a song verse (by the
/// song's id and the verse's key) or a custom slide (by id and index). Bible passages,
/// pictures, media and items that aren't in the library can't.
pub fn slide_ref(item: &ServiceItem, index: usize) -> Option<SlideRef> {
    let id = item.source_id?;
    let slide = item.slides.get(index)?;
    match item.kind {
        ServiceItemKind::Song => slide.openlp_key.as_deref().and_then(verse_key).map(|k| SlideRef::Song(id, k)),
        ServiceItemKind::Custom => Some(SlideRef::Custom(id, crate::own_words::custom_slide(item, index))),
        _ => None,
    }
}

// --- What the pages get in the state snapshot ---

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActiveOverlay {
    pub id: String,
    pub name: String,
    /// When it was switched on (server clock, ms): durations count from here.
    pub since_ms: i64,
    pub obs: bool,
    pub hide_when_done: bool,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySnapshot {
    /// The server's clock when this was made (ms): pages correct their own clock by it.
    pub now_ms: i64,
    /// Overlays that are on, in library order (later ones on top).
    pub active: Vec<ActiveOverlay>,
    /// Items of the live slide, and since when that slide is live (ms).
    pub live_items: Vec<Item>,
    pub live_since_ms: i64,
    /// Items of the Preview slide.
    pub preview_items: Vec<Item>,
    /// Bumped when the overlay library changes (the console reloads its list).
    pub library_version: u64,
    /// Bumped when slide items change (the console reloads its markers).
    pub items_version: u64,
}

// --- Files ---

#[derive(Debug, Serialize)]
struct OverlaysFile<'a> {
    version: u32,
    overlays: &'a [Overlay],
}

type SlideMap = BTreeMap<String, BTreeMap<String, Vec<Item>>>;

#[derive(Debug, Default, Clone, Serialize)]
struct SlideItemsFile {
    version: u32,
    /// Song id -> OpenLP verse key -> items.
    songs: SlideMap,
    /// Custom slide id -> slide index -> items.
    custom: SlideMap,
}

enum Loaded {
    /// The file's contents, or None when there is no file yet.
    Read(Option<Value>),
    /// There but unreadable now (locked, no permission): nothing is saved until it can be read.
    Failed(std::io::Error),
}

fn load(path: &Path) -> Loaded {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::Read(None),
        Err(e) => {
            tracing::warn!("{}: {e}; not saving until it can be read", path.display());
            return Loaded::Failed(e);
        }
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) => Loaded::Read(Some(v)),
        Err(e) => {
            // Keep the damaged file (renamed) instead of overwriting it at the next save.
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let aside = path.with_file_name(format!("{name}.unreadable-{stamp}"));
            tracing::warn!("{}: {e}; kept as {}", path.display(), aside.display());
            match std::fs::rename(path, &aside) {
                Ok(()) => Loaded::Read(None),
                Err(re) => Loaded::Failed(re),
            }
        }
    }
}

fn parse_overlays(v: Option<Value>) -> Vec<Overlay> {
    let Some(list) = v.as_ref().and_then(|v| v.get("overlays")).and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<Overlay> = Vec::new();
    for o in list.iter().take(MAX_OVERLAYS) {
        let id = o.get("id").and_then(Value::as_str).unwrap_or_default();
        if !valid_id(id) || out.iter().any(|x| x.id == id) {
            continue;
        }
        out.push(Overlay {
            id: id.to_string(),
            name: cut(o.get("name").and_then(Value::as_str).unwrap_or_default().trim(), MAX_NAME),
            items: o.get("items").map(lenient_items).unwrap_or_default(),
            obs: o.get("obs").and_then(Value::as_bool).unwrap_or(false),
            hide_when_done: o.get("hide_when_done").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    out
}

fn parse_slide_map(v: Option<&Value>, key_ok: fn(&str) -> Option<String>) -> SlideMap {
    let mut out = SlideMap::new();
    let Some(obj) = v.and_then(Value::as_object) else { return out };
    for (id, slides) in obj {
        if id.parse::<i64>().is_err() {
            continue;
        }
        let Some(slides) = slides.as_object() else { continue };
        for (key, items) in slides {
            let Some(key) = key_ok(key) else { continue };
            let items = lenient_items(items);
            if !items.is_empty() {
                out.entry(id.clone()).or_default().insert(key, items);
            }
        }
    }
    out
}

fn index_key(k: &str) -> Option<String> {
    k.parse::<usize>().ok().map(|i| i.to_string())
}

fn parse_slide_items(v: Option<Value>) -> SlideItemsFile {
    SlideItemsFile {
        version: 1,
        songs: parse_slide_map(v.as_ref().and_then(|v| v.get("songs")), verse_key),
        custom: parse_slide_map(v.as_ref().and_then(|v| v.get("custom")), index_key),
    }
}

/// Temporary file, fsync, rename (src/atomic.rs): a crash or a full disk never leaves half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    crate::atomic::write(path, bytes)
}

// --- The stores ---

/// A limit on how many overlays or slides with items there may be: the request asked for too
/// much (400), not a failure of this computer.
#[derive(Debug)]
pub struct TooMany(pub String);
impl std::fmt::Display for TooMany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for TooMany {}

#[derive(Debug, Clone)]
struct Active {
    id: String,
    since_ms: i64,
    /// Changes at every switch-on and edit: an older "hide when done" timer does nothing.
    seq: u64,
}

struct Inner {
    library: Vec<Overlay>,
    library_failed: bool,
    slides: SlideItemsFile,
    slides_failed: bool,
    active: Vec<Active>,
    seq: u64,
    library_version: u64,
    items_version: u64,
    /// The live slide (service item id + index) and since when it is live.
    live_slide: Option<(String, i64)>,
    /// Pictures the operator chose in the file dialog on this computer (shown in the editor
    /// before the item is saved).
    picked: Vec<String>,
}

/// How many picked pictures are remembered.
const MAX_PICKED: usize = 50;

/// A "hide when done" timer to start: turn overlay `id` off at `end_ms` unless `seq` changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expiry {
    pub id: String,
    pub seq: u64,
    pub end_ms: i64,
}

pub struct Overlays {
    overlays_path: PathBuf,
    slides_path: PathBuf,
    inner: Mutex<Inner>,
}

impl Overlays {
    pub fn open(data_dir: &Path) -> Self {
        let overlays_path = data_dir.join(OVERLAYS_FILE);
        let slides_path = data_dir.join(SLIDE_ITEMS_FILE);
        let (library, library_failed) = match load(&overlays_path) {
            Loaded::Read(v) => (parse_overlays(v), false),
            Loaded::Failed(_) => (Vec::new(), true),
        };
        let (slides, slides_failed) = match load(&slides_path) {
            Loaded::Read(v) => (parse_slide_items(v), false),
            Loaded::Failed(_) => (parse_slide_items(None), true),
        };
        Self {
            overlays_path,
            slides_path,
            inner: Mutex::new(Inner {
                library,
                library_failed,
                slides,
                slides_failed,
                active: Vec::new(),
                seq: 0,
                library_version: 1,
                items_version: 1,
                live_slide: None,
                picked: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Read the files again (after a restore put other ones in place).
    pub fn reload(&self) {
        let mut st = self.lock();
        match load(&self.overlays_path) {
            Loaded::Read(v) => {
                st.library = parse_overlays(v);
                st.library_failed = false;
            }
            Loaded::Failed(_) => st.library_failed = true,
        }
        match load(&self.slides_path) {
            Loaded::Read(v) => {
                st.slides = parse_slide_items(v);
                st.slides_failed = false;
            }
            Loaded::Failed(_) => st.slides_failed = true,
        }
        let ids: Vec<String> = st.library.iter().map(|o| o.id.clone()).collect();
        st.active.retain(|a| ids.contains(&a.id));
        st.library_version += 1;
        st.items_version += 1;
    }

    /// A file that could not be read before is read again before saving over it.
    fn ready_library(&self, st: &mut Inner) -> Result<()> {
        if st.library_failed {
            match load(&self.overlays_path) {
                Loaded::Read(v) => {
                    st.library = parse_overlays(v);
                    st.library_failed = false;
                }
                Loaded::Failed(e) => anyhow::bail!("{} could not be read ({e}); nothing was saved so nothing is lost", self.overlays_path.display()),
            }
        }
        Ok(())
    }

    fn ready_slides(&self, st: &mut Inner) -> Result<()> {
        if st.slides_failed {
            match load(&self.slides_path) {
                Loaded::Read(v) => {
                    st.slides = parse_slide_items(v);
                    st.slides_failed = false;
                }
                Loaded::Failed(e) => anyhow::bail!("{} could not be read ({e}); nothing was saved so nothing is lost", self.slides_path.display()),
            }
        }
        Ok(())
    }

    fn save_library(&self, library: &[Overlay]) -> Result<()> {
        let json = serde_json::to_string_pretty(&OverlaysFile { version: 1, overlays: library })?;
        write_atomic(&self.overlays_path, json.as_bytes())?;
        Ok(())
    }

    fn save_slides(&self, slides: &SlideItemsFile) -> Result<()> {
        let json = serde_json::to_string_pretty(slides)?;
        write_atomic(&self.slides_path, json.as_bytes())?;
        Ok(())
    }

    // Overlays

    pub fn list(&self) -> Vec<Overlay> {
        self.lock().library.clone()
    }

    pub fn get(&self, id: &str) -> Option<Overlay> {
        self.lock().library.iter().find(|o| o.id == id).cloned()
    }

    pub fn active_ids(&self) -> Vec<String> {
        self.lock().active.iter().map(|a| a.id.clone()).collect()
    }

    /// Add or replace an overlay (already normalised). Returns a new "hide when done" timer
    /// when it is on and has one.
    pub fn save(&self, ov: Overlay) -> Result<Option<Expiry>> {
        let mut st = self.lock();
        self.ready_library(&mut st)?;
        let mut next = st.library.clone();
        if let Some(pos) = next.iter().position(|o| o.id == ov.id) {
            next[pos] = ov.clone();
        } else if next.len() >= MAX_OVERLAYS {
            return Err(TooMany(format!("At most {MAX_OVERLAYS} overlays")).into());
        } else {
            next.push(ov.clone());
        }
        self.save_library(&next)?;
        st.library = next;
        st.library_version += 1;
        // An overlay that is on shows the edit at once; its timer follows the new countdowns
        // (durations still count from when it was switched on).
        let since = st.active.iter().find(|a| a.id == ov.id).map(|a| a.since_ms);
        Ok(match since {
            Some(since) => {
                st.seq += 1;
                let seq = st.seq;
                if let Some(a) = st.active.iter_mut().find(|a| a.id == ov.id) {
                    a.seq = seq;
                }
                expiry(&ov, since, seq)
            }
            None => None,
        })
    }

    /// Delete an overlay (switching it off). Returns whether there was one.
    pub fn delete(&self, id: &str) -> Result<bool> {
        let mut st = self.lock();
        self.ready_library(&mut st)?;
        if !st.library.iter().any(|o| o.id == id) {
            return Ok(false);
        }
        let next: Vec<Overlay> = st.library.iter().filter(|o| o.id != id).cloned().collect();
        self.save_library(&next)?;
        st.library = next;
        st.active.retain(|a| a.id != id);
        st.library_version += 1;
        Ok(true)
    }

    /// Switch an overlay on or off. Err when there is no such overlay. Switching on one that
    /// is on already changes nothing (its countdown keeps running).
    pub fn set_active(&self, id: &str, on: bool, now: i64) -> Result<Option<Expiry>, String> {
        let mut st = self.lock();
        let Some(ov) = st.library.iter().find(|o| o.id == id).cloned() else {
            return Err("No such overlay".into());
        };
        let is_on = st.active.iter().any(|a| a.id == id);
        if !on {
            st.active.retain(|a| a.id != id);
            return Ok(None);
        }
        if is_on {
            return Ok(None);
        }
        st.seq += 1;
        let seq = st.seq;
        st.active.push(Active { id: id.to_string(), since_ms: now, seq });
        Ok(expiry(&ov, now, seq))
    }

    pub fn all_off(&self) -> bool {
        let mut st = self.lock();
        let any = !st.active.is_empty();
        st.active.clear();
        any
    }

    /// A "hide when done" timer ran out: switch the overlay off unless it was switched off and
    /// on again, or edited, since. True when it was switched off.
    pub fn expire(&self, id: &str, seq: u64) -> bool {
        let mut st = self.lock();
        let before = st.active.len();
        st.active.retain(|a| !(a.id == id && a.seq == seq));
        st.active.len() != before
    }

    // Slide items

    fn map_for<'a>(slides: &'a SlideItemsFile, r: &SlideRef) -> Option<&'a Vec<Item>> {
        match r {
            SlideRef::Song(id, key) => slides.songs.get(&id.to_string())?.get(key),
            SlideRef::Custom(id, idx) => slides.custom.get(&id.to_string())?.get(&idx.to_string()),
        }
    }

    pub fn slide_items(&self, r: &SlideRef) -> Vec<Item> {
        Self::map_for(&self.lock().slides, r).cloned().unwrap_or_default()
    }

    /// Every slide of a song (verse key -> items) or a custom slide (index -> items).
    pub fn items_of_song(&self, song_id: i64) -> BTreeMap<String, Vec<Item>> {
        self.lock().slides.songs.get(&song_id.to_string()).cloned().unwrap_or_default()
    }

    pub fn items_of_custom(&self, custom_id: i64) -> BTreeMap<String, Vec<Item>> {
        self.lock().slides.custom.get(&custom_id.to_string()).cloned().unwrap_or_default()
    }

    /// Which slides have items: (song id -> verse keys, custom id -> indexes).
    pub fn index(&self) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, Vec<String>>) {
        let st = self.lock();
        let keys = |m: &SlideMap| -> BTreeMap<String, Vec<String>> {
            m.iter().map(|(id, s)| (id.clone(), s.keys().cloned().collect())).collect()
        };
        (keys(&st.slides.songs), keys(&st.slides.custom))
    }

    /// Set the items of one slide (already normalised); no items removes the entry.
    pub fn set_slide_items(&self, r: &SlideRef, items: Vec<Item>) -> Result<()> {
        let mut st = self.lock();
        self.ready_slides(&mut st)?;
        let mut next = st.slides.clone();
        let (map, id, key) = match r {
            SlideRef::Song(id, key) => (&mut next.songs, id.to_string(), key.clone()),
            SlideRef::Custom(id, idx) => (&mut next.custom, id.to_string(), idx.to_string()),
        };
        if items.is_empty() {
            if let Some(slides) = map.get_mut(&id) {
                slides.remove(&key);
                if slides.is_empty() {
                    map.remove(&id);
                }
            }
        } else {
            let exists = map.get(&id).is_some_and(|s| s.contains_key(&key));
            let entries: usize = next.songs.values().chain(next.custom.values()).map(BTreeMap::len).sum();
            if !exists && entries >= MAX_SLIDE_ENTRIES {
                return Err(TooMany(format!("At most {MAX_SLIDE_ENTRIES} slides can have items")).into());
            }
            let map = match r {
                SlideRef::Song(..) => &mut next.songs,
                SlideRef::Custom(..) => &mut next.custom,
            };
            map.entry(id).or_default().insert(key, items);
        }
        next.version = 1;
        self.save_slides(&next)?;
        st.slides = next;
        st.items_version += 1;
        Ok(())
    }

    /// Forget the items of a song (Some(id), None) or a custom slide (None, Some(id)) that was
    /// deleted. Returns whether it had any.
    pub fn forget(&self, song_id: Option<i64>, custom_id: Option<i64>) -> Result<bool> {
        let mut st = self.lock();
        let had = song_id.is_some_and(|id| st.slides.songs.contains_key(&id.to_string()))
            || custom_id.is_some_and(|id| st.slides.custom.contains_key(&id.to_string()));
        if !had {
            return Ok(false);
        }
        self.ready_slides(&mut st)?;
        let mut next = st.slides.clone();
        if let Some(id) = song_id {
            next.songs.remove(&id.to_string());
        }
        if let Some(id) = custom_id {
            next.custom.remove(&id.to_string());
        }
        next.version = 1;
        self.save_slides(&next)?;
        st.slides = next;
        st.items_version += 1;
        Ok(true)
    }

    /// A picture chosen in the file dialog on this computer may be shown from now on.
    pub fn allow_picture(&self, path: &str) {
        let mut st = self.lock();
        if !st.picked.iter().any(|p| p == path) {
            st.picked.push(path.to_string());
            if st.picked.len() > MAX_PICKED {
                st.picked.remove(0);
            }
        }
    }

    /// Is this picture shown by an overlay or a slide item, or was it just picked for one?
    /// (Then the pages may fetch it from /api/pictures/file.)
    pub fn uses_picture(&self, path: &str) -> bool {
        let st = self.lock();
        if st.picked.iter().any(|p| p == path) {
            return true;
        }
        let has = |items: &[Item]| items.iter().any(|i| i.image.as_ref().is_some_and(|im| im.path == path));
        st.library.iter().any(|o| has(o.items.as_slice()))
            || st.slides.songs.values().chain(st.slides.custom.values()).flat_map(|m| m.values()).any(|v| has(v.as_slice()))
    }

    /// The overlay part of the state snapshot. Also notes when the live slide changed, so a
    /// duration countdown on a slide counts from when that slide went live.
    pub fn snapshot(&self, live: Option<(&ServiceItem, usize)>, preview: Option<(&ServiceItem, usize)>) -> OverlaySnapshot {
        let now = now_ms();
        let mut st = self.lock();
        let live_key = live.map(|(item, idx)| format!("{}#{idx}", item.id));
        let prev = st.live_slide.clone();
        let live_since_ms = match (live_key, prev) {
            (Some(k), Some((old, since))) if k == old => since,
            (Some(k), _) => {
                st.live_slide = Some((k, now));
                now
            }
            (None, _) => {
                st.live_slide = None;
                0
            }
        };
        let items_at = |s: Option<(&ServiceItem, usize)>| -> Vec<Item> {
            s.and_then(|(item, idx)| slide_ref(item, idx))
                .and_then(|r| Self::map_for(&st.slides, &r).cloned())
                .unwrap_or_default()
        };
        let live_items = items_at(live);
        let preview_items = items_at(preview);
        let active = st
            .library
            .iter()
            .filter_map(|o| {
                let a = st.active.iter().find(|a| a.id == o.id)?;
                Some(ActiveOverlay {
                    id: o.id.clone(),
                    name: o.name.clone(),
                    since_ms: a.since_ms,
                    obs: o.obs,
                    hide_when_done: o.hide_when_done,
                    items: o.items.clone(),
                })
            })
            .collect();
        OverlaySnapshot {
            now_ms: now,
            active,
            live_items,
            live_since_ms,
            preview_items,
            library_version: st.library_version,
            items_version: st.items_version,
        }
    }
}

fn expiry(ov: &Overlay, since_ms: i64, seq: u64) -> Option<Expiry> {
    if !ov.hide_when_done {
        return None;
    }
    items_end_ms(&ov.items, since_ms).map(|end_ms| Expiry { id: ov.id.clone(), seq, end_ms })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SectionType, Slide};
    use serde_json::json;

    fn item(v: Value) -> Item {
        serde_json::from_value(v).unwrap()
    }

    fn countdown(secs: f64) -> Item {
        normalize_item(item(json!({ "type": "countdown", "countdown": { "mode": "duration", "duration": secs } }))).unwrap()
    }

    fn overlay(id: &str, items: Vec<Item>) -> Overlay {
        normalize_overlay(Overlay { id: id.into(), name: format!("Надпис {id}"), items, obs: false, hide_when_done: false }).unwrap()
    }

    fn slide(key: Option<&str>) -> Slide {
        Slide {
            id: "s".into(),
            tag: "V1".into(),
            openlp_key: key.map(str::to_string),
            section_type: SectionType::Verse,
            text: "Святий".into(),
            raw_text: "Святий".into(),
            footer: None,
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        }
    }

    fn service_item(kind: ServiceItemKind, source_id: Option<i64>, keys: &[Option<&str>]) -> ServiceItem {
        ServiceItem {
            id: "item-1".into(),
            kind,
            title: "Песен".into(),
            subtitle: None,
            slides: keys.iter().map(|k| slide(*k)).collect(),
            notes: String::new(),
            theme_name: None,
            source_id,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            play: Default::default(),
            web: None,
            own_words: false,
        }
    }

    #[test]
    fn numbers_are_clamped_and_choices_checked() {
        let it = normalize_item(item(json!({
            "id": "bad id!", "type": "TEXT", "x": 95, "y": -4, "w": 30, "h": 500,
            "style": { "font_size": 999, "color": "red", "background": "#00000080", "align": "middle", "weight": 750, "opacity": 3 },
            "countdown": { "mode": "time" }
        })))
        .unwrap();
        assert!(valid_id(&it.id) && it.id != "bad id!");
        assert_eq!(it.kind, "text");
        assert_eq!((it.x, it.y, it.w, it.h), (70.0, 0.0, 30.0, 100.0));
        assert_eq!(it.style.font_size, 50.0);
        assert_eq!(it.style.color, "#ffffff");
        assert_eq!(it.style.background, "#00000080");
        assert_eq!(it.style.align, "center");
        assert_eq!(it.style.weight, 800.0);
        assert_eq!(it.style.opacity, 1.0);
        assert!(it.countdown.is_none(), "only its own type's settings");
    }

    #[test]
    fn unknown_types_and_non_pictures_are_refused() {
        assert!(normalize_item(item(json!({ "type": "video" }))).is_err());
        assert!(normalize_item(item(json!({ "type": "image", "image": { "path": "/etc/passwd" } }))).is_err());
        assert!(normalize_item(item(json!({ "type": "image", "image": { "path": "C:\\Pics\\logo.PNG" } }))).is_ok());
        assert!(normalize_item(item(json!({ "type": "image" }))).is_ok(), "no picture chosen yet");
        let long = format!("C:\\{}.png", "a".repeat(MAX_PATH));
        assert!(normalize_item(item(json!({ "type": "image", "image": { "path": long } }))).is_err());
    }

    #[test]
    fn countdown_settings_and_text_limits() {
        let it = normalize_item(item(json!({
            "type": "countdown", "text": "я".repeat(MAX_TEXT + 5),
            "countdown": { "mode": "time", "time": "25:00", "duration": 1e9, "format": "ss", "at_zero": "boom" }
        })))
        .unwrap();
        assert_eq!(it.text.chars().count(), MAX_TEXT);
        let c = it.countdown.unwrap();
        assert_eq!((c.mode.as_str(), c.time.as_str(), c.duration), ("time", "10:00", MAX_DURATION));
        assert_eq!((c.format.as_str(), c.at_zero.as_str()), ("mm:ss", "zero"));
        let t = normalize_item(item(json!({ "type": "ticker", "ticker": { "speed": 0, "loop": false } }))).unwrap();
        assert_eq!(t.ticker, Some(Ticker { speed: 1.0, repeat: false }));
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(json["ticker"]["loop"], json!(false), "stored as \"loop\"");
    }

    #[test]
    fn item_count_is_capped_and_ids_made_unique() {
        let many: Vec<Item> = (0..MAX_ITEMS + 1).map(|_| item(json!({ "type": "text", "id": "same" }))).collect();
        assert!(normalize_items(many).is_err());
        let two = normalize_items(vec![item(json!({ "type": "text", "id": "a" })), item(json!({ "type": "clock", "id": "a" }))]).unwrap();
        assert_ne!(two[0].id, two[1].id);
    }

    #[test]
    fn times_of_day() {
        assert_eq!(parse_time_of_day("10:00"), Some((10, 0, 0)));
        assert_eq!(parse_time_of_day("9:05"), Some((9, 5, 0)));
        assert_eq!(parse_time_of_day(" 18:45:30 "), Some((18, 45, 30)));
        for bad in ["24:00", "10:60", "10", "10:5", "ab:cd", "", "1:2:3:4", "+1:00", "100:00"] {
            assert_eq!(parse_time_of_day(bad), None, "{bad:?}");
        }
        let at = |h, m| chrono::Local.with_ymd_and_hms(2026, 12, 20, h, m, 0).earliest().unwrap().timestamp_millis();
        assert_eq!(time_of_day_ms("10:00", at(9, 30)), Some(at(10, 0)));
        assert_eq!(time_of_day_ms("10:00", at(10, 5)), Some(at(10, 0)), "a few minutes late: ended");
        assert_eq!(time_of_day_ms("00:30", at(23, 0)), Some(at(0, 30) + DAY_MS), "after midnight");
    }

    /// Sofia in 2026 (EET/EEST): summer time from 29 March 01:00 UTC (03:00 -> 04:00) to
    /// 25 October 01:00 UTC (04:00 -> 03:00).
    #[derive(Clone, Copy, Debug)]
    struct Sofia;
    impl chrono::TimeZone for Sofia {
        type Offset = chrono::FixedOffset;
        fn from_offset(_: &chrono::FixedOffset) -> Self {
            Sofia
        }
        fn offset_from_local_date(&self, local: &chrono::NaiveDate) -> chrono::LocalResult<chrono::FixedOffset> {
            self.offset_from_local_datetime(&local.and_hms_opt(12, 0, 0).unwrap())
        }
        fn offset_from_local_datetime(&self, local: &chrono::NaiveDateTime) -> chrono::LocalResult<chrono::FixedOffset> {
            let (winter, summer) = (chrono::FixedOffset::east_opt(2 * 3600).unwrap(), chrono::FixedOffset::east_opt(3 * 3600).unwrap());
            let as_winter = self.offset_from_utc_datetime(&(*local - chrono::Duration::hours(2))) == winter;
            let as_summer = self.offset_from_utc_datetime(&(*local - chrono::Duration::hours(3))) == summer;
            match (as_summer, as_winter) {
                (true, true) => chrono::LocalResult::Ambiguous(summer, winter),
                (true, false) => chrono::LocalResult::Single(summer),
                (false, true) => chrono::LocalResult::Single(winter),
                (false, false) => chrono::LocalResult::None,
            }
        }
        fn offset_from_utc_date(&self, utc: &chrono::NaiveDate) -> chrono::FixedOffset {
            self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).unwrap())
        }
        fn offset_from_utc_datetime(&self, utc: &chrono::NaiveDateTime) -> chrono::FixedOffset {
            let at = |m, d| chrono::NaiveDate::from_ymd_opt(2026, m, d).unwrap().and_hms_opt(1, 0, 0).unwrap();
            let hours = if (at(3, 29)..at(10, 25)).contains(utc) { 3 } else { 2 };
            chrono::FixedOffset::east_opt(hours * 3600).unwrap()
        }
    }

    #[test]
    fn time_of_day_countdowns_across_daylight_saving_changes() {
        let utc = |m, d, h, min| chrono::Utc.with_ymd_and_hms(2026, m, d, h, min, 0).unwrap().timestamp_millis();
        let local = |m, d, h, min| Sofia.with_ymd_and_hms(2026, m, d, h, min, 0).earliest().unwrap().timestamp_millis();
        // Shown at 22:00 on Saturday, counting to 09:00: Sunday 09:00 summer time (06:00 UTC),
        // 23 hours after Saturday 09:00, not 24.
        assert_eq!(time_of_day_in(&Sofia, "09:00", local(3, 28, 22, 0)), Some(utc(3, 29, 6, 0)));
        // Back to winter time: 25 hours.
        assert_eq!(time_of_day_in(&Sofia, "09:00", local(10, 24, 22, 0)), Some(utc(10, 25, 7, 0)));
        // A time the clocks skip (03:30 on 29 March): 04:30 summer time.
        assert_eq!(time_of_day_in(&Sofia, "03:30", local(3, 29, 1, 0)), Some(utc(3, 29, 1, 30)));
        // A time that comes twice (03:30 on 25 October): the first one.
        assert_eq!(time_of_day_in(&Sofia, "03:30", local(10, 25, 1, 0)), Some(utc(10, 25, 0, 30)));
        // An ordinary day.
        assert_eq!(time_of_day_in(&Sofia, "10:00", local(12, 20, 9, 30)), Some(utc(12, 20, 8, 0)));
    }

    #[test]
    fn countdown_ends() {
        let items = vec![countdown(60.0), countdown(120.0), normalize_item(item(json!({ "type": "text" }))).unwrap()];
        assert_eq!(items_end_ms(&items, 1_000), Some(121_000));
        assert_eq!(items_end_ms(&items[2..], 1_000), None);
    }

    #[test]
    fn slide_refs() {
        let song = service_item(ServiceItemKind::Song, Some(336), &[Some("v1"), Some("C1"), None]);
        assert_eq!(slide_ref(&song, 0), Some(SlideRef::Song(336, "v1".into())));
        assert_eq!(slide_ref(&song, 1), Some(SlideRef::Song(336, "c1".into())));
        assert_eq!(slide_ref(&song, 2), None);
        assert_eq!(slide_ref(&song, 7), None);
        let loose = service_item(ServiceItemKind::Song, None, &[Some("v1")]);
        assert_eq!(slide_ref(&loose, 0), None, "not in the library");
        let custom = service_item(ServiceItemKind::Custom, Some(12), &[Some("o1"), Some("o2")]);
        assert_eq!(slide_ref(&custom, 1), Some(SlideRef::Custom(12, 1)));
        let bible = service_item(ServiceItemKind::Bible, Some(1), &[None]);
        assert_eq!(slide_ref(&bible, 0), None);
    }

    #[test]
    fn overlays_survive_a_restart_but_stay_off() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        store.save(overlay("o1", vec![countdown(300.0)])).unwrap();
        store.save(overlay("o2", vec![])).unwrap();
        assert!(store.set_active("o1", true, 1_000).unwrap().is_none(), "no timer without hide_when_done");
        assert!(store.set_active("nope", true, 1_000).is_err());
        assert_eq!(store.active_ids(), vec!["o1".to_string()]);
        assert!(!dir.path().read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));

        let again = Overlays::open(dir.path());
        assert_eq!(again.list().len(), 2);
        assert_eq!(again.get("o1").unwrap().items.len(), 1);
        assert!(again.active_ids().is_empty(), "nothing comes up on the projector by itself");
        let text = std::fs::read_to_string(dir.path().join(OVERLAYS_FILE)).unwrap();
        assert!(text.contains("\"version\": 1") && text.contains("Надпис o1"));
    }

    #[test]
    fn active_overlays_in_the_snapshot_in_library_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        store.save(overlay("a", vec![countdown(60.0)])).unwrap();
        store.save(overlay("b", vec![])).unwrap();
        store.set_active("b", true, 5).unwrap();
        store.set_active("a", true, 7).unwrap();
        store.set_active("a", true, 99).unwrap(); // already on: keeps counting from 7
        let snap = store.snapshot(None, None);
        assert_eq!(snap.active.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), vec!["a", "b"]);
        assert_eq!(snap.active[0].since_ms, 7);
        assert_eq!(snap.active[0].items.len(), 1);
        store.set_active("a", false, 100).unwrap();
        assert_eq!(store.snapshot(None, None).active.len(), 1);
        assert!(store.all_off());
        assert!(store.snapshot(None, None).active.is_empty());
        assert!(!store.all_off());
    }

    #[test]
    fn hide_when_done_timers_ignore_older_switch_ons_and_edits() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        let mut ov = overlay("c", vec![countdown(60.0)]);
        ov.hide_when_done = true;
        store.save(ov.clone()).unwrap();
        let first = store.set_active("c", true, 1_000).unwrap().unwrap();
        assert_eq!(first.end_ms, 61_000);
        // Edited while on: a new timer, the old one does nothing.
        ov.items = vec![countdown(120.0)];
        let edited = store.save(ov).unwrap().unwrap();
        assert_eq!(edited.end_ms, 121_000, "still counts from when it was switched on");
        assert!(!store.expire("c", first.seq));
        assert_eq!(store.active_ids(), vec!["c".to_string()]);
        assert!(store.expire("c", edited.seq));
        assert!(store.active_ids().is_empty());
    }

    #[test]
    fn deleting_an_overlay_switches_it_off() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        store.save(overlay("d", vec![])).unwrap();
        store.set_active("d", true, 1).unwrap();
        assert!(store.delete("d").unwrap());
        assert!(!store.delete("d").unwrap());
        assert!(store.active_ids().is_empty());
        assert!(Overlays::open(dir.path()).list().is_empty());
    }

    #[test]
    fn slide_items_by_verse_and_custom_index() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        let v1 = SlideRef::Song(336, "v1".into());
        store.set_slide_items(&v1, vec![countdown(30.0)]).unwrap();
        store.set_slide_items(&SlideRef::Custom(12, 0), vec![countdown(10.0)]).unwrap();

        // The verse's items come with it wherever it is in the verse order.
        let song = service_item(ServiceItemKind::Song, Some(336), &[Some("c1"), Some("v1"), Some("c1"), Some("v1")]);
        let snap = store.snapshot(Some((&song, 3)), Some((&song, 0)));
        assert_eq!(snap.live_items.len(), 1);
        assert!(snap.preview_items.is_empty(), "the chorus has none");

        let again = Overlays::open(dir.path());
        assert_eq!(again.slide_items(&v1).len(), 1);
        assert_eq!(again.items_of_custom(12).keys().collect::<Vec<_>>(), vec!["0"]);
        let (songs, custom) = again.index();
        assert_eq!(songs["336"], vec!["v1".to_string()]);
        assert_eq!(custom["12"], vec!["0".to_string()]);

        // No items: the entry goes.
        again.set_slide_items(&v1, Vec::new()).unwrap();
        assert!(Overlays::open(dir.path()).items_of_song(336).is_empty());
        let text = std::fs::read_to_string(dir.path().join(SLIDE_ITEMS_FILE)).unwrap();
        assert!(!text.contains("\"336\""));
    }

    #[test]
    fn live_since_changes_only_when_the_live_slide_does() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        let song = service_item(ServiceItemKind::Song, Some(1), &[Some("v1"), Some("v2")]);
        let first = store.snapshot(Some((&song, 0)), None).live_since_ms;
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(store.snapshot(Some((&song, 0)), None).live_since_ms, first);
        let next = store.snapshot(Some((&song, 1)), None).live_since_ms;
        assert!(next > first);
        assert_eq!(store.snapshot(None, None).live_since_ms, 0);
    }

    #[test]
    fn pictures_in_items_may_be_served() {
        let dir = tempfile::tempdir().unwrap();
        let store = Overlays::open(dir.path());
        let pic = normalize_item(item(json!({ "type": "image", "image": { "path": "/pics/logo.png" } }))).unwrap();
        assert!(!store.uses_picture("/pics/logo.png"));
        store.save(overlay("p", vec![pic.clone()])).unwrap();
        assert!(store.uses_picture("/pics/logo.png"));
        assert!(!store.uses_picture("/pics/other.png"));
        store.delete("p").unwrap();
        store.set_slide_items(&SlideRef::Custom(3, 1), vec![pic]).unwrap();
        assert!(store.uses_picture("/pics/logo.png"));
        store.allow_picture("/pics/picked.jpg");
        assert!(store.uses_picture("/pics/picked.jpg"));
    }

    #[test]
    fn damaged_files_are_kept_aside_and_bad_entries_skipped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(OVERLAYS_FILE), "{ not json").unwrap();
        std::fs::write(
            dir.path().join(SLIDE_ITEMS_FILE),
            json!({
                "version": 1,
                "songs": { "336": { "v1": [{ "type": "text", "text": "ok" }, { "type": "hologram" }], "../x": [{ "type": "text" }] }, "abc": { "v1": [{ "type": "text" }] } },
                "custom": { "12": { "0": [{ "type": "clock" }], "x": [{ "type": "clock" }] } }
            })
            .to_string(),
        )
        .unwrap();
        let store = Overlays::open(dir.path());
        assert!(store.list().is_empty());
        let aside = dir.path().read_dir().unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{OVERLAYS_FILE}.unreadable-"))).count();
        assert_eq!(aside, 1);
        let items = store.items_of_song(336);
        assert_eq!(items.keys().collect::<Vec<_>>(), vec!["v1"]);
        assert_eq!(items["v1"].len(), 1, "an unknown type from a newer version is left out");
        let (songs, custom) = store.index();
        assert_eq!(songs.len(), 1);
        assert_eq!(custom["12"], vec!["0".to_string()]);
        store.save(overlay("n", vec![])).unwrap();
        assert_eq!(Overlays::open(dir.path()).list().len(), 1);
    }

    /// A file that is there but can't be read now is never overwritten.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_now_is_not_overwritten() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        Overlays::open(dir.path()).save(overlay("old", vec![])).unwrap();
        let path = dir.path().join(OVERLAYS_FILE);
        let before = std::fs::read(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&path).is_ok() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            return; // running as root
        }
        let store = Overlays::open(dir.path());
        assert!(store.save(overlay("new", vec![])).is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        store.save(overlay("new", vec![])).unwrap();
        assert_eq!(Overlays::open(dir.path()).list().len(), 2, "the old overlay was kept");
    }

    #[test]
    fn the_snapshot_part_round_trips_as_json() {
        let snap = OverlaySnapshot { now_ms: 5, ..Default::default() };
        let v = serde_json::to_value(&snap).unwrap();
        assert_eq!(v["now_ms"], json!(5));
        let back: OverlaySnapshot = serde_json::from_value(json!({ "now_ms": 5 })).unwrap();
        assert_eq!(back, snap);
    }
}
