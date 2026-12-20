use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::db::Database;
use crate::model::{SectionType, ServiceItem, ServiceItemKind, Slide};
use crate::xml::strip_chords;

const PCO_BASE: &str = "https://api.planningcenteronline.com/services/v2";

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub plan_title: String,
    pub total_items: usize,
    pub matched_local_songs: usize,
    pub matched_bibles: usize,
    pub imported_from_pco: usize,
}

pub struct PcoClient {
    config_path: PathBuf,
    http: Client,
    config: Mutex<Option<PcoConfig>>,
    linked: Mutex<Option<LinkedPlan>>,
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
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            config_path,
            http,
            config: Mutex::new(config),
            linked: Mutex::new(None),
        }
    }

    pub fn status(&self) -> PcoStatus {
        let cfg = self.config.lock().unwrap();
        let linked = self.linked.lock().unwrap().clone();
        PcoStatus {
            configured: cfg.is_some(),
            app_id_hint: cfg.as_ref().map(|c| {
                let s = c.app_id.trim();
                if s.len() > 8 {
                    format!("{}…{}", &s[..4], &s[s.len() - 4..])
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
        Ok(())
    }

    pub fn clear_config(&self) {
        let _ = std::fs::remove_file(&self.config_path);
        *self.config.lock().unwrap() = None;
        *self.linked.lock().unwrap() = None;
    }

    pub fn set_linked_plan(&self, plan: LinkedPlan) {
        *self.linked.lock().unwrap() = Some(plan);
    }

    pub fn linked_plan(&self) -> Option<LinkedPlan> {
        self.linked.lock().unwrap().clone()
    }

    fn get_creds(&self) -> Result<PcoConfig> {
        self.config
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| anyhow::anyhow!("Planning Center не е конфигуриран (въведи App ID и Secret)."))
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let cfg = self.get_creds()?;
        let base = cfg.base_url.as_deref().unwrap_or(PCO_BASE).trim_end_matches('/');
        let url = format!("{}{}", base, path);
        let resp = self
            .http
            .get(&url)
            .basic_auth(&cfg.app_id, Some(&cfg.secret))
            .send()
            .await
            .with_context(|| format!("Грешка при връзка с Planning Center ({})", url))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Planning Center HTTP {}: {}", status.as_u16(), body.chars().take(200).collect::<String>());
        }
        Ok(resp.json().await?)
    }

    pub async fn list_service_types(&self) -> Result<Vec<PcoServiceType>> {
        let json = self.get_json("/service_types?per_page=50").await?;
        let data = json.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for item in data {
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let name = item
                .pointer("/attributes/name")
                .and_then(|v| v.as_str())
                .unwrap_or("Service")
                .to_string();
            if !id.is_empty() {
                out.push(PcoServiceType { id, name });
            }
        }
        Ok(out)
    }

    pub async fn list_plans(&self, service_type_id: &str) -> Result<Vec<PcoPlan>> {
        // Fetch upcoming plans first; fall back to recent plans if none scheduled in the future
        let path = format!(
            "/service_types/{}/plans?filter=future&order=sort_date&per_page=20",
            service_type_id
        );
        let mut json = self.get_json(&path).await?;
        let mut data = json.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        if data.is_empty() {
            let fallback = format!(
                "/service_types/{}/plans?order=-sort_date&per_page=15",
                service_type_id
            );
            json = self.get_json(&fallback).await?;
            data = json.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        }

        let mut plans = Vec::new();
        for item in data {
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let title = item
                .pointer("/attributes/title")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Служба")
                .to_string();
            let dates = item
                .pointer("/attributes/dates")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sort_date = item
                .pointer("/attributes/sort_date")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let items_count = item
                .pointer("/attributes/items_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            if !id.is_empty() {
                plans.push(PcoPlan {
                    id,
                    title,
                    dates,
                    sort_date,
                    items_count,
                });
            }
        }
        Ok(plans)
    }

    /// Fetch a Planning Center plan and convert every item into OpenWorship `ServiceItem`s,
    /// matching local `songs.sqlite` and local Bibles (`РИ ББД`) automatically.
    pub async fn fetch_plan_items(
        &self,
        db: &Database,
        service_type_id: &str,
        plan_id: &str,
        plan_title: &str,
        plan_dates: &str,
    ) -> Result<(Vec<ServiceItem>, SyncReport)> {
        let path = format!(
            "/service_types/{}/plans/{}/items?include=song,arrangement&per_page=100",
            service_type_id, plan_id
        );
        let json = self.get_json(&path).await?;
        let (items, report) = map_pco_items_to_service(&json, db, plan_title);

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
}

/// Pure mapper from Planning Center JSON:API response to OpenWorship `ServiceItem`s.
pub fn map_pco_items_to_service(
    json: &Value,
    db: &Database,
    plan_title: &str,
) -> (Vec<ServiceItem>, SyncReport) {
    // Index `included` resources by (type, id)
    let mut included: HashMap<(String, String), &Value> = HashMap::new();
    if let Some(arr) = json.get("included").and_then(|v| v.as_array()) {
        for inc in arr {
            if let (Some(t), Some(id)) = (
                inc.get("type").and_then(|v| v.as_str()),
                inc.get("id").and_then(|v| v.as_str()),
            ) {
                included.insert((t.to_string(), id.to_string()), inc);
            }
        }
    }

    let default_bible = db.bibles.default_bible_id();
    let data = json.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();

    let mut out = Vec::new();
    let mut matched_local_songs = 0usize;
    let mut matched_bibles = 0usize;
    let mut imported_from_pco = 0usize;

    for raw_item in data {
        let item_type = raw_item
            .pointer("/attributes/item_type")
            .and_then(|v| v.as_str())
            .unwrap_or("item");

        // Skip visual section headers in PCO
        if item_type == "header" {
            continue;
        }

        let title = raw_item
            .pointer("/attributes/title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let description = raw_item
            .pointer("/attributes/description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let key_name = raw_item
            .pointer("/attributes/key_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        if title.is_empty() {
            continue;
        }

        let mut note_parts = Vec::new();
        if !key_name.is_empty() {
            note_parts.push(format!("Тоналност: {}", key_name));
        }
        if !description.is_empty() {
            note_parts.push(description.clone());
        }
        let notes = note_parts.join(" · ");

        // 1. If it's a song, try matching local songs.sqlite first (by title), else use PCO arrangement lyrics
        if item_type == "song" {
            let song_id_rel = raw_item
                .pointer("/relationships/song/data/id")
                .and_then(|v| v.as_str());
            let arr_id_rel = raw_item
                .pointer("/relationships/arrangement/data/id")
                .and_then(|v| v.as_str());

            let pco_song = song_id_rel
                .and_then(|id| included.get(&("Song".to_string(), id.to_string())).copied());
            let pco_arr = arr_id_rel
                .and_then(|id| included.get(&("Arrangement".to_string(), id.to_string())).copied());

            let search_title = pco_song
                .and_then(|s| s.pointer("/attributes/title").and_then(|v| v.as_str()))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&title);

            if let Ok(hits) = db.songs.search(search_title, 5) {
                let best = hits
                    .iter()
                    .find(|h| h.title.eq_ignore_ascii_case(search_title))
                    .or_else(|| hits.first());
                if let Some(hit) = best {
                    if let Ok(Some(mut local_item)) = db.songs.get_service_item(hit.id) {
                        local_item.notes = notes;
                        out.push(local_item);
                        matched_local_songs += 1;
                        continue;
                    }
                }
            }

            // Fallback: build slides from PCO arrangement lyrics if available
            let pco_lyrics = pco_arr
                .and_then(|a| a.pointer("/attributes/lyrics").and_then(|v| v.as_str()))
                .unwrap_or("")
                .trim();
            let pco_author = pco_song
                .and_then(|s| s.pointer("/attributes/author").and_then(|v| v.as_str()))
                .map(|s| s.to_string());
            let pco_ccli = pco_song
                .and_then(|s| s.pointer("/attributes/ccli_number"))
                .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())));

            let slides = if !pco_lyrics.is_empty() {
                split_plain_lyrics_to_slides(pco_lyrics)
            } else {
                vec![Slide {
                    id: uuid::Uuid::new_v4().to_string(),
                    tag: "1".to_string(),
                    openlp_key: None,
                    section_type: SectionType::Verse,
                    text: title.clone(),
                    raw_text: title.clone(),
                    footer: pco_author.clone(),
                    verse_ref: None,
                    bible_meta: None,
                    second_text: None,
                    image: None,
                }]
            };

            out.push(ServiceItem {
                id: uuid::Uuid::new_v4().to_string(),
                kind: ServiceItemKind::Song,
                title: search_title.to_string(),
                subtitle: pco_author.clone().or_else(|| Some("Planning Center".to_string())),
                slides,
                notes,
                theme_name: None,
                source_id: None,
                authors: pco_author,
                copyright: None,
                ccli_number: pco_ccli,
                media_path: None,
                macro_id: None,
                background_audio: Vec::new(),
                auto_play: Default::default(),
            });
            imported_from_pco += 1;
            continue;
        }

        // 2. Check if title or description is a Bible reference (e.g. "Йоан 3:16-18")
        if let Some(ref bible_id) = default_bible {
            let candidates = [title.as_str(), description.as_str()];
            let mut matched_bible_item = None;
            for cand in candidates {
                if cand.is_empty() {
                    continue;
                }
                if let Ok(Some(mut b_item)) = db.bibles.lookup_reference(bible_id, cand) {
                    b_item.notes = notes.clone();
                    matched_bible_item = Some(b_item);
                    break;
                }
            }
            if let Some(b_item) = matched_bible_item {
                out.push(b_item);
                matched_bibles += 1;
                continue;
            }
        }

        // 3. Generic item (Sermon, Prayer, Announcements, etc.) -> Custom slide cue
        let slide_text = if !description.is_empty() {
            format!("{}\n{}", title, description)
        } else {
            title.clone()
        };
        out.push(ServiceItem {
            id: uuid::Uuid::new_v4().to_string(),
            kind: ServiceItemKind::Custom,
            title,
            subtitle: Some("Planning Center".to_string()),
            slides: vec![Slide {
                id: uuid::Uuid::new_v4().to_string(),
                tag: "1".to_string(),
                openlp_key: None,
                section_type: SectionType::Custom,
                text: slide_text.clone(),
                raw_text: slide_text,
                footer: None,
                verse_ref: None,
                bible_meta: None,
                second_text: None,
                image: None,
            }],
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
        });
        imported_from_pco += 1;
    }

    let report = SyncReport {
        plan_title: plan_title.to_string(),
        total_items: out.len(),
        matched_local_songs,
        matched_bibles,
        imported_from_pco,
    };
    (out, report)
}

fn split_plain_lyrics_to_slides(lyrics: &str) -> Vec<Slide> {
    lyrics
        .replace("\r\n", "\n")
        .split("\n\n")
        .map(|chunk| chunk.trim())
        .filter(|chunk| !chunk.is_empty())
        .enumerate()
        .map(|(i, chunk)| {
            let mut lines = chunk.lines();
            let first = lines.next().unwrap_or("");
            let lower = first.to_ascii_lowercase();
            let (section_type, tag, body) = if lower.starts_with("chorus") || lower.starts_with("припев") {
                (SectionType::Chorus, format!("C{}", i + 1), lines.collect::<Vec<_>>().join("\n"))
            } else if lower.starts_with("bridge") || lower.starts_with("мост") {
                (SectionType::Bridge, format!("B{}", i + 1), lines.collect::<Vec<_>>().join("\n"))
            } else if lower.starts_with("verse") || lower.starts_with("куплет") {
                (SectionType::Verse, format!("V{}", i + 1), lines.collect::<Vec<_>>().join("\n"))
            } else {
                (SectionType::Verse, format!("V{}", i + 1), chunk.to_string())
            };
            let raw = if body.trim().is_empty() { chunk.to_string() } else { body };
            Slide {
                id: uuid::Uuid::new_v4().to_string(),
                tag,
                openlp_key: None,
                section_type,
                text: strip_chords(&raw),
                raw_text: raw,
                footer: None,
                verse_ref: None,
                bible_meta: None,
                second_text: None,
                image: None,
            }
        })
        .collect()
}
