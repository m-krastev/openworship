//! Planning Center Services (PCO) client: plans, plan items and the song library.
//!
//! Matches OpenLP 3's Planning Center plugin (openlp/plugins/planningcenter): same endpoints,
//! the same plan list (upcoming plans, then recent past ones) and the same lyrics parsing
//! (see `pco_lyrics`). On top of that OpenWorship can open single items and songs, link them to
//! the local library and import a song into `songs.sqlite`.
//!
//! Responses are cached in memory for a short time, requests never block the console (all of
//! this runs on the async runtime), and errors are classified so the console can say what went
//! wrong: no credentials, a wrong ID/secret, offline, rate limited (honouring Retry-After).

use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use crate::sync::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::db::Database;
use crate::db::songs::{LibraryCandidate, PcoQuery};
use crate::model::{EditableSong, EditableVerse, SectionType, ServiceItem, ServiceItemKind, Slide};
use crate::openlp_settings::OpenLpSettings;
use crate::pco_links::{PcoLinkStore, StoredLink};
use crate::pco_lyrics::{html_details_to_text, lyrics_from_chord_chart, parse_pco_lyrics, split_authors};
use crate::xml::{build_song_slides, openlp_clean_string, openlp_search_lyrics, remove_format_tags, serialize_openlp_xml, strip_chords};

const PCO_BASE: &str = "https://api.planningcenteronline.com/services/v2";
/// Plans, items, songs: short enough that edits in Planning Center show up within a minute.
const TTL_SHORT: Duration = Duration::from_secs(60);
/// Service types rarely change.
const TTL_LONG: Duration = Duration::from_secs(300);
const CACHE_MAX_ENTRIES: usize = 200;
/// Follow `links.next` at most this many times (100 items per page).
const MAX_PAGES: usize = 10;
/// A 429 with a Retry-After this short is waited out once instead of reported.
const AUTO_RETRY_MAX_SECS: u64 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoConfig {
    pub app_id: String,
    pub secret: String,
    #[serde(default)]
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoStatus {
    pub configured: bool,
    pub app_id_hint: Option<String>,
    pub linked_plan: Option<LinkedPlan>,
    /// OpenLP's own settings were found here: connecting and disconnecting change them too.
    #[serde(default)]
    pub shared_with_openlp: bool,
    /// Why the last connect or disconnect couldn't change OpenLP's settings (OpenWorship's own
    /// copy was still saved or removed).
    #[serde(default)]
    pub openlp_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedPlan {
    pub service_type_id: String,
    pub plan_id: String,
    pub title: String,
    pub dates: String,
    pub last_synced: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoServiceType {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoPlan {
    pub id: String,
    pub title: String,
    pub dates: String,
    pub sort_date: String,
    pub items_count: usize,
    /// Already happened (OpenLP lists the 10 most recent past plans after the upcoming ones).
    #[serde(default)]
    pub past: bool,
    #[serde(default)]
    pub series_title: String,
    /// Total planned length in seconds.
    #[serde(default)]
    pub total_length: u64,
}

/// One page of plans from `list_plans_page`.
#[derive(Debug, Clone, Serialize)]
pub struct PcoPlanPage {
    pub plans: Vec<PcoPlan>,
    /// How many plans match in all (Planning Center's `meta.total_count`).
    pub total: Option<u64>,
    /// Offset of the next page, if Planning Center has one.
    pub next_offset: Option<u32>,
}

/// Which plans of a service type to list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanQuery {
    /// Upcoming plans, nearest first.
    Upcoming { offset: u32, limit: u32 },
    /// Past plans, most recent first; `offset` pages further back.
    Past { offset: u32, limit: u32 },
    /// Plans after `after` (from that day on) and before `before` (up to the day before),
    /// either end may be open. Oldest first when `after` is given, else newest first.
    Range { after: Option<NaiveDate>, before: Option<NaiveDate>, offset: u32, limit: u32 },
}

/// At most this many plans per request (Planning Center's own page limit is 100).
pub const PLAN_PAGE_MAX: u32 = 100;
/// Paging further than this is a mistake, not a church's history.
pub const PLAN_OFFSET_MAX: u32 = 100_000;

/// A strict `YYYY-MM-DD` calendar date: exactly ten characters, digits and dashes only, and a
/// day that exists (no 2025-02-30). This is what goes into a Planning Center URL.
pub fn parse_plan_date(s: &str) -> Option<NaiveDate> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if y < 1900 {
        return None;
    }
    NaiveDate::from_ymd_opt(y, m, d)
}

/// A strict `YYYY-MM` month: its first day and the first day of the next month.
pub fn parse_plan_month(s: &str) -> Option<(NaiveDate, NaiveDate)> {
    if s.len() != 7 {
        return None;
    }
    let first = parse_plan_date(&format!("{s}-01"))?;
    let next = if first.month() == 12 {
        NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)?
    };
    Some((first, next))
}

/// The Planning Center path (relative to the API base) for a plan query.
pub fn plan_query_path(service_type_id: &str, q: &PlanQuery) -> String {
    let st = urlencoding::encode(service_type_id);
    let page = |offset: u32, limit: u32| {
        let limit = limit.clamp(1, PLAN_PAGE_MAX);
        if offset > 0 { format!("per_page={limit}&offset={offset}") } else { format!("per_page={limit}") }
    };
    let ymd = |d: &NaiveDate| d.format("%Y-%m-%d").to_string();
    match q {
        PlanQuery::Upcoming { offset, limit } => {
            format!("/service_types/{st}/plans?filter=future&{}&order=sort_date", page(*offset, *limit))
        }
        PlanQuery::Past { offset, limit } => {
            format!("/service_types/{st}/plans?filter=past&{}&order=-sort_date", page(*offset, *limit))
        }
        PlanQuery::Range { after, before, offset, limit } => {
            let (filter, dates, order) = match (after, before) {
                (Some(a), Some(b)) => ("after,before", format!("&after={}&before={}", ymd(a), ymd(b)), "sort_date"),
                (Some(a), None) => ("after", format!("&after={}", ymd(a)), "sort_date"),
                (None, Some(b)) => ("before", format!("&before={}", ymd(b)), "-sort_date"),
                (None, None) => ("past", String::new(), "-sort_date"),
            };
            format!("/service_types/{st}/plans?filter={filter}{dates}&{}&order={order}", page(*offset, *limit))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub plan_title: String,
    pub total_items: usize,
    pub matched_local_songs: usize,
    pub matched_bibles: usize,
    pub imported_from_pco: usize,
    /// Songs taken from the library because they are linked (also counted in matched_local_songs).
    #[serde(default)]
    pub linked_songs: usize,
}

/// The library song a Planning Center song is linked to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PcoLinkView {
    pub song_id: i64,
    pub title: String,
    /// "Песни 79"; may be empty.
    pub songbook: String,
    /// The library song was deleted: the link does nothing until it is changed or removed.
    pub broken: bool,
}

/// One remembered link, for the list of links.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoLinkEntry {
    pub pco_song_id: String,
    pub pco_title: String,
    pub link: PcoLinkView,
}

/// A library song that a Planning Center song links to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalMatch {
    pub song_id: i64,
    pub title: String,
    /// "ccli" or "title"
    pub by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PcoSongInfo {
    pub id: String,
    pub title: String,
    pub author: String,
    pub copyright: String,
    pub ccli_number: Option<String>,
    #[serde(default)]
    pub themes: String,
    #[serde(default)]
    pub last_scheduled: String,
    pub local_match: Option<LocalMatch>,
    /// The remembered link to a library song, if any.
    #[serde(default)]
    pub link: Option<PcoLinkView>,
    /// Library songs this may be, best first (never applied without the operator).
    #[serde(default)]
    pub suggestions: Vec<LibraryCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PcoArrangement {
    pub id: String,
    pub name: String,
    /// Section labels in order, e.g. ["Verse 1", "Chorus", "Verse 2"].
    pub sequence: Vec<String>,
    pub length: Option<u64>,
    pub has_lyrics: bool,
    pub key: String,
    pub bpm: Option<f64>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoNote {
    pub category: String,
    pub content: String,
}

/// One row of a plan as the console lists it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoPlanItem {
    pub id: String,
    /// "song", "header", "media" or "item"
    pub item_type: String,
    pub title: String,
    pub description: String,
    pub key_name: String,
    /// Seconds.
    pub length: Option<u64>,
    /// "pre", "during" or "post"
    pub service_position: String,
    pub notes: Vec<PcoNote>,
    pub song: Option<PcoSongInfo>,
    pub arrangement: Option<PcoArrangement>,
    /// The plan's own section order for this song, when it differs from the arrangement's.
    pub custom_sequence: Vec<String>,
    pub media_type: Option<String>,
    pub has_details: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcoSongPage {
    pub songs: Vec<PcoSongInfo>,
    pub total: Option<u64>,
    pub next_offset: Option<u64>,
}

// ---------------------------------------------------------------------------------------------
// Errors

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PcoErrorKind {
    NotConfigured,
    Auth,
    Forbidden,
    NotFound,
    RateLimited,
    Offline,
    Timeout,
    Server,
    Http,
    BadResponse,
    /// The console asked for something malformed (e.g. a date that isn't a real date).
    BadRequest,
}

impl PcoErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::Auth => "auth",
            Self::Forbidden => "forbidden",
            Self::NotFound => "not_found",
            Self::RateLimited => "rate_limited",
            Self::Offline => "offline",
            Self::Timeout => "timeout",
            Self::Server => "server",
            Self::Http => "http",
            Self::BadResponse => "bad_response",
            Self::BadRequest => "bad_request",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PcoError {
    pub kind: PcoErrorKind,
    pub message: String,
    /// Seconds to wait before asking again (rate limit).
    pub retry_after: Option<u64>,
}

impl PcoError {
    fn new(kind: PcoErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into(), retry_after: None }
    }
}

impl std::fmt::Display for PcoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PcoError {}

/// Planning Center's JSON:API error detail (`{"errors":[{"title":..,"detail":..}]}`), if any.
fn api_error_detail(body: &str) -> String {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let from_json = parsed.as_ref().and_then(|v| v.pointer("/errors/0")).map(|e| {
        let title = e.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let detail = e.get("detail").and_then(|v| v.as_str()).unwrap_or("");
        if detail.is_empty() || detail == title { title.to_string() } else { format!("{title}: {detail}") }
    });
    from_json
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| body.chars().take(160).collect::<String>())
}

// ---------------------------------------------------------------------------------------------
// Client

struct CacheEntry {
    at: Instant,
    ttl: Duration,
    value: Arc<Value>,
}

pub struct PcoClient {
    config_path: PathBuf,
    /// Where OpenLP keeps its own Planning Center settings (None: not found here).
    openlp: Option<OpenLpSettings>,
    openlp_error: Mutex<Option<String>>,
    /// Planning Center song -> library song links (openworship_pco_links.json).
    pub links: Arc<PcoLinkStore>,
    http: Client,
    config: Mutex<Option<PcoConfig>>,
    linked: Mutex<Option<LinkedPlan>>,
    cache: Mutex<HashMap<String, CacheEntry>>,
    /// Set by a 429: no requests go out before this moment.
    blocked_until: Mutex<Option<Instant>>,
}

impl PcoClient {
    pub fn new(data_dir: &Path) -> Self {
        let openlp = OpenLpSettings::locate(data_dir);
        if let Some(o) = &openlp {
            tracing::info!("Planning Center credentials are shared with OpenLP's settings: {}", o.describe());
        }
        Self::with_openlp(data_dir, openlp)
    }

    /// Where the credentials come from, first found wins:
    /// 1. OpenLP's own settings (`planningcenter/application_id` and `secret`, see
    ///    `openlp_settings`), when both are filled in: the copy the operator sees in OpenLP;
    /// 2. OpenWorship's `openworship_pco.json` in the data folder (installs from before the
    ///    sharing, a computer without OpenLP, or OpenLP's settings couldn't be written);
    /// 3. the PCO_APP_ID / PCO_SECRET environment variables (testing).
    ///
    /// Connecting writes both 1 and 2; disconnecting empties 1 and removes 2.
    pub fn with_openlp(data_dir: &Path, openlp: Option<OpenLpSettings>) -> Self {
        let config_path = data_dir.join("openworship_pco.json");

        let from_file: Option<PcoConfig> = std::fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
        let from_openlp = openlp.as_ref().and_then(|o| o.read()).map(|(app_id, secret)| PcoConfig {
            app_id,
            secret,
            base_url: from_file.as_ref().and_then(|c| c.base_url.clone()).or_else(|| std::env::var("PCO_BASE_URL").ok()),
        });

        let config = from_openlp.or(from_file).or_else(|| {
            let app_id = std::env::var("PCO_APP_ID").ok()?;
            let secret = std::env::var("PCO_SECRET").ok()?;
            if app_id.trim().is_empty() || secret.trim().is_empty() {
                return None;
            }
            Some(PcoConfig {
                app_id,
                secret,
                base_url: std::env::var("PCO_BASE_URL").ok(),
            })
        });

        let http = Client::builder()
            .user_agent(format!("OpenWorship/{}", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            config_path,
            openlp,
            openlp_error: Mutex::new(None),
            links: Arc::new(PcoLinkStore::open(data_dir)),
            http,
            config: Mutex::new(config),
            linked: Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            blocked_until: Mutex::new(None),
        }
    }

    pub fn status(&self) -> PcoStatus {
        self.refresh_from_openlp();
        let cfg = self.config.lock().unwrap();
        let linked = self.linked.lock().unwrap().clone();
        PcoStatus {
            configured: cfg.is_some(),
            app_id_hint: cfg.as_ref().map(|c| {
                let s = c.app_id.trim();
                if s.chars().count() > 8 {
                    let head: String = s.chars().take(4).collect();
                    let tail: String = s.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                    format!("{head}…{tail}")
                } else {
                    s.to_string()
                }
            }),
            linked_plan: linked,
            shared_with_openlp: self.openlp.is_some(),
            openlp_error: self.openlp_error.lock().unwrap().clone(),
        }
    }

    /// Credentials changed in OpenLP while OpenWorship runs: use them from now on (checked
    /// whenever the console asks for the status, e.g. on opening the Planning Center settings).
    fn refresh_from_openlp(&self) {
        let Some((app_id, secret)) = self.openlp.as_ref().and_then(|o| o.read()) else { return };
        let mut cfg = self.config.lock().unwrap();
        if cfg.as_ref().is_some_and(|c| c.app_id == app_id && c.secret == secret) {
            return;
        }
        let base_url = cfg.as_ref().and_then(|c| c.base_url.clone()).or_else(|| std::env::var("PCO_BASE_URL").ok());
        *cfg = Some(PcoConfig { app_id, secret, base_url });
        drop(cfg);
        self.clear_cache();
    }

    /// Note how changing OpenLP's settings went (for the status and the log).
    fn note_openlp(&self, what: &str, r: std::io::Result<()>) {
        let err = match (r, &self.openlp) {
            (Err(e), Some(o)) => {
                tracing::warn!("Could not {what} the Planning Center credentials in OpenLP's settings ({}): {e}", o.describe());
                Some(e.to_string())
            }
            _ => None,
        };
        *self.openlp_error.lock().unwrap() = err;
    }

    /// The credentials in use now (to put back when new ones turn out to be wrong).
    pub fn current_config(&self) -> Option<PcoConfig> {
        self.config.lock().unwrap().clone()
    }

    pub fn save_config(&self, app_id: String, secret: String, base_url: Option<String>) -> Result<()> {
        let cfg = PcoConfig {
            app_id: app_id.trim().to_string(),
            secret: secret.trim().to_string(),
            base_url: base_url.filter(|u| !u.trim().is_empty()),
        };
        let json = serde_json::to_string_pretty(&cfg)?;
        crate::atomic::write_private(&self.config_path, json.as_bytes())?;
        // OpenLP's copy too; a failure there is reported in the status, not as an error, since
        // OpenWorship's own copy is saved and works.
        if let Some(o) = &self.openlp {
            self.note_openlp("save", o.write(&cfg.app_id, &cfg.secret));
        }
        *self.config.lock().unwrap() = Some(cfg);
        self.clear_cache();
        Ok(())
    }

    /// Disconnect: OpenWorship's copy goes, and OpenLP's settings are emptied (otherwise the
    /// next start would connect again from them). Note that OpenLP, if it is open with its
    /// settings dialog, may write its own copy back when that dialog is saved.
    pub fn clear_config(&self) {
        if let Some(o) = &self.openlp {
            self.note_openlp("remove", o.clear());
        }
        let _ = std::fs::remove_file(&self.config_path);
        *self.config.lock().unwrap() = None;
        *self.linked.lock().unwrap() = None;
        self.clear_cache();
    }

    fn clear_cache(&self) {
        self.cache.lock().unwrap().clear();
        *self.blocked_until.lock().unwrap() = None;
    }

    pub fn set_linked_plan(&self, plan: LinkedPlan) {
        *self.linked.lock().unwrap() = Some(plan);
    }

    pub fn linked_plan(&self) -> Option<LinkedPlan> {
        self.linked.lock().unwrap().clone()
    }

    fn get_creds(&self) -> Result<PcoConfig, PcoError> {
        self.config.lock().unwrap().clone().ok_or_else(|| {
            PcoError::new(
                PcoErrorKind::NotConfigured,
                "Planning Center не е конфигуриран (въведи App ID и Secret).",
            )
        })
    }

    fn cached(&self, key: &str) -> Option<Arc<Value>> {
        let cache = self.cache.lock().unwrap();
        cache.get(key).filter(|e| e.at.elapsed() < e.ttl).map(|e| Arc::clone(&e.value))
    }

    fn store(&self, key: String, ttl: Duration, value: Arc<Value>) {
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= CACHE_MAX_ENTRIES {
            cache.retain(|_, e| e.at.elapsed() < e.ttl);
            if cache.len() >= CACHE_MAX_ENTRIES {
                if let Some(oldest) = cache.iter().min_by_key(|(_, e)| e.at).map(|(k, _)| k.clone()) {
                    cache.remove(&oldest);
                }
            }
        }
        cache.insert(key, CacheEntry { at: Instant::now(), ttl, value });
    }

    /// GET one Planning Center resource. `path` is relative to the API base ("/songs?…") or a
    /// full URL from `links.next` (only followed when it points at the same API base, so the
    /// credentials never go anywhere else).
    async fn get_json(&self, path: &str, ttl: Duration, fresh: bool) -> Result<Arc<Value>, PcoError> {
        let cfg = self.get_creds()?;
        let base = cfg.base_url.as_deref().unwrap_or(PCO_BASE).trim_end_matches('/').to_string();
        let url = if path.starts_with("http://") || path.starts_with("https://") {
            if !path.starts_with(&base) {
                return Err(PcoError::new(PcoErrorKind::BadResponse, format!("Неочакван адрес от Planning Center: {path}")));
            }
            path.to_string()
        } else {
            format!("{base}{path}")
        };
        let key = format!("{}|{}", cfg.app_id, url);
        if !fresh {
            if let Some(v) = self.cached(&key) {
                return Ok(v);
            }
        }

        let mut attempt = 0;
        loop {
            attempt += 1;
            if let Some(until) = *self.blocked_until.lock().unwrap() {
                let now = Instant::now();
                if until > now {
                    let secs = (until - now).as_secs().max(1);
                    return Err(rate_limited(secs));
                }
            }
            let resp = match self.http.get(&url).basic_auth(&cfg.app_id, Some(&cfg.secret)).send().await {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("Planning Center request failed: {e}");
                    return Err(if e.is_timeout() {
                        PcoError::new(PcoErrorKind::Timeout, "Planning Center не отговаря навреме. Опитай пак.")
                    } else {
                        PcoError::new(
                            PcoErrorKind::Offline,
                            "Няма връзка с Planning Center. Провери интернета.",
                        )
                    });
                }
            };
            let status = resp.status().as_u16();
            if status == 429 {
                let retry = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(20);
                if retry <= AUTO_RETRY_MAX_SECS && attempt == 1 {
                    tokio::time::sleep(Duration::from_secs(retry.max(1))).await;
                    continue;
                }
                *self.blocked_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(retry));
                return Err(rate_limited(retry));
            }
            if !(200..300).contains(&status) {
                let body = resp.text().await.unwrap_or_default();
                let detail = api_error_detail(&body);
                tracing::warn!("Planning Center HTTP {status} for {url}: {detail}");
                return Err(match status {
                    401 => PcoError::new(
                        PcoErrorKind::Auth,
                        "Planning Center отказа достъп: грешен Application ID или Secret.",
                    ),
                    403 => PcoError::new(
                        PcoErrorKind::Forbidden,
                        "Този Planning Center акаунт няма достъп до Services.",
                    ),
                    404 => PcoError::new(PcoErrorKind::NotFound, "Не е намерено в Planning Center (изтрито ли е?)."),
                    500..=599 => PcoError::new(
                        PcoErrorKind::Server,
                        format!("Planning Center има проблем (HTTP {status}). Опитай по-късно."),
                    ),
                    _ => PcoError::new(PcoErrorKind::Http, format!("Planning Center HTTP {status}: {detail}")),
                });
            }
            let value: Value = resp.json().await.map_err(|e| {
                PcoError::new(PcoErrorKind::BadResponse, format!("Неразбираем отговор от Planning Center: {e}"))
            })?;
            let value = Arc::new(value);
            self.store(key, ttl, Arc::clone(&value));
            return Ok(value);
        }
    }

    /// GET a list and follow `links.next`, merging `data` and `included` of every page.
    async fn get_all(&self, path: &str, ttl: Duration, fresh: bool) -> Result<Value, PcoError> {
        let mut data: Vec<Value> = Vec::new();
        let mut included: Vec<Value> = Vec::new();
        let mut seen_included: std::collections::HashSet<(String, String)> = Default::default();
        let mut meta = Value::Null;
        let mut next: Option<String> = Some(path.to_string());
        let mut pages = 0;
        while let Some(p) = next.take() {
            pages += 1;
            let page = self.get_json(&p, ttl, fresh).await?;
            if meta.is_null() {
                meta = page.get("meta").cloned().unwrap_or(Value::Null);
            }
            if let Some(arr) = page.get("data").and_then(|d| d.as_array()) {
                data.extend(arr.iter().cloned());
            }
            if let Some(arr) = page.get("included").and_then(|d| d.as_array()) {
                for inc in arr {
                    let k = (str_at(inc, "/type"), str_at(inc, "/id"));
                    if seen_included.insert(k) {
                        included.push(inc.clone());
                    }
                }
            }
            if pages < MAX_PAGES {
                next = page.pointer("/links/next").and_then(|v| v.as_str()).map(str::to_string);
            }
        }
        Ok(json!({ "data": data, "included": included, "meta": meta }))
    }

    // --- Service types and plans -------------------------------------------------------------

    pub async fn list_service_types(&self) -> Result<Vec<PcoServiceType>, PcoError> {
        self.list_service_types_opt(false).await
    }

    pub async fn list_service_types_opt(&self, fresh: bool) -> Result<Vec<PcoServiceType>, PcoError> {
        let json = self.get_all("/service_types?per_page=100&order=sequence", TTL_LONG, fresh).await?;
        Ok(json
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter(|it| !str_at(it, "/id").is_empty())
                    .map(|it| PcoServiceType {
                        id: str_at(it, "/id"),
                        name: Some(str_at(it, "/attributes/name")).filter(|s| !s.is_empty()).unwrap_or_else(|| "Service".into()),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn list_plans(&self, service_type_id: &str) -> Result<Vec<PcoPlan>, PcoError> {
        self.list_plans_opt(service_type_id, false).await
    }

    /// OpenLP's `get_plan_list`: the next 10 plans and the 10 most recent past ones. Listed
    /// upcoming first (nearest first), then past (most recent first).
    pub async fn list_plans_opt(&self, service_type_id: &str, fresh: bool) -> Result<Vec<PcoPlan>, PcoError> {
        let st = urlencoding::encode(service_type_id);
        let future_path = format!("/service_types/{st}/plans?filter=future&per_page=10&order=sort_date");
        let past_path = format!("/service_types/{st}/plans?filter=past&per_page=10&order=-sort_date");
        let (future, past) = tokio::join!(
            self.get_json(&future_path, TTL_SHORT, fresh),
            self.get_json(&past_path, TTL_SHORT, fresh)
        );
        let future = future?;
        // The past list is a nice-to-have; a failure there shouldn't hide upcoming plans.
        let past = past.ok();
        let mut plans: Vec<PcoPlan> = plans_from(&future, false);
        if let Some(p) = past {
            plans.extend(plans_from(&p, true));
        }
        Ok(plans)
    }

    /// One page of plans (upcoming, past, or the plans between two dates, e.g. a month).
    pub async fn list_plans_page(&self, service_type_id: &str, q: &PlanQuery, fresh: bool) -> Result<PcoPlanPage, PcoError> {
        let path = plan_query_path(service_type_id, q);
        let today = chrono::Local::now().date_naive();
        // A range that ended before today is history: it can be kept longer.
        let ttl = match q {
            PlanQuery::Range { before: Some(b), .. } if *b <= today => TTL_LONG,
            _ => TTL_SHORT,
        };
        let json = self.get_json(&path, ttl, fresh).await?;
        let now = chrono::Utc::now();
        let mut plans = plans_from(&json, false);
        for p in &mut plans {
            p.past = match q {
                PlanQuery::Upcoming { .. } => false,
                PlanQuery::Past { .. } => true,
                PlanQuery::Range { .. } => sort_date_is_past(&p.sort_date, now),
            };
        }
        let offset = match q {
            PlanQuery::Upcoming { offset, .. } | PlanQuery::Past { offset, .. } | PlanQuery::Range { offset, .. } => *offset,
        };
        let total = u64_at(&json, "/meta/total_count");
        let has_next = json.pointer("/links/next").and_then(|v| v.as_str()).is_some();
        let next_offset = if has_next && !plans.is_empty() {
            u64_at(&json, "/meta/next/offset")
                .map(|o| o as u32)
                .or(Some(offset + plans.len() as u32))
        } else {
            None
        };
        Ok(PcoPlanPage { plans, total, next_offset })
    }

    // --- Plan items ---------------------------------------------------------------------------

    async fn plan_items_json(&self, service_type_id: &str, plan_id: &str, fresh: bool) -> Result<Value, PcoError> {
        let path = format!(
            "/service_types/{}/plans/{}/items?include=song,arrangement,key,item_notes,media&per_page=100",
            urlencoding::encode(service_type_id),
            urlencoding::encode(plan_id)
        );
        self.get_all(&path, TTL_SHORT, fresh).await
    }

    /// The items of a plan, for listing in the console.
    pub async fn plan_items(
        &self,
        db: &Arc<Database>,
        service_type_id: &str,
        plan_id: &str,
        fresh: bool,
    ) -> Result<Vec<PcoPlanItem>, PcoError> {
        let json = self.plan_items_json(service_type_id, plan_id, fresh).await?;
        let (db, links) = (Arc::clone(db), Arc::clone(&self.links));
        blocking(move || plan_item_views(&json, &db, &links)).await
    }

    /// One plan item as a service item, ready for Preview/Live/Service.
    pub async fn plan_item_service_item(
        &self,
        db: &Arc<Database>,
        service_type_id: &str,
        plan_id: &str,
        item_id: &str,
        use_local: bool,
    ) -> Result<ServiceItem, PcoError> {
        let json = self.plan_items_json(service_type_id, plan_id, false).await?;
        let (db, links, item_id) = (Arc::clone(db), Arc::clone(&self.links), item_id.to_string());
        blocking(move || {
            let idx = IncludedIndex::new(&json);
            let raw = json
                .get("data")
                .and_then(|d| d.as_array())
                .and_then(|arr| arr.iter().find(|it| str_at(it, "/id") == item_id))
                .ok_or_else(|| PcoError::new(PcoErrorKind::NotFound, "Елементът вече не е в плана."))?;
            let matches = local_matches_for_items(&[raw], &idx, &db);
            let built = build_item(raw, &idx, &db, &links, use_local, matches.into_iter().next().flatten().as_ref());
            Ok(built.map(|(item, _)| item).unwrap_or_else(|| custom_item(&str_at(raw, "/attributes/title"), "", String::new())))
        })
        .await?
    }

    /// Fetch a Planning Center plan and convert every item into OpenWorship `ServiceItem`s,
    /// matching local `songs.sqlite` (CCLI number, then title) and local Bibles.
    pub async fn fetch_plan_items(
        &self,
        db: &Arc<Database>,
        service_type_id: &str,
        plan_id: &str,
        plan_title: &str,
        plan_dates: &str,
        use_local: bool,
    ) -> Result<(Vec<ServiceItem>, SyncReport)> {
        // An explicit import/resync always asks Planning Center again.
        let json = self.plan_items_json(service_type_id, plan_id, true).await?;
        let (db, links, title) = (Arc::clone(db), Arc::clone(&self.links), plan_title.to_string());
        let (items, report) = blocking(move || map_pco_items_to_service(&json, &db, &links, &title, use_local)).await?;

        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.set_linked_plan(LinkedPlan {
            service_type_id: service_type_id.to_string(),
            plan_id: plan_id.to_string(),
            title: plan_title.to_string(),
            dates: plan_dates.to_string(),
            last_synced: now,
        });

        Ok((items, report))
    }

    // --- Song library ---------------------------------------------------------------------------

    /// Search Planning Center's song library. `field` is "title", "author" or "ccli"; a query of
    /// only digits searches CCLI numbers. An empty query lists every song by title.
    pub async fn search_songs(
        &self,
        db: &Arc<Database>,
        field: &str,
        query: &str,
        offset: u64,
        fresh: bool,
    ) -> Result<PcoSongPage, PcoError> {
        let q = query.trim();
        let field = if !q.is_empty() && q.chars().all(|c| c.is_ascii_digit()) {
            "ccli_number"
        } else {
            match field {
                "author" => "author",
                "ccli" | "ccli_number" => "ccli_number",
                _ => "title",
            }
        };
        let mut path = String::from("/songs?order=title&per_page=25");
        if !q.is_empty() {
            path.push_str(&format!("&where[{field}]={}", urlencoding::encode(q)));
        }
        if offset > 0 {
            path.push_str(&format!("&offset={offset}"));
        }
        let page = self.get_json(&path, TTL_SHORT, fresh).await?;
        let raws: Vec<&Value> = page.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
        let songs: Vec<PcoSongInfo> = raws.iter().map(|s| song_info(s)).collect();
        let (db2, links) = (Arc::clone(db), Arc::clone(&self.links));
        let songs = blocking(move || {
            let mut songs = songs;
            attach_local_matches(&mut songs, &db2);
            let lyrics = vec![String::new(); songs.len()];
            attach_links_and_suggestions(&mut songs.iter_mut().collect::<Vec<_>>(), &lyrics, &db2, &links);
            songs
        })
        .await?;
        let next_offset = page
            .pointer("/meta/next/offset")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                page.pointer("/links/next")
                    .and_then(|v| v.as_str())
                    .and_then(|u| u.split(['?', '&']).find_map(|kv| kv.strip_prefix("offset=")))
                    .and_then(|n| n.parse().ok())
            });
        Ok(PcoSongPage {
            songs,
            total: page.pointer("/meta/total_count").and_then(|v| v.as_u64()),
            next_offset,
        })
    }

    async fn song_json(&self, song_id: &str) -> Result<Arc<Value>, PcoError> {
        self.get_json(&format!("/songs/{}", urlencoding::encode(song_id)), TTL_SHORT, false).await
    }

    async fn arrangements_json(&self, song_id: &str, fresh: bool) -> Result<Value, PcoError> {
        let path = format!("/songs/{}/arrangements?order=name&per_page=100", urlencoding::encode(song_id));
        self.get_all(&path, TTL_SHORT, fresh).await
    }

    /// A song's arrangements (archived ones only when there's nothing else).
    pub async fn song_arrangements(&self, song_id: &str, fresh: bool) -> Result<Vec<PcoArrangement>, PcoError> {
        let json = self.arrangements_json(song_id, fresh).await?;
        let all: Vec<&Value> = json.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
        let active: Vec<&Value> = all.iter().copied().filter(|a| a.pointer("/attributes/archived_at").is_none_or(Value::is_null)).collect();
        let list = if active.is_empty() { all } else { active };
        Ok(list.into_iter().map(arrangement_info).collect())
    }

    async fn song_and_arrangement(&self, song_id: &str, arrangement_id: Option<&str>) -> Result<(Value, Option<Value>), PcoError> {
        let (song, arrs) = tokio::join!(self.song_json(song_id), self.arrangements_json(song_id, false));
        let song = song?
            .get("data")
            .cloned()
            .ok_or_else(|| PcoError::new(PcoErrorKind::BadResponse, "Песента липсва в отговора."))?;
        let arrs = arrs?;
        let list: Vec<&Value> = arrs.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
        let arr = match arrangement_id.filter(|s| !s.is_empty()) {
            Some(id) => list.iter().find(|a| str_at(a, "/id") == id).map(|a| (*a).clone()),
            None => list
                .iter()
                .find(|a| a.pointer("/attributes/archived_at").is_none_or(Value::is_null))
                .or(list.first())
                .map(|a| (*a).clone()),
        };
        Ok((song, arr))
    }

    /// A Planning Center song (one arrangement) as a service item. With `use_local`, a matching
    /// library song is used instead, with its own theme, audio and formatting.
    pub async fn song_service_item(
        &self,
        db: &Arc<Database>,
        song_id: &str,
        arrangement_id: Option<&str>,
        use_local: bool,
    ) -> Result<ServiceItem, PcoError> {
        let (song, arr) = self.song_and_arrangement(song_id, arrangement_id).await?;
        let (db, links, pco_id) = (Arc::clone(db), Arc::clone(&self.links), song_id.to_string());
        blocking(move || song_item_from(&song, arr.as_ref(), &pco_id, &db, &links, use_local)).await?
    }

    /// Import a Planning Center song into the local library (`songs.sqlite`), the way OpenLP's
    /// Planning Center import builds it, but as a normal (not temporary) song, and link the
    /// Planning Center song to it. Returns its id.
    pub async fn import_song(&self, db: &Arc<Database>, song_id: &str, arrangement_id: Option<&str>) -> Result<(i64, String), PcoError> {
        let (song, arr) = self.song_and_arrangement(song_id, arrangement_id).await?;
        let (db, links, pco_id) = (Arc::clone(db), Arc::clone(&self.links), song_id.to_string());
        blocking(move || {
            let attrs = song.get("attributes").cloned().unwrap_or(Value::Null);
            let editable = editable_song_from_pco(&attrs, arr.as_ref().and_then(|a| a.get("attributes")));
            let title = editable.title.clone();
            let id = db
                .songs
                .save_song(&editable)
                .map_err(|e| PcoError::new(PcoErrorKind::Http, format!("Песента не можа да се запише: {e}")))?;
            let link = StoredLink { song_id: id, pco_title: str_at(&attrs, "/title"), song_title: title.clone(), linked_at: String::new() };
            if let Err(e) = links.set(&pco_id, link) {
                tracing::warn!("Planning Center link for imported song {id}: {e}");
            }
            Ok((id, title))
        })
        .await?
    }
}

/// Run database work off the async workers.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, PcoError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| PcoError::new(PcoErrorKind::BadResponse, format!("Вътрешна грешка: {e}")))
}

/// A Planning Center song (one arrangement) as a service item: the linked library song, else
/// (with `use_local`) a library song with the same CCLI number or title, else Planning Center's text.
fn song_item_from(song: &Value, arr: Option<&Value>, pco_id: &str, db: &Database, links: &PcoLinkStore, use_local: bool) -> Result<ServiceItem, PcoError> {
    let arr_attrs = arr.and_then(|a| a.get("attributes"));
    if let Some(l) = links.get(pco_id) {
        if let Some(item) = linked_song_item(db, l.song_id, arr_attrs, &[]) {
            return Ok(item);
        }
    }
    if use_local {
        let info = song_info(song);
        if let Some(m) = db.songs.find_pco_matches(&[(info.ccli_number.clone(), info.title.clone())]).into_iter().next().flatten() {
            if let Ok(Some(item)) = db.songs.get_service_item(m.0) {
                return Ok(item);
            }
        }
    }
    let attrs = song.get("attributes").cloned().unwrap_or(Value::Null);
    let mut notes = Vec::new();
    if let Some(a) = arr_attrs {
        let name = str_at(a, "/name");
        if !name.is_empty() {
            notes.push(format!("Аранжимент: {name}"));
        }
        let key = str_at(a, "/chord_chart_key");
        if !key.is_empty() {
            notes.push(format!("Тоналност: {key}"));
        }
    }
    Ok(pco_song_item(&attrs, arr_attrs, &[], "", notes.join(" · ")))
}

fn rate_limited(secs: u64) -> PcoError {
    PcoError {
        kind: PcoErrorKind::RateLimited,
        message: format!("Planning Center ограничи заявките. Опитай пак след {secs} с."),
        retry_after: Some(secs),
    }
}

// ---------------------------------------------------------------------------------------------
// JSON helpers and mapping

fn str_at(v: &Value, ptr: &str) -> String {
    match v.pointer(ptr) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn u64_at(v: &Value, ptr: &str) -> Option<u64> {
    v.pointer(ptr).and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64)))
}

fn strings_at(v: &Value, ptr: &str) -> Vec<String> {
    v.pointer(ptr)
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn plans_from(json: &Value, past: bool) -> Vec<PcoPlan> {
    json.get("data")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter(|it| !str_at(it, "/id").is_empty())
                .map(|it| PcoPlan {
                    id: str_at(it, "/id"),
                    title: str_at(it, "/attributes/title"),
                    dates: str_at(it, "/attributes/dates"),
                    sort_date: str_at(it, "/attributes/sort_date"),
                    items_count: u64_at(it, "/attributes/items_count").unwrap_or(0) as usize,
                    past,
                    series_title: str_at(it, "/attributes/series_title"),
                    total_length: u64_at(it, "/attributes/total_length").unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a plan's `sort_date` (RFC 3339) is before `now`. Unknown dates count as upcoming.
fn sort_date_is_past(sort_date: &str, now: chrono::DateTime<chrono::Utc>) -> bool {
    chrono::DateTime::parse_from_rfc3339(sort_date).map(|d| d < now).unwrap_or(false)
}

/// `included` resources of a JSON:API document, by (type, id).
struct IncludedIndex<'a> {
    map: HashMap<(String, String), &'a Value>,
}

impl<'a> IncludedIndex<'a> {
    fn new(json: &'a Value) -> Self {
        let mut map = HashMap::new();
        if let Some(arr) = json.get("included").and_then(|v| v.as_array()) {
            for inc in arr {
                let (t, id) = (str_at(inc, "/type"), str_at(inc, "/id"));
                if !t.is_empty() && !id.is_empty() {
                    map.insert((t, id), inc);
                }
            }
        }
        Self { map }
    }

    /// The included resource a to-one relationship points at.
    fn one(&self, item: &Value, rel: &str) -> Option<&'a Value> {
        let data = item.pointer(&format!("/relationships/{rel}/data"))?;
        self.map.get(&(str_at(data, "/type"), str_at(data, "/id"))).copied()
    }

    /// The included resources a to-many relationship points at.
    fn many(&self, item: &Value, rel: &str) -> Vec<&'a Value> {
        item.pointer(&format!("/relationships/{rel}/data"))
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|d| self.map.get(&(str_at(d, "/type"), str_at(d, "/id"))).copied())
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn ccli_of(song_attrs: &Value) -> Option<String> {
    let c = str_at(song_attrs, "/ccli_number");
    (!c.is_empty() && c != "0").then_some(c)
}

fn song_info(song: &Value) -> PcoSongInfo {
    PcoSongInfo {
        id: str_at(song, "/id"),
        title: str_at(song, "/attributes/title"),
        author: str_at(song, "/attributes/author"),
        copyright: str_at(song, "/attributes/copyright"),
        ccli_number: song.get("attributes").and_then(ccli_of),
        themes: str_at(song, "/attributes/themes"),
        last_scheduled: str_at(song, "/attributes/last_scheduled_short_dates"),
        local_match: None,
        link: None,
        suggestions: Vec::new(),
    }
}

fn arrangement_info(a: &Value) -> PcoArrangement {
    let lyrics = str_at(a, "/attributes/lyrics");
    let chart = str_at(a, "/attributes/chord_chart");
    PcoArrangement {
        id: str_at(a, "/id"),
        name: str_at(a, "/attributes/name"),
        sequence: strings_at(a, "/attributes/sequence"),
        length: u64_at(a, "/attributes/length").filter(|n| *n > 0),
        has_lyrics: !lyrics.is_empty() || !chart.is_empty(),
        key: str_at(a, "/attributes/chord_chart_key"),
        bpm: a.pointer("/attributes/bpm").and_then(|v| v.as_f64()).filter(|b| *b > 0.0),
        updated_at: str_at(a, "/attributes/updated_at"),
    }
}

fn to_match(m: (i64, String, &'static str)) -> LocalMatch {
    LocalMatch { song_id: m.0, title: m.1, by: m.2.to_string() }
}

fn attach_local_matches(songs: &mut [PcoSongInfo], db: &Database) {
    let wanted: Vec<(Option<String>, String)> = songs.iter().map(|s| (s.ccli_number.clone(), s.title.clone())).collect();
    for (s, m) in songs.iter_mut().zip(db.songs.find_pco_matches(&wanted)) {
        s.local_match = m.map(to_match);
    }
}

/// Library matches for the song items of a plan (None for other items), one database pass.
fn local_matches_for_items(items: &[&Value], idx: &IncludedIndex, db: &Database) -> Vec<Option<LocalMatch>> {
    let mut wanted = Vec::new();
    let mut slots = Vec::new();
    for it in items {
        if str_at(it, "/attributes/item_type") == "song" {
            let song = idx.one(it, "song");
            let title = song
                .map(|s| str_at(s, "/attributes/title"))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| str_at(it, "/attributes/title"));
            slots.push(Some(wanted.len()));
            wanted.push((song.and_then(|s| s.get("attributes")).and_then(ccli_of), title));
        } else {
            slots.push(None);
        }
    }
    let found = if wanted.is_empty() { Vec::new() } else { db.songs.find_pco_matches(&wanted) };
    slots
        .into_iter()
        .map(|s| s.and_then(|i| found.get(i).cloned().flatten()).map(to_match))
        .collect()
}

/// Planning Center lyrics of an arrangement as OpenLP `search_lyrics`, for comparing with songs.
fn pco_search_lyrics(arr_attrs: Option<&Value>) -> String {
    let text = arrangement_lyrics(arr_attrs);
    if text.trim().is_empty() {
        return String::new();
    }
    openlp_search_lyrics(&parse_pco_lyrics(&text, "").verses)
}

/// What the library knows about these Planning Center songs: the stored link (resolved, so a
/// deleted library song shows as broken) and suggestions. `lyrics[i]` is song i's Planning
/// Center lyrics as `search_lyrics` ("" when not at hand).
fn attach_links_and_suggestions(songs: &mut [&mut PcoSongInfo], lyrics: &[String], db: &Database, links: &PcoLinkStore) {
    let stored: Vec<Option<StoredLink>> = songs.iter().map(|s| links.get(&s.id)).collect();
    let ids: Vec<i64> = stored.iter().flatten().map(|l| l.song_id).collect();
    let briefs = db.songs.song_briefs(&ids);
    let queries: Vec<PcoQuery> = songs
        .iter()
        .zip(lyrics)
        .map(|(s, l)| PcoQuery { title: s.title.clone(), ccli: s.ccli_number.clone(), lyrics: l.clone() })
        .collect();
    let suggestions = db.songs.suggest_pco_links(&queries, 4);
    for ((s, link), sugg) in songs.iter_mut().zip(stored).zip(suggestions) {
        s.link = link.map(|l| link_view(&l, &briefs));
        s.suggestions = sugg;
    }
}

fn link_view(l: &StoredLink, briefs: &HashMap<i64, (String, String)>) -> PcoLinkView {
    match briefs.get(&l.song_id) {
        Some((title, book)) => PcoLinkView { song_id: l.song_id, title: title.clone(), songbook: book.clone(), broken: false },
        None => PcoLinkView { song_id: l.song_id, title: l.song_title.clone(), songbook: String::new(), broken: true },
    }
}

/// Every remembered link, resolved against the library.
pub fn list_links(db: &Database, links: &PcoLinkStore) -> Vec<PcoLinkEntry> {
    let all = links.all();
    let ids: Vec<i64> = all.values().map(|l| l.song_id).collect();
    let briefs = db.songs.song_briefs(&ids);
    all.into_iter()
        .map(|(id, l)| PcoLinkEntry { pco_song_id: id, pco_title: l.pco_title.clone(), link: link_view(&l, &briefs) })
        .collect()
}

/// Link Planning Center songs (id, library song id, Planning Center title) to library songs.
/// Every library song must exist; nothing is saved otherwise.
pub fn link_songs(db: &Database, links: &PcoLinkStore, wanted: &[(String, i64, String)]) -> Result<Vec<PcoLinkView>, String> {
    let ids: Vec<i64> = wanted.iter().map(|w| w.1).collect();
    let briefs = db.songs.song_briefs(&ids);
    if let Some(missing) = wanted.iter().find(|w| !briefs.contains_key(&w.1)) {
        return Err(format!("Song {} is not in the library", missing.1));
    }
    let records: Vec<(String, StoredLink)> = wanted
        .iter()
        .map(|(pco, id, pco_title)| {
            let title = briefs.get(id).map(|b| b.0.clone()).unwrap_or_default();
            (pco.clone(), StoredLink { song_id: *id, pco_title: pco_title.clone(), song_title: title, linked_at: String::new() })
        })
        .collect();
    links.set_many(records.clone()).map_err(|e| e.to_string())?;
    Ok(records.iter().map(|(_, l)| link_view(l, &briefs)).collect())
}

fn plan_item_views(json: &Value, db: &Database, links: &PcoLinkStore) -> Vec<PcoPlanItem> {
    let idx = IncludedIndex::new(json);
    let data: Vec<&Value> = json.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let matches = local_matches_for_items(&data, &idx, db);
    let mut views = plan_item_views_inner(&data, &idx, matches);
    // Links and suggestions, one pass for the whole plan (lyrics from each item's arrangement).
    let lyrics: Vec<String> = data
        .iter()
        .zip(views.iter())
        .filter(|(_, v)| v.song.is_some())
        .map(|(raw, _)| pco_search_lyrics(idx.one(raw, "arrangement").and_then(|a| a.get("attributes"))))
        .collect();
    let mut songs: Vec<&mut PcoSongInfo> = views.iter_mut().filter_map(|v| v.song.as_mut()).collect();
    attach_links_and_suggestions(&mut songs, &lyrics, db, links);
    views
}

fn plan_item_views_inner(data: &[&Value], idx: &IncludedIndex, matches: Vec<Option<LocalMatch>>) -> Vec<PcoPlanItem> {
    data.iter()
        .zip(matches)
        .map(|(it, local)| {
            let item_type = Some(str_at(it, "/attributes/item_type")).filter(|s| !s.is_empty()).unwrap_or_else(|| "item".into());
            let song = idx.one(it, "song").map(|s| {
                let mut info = song_info(s);
                info.local_match = local.clone();
                info
            });
            let arrangement = idx.one(it, "arrangement").map(arrangement_info);
            let notes = idx
                .many(it, "item_notes")
                .into_iter()
                .map(|n| PcoNote {
                    category: str_at(n, "/attributes/category_name"),
                    content: str_at(n, "/attributes/content"),
                })
                .filter(|n| !n.content.is_empty())
                .collect();
            let media_type = idx.many(it, "media").first().map(|m| str_at(m, "/attributes/media_type")).filter(|s| !s.is_empty());
            let mut key_name = str_at(it, "/attributes/key_name");
            if key_name.is_empty() {
                if let Some(k) = idx.one(it, "key") {
                    key_name = str_at(k, "/attributes/name");
                }
            }
            PcoPlanItem {
                id: str_at(it, "/id"),
                item_type,
                title: str_at(it, "/attributes/title"),
                description: str_at(it, "/attributes/description"),
                key_name,
                length: u64_at(it, "/attributes/length").filter(|n| *n > 0),
                service_position: str_at(it, "/attributes/service_position"),
                notes,
                song,
                arrangement,
                custom_sequence: strings_at(it, "/attributes/custom_arrangement_sequence"),
                media_type,
                has_details: !str_at(it, "/attributes/html_details").is_empty(),
            }
        })
        .collect()
}

fn notes_for_item(raw: &Value, idx: &IncludedIndex) -> String {
    let mut parts = Vec::new();
    let mut key_name = str_at(raw, "/attributes/key_name");
    if key_name.is_empty() {
        if let Some(k) = idx.one(raw, "key") {
            key_name = str_at(k, "/attributes/name");
        }
    }
    if !key_name.is_empty() {
        parts.push(format!("Тоналност: {key_name}"));
    }
    if let Some(arr) = idx.one(raw, "arrangement") {
        let name = str_at(arr, "/attributes/name");
        if !name.is_empty() {
            parts.push(format!("Аранжимент: {name}"));
        }
    }
    let description = str_at(raw, "/attributes/description");
    if !description.is_empty() {
        parts.push(description);
    }
    for n in idx.many(raw, "item_notes") {
        let content = str_at(n, "/attributes/content");
        if content.is_empty() {
            continue;
        }
        let cat = str_at(n, "/attributes/category_name");
        parts.push(if cat.is_empty() { content } else { format!("{cat}: {content}") });
    }
    parts.join(" · ")
}

fn text_slide(text: &str, section_type: SectionType) -> Slide {
    Slide {
        id: uuid::Uuid::new_v4().to_string(),
        tag: "1".to_string(),
        openlp_key: None,
        section_type,
        text: text.to_string(),
        raw_text: text.to_string(),
        footer: None,
        verse_ref: None,
        bible_meta: None,
        second_text: None,
        image: None,
    }
}

/// OpenLP's custom-slide import for non-song items: the HTML details as text, else the title.
fn custom_item(title: &str, html_details: &str, notes: String) -> ServiceItem {
    let text = if html_details.trim().is_empty() { title.to_string() } else { html_details_to_text(html_details) };
    let text = if text.trim().is_empty() { title.to_string() } else { text };
    ServiceItem {
        id: uuid::Uuid::new_v4().to_string(),
        kind: ServiceItemKind::Custom,
        title: title.to_string(),
        subtitle: Some("Planning Center".to_string()),
        slides: vec![text_slide(&text, SectionType::Custom)],
        notes,
        theme_name: None,
        source_id: None,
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

/// Lyrics of an arrangement: its plain lyrics, else its chord chart without the chords.
fn arrangement_lyrics(arr_attrs: Option<&Value>) -> String {
    let Some(a) = arr_attrs else { return String::new() };
    let lyrics = a.get("lyrics").and_then(|v| v.as_str()).unwrap_or("").trim();
    if !lyrics.is_empty() {
        return lyrics.to_string();
    }
    let chart = a.get("chord_chart").and_then(|v| v.as_str()).unwrap_or("").trim();
    if chart.is_empty() { String::new() } else { lyrics_from_chord_chart(chart) }
}

/// A Planning Center song as a service item, verses ordered by the arrangement's sequence (or
/// the plan's own `custom_sequence` for this item when there is one).
fn pco_song_item(song_attrs: &Value, arr_attrs: Option<&Value>, custom_sequence: &[String], title_fallback: &str, notes: String) -> ServiceItem {
    let title = Some(str_at(song_attrs, "/title")).filter(|t| !t.is_empty()).unwrap_or_else(|| title_fallback.to_string());
    let author = str_at(song_attrs, "/author");
    let copyright = str_at(song_attrs, "/copyright");
    let ccli = ccli_of(song_attrs);
    let parsed = parse_pco_lyrics(&arrangement_lyrics(arr_attrs), &title);
    let sequence: Vec<String> = if !custom_sequence.is_empty() {
        custom_sequence.to_vec()
    } else {
        arr_attrs.map(|a| strings_at(a, "/sequence")).unwrap_or_default()
    };
    let order = parsed.verse_order(&sequence);

    let mut footer_parts = Vec::new();
    if !author.is_empty() {
        footer_parts.push(author.clone());
    }
    if !copyright.is_empty() {
        footer_parts.push(copyright.clone());
    }
    if let Some(c) = &ccli {
        footer_parts.push(format!("CCLI #{c}"));
    }
    let footer = (!footer_parts.is_empty()).then(|| footer_parts.join(" · "));
    let xml = serialize_openlp_xml(&parsed.verses);
    let mut slides = build_song_slides(0, &xml, &order, footer);
    for s in &mut slides {
        s.id = uuid::Uuid::new_v4().to_string();
    }
    ServiceItem {
        id: uuid::Uuid::new_v4().to_string(),
        kind: ServiceItemKind::Song,
        title,
        subtitle: Some(if author.is_empty() { "Planning Center".to_string() } else { author.clone() }),
        slides,
        notes,
        theme_name: None,
        source_id: None,
        authors: (!author.is_empty()).then_some(author),
        copyright: (!copyright.is_empty()).then_some(copyright),
        ccli_number: ccli,
        media_path: None,
        macro_id: None,
        background_audio: Vec::new(),
        auto_play: Default::default(),
        play: Default::default(),
        web: None,
        own_words: false,
    }
}

/// What OpenLP's `PlanningCenterSongImport.add_song` writes, as an `EditableSong` for
/// `SongStore::save_song`.
fn editable_song_from_pco(song_attrs: &Value, arr_attrs: Option<&Value>) -> EditableSong {
    let title = str_at(song_attrs, "/title");
    let parsed = parse_pco_lyrics(&arrangement_lyrics(arr_attrs), &title);
    let sequence = arr_attrs.map(|a| strings_at(a, "/sequence")).unwrap_or_default();
    let mut authors = split_authors(&str_at(song_attrs, "/author"));
    if authors.is_empty() {
        // OpenLP's clean_song() links songs without authors to "Author Unknown".
        authors.push("Author Unknown".to_string());
    }
    let copyright = str_at(song_attrs, "/copyright");
    EditableSong {
        id: None,
        title: title.clone(),
        alternate_title: None,
        authors,
        verse_order: parsed.verse_order(&sequence),
        copyright: (!copyright.is_empty()).then_some(copyright),
        ccli_number: ccli_of(song_attrs),
        theme_name: None,
        comments: None,
        verses: parsed
            .verses
            .iter()
            .map(|v| EditableVerse { verse_type: v.verse_type.clone(), label: v.label.clone(), raw_text: v.raw_text.clone(), lang: None })
            .collect(),
        arrangements: Vec::new(),
        author_types: Vec::new(),
        songbooks: None,
        topics: None,
    }
}

/// The verse order a Planning Center sequence ("Verse 1", "Chorus", "Verse 2") gives a linked
/// library song, or None to keep the song's own order.
///
/// Only used when it maps cleanly: every section of the sequence that Planning Center has words
/// for must name a library verse of the same tag ("Verse 2" -> v2, "Chorus" -> c1) whose words are
/// the same as Planning Center's for that section. Sections without words (an intro, an
/// instrumental) are left out. Anything else (the library numbers its verses differently, keeps
/// a chorus as v4, or splits a section over two slides) keeps the song's own order, so a wrong
/// guess never reorders a song on the projector.
///
/// The library's intro, ending and "other" sections (a title slide as i1 or o1) that the
/// sequence doesn't name stay where the song's own order (`local_order`, or the verses' order
/// when it is empty) has them: before the first section the sequence names, or after the last.
/// One between named sections has no clear place, so the song's own order is kept.
pub fn order_from_pco_sequence(local: &[EditableVerse], local_order: &str, pco_lyrics: &str, sequence: &[String]) -> Option<String> {
    if sequence.is_empty() || pco_lyrics.trim().is_empty() || local.is_empty() {
        return None;
    }
    let parsed = parse_pco_lyrics(pco_lyrics, "");
    if parsed.verses.is_empty() {
        return None;
    }
    let words = |text: &str| -> Vec<String> {
        openlp_clean_string(&remove_format_tags(&strip_chords(text))).split_whitespace().map(str::to_string).collect()
    };
    let mut keys: Vec<String> = Vec::new();
    for label in sequence {
        let Some(pco_key) = parsed.key_for_sequence_label(label) else {
            // No words for this section in Planning Center (intro, instrumental, a tag).
            continue;
        };
        let pco_text: Vec<String> = parsed.verses.iter().filter(|v| v.key() == pco_key).flat_map(|v| words(&v.raw_text)).collect();
        if pco_text.is_empty() {
            continue;
        }
        let local_text: Vec<String> = local
            .iter()
            .filter(|v| format!("{}{}", v.verse_type.to_lowercase(), v.label.to_lowercase()) == pco_key)
            .flat_map(|v| words(&v.raw_text))
            .collect();
        if local_text.is_empty() || word_dice(&pco_text, &local_text) < 0.6 {
            return None;
        }
        keys.push(pco_key);
    }
    if keys.is_empty() {
        return None;
    }
    // The library's own order, as keys.
    let own: Vec<String> = if local_order.split_whitespace().next().is_some() {
        local_order.split_whitespace().map(str::to_lowercase).collect()
    } else {
        local.iter().map(|v| format!("{}{}", v.verse_type.to_lowercase(), v.label.to_lowercase())).collect()
    };
    let named = |k: &String| keys.contains(k);
    let first = own.iter().position(named);
    let last = own.iter().rposition(named);
    let (mut before, mut after): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for (i, k) in own.iter().enumerate() {
        if named(k) || !matches!(k.chars().next(), Some('i' | 'e' | 'o')) {
            continue;
        }
        let side = match (first, last) {
            (Some(f), _) if i < f => &mut before,
            (_, Some(l)) if i > l => &mut after,
            // Between named sections, or the sequence names nothing the library order shows.
            _ => return None,
        };
        if !side.contains(k) {
            side.push(k.clone());
        }
    }
    Some(before.into_iter().chain(keys).chain(after).collect::<Vec<_>>().join(" "))
}

fn word_dice(a: &[String], b: &[String]) -> f32 {
    let mut bag: HashMap<&str, i32> = HashMap::new();
    for w in b {
        *bag.entry(w.as_str()).or_insert(0) += 1;
    }
    let mut common = 0;
    for w in a {
        if let Some(n) = bag.get_mut(w.as_str()) {
            if *n > 0 {
                *n -= 1;
                common += 1;
            }
        }
    }
    2.0 * common as f32 / (a.len() + b.len()).max(1) as f32
}

/// A linked library song as a service item: exactly what the Songs library adds, except that a
/// Planning Center sequence that maps cleanly onto its verses orders it (for this item only).
fn linked_song_item(db: &Database, song_id: i64, arr_attrs: Option<&Value>, custom_sequence: &[String]) -> Option<ServiceItem> {
    let sequence: Vec<String> = if !custom_sequence.is_empty() {
        custom_sequence.to_vec()
    } else {
        arr_attrs.map(|a| strings_at(a, "/sequence")).unwrap_or_default()
    };
    let lyrics = arrangement_lyrics(arr_attrs);
    let order = if sequence.is_empty() || lyrics.is_empty() {
        None
    } else {
        db.songs
            .get_editable(song_id)
            .ok()
            .flatten()
            .and_then(|ed| order_from_pco_sequence(&ed.verses, &ed.verse_order, &lyrics, &sequence).filter(|o| o.as_str() != ed.verse_order.trim()))
    };
    match order {
        Some(o) => db.songs.get_service_item_with_order(song_id, Some(&o)).ok().flatten(),
        None => db.songs.get_service_item(song_id).ok().flatten(),
    }
}

enum Built {
    LinkedSong,
    LocalSong,
    PcoSong,
    Bible,
    Custom,
}

/// One plan item -> service item (None for headers and untitled items).
fn build_item(
    raw: &Value,
    idx: &IncludedIndex,
    db: &Database,
    links: &PcoLinkStore,
    use_local: bool,
    local: Option<&LocalMatch>,
) -> Option<(ServiceItem, Built)> {
    let item_type = str_at(raw, "/attributes/item_type");
    if item_type == "header" {
        return None;
    }
    let title = str_at(raw, "/attributes/title");
    if title.is_empty() {
        return None;
    }
    let notes = notes_for_item(raw, idx);

    if item_type == "song" {
        let pco_song_id = idx.one(raw, "song").map(|s| str_at(s, "/id")).unwrap_or_default();
        if let Some(l) = (!pco_song_id.is_empty()).then(|| links.get(&pco_song_id)).flatten() {
            let arr_attrs = idx.one(raw, "arrangement").and_then(|a| a.get("attributes"));
            let custom_seq = strings_at(raw, "/attributes/custom_arrangement_sequence");
            if let Some(mut item) = linked_song_item(db, l.song_id, arr_attrs, &custom_seq) {
                item.notes = notes;
                return Some((item, Built::LinkedSong));
            }
            // A broken link (the library song was deleted): as if it weren't linked.
        }
        if use_local {
            if let Some(m) = local {
                if let Ok(Some(mut item)) = db.songs.get_service_item(m.song_id) {
                    item.notes = notes;
                    return Some((item, Built::LocalSong));
                }
            }
        }
        let song_attrs = idx.one(raw, "song").and_then(|s| s.get("attributes")).cloned().unwrap_or(Value::Null);
        let arr_attrs = idx.one(raw, "arrangement").and_then(|a| a.get("attributes"));
        let custom_seq = strings_at(raw, "/attributes/custom_arrangement_sequence");
        return Some((pco_song_item(&song_attrs, arr_attrs, &custom_seq, &title, notes), Built::PcoSong));
    }

    // Like OpenLP: an item without details whose title is a Bible reference becomes that passage.
    let html_details = str_at(raw, "/attributes/html_details");
    if html_details.is_empty() {
        if let Some(bible_id) = db.bibles.default_bible_id() {
            let description = str_at(raw, "/attributes/description");
            for cand in [title.replace('–', "-"), description.replace('–', "-")] {
                if cand.trim().is_empty() {
                    continue;
                }
                if let Ok(Some(mut b)) = db.bibles.lookup_reference(&bible_id, &cand) {
                    b.notes = notes.clone();
                    return Some((b, Built::Bible));
                }
            }
        }
    }
    Some((custom_item(&title, &html_details, notes), Built::Custom))
}

/// Pure mapper from a Planning Center plan's items to OpenWorship `ServiceItem`s (headers are
/// left out). With `use_local`, library songs are used where they match.
pub fn map_pco_items_to_service(json: &Value, db: &Database, links: &PcoLinkStore, plan_title: &str, use_local: bool) -> (Vec<ServiceItem>, SyncReport) {
    let idx = IncludedIndex::new(json);
    let data: Vec<&Value> = json.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let matches = local_matches_for_items(&data, &idx, db);
    let mut out = Vec::new();
    let (mut local, mut bibles, mut from_pco, mut linked) = (0, 0, 0, 0);
    for (raw, m) in data.iter().zip(matches) {
        if let Some((item, how)) = build_item(raw, &idx, db, links, use_local, m.as_ref()) {
            match how {
                Built::LinkedSong => {
                    linked += 1;
                    local += 1;
                }
                Built::LocalSong => local += 1,
                Built::Bible => bibles += 1,
                Built::PcoSong | Built::Custom => from_pco += 1,
            }
            out.push(item);
        }
    }
    let report = SyncReport {
        plan_title: plan_title.to_string(),
        total_items: out.len(),
        matched_local_songs: local,
        matched_bibles: bibles,
        imported_from_pco: from_pco,
        linked_songs: linked,
    };
    (out, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_item_uses_arrangement_sequence_and_footer() {
        let song = json!({"title": "Велик е Бог", "author": "Иван Петров", "copyright": "© 2020", "ccli_number": 1234567});
        let arr = json!({"lyrics": "Куплет 1\nПърви ред\n\nПрипев\nСвят, свят\n\nКуплет 2\nВтори ред", "sequence": ["Verse 1", "Chorus", "Verse 2", "Chorus"]});
        let item = pco_song_item(&song, Some(&arr), &[], "", String::new());
        let tags: Vec<&str> = item.slides.iter().map(|s| s.tag.as_str()).collect();
        assert_eq!(tags, vec!["V1", "C1", "V2", "C1"]);
        assert_eq!(item.ccli_number.as_deref(), Some("1234567"));
        assert_eq!(item.slides[0].footer.as_deref(), Some("Иван Петров · © 2020 · CCLI #1234567"));
        // Slide ids are unique, so two Planning Center songs never share them.
        assert_ne!(item.slides[1].id, item.slides[3].id);
        // The plan's own order wins.
        let custom = vec!["Chorus".to_string(), "Verse 2".to_string()];
        let item = pco_song_item(&song, Some(&arr), &custom, "", String::new());
        let tags: Vec<&str> = item.slides.iter().map(|s| s.tag.as_str()).collect();
        assert_eq!(tags, vec!["C1", "V2"]);
    }

    #[test]
    fn editable_song_for_import() {
        let song = json!({"title": "Song", "author": "", "ccli_number": null});
        let arr = json!({"lyrics": "A\n\nB", "sequence": []});
        let ed = editable_song_from_pco(&song, Some(&arr));
        assert_eq!(ed.authors, vec!["Author Unknown"]);
        assert_eq!(ed.ccli_number, None);
        assert_eq!(ed.verses.len(), 2);
        assert_eq!(ed.verse_order, "");
    }

    const OPENLP_SONGS_SCHEMA: &str = "
        CREATE TABLE authors (id INTEGER NOT NULL, first_name VARCHAR(128), last_name VARCHAR(128), display_name VARCHAR(255) NOT NULL, PRIMARY KEY (id));
        CREATE TABLE song_books (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, publisher VARCHAR(128), PRIMARY KEY (id));
        CREATE TABLE songs (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255), lyrics TEXT NOT NULL,
            verse_order VARCHAR(128), copyright VARCHAR(255), comments TEXT, ccli_number VARCHAR(64), theme_name VARCHAR(128),
            search_title VARCHAR(255) NOT NULL, search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME,
            \"temporary\" BOOLEAN, PRIMARY KEY (id));
        CREATE TABLE topics (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, PRIMARY KEY (id));
        CREATE TABLE media_files (id INTEGER NOT NULL, song_id INTEGER, file_path VARCHAR NOT NULL, type VARCHAR(64) NOT NULL, weight INTEGER, file_hash VARCHAR(128), PRIMARY KEY (id));
        CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, author_type VARCHAR(255) DEFAULT \"\" NOT NULL, PRIMARY KEY (author_id, song_id, author_type));
        CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL, entry VARCHAR(255) NOT NULL, PRIMARY KEY (songbook_id, song_id, entry));
        CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, PRIMARY KEY (song_id, topic_id));
        INSERT INTO authors VALUES (1, '', '', 'Author Unknown');
        INSERT INTO songs (id, title, lyrics, ccli_number, search_title, search_lyrics, \"temporary\")
            VALUES (10, 'БОГ ИЗПРАТИ СВОЯ СИН', '<song/>', '1234567', 'бог изпрати своя син@', '', 0),
                   (11, 'Свят, свят!', '<song/>', NULL, 'свят свят @', '', 0),
                   (12, 'Временна', '<song/>', '999', 'временна@', '', 1);
    ";

    /// The matcher's library index is kept between requests and made again when the library
    /// changes.
    #[test]
    fn suggestions_follow_library_changes() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("songs.sqlite");
        rusqlite::Connection::open(&db_path).unwrap().execute_batch(OPENLP_SONGS_SCHEMA).unwrap();
        let store = crate::db::songs::SongStore::open(&db_path).unwrap();
        let q = |t: &str| crate::db::songs::PcoQuery { title: t.into(), ..Default::default() };
        let top = |t: &str| store.suggest_pco_links(&[q(t)], 4).remove(0).first().map(|c| c.song_id);
        assert_eq!(top("Свят, свят!"), Some(11));
        assert_eq!(top("Велик си Ти"), None);
        rusqlite::Connection::open(&db_path)
            .unwrap()
            .execute_batch("UPDATE songs SET title = 'Велик си Ти', search_title = 'велик си ти@' WHERE id = 11")
            .unwrap();
        // Not yet re-read: still the old title.
        assert_eq!(top("Свят, свят!"), Some(11));
        store.rebuild_index().unwrap();
        assert_eq!(top("Велик си Ти"), Some(11));
        assert_eq!(top("Свят, свят!"), None);
    }

    #[test]
    fn library_matching_and_import_into_openlp_db() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("songs.sqlite");
        rusqlite::Connection::open(&db_path).unwrap().execute_batch(OPENLP_SONGS_SCHEMA).unwrap();
        let store = crate::db::songs::SongStore::open(&db_path).unwrap();
        let m = store.find_pco_matches(&[
            (Some("1234567".into()), "Different title".into()), // CCLI wins
            (None, "Свят свят".into()),                         // title, punctuation ignored like OpenLP
            (Some("999".into()), "Временна".into()),            // temporary songs are not the library
            (Some("5".into()), "Няма такава".into()),
        ]);
        assert_eq!(m[0].as_ref().map(|x| (x.0, x.2)), Some((10, "ccli")));
        assert_eq!(m[1].as_ref().map(|x| (x.0, x.2)), Some((11, "title")));
        assert!(m[2].is_none());
        assert!(m[3].is_none());

        // Importing writes an ordinary OpenLP song row.
        let song = json!({"title": "Велик е нашият Бог", "author": "Иван Петров & Мария Иванова", "copyright": "© 2024", "ccli_number": 7777});
        let arr = json!({"lyrics": "Куплет 1\nВелик\n\nПрипев\nСвят\n\nКуплет 2\nЦар", "sequence": ["Verse 1", "Chorus", "Verse 2", "Chorus"]});
        let id = store.save_song(&editable_song_from_pco(&song, Some(&arr))).unwrap();
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let (verse_order, ccli, search_title, temporary, lyrics): (String, String, String, i64, String) = conn
            .query_row(
                "SELECT verse_order, ccli_number, search_title, \"temporary\", lyrics FROM songs WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(verse_order, "v1 c1 v2 c1");
        assert_eq!(ccli, "7777");
        assert_eq!(search_title, "велик е нашият бог@");
        assert_eq!(temporary, 0);
        assert!(lyrics.starts_with("<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\">"));
        let authors: Vec<String> = conn
            .prepare("SELECT a.display_name FROM authors_songs s JOIN authors a ON a.id = s.author_id WHERE s.song_id = ?1 ORDER BY a.id")
            .unwrap()
            .query_map([id], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(authors, vec!["Иван Петров", "Мария Иванова"]);
        // And it is found by CCLI number afterwards.
        let again = store.find_pco_matches(&[(Some("7777".into()), String::new())]);
        assert_eq!(again[0].as_ref().map(|x| x.0), Some(id));
    }

    fn verse(t: &str, l: &str, text: &str) -> EditableVerse {
        EditableVerse { verse_type: t.into(), label: l.into(), raw_text: text.into(), lang: None }
    }

    #[test]
    fn pco_sequence_orders_a_linked_song_only_when_it_maps_cleanly() {
        let pco = "VERSE 1\nИЗГРЯВА ЗОРАТА И ПЕЕ ЗЕМЯТА ХВАЛА\nСЪЗДАТЕЛ НА ВСИЧКО\n\nCHORUS\nНА ВЕЧНИЯ ЦАР ДА БЪДЕ СЛАВА\nНА БОЖИЯ СИН\n\nVERSE 2\nТИ СИ ЦАР НА ЦАРЕТЕ";
        let seq: Vec<String> = ["Intro", "Verse 1", "Chorus", "Verse 2", "Chorus"].iter().map(|s| s.to_string()).collect();
        // Same tags and the same words (chords, case and punctuation don't matter): used.
        let local = vec![
            verse("v", "1", "[C]Изгрява зората и [F]пее земята хвала,\nСъздател на всичко"),
            verse("c", "1", "На вечния Цар да бъде слава, на Божия Син"),
            verse("v", "2", "Ти си Цар на царете"),
        ];
        assert_eq!(order_from_pco_sequence(&local, "", pco, &seq).as_deref(), Some("v1 c1 v2 c1"));
        // The library keeps the chorus as v4 (and a title slide as v1): its own order stays.
        let local = vec![
            verse("v", "1", "ИЗГРЯВА ЗОРАТА"),
            verse("v", "2", "ИЗГРЯВА ЗОРАТА И ПЕЕ ЗЕМЯТА ХВАЛА\nСЪЗДАТЕЛ НА ВСИЧКО"),
            verse("v", "3", "НА ВЕЧНИЯ ЦАР ДА БЪДЕ СЛАВА\nНА БОЖИЯ СИН"),
        ];
        assert_eq!(order_from_pco_sequence(&local, "", pco, &seq), None);
        // Planning Center's "Verse" is the library's two slides v2+v3, v1 only the title: kept.
        let pco = "VERSE 1\nАЗ СЪМ СЪЗДАДЕН ЗА ДА СЕ ПОКЛАНЯМ\nПРЕД ТВОЯТА ЦАРСТВЕНОСТ\nДА ИЗЯВЯ ДЕЛАТА ТИ";
        let local = vec![
            verse("v", "1", "АЗ СЪМ СЪЗДАДЕН"),
            verse("v", "2", "АЗ СЪМ СЪЗДАДЕН, ЗА ДА СЕ ПОКЛАНЯМ"),
            verse("v", "3", "ПРЕД ТВОЯТА ЦАРСТВЕНОСТ – ДА ИЗЯВЯ ДЕЛАТА ТИ"),
        ];
        assert_eq!(order_from_pco_sequence(&local, "", pco, &["Verse".to_string()]), None);
        // No words from Planning Center: nothing to confirm with.
        assert_eq!(order_from_pco_sequence(&local, "", "", &seq), None);
    }

    #[test]
    fn pco_sequence_keeps_the_library_title_and_ending_slides() {
        // Planning Center's "Intro" has no words; the library has a title slide i1 (or o1).
        let pco = "VERSE 1\nИЗГРЯВА ЗОРАТА И ПЕЕ ЗЕМЯТА ХВАЛА\n\nCHORUS\nНА ВЕЧНИЯ ЦАР ДА БЪДЕ СЛАВА\n\nVERSE 2\nТИ СИ ЦАР НА ЦАРЕТЕ";
        let seq: Vec<String> = ["Intro", "Verse 1", "Chorus", "Verse 2", "Chorus", "Ending"].iter().map(|s| s.to_string()).collect();
        let body = |first: (&str, &str)| {
            vec![
                verse(first.0, first.1, "ИЗГРЯВА ЗОРАТА"),
                verse("v", "1", "Изгрява зората и пее земята хвала"),
                verse("c", "1", "На вечния Цар да бъде слава"),
                verse("v", "2", "Ти си Цар на царете"),
            ]
        };
        assert_eq!(order_from_pco_sequence(&body(("i", "1")), "", pco, &seq).as_deref(), Some("i1 v1 c1 v2 c1"));
        assert_eq!(order_from_pco_sequence(&body(("o", "1")), "", pco, &seq).as_deref(), Some("o1 v1 c1 v2 c1"));
        // The song's own order decides where they go, and leaves out what it leaves out.
        let mut local = body(("i", "1"));
        local.push(verse("e", "1", "АМИН"));
        assert_eq!(order_from_pco_sequence(&local, "i1 v1 c1 v2 c1 e1", pco, &seq).as_deref(), Some("i1 v1 c1 v2 c1 e1"));
        assert_eq!(order_from_pco_sequence(&local, "v1 c1 v2 c1", pco, &seq).as_deref(), Some("v1 c1 v2 c1"));
        // Leading verses the sequence skips are the leader's choice: still left out.
        let mut local = body(("i", "1"));
        local.insert(1, verse("v", "3", "Друг куплет"));
        assert_eq!(order_from_pco_sequence(&local, "i1 v3 v1 c1 v2", pco, &seq).as_deref(), Some("i1 v1 c1 v2 c1"));
        // An "other" section between named ones has no clear place: the song's own order stays.
        assert_eq!(order_from_pco_sequence(&body(("o", "1")), "v1 o1 c1 v2", pco, &seq), None);
    }

    /// An OpenLP Data folder with two Песни songs, one of them with linked audio.
    fn linked_env() -> (tempfile::TempDir, Database, crate::pco_links::PcoLinkStore) {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        let audio = data.join("songs").join("audio").join("484");
        std::fs::create_dir_all(&audio).unwrap();
        std::fs::write(audio.join("izgryava.mp3"), b"ID3").unwrap();
        let conn = rusqlite::Connection::open(data.join("songs").join("songs.sqlite")).unwrap();
        conn.execute_batch(OPENLP_SONGS_SCHEMA).unwrap();
        let xml = |verses: &[(&str, &str, &str)]| {
            let mut x = String::from("<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics>");
            for (t, l, text) in verses {
                x.push_str(&format!("<verse type=\"{t}\" label=\"{l}\"><![CDATA[{text}]]></verse>"));
            }
            x + "</lyrics></song>"
        };
        conn.execute(
            "INSERT INTO songs (id, title, lyrics, verse_order, theme_name, search_title, search_lyrics, \"temporary\") VALUES (336, '79-mrazen-i-syden', ?1, '', 'Песни', '79 mrazen i syden@', '', 0)",
            [xml(&[("v", "1", "МРАЗЕН И СЪДЕН"), ("v", "2", "[C]МРАЗЕН И СЪДЕН /2\nНЕСПРАВЕДЛИВО"), ("v", "3", "БОГ Е С НАС,\nБЛИЗО ДО НАС.")])],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (id, title, lyrics, verse_order, theme_name, search_title, search_lyrics, \"temporary\") VALUES (484, 'ИЗГРЯВА ЗОРАТА', ?1, '', 'Песни', 'изгрява зората@', '', 0)",
            [xml(&[("v", "1", "[C]ИЗГРЯВА ЗОРАТА И ПЕЕ ЗЕМЯТА ХВАЛА"), ("c", "1", "НА ВЕЧНИЯ ЦАР ДА БЪДЕ СЛАВА"), ("v", "2", "ТИ СИ ЦАР НА ЦАРЕТЕ")])],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO song_books VALUES (1, 'Песни', ''); INSERT INTO songs_songbooks VALUES (1, 336, '79'), (1, 484, '248');
             INSERT INTO authors_songs VALUES (1, 336, ''), (1, 484, '');",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO media_files (id, song_id, file_path, type, weight) VALUES (1, 484, ?1, 'audio', 0)",
            [audio.join("izgryava.mp3").to_string_lossy().into_owned()],
        )
        .unwrap();
        drop(conn);
        let db = Database::open(data.clone()).unwrap();
        let links = crate::pco_links::PcoLinkStore::open(&data);
        (dir, db, links)
    }

    /// The Dec 20 plan's first two songs as Planning Center sends them.
    fn real_plan_json() -> Value {
        json!({
            "data": [
                {"type": "Item", "id": "i1", "attributes": {"item_type": "song", "title": "248. ИЗГРЯВА ЗОРАТА"},
                 "relationships": {"song": {"data": {"type": "Song", "id": "30499906"}}, "arrangement": {"data": {"type": "Arrangement", "id": "a1"}}}},
                {"type": "Item", "id": "i2", "attributes": {"item_type": "song", "title": "79.MРАЗЕН И СЪДЕН"},
                 "relationships": {"song": {"data": {"type": "Song", "id": "7118074"}}, "arrangement": {"data": {"type": "Arrangement", "id": "a2"}}}}
            ],
            "included": [
                {"type": "Song", "id": "30499906", "attributes": {"title": "248. ИЗГРЯВА ЗОРАТА"}},
                {"type": "Song", "id": "7118074", "attributes": {"title": "79.MРАЗЕН И СЪДЕН"}},
                {"type": "Arrangement", "id": "a1", "attributes": {"name": "Default Arrangement", "sequence": ["Intro", "Verse 1", "Chorus", "Verse 2", "Chorus"],
                    "lyrics": "INTRO\n\nVERSE 1\nИЗГРЯВА ЗОРАТА И ПЕЕ ЗЕМЯТА ХВАЛА\n\nCHORUS\nНА ВЕЧНИЯ ЦАР ДА БЪДЕ СЛАВА\n\nVERSE 2\nТИ СИ ЦАР НА ЦАРЕТЕ"}},
                {"type": "Arrangement", "id": "a2", "attributes": {"name": "Default Arrangement", "sequence": ["Verse", "Chorus"],
                    "lyrics": "VERSE 1\nМРАЗЕН И СЪДЕН 2\nНЕСПРАВЕДЛИВО 2\n\nCHORUS\nБОГ Е СЪС НАС,\nБЛИЗО ДО НАС."}}
            ]
        })
    }

    #[test]
    fn linked_songs_come_from_the_library() {
        let (_dir, db, links) = linked_env();
        let plan = real_plan_json();

        // Not linked (and no automatic match): Planning Center's text, but suggestions are offered.
        let (items, report) = map_pco_items_to_service(&plan, &db, &links, "Plan", true);
        assert!(items.iter().all(|i| i.source_id.is_none()));
        assert_eq!((report.linked_songs, report.matched_local_songs), (0, 0));
        let views = plan_item_views(&plan, &db, &links);
        let s = views[1].song.as_ref().unwrap();
        assert!(s.link.is_none());
        assert_eq!(s.suggestions.first().map(|c| (c.song_id, c.strong, c.songbook.as_str())), Some((336, true, "Песни 79")));

        // Linked: the library songs, exactly as the Songs library builds them.
        link_songs(&db, &links, &[("30499906".into(), 484, "248. ИЗГРЯВА ЗОРАТА".into()), ("7118074".into(), 336, "79.MРАЗЕН И СЪДЕН".into())]).unwrap();
        let (items, report) = map_pco_items_to_service(&plan, &db, &links, "Plan", false);
        assert_eq!((report.linked_songs, report.matched_local_songs, report.imported_from_pco), (2, 2, 0));
        let library = db.songs.get_service_item(336).unwrap().unwrap();
        let mrazen = &items[1];
        assert_eq!(mrazen.source_id, Some(336));
        assert_eq!(mrazen.theme_name.as_deref(), Some("Песни"));
        assert_eq!(mrazen.slides.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), library.slides.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(),
            "Planning Center's Verse/Chorus don't map onto v1 v2 v3: the song's own order");
        assert_eq!(mrazen.authors.as_deref(), Some("Author Unknown"));
        // 484's tags and words agree with the arrangement: its sequence orders this item.
        let zora = &items[0];
        assert_eq!(zora.source_id, Some(484));
        assert_eq!(zora.slides.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), vec!["V1", "C1", "V2", "C1"]);
        assert_eq!(zora.background_audio.len(), 1, "linked audio comes along");
        // …without touching the song itself.
        assert_eq!(db.songs.get_editable(484).unwrap().unwrap().verse_order, "");

        // The plan view shows the links.
        let views = plan_item_views(&plan, &db, &links);
        let l = views[1].song.as_ref().unwrap().link.clone().unwrap();
        assert_eq!((l.song_id, l.title.as_str(), l.songbook.as_str(), l.broken), (336, "79-mrazen-i-syden", "Песни 79", false));

        // The library song is deleted: the link is shown as broken and Planning Center's text is used.
        db.songs.delete_song(336).unwrap();
        let views = plan_item_views(&plan, &db, &links);
        let l = views[1].song.as_ref().unwrap().link.clone().unwrap();
        assert!(l.broken);
        assert_eq!(l.title, "79-mrazen-i-syden");
        let (items, report) = map_pco_items_to_service(&plan, &db, &links, "Plan", true);
        assert_eq!(report.linked_songs, 1);
        assert_eq!(items[1].source_id, None);
        assert_eq!(items[1].title, "79.MРАЗЕН И СЪДЕН");
        // Linking to a song that isn't there is refused.
        assert!(link_songs(&db, &links, &[("7118074".into(), 336, String::new())]).is_err());
        assert_eq!(list_links(&db, &links).len(), 2);
    }

    #[test]
    fn plan_query_urls() {
        let d = |s: &str| parse_plan_date(s).unwrap();
        assert_eq!(
            plan_query_path("134602", &PlanQuery::Past { offset: 0, limit: 15 }),
            "/service_types/134602/plans?filter=past&per_page=15&order=-sort_date"
        );
        assert_eq!(
            plan_query_path("134602", &PlanQuery::Past { offset: 25, limit: 5 }),
            "/service_types/134602/plans?filter=past&per_page=5&offset=25&order=-sort_date"
        );
        assert_eq!(
            plan_query_path("134602", &PlanQuery::Upcoming { offset: 0, limit: 500 }),
            "/service_types/134602/plans?filter=future&per_page=100&order=sort_date"
        );
        let (first, next) = parse_plan_month("2025-12").unwrap();
        assert_eq!(
            plan_query_path("134602", &PlanQuery::Range { after: Some(first), before: Some(next), offset: 0, limit: 100 }),
            "/service_types/134602/plans?filter=after,before&after=2025-12-01&before=2026-01-01&per_page=100&order=sort_date"
        );
        assert_eq!(
            plan_query_path("134602", &PlanQuery::Range { after: None, before: Some(d("2025-12-26")), offset: 0, limit: 5 }),
            "/service_types/134602/plans?filter=before&before=2025-12-26&per_page=5&order=-sort_date"
        );
        assert_eq!(
            plan_query_path("134602", &PlanQuery::Range { after: Some(d("2025-12-26")), before: None, offset: 10, limit: 0 }),
            "/service_types/134602/plans?filter=after&after=2025-12-26&per_page=1&offset=10&order=sort_date"
        );
    }

    #[test]
    fn plan_dates_are_strict() {
        assert_eq!(parse_plan_date("2025-12-24"), NaiveDate::from_ymd_opt(2025, 12, 24));
        assert_eq!(parse_plan_date("2024-02-29"), NaiveDate::from_ymd_opt(2024, 2, 29));
        for bad in ["2025-02-29", "2025-12-32", "2025-12-1", "2025-12-01 ", "2025-12-٠١", "2025-12-0a", "-2025-12-1", ""] {
            assert_eq!(parse_plan_date(bad), None, "{bad}");
        }
        assert_eq!(parse_plan_month("2026-01").map(|(a, b)| (a.to_string(), b.to_string())), Some(("2026-01-01".into(), "2026-02-01".into())));
        assert_eq!(parse_plan_month("2026-1"), None);
        assert_eq!(parse_plan_month("2026-12-"), None);
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-21T12:00:00Z").unwrap().with_timezone(&chrono::Utc);
        assert!(sort_date_is_past("2025-12-21T10:00:00Z", now));
        assert!(!sort_date_is_past("2026-12-27T10:00:00Z", now));
        assert!(!sort_date_is_past("", now));
    }

    #[test]
    fn api_error_details() {
        assert_eq!(
            api_error_detail(r#"{"errors":[{"status":"401","title":"Unauthorized","detail":"bad"}]}"#),
            "Unauthorized: bad"
        );
        assert_eq!(api_error_detail("plain"), "plain");
    }

    #[test]
    fn included_index_follows_relationships() {
        let doc = json!({
            "data": [{"type": "Item", "id": "1", "attributes": {"item_type": "song", "title": "X"},
                      "relationships": {"song": {"data": {"type": "Song", "id": "9"}},
                                        "item_notes": {"data": [{"type": "ItemNote", "id": "n1"}]}}}],
            "included": [{"type": "Song", "id": "9", "attributes": {"title": "Song 9"}},
                         {"type": "ItemNote", "id": "n1", "attributes": {"category_name": "Vocals", "content": "Всички"}}]
        });
        let idx = IncludedIndex::new(&doc);
        let item = &doc["data"][0];
        assert_eq!(str_at(idx.one(item, "song").unwrap(), "/attributes/title"), "Song 9");
        assert_eq!(notes_for_item(item, &idx), "Vocals: Всички");
    }

    // Credentials shared with OpenLP's settings (fake values; temp files only).
    const OPENLP_INI: &str = "[General]\r\nlanguage=bg\r\n\r\n[planningcenter]\r\napplication_id=fake-openlp-id\r\nsecret=fake-openlp-secret\r\nstatus=@Variant(\\0\\0\\0\\x2)\r\n\r\n[songs]\r\nx=1\r\n";

    fn openlp_env(ini: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("OpenLP.ini");
        if let Some(text) = ini {
            std::fs::write(&p, text).unwrap();
        }
        (dir, p)
    }

    fn sidecar(dir: &Path) -> Option<PcoConfig> {
        serde_json::from_str(&std::fs::read_to_string(dir.join("openworship_pco.json")).ok()?).ok()
    }

    #[test]
    fn credentials_come_from_openlp_first() {
        let (dir, ini) = openlp_env(Some(OPENLP_INI));
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(ini.clone())));
        let st = c.status();
        assert!(st.configured && st.shared_with_openlp && st.openlp_error.is_none());
        assert_eq!(c.get_creds().unwrap().app_id, "fake-openlp-id");

        // OpenLP's copy wins over OpenWorship's own; the API address stays from the sidecar.
        let side = PcoConfig { app_id: "fake-own-id".into(), secret: "fake-own-secret".into(), base_url: Some("http://127.0.0.1:9".into()) };
        std::fs::write(dir.path().join("openworship_pco.json"), serde_json::to_string(&side).unwrap()).unwrap();
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(ini.clone())));
        let cfg = c.get_creds().unwrap();
        assert_eq!((cfg.app_id.as_str(), cfg.secret.as_str()), ("fake-openlp-id", "fake-openlp-secret"));
        assert_eq!(cfg.base_url.as_deref(), Some("http://127.0.0.1:9"));

        // Empty in OpenLP: OpenWorship's own copy is used.
        std::fs::write(&ini, OPENLP_INI.replace("fake-openlp-id", "")).unwrap();
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(ini.clone())));
        assert_eq!(c.get_creds().unwrap().app_id, "fake-own-id");

        // Changed in OpenLP while running: the next status picks it up.
        std::fs::write(&ini, OPENLP_INI.replace("fake-openlp-id", "fake-changed-id")).unwrap();
        assert!(c.status().configured);
        assert_eq!(c.get_creds().unwrap().app_id, "fake-changed-id");
    }

    #[test]
    fn connecting_and_disconnecting_change_openlp_too() {
        let (dir, ini) = openlp_env(Some("[General]\r\nlanguage=bg\r\n\r\n[songs]\r\nx=1\r\n"));
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(ini.clone())));
        assert!(!c.status().configured);
        c.save_config(" fake-new-id ".into(), "fake-new-secret".into(), None).unwrap();
        let text = std::fs::read_to_string(&ini).unwrap();
        assert_eq!(text, "[General]\r\nlanguage=bg\r\n\r\n[songs]\r\nx=1\r\n\r\n[planningcenter]\r\napplication_id=fake-new-id\r\nsecret=fake-new-secret\r\n");
        assert_eq!(sidecar(dir.path()).unwrap().app_id, "fake-new-id");
        assert!(c.status().openlp_error.is_none());

        // A fresh start reads them back from OpenLP.
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(ini.clone())));
        assert_eq!(c.get_creds().unwrap().secret, "fake-new-secret");

        c.clear_config();
        let st = c.status();
        assert!(!st.configured && st.openlp_error.is_none());
        assert!(sidecar(dir.path()).is_none());
        let text = std::fs::read_to_string(&ini).unwrap();
        assert_eq!(text, "[General]\r\nlanguage=bg\r\n\r\n[songs]\r\nx=1\r\n\r\n[planningcenter]\r\napplication_id=\r\nsecret=\r\n");
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(ini)));
        assert!(!c.status().configured);
    }

    #[test]
    fn openlp_settings_that_cannot_be_written_still_save_our_copy() {
        let (dir, _) = openlp_env(None);
        // A folder where the INI file should be: reading and writing it fail.
        let blocked = dir.path().join("blocked.ini");
        std::fs::create_dir_all(&blocked).unwrap();
        let c = PcoClient::with_openlp(dir.path(), Some(OpenLpSettings::Ini(blocked)));
        c.save_config("fake-id".into(), "fake-secret".into(), None).unwrap();
        let st = c.status();
        assert!(st.configured && st.shared_with_openlp);
        assert!(st.openlp_error.is_some());
        assert_eq!(sidecar(dir.path()).unwrap().app_id, "fake-id");

        // Without OpenLP's settings: only our own copy, nothing reported.
        let (dir, _) = openlp_env(None);
        let c = PcoClient::with_openlp(dir.path(), None);
        c.save_config("fake-id".into(), "fake-secret".into(), None).unwrap();
        let st = c.status();
        assert!(st.configured && !st.shared_with_openlp && st.openlp_error.is_none());
        let names: Vec<String> = std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["openworship_pco.json"]);
    }
}
