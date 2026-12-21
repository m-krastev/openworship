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
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::db::Database;
use crate::model::{EditableSong, EditableVerse, SectionType, ServiceItem, ServiceItemKind, Slide};
use crate::pco_lyrics::{html_details_to_text, lyrics_from_chord_chart, parse_pco_lyrics, split_authors};
use crate::xml::{build_song_slides, serialize_openlp_xml};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub plan_title: String,
    pub total_items: usize,
    pub matched_local_songs: usize,
    pub matched_bibles: usize,
    pub imported_from_pco: usize,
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
    http: Client,
    config: Mutex<Option<PcoConfig>>,
    linked: Mutex<Option<LinkedPlan>>,
    cache: Mutex<HashMap<String, CacheEntry>>,
    /// Set by a 429: no requests go out before this moment.
    blocked_until: Mutex<Option<Instant>>,
}

impl PcoClient {
    pub fn new(data_dir: &Path) -> Self {
        let config_path = data_dir.join("openworship_pco.json");

        let from_file: Option<PcoConfig> = std::fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());

        let config = from_file.or_else(|| {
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
            http,
            config: Mutex::new(config),
            linked: Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            blocked_until: Mutex::new(None),
        }
    }

    pub fn status(&self) -> PcoStatus {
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
        }
    }

    pub fn save_config(&self, app_id: String, secret: String, base_url: Option<String>) -> Result<()> {
        let cfg = PcoConfig {
            app_id: app_id.trim().to_string(),
            secret: secret.trim().to_string(),
            base_url: base_url.filter(|u| !u.trim().is_empty()),
        };
        if let Some(parent) = self.config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&cfg)?;
        std::fs::write(&self.config_path, json)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.config_path, std::fs::Permissions::from_mode(0o600));
        }
        *self.config.lock().unwrap() = Some(cfg);
        self.clear_cache();
        Ok(())
    }

    pub fn clear_config(&self) {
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
        db: &Database,
        service_type_id: &str,
        plan_id: &str,
        fresh: bool,
    ) -> Result<Vec<PcoPlanItem>, PcoError> {
        let json = self.plan_items_json(service_type_id, plan_id, fresh).await?;
        Ok(plan_item_views(&json, db))
    }

    /// One plan item as a service item, ready for Preview/Live/Service.
    pub async fn plan_item_service_item(
        &self,
        db: &Database,
        service_type_id: &str,
        plan_id: &str,
        item_id: &str,
        use_local: bool,
    ) -> Result<ServiceItem, PcoError> {
        let json = self.plan_items_json(service_type_id, plan_id, false).await?;
        let idx = IncludedIndex::new(&json);
        let raw = json
            .get("data")
            .and_then(|d| d.as_array())
            .and_then(|arr| arr.iter().find(|it| str_at(it, "/id") == item_id))
            .ok_or_else(|| PcoError::new(PcoErrorKind::NotFound, "Елементът вече не е в плана."))?;
        let matches = local_matches_for_items(&[raw], &idx, db);
        let built = build_item(raw, &idx, db, use_local, matches.into_iter().next().flatten().as_ref());
        Ok(built.map(|(item, _)| item).unwrap_or_else(|| custom_item(&str_at(raw, "/attributes/title"), "", String::new())))
    }

    /// Fetch a Planning Center plan and convert every item into OpenWorship `ServiceItem`s,
    /// matching local `songs.sqlite` (CCLI number, then title) and local Bibles.
    pub async fn fetch_plan_items(
        &self,
        db: &Database,
        service_type_id: &str,
        plan_id: &str,
        plan_title: &str,
        plan_dates: &str,
        use_local: bool,
    ) -> Result<(Vec<ServiceItem>, SyncReport)> {
        // An explicit import/resync always asks Planning Center again.
        let json = self.plan_items_json(service_type_id, plan_id, true).await?;
        let (items, report) = map_pco_items_to_service(&json, db, plan_title, use_local);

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
        db: &Database,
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
        let mut songs: Vec<PcoSongInfo> = raws.iter().map(|s| song_info(s)).collect();
        attach_local_matches(&mut songs, db);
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
        db: &Database,
        song_id: &str,
        arrangement_id: Option<&str>,
        use_local: bool,
    ) -> Result<ServiceItem, PcoError> {
        let (song, arr) = self.song_and_arrangement(song_id, arrangement_id).await?;
        if use_local {
            let info = song_info(&song);
            if let Some(m) = db.songs.find_pco_matches(&[(info.ccli_number.clone(), info.title.clone())]).into_iter().next().flatten() {
                if let Ok(Some(item)) = db.songs.get_service_item(m.0) {
                    return Ok(item);
                }
            }
        }
        let attrs = song.get("attributes").cloned().unwrap_or(Value::Null);
        let arr_attrs = arr.as_ref().and_then(|a| a.get("attributes"));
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

    /// Import a Planning Center song into the local library (`songs.sqlite`), the way OpenLP's
    /// Planning Center import builds it, but as a normal (not temporary) song. Returns its id.
    pub async fn import_song(&self, db: &Database, song_id: &str, arrangement_id: Option<&str>) -> Result<(i64, String), PcoError> {
        let (song, arr) = self.song_and_arrangement(song_id, arrangement_id).await?;
        let attrs = song.get("attributes").cloned().unwrap_or(Value::Null);
        let editable = editable_song_from_pco(&attrs, arr.as_ref().and_then(|a| a.get("attributes")));
        let title = editable.title.clone();
        let id = db
            .songs
            .save_song(&editable)
            .map_err(|e| PcoError::new(PcoErrorKind::Http, format!("Песента не можа да се запише: {e}")))?;
        Ok((id, title))
    }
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

fn plan_item_views(json: &Value, db: &Database) -> Vec<PcoPlanItem> {
    let idx = IncludedIndex::new(json);
    let data: Vec<&Value> = json.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let matches = local_matches_for_items(&data, &idx, db);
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

enum Built {
    LocalSong,
    PcoSong,
    Bible,
    Custom,
}

/// One plan item -> service item (None for headers and untitled items).
fn build_item(raw: &Value, idx: &IncludedIndex, db: &Database, use_local: bool, local: Option<&LocalMatch>) -> Option<(ServiceItem, Built)> {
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
pub fn map_pco_items_to_service(json: &Value, db: &Database, plan_title: &str, use_local: bool) -> (Vec<ServiceItem>, SyncReport) {
    let idx = IncludedIndex::new(json);
    let data: Vec<&Value> = json.get("data").and_then(|d| d.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let matches = local_matches_for_items(&data, &idx, db);
    let mut out = Vec::new();
    let (mut local, mut bibles, mut from_pco) = (0, 0, 0);
    for (raw, m) in data.iter().zip(matches) {
        if let Some((item, how)) = build_item(raw, &idx, db, use_local, m.as_ref()) {
            match how {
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
}
