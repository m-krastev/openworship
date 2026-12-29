use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use axum::http::StatusCode;
use crate::sync::Mutex;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use tokio::sync::broadcast;

use crate::db::Database;
use crate::model::*;
use crate::mpv::MpvController;
use crate::own_words::{self, Words};
use crate::pco::PcoClient;
use crate::service_history::{Change, ServiceHistory, StepKind};

#[path = "live_steps.rs"]
mod live_steps;
use live_steps::LiveStep;

const MAX_RECENT_SERVICES: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedState {
    layers: LayersState,
    service: Vec<ServiceItem>,
    active_service_index: Option<usize>,
    stage: StageState,
    macros: Vec<MacroDef>,
    recent_passages: Vec<RecentPassage>,
    #[serde(default)]
    recent_services: Vec<RecentService>,
    song_usage_tracking: bool,
    #[serde(default)]
    default_theme: Option<String>,
    #[serde(default)]
    all_caps: bool,
    #[serde(default)]
    settings: AppSettings,
    #[serde(default)]
    service_modified: bool,
}

enum PersistJob {
    Write {
        state: PersistedState,
        settings: Option<AppSettings>,
    },
    Flush(mpsc::Sender<()>),
}

/// Writes `openworship_state.json` (and `openworship_settings.json` only when changed) on a
/// dedicated background thread using Windows-safe atomic renames, coalescing rapid bursts of
/// slide clicks so the UI mutex never blocks on disk I/O.
struct StatePersister {
    state_file: PathBuf,
    settings_file: PathBuf,
    tx: Mutex<Option<mpsc::Sender<PersistJob>>>,
}

impl StatePersister {
    fn new(state_file: PathBuf, settings_file: PathBuf) -> Self {
        Self {
            state_file,
            settings_file,
            tx: Mutex::new(None),
        }
    }

    fn enqueue(&self, state: PersistedState, settings: Option<AppSettings>) {
        self.send(PersistJob::Write { state, settings });
    }

    /// Wait for any queued state/settings writes to reach disk (up to 5 s).
    fn flush(&self) {
        let tx = self.tx.lock().unwrap().clone();
        let Some(tx) = tx else {
            return;
        };
        let (done_tx, done_rx) = mpsc::channel();
        if tx.send(PersistJob::Flush(done_tx)).is_ok() {
            let _ = done_rx.recv_timeout(Duration::from_secs(5));
        }
    }

    fn send(&self, job: PersistJob) {
        let mut tx = self.tx.lock().unwrap();
        if tx.is_none() {
            let (sender, receiver) = mpsc::channel();
            let state_file = self.state_file.clone();
            let settings_file = self.settings_file.clone();
            let spawned = std::thread::Builder::new()
                .name("state-persister".into())
                .spawn(move || persist_loop(receiver, state_file, settings_file));
            if spawned.is_err() {
                return;
            }
            *tx = Some(sender);
        }
        if let Some(t) = tx.as_ref() {
            let _ = t.send(job);
        }
    }
}

fn persist_loop(rx: mpsc::Receiver<PersistJob>, state_file: PathBuf, settings_file: PathBuf) {
    // Kept until it is really on the disk: at the next start the settings file wins over the copy
    // in the state file, so a failed write that is forgotten would bring old settings back.
    let mut latest_settings: Option<AppSettings> = None;
    while let Ok(first) = rx.recv() {
        let mut latest_state: Option<PersistedState> = None;
        let mut flushes = Vec::new();

        for job in std::iter::once(first).chain(rx.try_iter()) {
            match job {
                PersistJob::Write { state, settings } => {
                    latest_state = Some(state);
                    if let Some(s) = settings {
                        latest_settings = Some(s);
                    }
                }
                PersistJob::Flush(done) => flushes.push(done),
            }
        }

        if let Some(persisted) = latest_state {
            if let Ok(json) = serde_json::to_vec_pretty(&persisted) {
                if let Err(e) = crate::atomic::write(&state_file, &json) {
                    tracing::warn!("Could not save {}: {e}", state_file.display());
                }
            }
        }
        if let Some(json) = latest_settings.as_ref().and_then(|s| serde_json::to_vec_pretty(s).ok()) {
            match crate::atomic::write(&settings_file, &json) {
                Ok(()) => latest_settings = None,
                Err(e) => tracing::warn!("Could not save {} (tried again with the next change): {e}", settings_file.display()),
            }
        }
        for done in flushes {
            let _ = done.send(());
        }
    }
}

struct InnerState {
    /// Undo and redo of the service list, and whether it changed since it was last opened or
    /// saved (OpenLP's "*" in the title bar).
    history: ServiceHistory,
    /// `settings` changed since it was last queued for `openworship_settings.json`.
    settings_dirty: bool,
    version: u64,
    layers: LayersState,
    preview: SlideLayer,
    service: Vec<ServiceItem>,
    active_service_index: Option<usize>,
    stage: StageState,
    macros: Vec<MacroDef>,
    recent_passages: Vec<RecentPassage>,
    recent_services: Vec<RecentService>,
    settings: AppSettings,
    auto_loop: LoopState,
    undo_stack: Vec<LiveStep>,
    /// The service item something from outside the service went live over, for the way back.
    interrupted: Option<Arc<LiveStep>>,
}

pub struct AppState {
    pub db: Arc<Database>,
    pub mpv: Arc<MpvController>,
    pub pco: Arc<PcoClient>,
    pub port: u16,
    persister: StatePersister,
    inner: Mutex<InnerState>,
    loop_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Bumped by every alert so an older alert's timer never clears a newer one.
    alert_seq: std::sync::atomic::AtomicU64,
    tx: broadcast::Sender<AppSnapshot>,
    /// Projector windows (`/display` pages) currently connected.
    pub display_clients: std::sync::atomic::AtomicUsize,
    /// When the projector window was last opened, so a reloaded console doesn't open a second.
    pub display_launched_at: Mutex<Option<std::time::Instant>>,
    /// Signalled by "Quit OpenWorship" in the console.
    pub quit: tokio::sync::Notify,
    /// This state itself, for background tasks that report back (e.g. mpv started playing).
    me: std::sync::Weak<AppState>,
    /// The live item whose video or background audio mpv is playing, if any.
    background_audio_for: Mutex<Option<String>>,
    /// Text files for OBS text sources, kept up to date from every state change.
    pub obs_text: crate::obs_text::ObsTextOutput,
    /// Network access: password, logged-in devices, pairing codes (src/auth.rs).
    pub auth: crate::auth::Auth,
    /// Daily backups (src/backup). Its schedule is started by main, not here.
    pub backup: Arc<crate::backup::BackupService>,
    /// Overlays and slide items (src/overlays.rs).
    pub overlays: crate::overlays::Overlays,
    /// Companion / OpenLP API / OBS scenes / MIDI / OSC (src/integrations), all off by default.
    pub integrations: crate::integrations::Integrations,
    /// The words on the screen for the public page /lyrics (src/lyrics.rs).
    pub lyrics: crate::lyrics::Lyrics,
    /// The speaker notes of presentations, for /stage (src/speaker_notes.rs).
    pub speaker_notes: crate::speaker_notes::SpeakerNotes,
    /// The live web page (src/webpage.rs).
    pub web: crate::webpage::LivePage,
    pub web_preview: crate::web_preview::PreviewPage,
    /// What `prepare_backgrounds` last looked at.
    prepared_for: std::sync::atomic::AtomicU64,
    /// Named outputs at /display/<id>, and which of them each overlay shows on (src/outputs.rs).
    pub outputs: crate::outputs::Outputs,
    /// Nobody chose a language yet: the first start with this data folder.
    language_open: std::sync::atomic::AtomicBool,
    /// Videos downloaded from YouTube (src/youtube).
    pub youtube: crate::youtube::YouTube,
}

impl AppState {
    pub fn new(db: Arc<Database>, mpv: Arc<MpvController>, port: u16) -> Arc<Self> {
        let pco = Arc::new(PcoClient::new(&db.data_dir));
        let state_file = db.data_dir.join("openworship_state.json");
        let settings_file = db.data_dir.join("openworship_settings.json");
        let (tx, _) = broadcast::channel(64);

        let restored: Option<PersistedState> = std::fs::read_to_string(&state_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());

        let restored_settings: Option<AppSettings> = std::fs::read_to_string(&settings_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());

        let first_start = !state_file.exists() && !settings_file.exists();
        let inner = if let Some(p) = restored {
            let mut settings = restored_settings.unwrap_or(p.settings);
            settings.within_limits();
            if settings.default_theme.is_none() {
                settings.default_theme = p.default_theme;
            }
            let mut stage = p.stage;
            stage.show_chords = settings.stage_show_chords;
            let mut layers = p.layers;
            // Like a video, a web page doesn't start by itself the next time.
            if layers.slide.item.as_ref().is_some_and(|i| i.kind == ServiceItemKind::Web) {
                layers.slide = SlideLayer::default();
            }
            if settings.show_logo_on_startup {
                layers.props.logo_visible = true;
            }
            // (Chords that an earlier version took for words.)
            let mut last_service = p.service;
            let songs = last_service.iter_mut().chain(layers.slide.item.as_mut()).filter(|i| i.kind == ServiceItemKind::Song);
            songs.flat_map(|i| &mut i.slides).for_each(|s| s.text = crate::xml::strip_chords(if s.raw_text.is_empty() { &s.text } else { &s.raw_text }));
            let (service, active_service_index, service_modified) = if settings.auto_open_last_service {
                // (As it is kept true from here on, whatever the file has.)
                let service = Self::own_ids(&[], last_service);
                let active = p.active_service_index.filter(|i| *i < service.len());
                (service, active, p.service_modified)
            } else {
                (Vec::new(), None, false)
            };
            let loop_secs = settings.default_loop_interval_secs.clamp(1, 180);
            InnerState {
                history: ServiceHistory::new(service_modified),
                settings_dirty: false,
                version: 1,
                layers,
                preview: SlideLayer::default(),
                service,
                active_service_index,
                stage,
                macros: if p.macros.is_empty() {
                    default_macros()
                } else {
                    p.macros
                },
                recent_passages: p.recent_passages,
                recent_services: p.recent_services.into_iter().take(MAX_RECENT_SERVICES).collect(),
                settings,
                auto_loop: LoopState {
                    enabled: false,
                    interval_secs: loop_secs,
                    once: false,
                },
                undo_stack: Vec::new(),
                interrupted: None,
            }
        } else {
            let mut settings = restored_settings.unwrap_or_default();
            settings.within_limits();
            let mut stage = StageState::default();
            stage.show_chords = settings.stage_show_chords;
            let mut layers = LayersState::default();
            if settings.show_logo_on_startup {
                layers.props.logo_visible = true;
            }
            let loop_secs = settings.default_loop_interval_secs.clamp(1, 180);
            InnerState {
                history: ServiceHistory::new(false),
                settings_dirty: false,
                version: 1,
                layers,
                preview: SlideLayer::default(),
                service: Vec::new(),
                active_service_index: None,
                stage,
                macros: default_macros(),
                recent_passages: Vec::new(),
                recent_services: Vec::new(),
                settings,
                auto_loop: LoopState {
                    enabled: false,
                    interval_secs: loop_secs,
                    once: false,
                },
                undo_stack: Vec::new(),
                interrupted: None,
            }
        };

        db.bibles.set_preferred(inner.settings.default_bible_id.clone());
        db.bibles.set_ui_language(&inner.settings.language);
        mpv.prefer_audio_device(&inner.settings.audio_device, &inner.settings.audio_device_description);
        mpv.prefer_decoding(inner.settings.video_decoding);
        let backup = crate::backup::BackupService::new(db.data_dir.clone(), inner.settings.backup.clone());
        let obs_text = crate::obs_text::ObsTextOutput::new();
        let overlays = crate::overlays::Overlays::open(&db.data_dir);
        let outputs = crate::outputs::Outputs::open(&db.data_dir);
        // Team notes kept by service item: only those of items still in the service, Preview or
        // Live are kept (a saved .osz carries its own copy).
        {
            let ids: std::collections::HashSet<String> = inner
                .service
                .iter()
                .chain(inner.preview.item.iter())
                .chain(inner.layers.slide.item.iter())
                .map(|i| i.id.clone())
                .collect();
            db.slide_notes.prune(None, None, Some(&ids));
        }
        // The restored live slide, if the OBS text files are on.
        obs_text.update(&inner.layers, &inner.settings);
        let auth = crate::auth::Auth::open(crate::auth::default_store_path());
        let lyrics = crate::lyrics::Lyrics::new();
        lyrics.switch(auth.lyrics(), &inner.layers, &inner.settings);
        let state = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            background_audio_for: Mutex::new(None),
            obs_text,
            auth,
            lyrics,
            backup,
            overlays,
            integrations: crate::integrations::Integrations::open(crate::integrations::default_store_path()),
            web: crate::webpage::LivePage::new(me.clone()),
            web_preview: crate::web_preview::PreviewPage::new(me.clone()),
            prepared_for: Default::default(),
            outputs,
            speaker_notes: Default::default(),
            youtube: crate::youtube::YouTube::here(),
            db,
            mpv,
            pco,
            port,
            persister: StatePersister::new(state_file, settings_file),
            inner: Mutex::new(inner),
            loop_task: Mutex::new(None),
            alert_seq: std::sync::atomic::AtomicU64::new(0),
            display_clients: std::sync::atomic::AtomicUsize::new(0),
            language_open: std::sync::atomic::AtomicBool::new(first_start),
            display_launched_at: Mutex::new(None),
            quit: tokio::sync::Notify::new(),
            tx,
        });
        // A video that ended, its length, where a seek landed: mpv reports these by itself.
        let me = Arc::downgrade(&state);
        state.mpv.on_change(move || {
            if let Some(state) = me.upgrade() {
                state.broadcast_now();
            }
        });
        state
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppSnapshot> {
        self.tx.subscribe()
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let guard = self.inner.lock().unwrap();
        self.build_snapshot(&guard)
    }

    /// Theme for an item, OpenLP order: at Song level an item's own theme wins, then the
    /// Bible Theme for Bible items, then the global default. At Global level item themes are
    /// ignored (the Bible Theme still applies to Bible items).
    fn resolve_theme(&self, item: Option<&ServiceItem>, settings: &AppSettings) -> Option<OpenLpTheme> {
        let named = |name: Option<&str>| name.and_then(|n| self.db.themes.get(n));
        // Pictures bring their own look (OpenLP's ProvidesOwnTheme): the item's theme (the
        // Images theme) whatever the theme level, else none, i.e. the plain image background.
        if let Some(i) = item.filter(|i| matches!(i.kind, ServiceItemKind::Image | ServiceItemKind::Presentation)) {
            return named(i.theme_name.as_deref());
        }
        if settings.theme_level == ThemeLevel::Song {
            if let Some(t) = named(item.and_then(|i| i.theme_name.as_deref())) {
                return Some(t);
            }
        }
        if item.is_some_and(|i| i.kind == ServiceItemKind::Bible) {
            if let Some(t) = named(settings.bible_theme.as_deref()) {
                return Some(t);
            }
        }
        named(settings.default_theme.as_deref())
    }

    /// Compute exact 1920×1080 text-box metrics for the currently active Bible theme & settings.
    pub fn bible_box_metrics(&self) -> crate::db::bibles::SlideBoxMetrics {
        let settings = self.get_settings();
        let theme = settings
            .bible_theme
            .as_deref()
            .and_then(|name| self.db.themes.get(name))
            .or_else(|| {
                settings
                    .default_theme
                    .as_deref()
                    .and_then(|name| self.db.themes.get(name))
            });
        crate::db::bibles::SlideBoxMetrics::from_theme_and_settings(
            theme.as_ref(),
            &settings,
        )
    }

    fn build_snapshot(&self, st: &InnerState) -> AppSnapshot {
        let next_item = st.active_service_index.and_then(|idx| st.service.get(idx + 1));
        let next_background = next_item
            .and_then(|item| self.resolve_theme(Some(item), &st.settings))
            .filter(|t| t.background_type == "image")
            .and_then(|t| t.bg_url);
        let picture = |item: Option<&ServiceItem>, i: usize| item.and_then(|item| item.slides.get(i)?.image.clone());
        let next_picture = picture(st.layers.slide.item.as_ref(), st.layers.slide.slide_index + 1).or_else(|| picture(next_item, 0));

        let live_theme = self.resolve_theme(st.layers.slide.item.as_ref(), &st.settings);
        let preview_theme = self.resolve_theme(st.preview.item.as_ref(), &st.settings);
        let overlays = self.overlays.snapshot(
            st.layers.slide.item.as_ref().map(|i| (i, st.layers.slide.slide_index)),
            st.preview.item.as_ref().map(|i| (i, st.preview.slide_index)),
        );

        let mut layers = st.layers.clone();
        if let Some(bg) = layers.slide.background.as_mut() {
            bg.path.clear(); // a path of this computer: not for the pages
        }

        AppSnapshot {
            version: st.version,
            layers,
            preview: st.preview.clone(),
            service: st.service.clone(),
            service_modified: st.history.modified(),
            service_undo: st.history.undo_label(),
            service_redo: st.history.redo_label(),
            active_service_index: st.active_service_index,
            stage: st.stage.clone(),
            macros: st.macros.clone(),
            recent_passages: st.recent_passages.clone(),
            mpv: self.mpv.status(),
            web: self.web.status(),
            web_preview: self.web_preview.status(),
            song_usage_tracking: st.settings.song_usage_tracking,
            can_undo: !st.undo_stack.is_empty(),
            return_to: st.return_to(),
            next_background,
            next_picture,
            default_theme: st.settings.default_theme.clone(),
            live_theme,
            preview_theme,
            all_caps: st.settings.all_caps,
            settings: st.settings.clone(),
            auto_loop: st.auto_loop.clone(),
            overlays,
            outputs_version: self.outputs.version(),
            playlists_version: self.db.playlists.version(),
            prop_targets: self.outputs.targets(),
            favourite_songs: self.db.favourites.ids(),
            team_notes: TeamNotes {
                preview: st.preview.item.as_ref().map(|i| self.db.slide_notes.item_notes(i)).unwrap_or_default(),
                live: st.layers.slide.item.as_ref().map(|i| self.db.slide_notes.item_notes(i)).unwrap_or_default(),
                service: st.service.iter().map(|i| self.db.slide_notes.item_notes(i)).collect(),
                speaker: st.settings.stage_speaker_notes.then(|| self.speaker_notes.live(&st.layers.slide, &self.me)).flatten(),
                speaker_shown: None,
            },
        }
    }

    /// The pictures behind the service's songs, scaled down before they are needed (src/bgcache.rs).
    fn prepare_backgrounds(&self, st: &InnerState) {
        if cfg!(test) {
            return;
        }
        // Every step of a slide comes by here: looked for anew only when there may be others.
        let mut hash = std::hash::DefaultHasher::new();
        let s = &st.settings;
        (self.db.themes.version(), s.theme_level as u8, &s.default_theme, &s.bible_theme).hash(&mut hash);
        st.service.iter().for_each(|i| (i.kind as u8, &i.theme_name).hash(&mut hash));
        if self.prepared_for.swap(hash.finish(), std::sync::atomic::Ordering::SeqCst) == hash.finish() {
            return;
        }
        let mut pictures: Vec<PathBuf> = Vec::new();
        for item in st.service.iter().map(Some).chain([None]) {
            let theme = self.resolve_theme(item, &st.settings).filter(|t| t.background_type == "image");
            if let Some(p) = theme.and_then(|t| self.db.themes.bg_path(&t.name)).filter(|p| !pictures.contains(p)) {
                pictures.push(p);
            }
        }
        let mpv = Arc::clone(&self.mpv);
        crate::bgcache::prepare(pictures, move || mpv.is_playing_video());
    }

    /// At the start: the last service's.
    pub fn prepare_last_service(&self) {
        self.prepare_backgrounds(&self.inner.lock().unwrap());
    }

    fn commit(&self, st: &mut InnerState) -> AppSnapshot {
        st.version += 1;
        crate::screens::set_mask(st.layers.mask);
        let logo = st.layers.props.logo_visible && st.settings.logo_image.is_some();
        let live = st.layers.slide.item.as_ref();
        self.web.follow(live, st.layers.mask == MaskMode::Normal && !logo, live.and_then(|i| self.web_preview.reached(i)));
        // (After it: what was in Preview may just have gone live.)
        self.web_preview.follow(st.preview.item.as_ref());
        self.prepare_backgrounds(st);
        let snap = self.build_snapshot(st);
        let persisted = PersistedState {
            layers: st.layers.clone(),
            service: st.service.clone(),
            active_service_index: st.active_service_index,
            stage: st.stage.clone(),
            macros: st.macros.clone(),
            recent_passages: st.recent_passages.clone(),
            recent_services: st.recent_services.clone(),
            song_usage_tracking: st.settings.song_usage_tracking,
            default_theme: st.settings.default_theme.clone(),
            all_caps: st.settings.all_caps,
            settings: st.settings.clone(),
            service_modified: st.history.modified(),
        };
        let settings_to_write = if st.settings_dirty {
            st.settings_dirty = false;
            Some(st.settings.clone())
        } else {
            None
        };
        self.persister.enqueue(persisted, settings_to_write);
        // The single place every change goes through: keep the OBS text files in step.
        self.obs_text.update(&st.layers, &st.settings);
        self.lyrics.update(&st.layers, &st.settings);
        let _ = self.tx.send(snap.clone());
        snap
    }

    pub fn switch_lyrics(&self, on: bool) {
        let st = self.inner.lock().unwrap();
        self.lyrics.switch(on, &st.layers, &st.settings);
    }

    /// Wait until queued state/settings writes have been flushed to disk (called on shutdown).
    pub fn flush_persisted(&self) {
        self.persister.flush();
    }

    /// A web page that is sent live although it is live already goes where it was brought in Preview.
    fn web_page_on_live(&self, item: &ServiceItem) {
        if let Some(reached) = self.web_preview.reached(item) {
            if reached.moved {
                self.web.go(item, reached.spot);
            }
            self.web_preview.sent();
        }
    }

    /// The page in Preview was zoomed there: so it goes live.
    pub fn zoom_preview(&self, id: &str, zoom: u16) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(page) = st.preview.item.as_mut().filter(|i| i.id == id).and_then(|i| i.web.as_mut()) {
            page.zoom = zoom;
        }
        self.commit(&mut st)
    }

    fn maybe_log_song_usage(&self, st: &InnerState, item: &ServiceItem) {
        if st.settings.song_usage_tracking && item.kind == ServiceItemKind::Song {
            let _ = self.db.usage.record_live_song(item);
        }
    }

    fn record_recent_passage(st: &mut InnerState, item: &ServiceItem) {
        if item.kind != ServiceItemKind::Bible {
            return;
        }
        let (Some(first), Some(last)) = (
            item.slides.first().and_then(|s| s.bible_meta.as_ref()),
            item.slides.last().and_then(|s| s.bible_meta.as_ref()),
        ) else {
            return;
        };
        let rec = RecentPassage {
            bible_id: first.bible_id.clone(),
            bible_name: first.bible_name.clone(),
            reference: crate::db::bibles::item_passage_title(item).unwrap_or_else(|| item.title.clone()),
            verses: crate::db::bibles::item_verse_keys(item),
            book_id: first.book_id,
            book_name: first.book_name.clone(),
            chapter: first.chapter,
            start_verse: first.verse,
            end_verse: last.verse,
        };
        st.recent_passages
            .retain(|r| !(r.bible_id == rec.bible_id && r.reference == rec.reference));
        st.recent_passages.insert(0, rec);
        st.recent_passages.truncate(15);
    }

    pub fn set_preview(&self, item: ServiceItem, slide_index: usize) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        let idx = slide_index.min(item.slides.len().saturating_sub(1));
        Self::record_recent_passage(&mut st, &item);
        st.preview = SlideLayer {
            item: Some(item),
            slide_index: idx,
            ..Default::default()
        };
        self.commit(&mut st)
    }

    pub fn set_preview_slide(&self, slide_index: usize) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(ref item) = st.preview.item {
            st.preview.slide_index = slide_index.min(item.slides.len().saturating_sub(1));
        }
        self.commit(&mut st)
    }

    pub fn go_live(
        &self,
        item: ServiceItem,
        slide_index: usize,
    ) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        // Where it is now. (Gone from the service, or never in it: what was next is still next.)
        let service_index = st.service.iter().position(|s| s.id == item.id);
        let back = st.is_back(service_index);
        let step = self.step(&st);
        self.push_undo_item(&mut st, step, &item);
        let idx = slide_index.min(item.slides.len().saturating_sub(1));
        Self::record_recent_passage(&mut st, &item);
        self.maybe_log_song_usage(&st, &item);
        self.start_media_if_needed(&item, st.settings.effective_video_screen());
        self.background_audio_on_live(&item, &st.settings);
        self.auto_play_on_live(&mut st, &item);
        self.web_page_on_live(&item);
        st.layers.slide = SlideLayer { back, ..st.layers.slide.with_item(item, idx) };
        if st.settings.unblank_on_live || st.layers.mask == MaskMode::ClearText {
            st.layers.mask = MaskMode::Normal;
        }
        if let Some(si) = service_index {
            st.active_service_index = Some(si);
            st.preview_next(si);
        }
        self.commit(&mut st)
    }

    pub fn preview_to_live(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(item) = st.preview.item.clone() {
            let idx = st.preview.slide_index;
            let step = self.step(&st);
            self.push_undo_item(&mut st, step, &item);
            self.maybe_log_song_usage(&st, &item);
            self.start_media_if_needed(&item, st.settings.effective_video_screen());
            self.background_audio_on_live(&item, &st.settings);
            self.auto_play_on_live(&mut st, &item);
            self.web_page_on_live(&item);
            let matched_si = st.service.iter().position(|s| s.id == item.id);
            st.layers.slide = SlideLayer { back: st.is_back(matched_si), ..st.layers.slide.with_item(item, idx) };
            if st.settings.unblank_on_live || st.layers.mask == MaskMode::ClearText {
                st.layers.mask = MaskMode::Normal;
            }
            if let Some(si) = matched_si {
                st.active_service_index = Some(si);
                st.preview_next(si);
            }
        }
        self.commit(&mut st)
    }

    pub fn live_select_slide(&self, slide_index: usize) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(ref item) = st.layers.slide.item {
            if slide_index < item.slides.len() {
                self.push_undo(&mut st);
                st.layers.slide.back = slide_index < st.layers.slide.slide_index;
                st.layers.slide.slide_index = slide_index;
                if st.settings.unblank_on_slide_change || st.layers.mask == MaskMode::ClearText {
                    st.layers.mask = MaskMode::Normal;
                }
            }
        }
        self.commit(&mut st)
    }

    /// Jump to a slide by section tag hotkey (e.g. "V1", "C", "B").
    pub fn live_jump_tag(&self, tag_prefix: &str) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(ref item) = st.layers.slide.item {
            let tags: Vec<&str> = item.slides.iter().map(|s| s.tag.as_str()).collect();
            let found = section_jump_target(&tags, tag_prefix, st.layers.slide.slide_index);
            if let Some(idx) = found {
                self.push_undo(&mut st);
                st.layers.slide.back = idx < st.layers.slide.slide_index;
                st.layers.slide.slide_index = idx;
                if st.settings.unblank_on_slide_change || st.layers.mask == MaskMode::ClearText {
                    st.layers.mask = MaskMode::Normal;
                }
            }
        }
        self.commit(&mut st)
    }

    /// Next slide in Live — with seamless Bible verse stepping and OpenLP slide wrap modes.
    pub fn live_next(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        let cur_idx = st.layers.slide.slide_index;
        let seamless = st.settings.seamless_verse_stepping;
        let wrap_mode = st.settings.slide_wrap_mode;
        let before = self.step(&st);
        let mut stepped = false;
        let mut switched_item: Option<(usize, ServiceItem)> = None;

        if let Some(ref mut item) = st.layers.slide.item {
            if cur_idx + 1 < item.slides.len() {
                st.layers.slide.slide_index = cur_idx + 1;
                stepped = true;
            } else if item.kind == ServiceItemKind::Bible && seamless {
                if let Some(meta) = item.slides.last().and_then(|s| s.bible_meta.clone()) {
                    if let Ok(Some(mut next_slide)) = self.db.bibles.step_verse(&meta, 1) {
                        self.attach_second_version(&meta, &mut next_slide);
                        item.slides.push(next_slide);
                        if let Some(t) = crate::db::bibles::item_passage_title(item) {
                            item.title = t;
                        }
                        st.layers.slide.slide_index = item.slides.len() - 1;
                        stepped = true;
                    }
                }
            } else if wrap_mode == SlideWrapMode::Wrap && item.slides.len() > 1 {
                st.layers.slide.slide_index = 0;
                stepped = true;
            } else if wrap_mode == SlideWrapMode::NextItem {
                if let Some(si) = st.active_service_index {
                    if si + 1 < st.service.len() {
                        switched_item = Some((si + 1, st.service[si + 1].clone()));
                    }
                }
            }
        }
        if let Some((next_si, next_item)) = switched_item {
            self.maybe_log_song_usage(&st, &next_item);
            self.start_media_if_needed(&next_item, st.settings.effective_video_screen());
            self.background_audio_on_live(&next_item, &st.settings);
            self.auto_play_on_live(&mut st, &next_item);
            st.layers.slide = st.layers.slide.with_item(next_item, 0);
            st.active_service_index = Some(next_si);
            st.preview_next(next_si);
            if st.settings.unblank_on_live || st.settings.unblank_on_slide_change || st.layers.mask == MaskMode::ClearText {
                st.layers.mask = MaskMode::Normal;
            }
            stepped = true;
        } else if stepped && (st.settings.unblank_on_slide_change || st.layers.mask == MaskMode::ClearText) {
            st.layers.mask = MaskMode::Normal;
        }
        if stepped {
            st.layers.slide.back = false;
            self.push_step(&mut st, before);
        }
        self.commit(&mut st)
    }

    /// Previous slide in Live — with seamless backward Bible verse stepping and OpenLP slide wrap modes.
    pub fn live_prev(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        let cur_idx = st.layers.slide.slide_index;
        let seamless = st.settings.seamless_verse_stepping;
        let wrap_mode = st.settings.slide_wrap_mode;
        let before = self.step(&st);
        let mut stepped = false;
        let mut switched_item: Option<(usize, ServiceItem)> = None;

        if let Some(ref mut item) = st.layers.slide.item {
            if cur_idx > 0 {
                st.layers.slide.slide_index = cur_idx - 1;
                stepped = true;
            } else if item.kind == ServiceItemKind::Bible && seamless {
                if let Some(meta) = item.slides.first().and_then(|s| s.bible_meta.clone()) {
                    if let Ok(Some(mut prev_slide)) = self.db.bibles.step_verse(&meta, -1) {
                        self.attach_second_version(&meta, &mut prev_slide);
                        item.slides.insert(0, prev_slide);
                        if let Some(t) = crate::db::bibles::item_passage_title(item) {
                            item.title = t;
                        }
                        st.layers.slide.slide_index = 0;
                        stepped = true;
                    }
                }
            } else if wrap_mode == SlideWrapMode::Wrap && item.slides.len() > 1 {
                st.layers.slide.slide_index = item.slides.len() - 1;
                stepped = true;
            } else if wrap_mode == SlideWrapMode::NextItem {
                if let Some(si) = st.active_service_index {
                    let before = si.checked_sub(1).and_then(|p| Some((p, st.service.get(p)?.clone())));
                    switched_item = before;
                }
            }
        }
        if let Some((prev_si, prev_item)) = switched_item {
            let last_slide = prev_item.slides.len().saturating_sub(1);
            self.maybe_log_song_usage(&st, &prev_item);
            self.start_media_if_needed(&prev_item, st.settings.effective_video_screen());
            self.background_audio_on_live(&prev_item, &st.settings);
            self.auto_play_on_live(&mut st, &prev_item);
            st.layers.slide = st.layers.slide.with_item(prev_item, last_slide);
            st.active_service_index = Some(prev_si);
            st.preview_next(prev_si);
            if st.settings.unblank_on_live || st.settings.unblank_on_slide_change || st.layers.mask == MaskMode::ClearText {
                st.layers.mask = MaskMode::Normal;
            }
            stepped = true;
        } else if stepped && (st.settings.unblank_on_slide_change || st.layers.mask == MaskMode::ClearText) {
            st.layers.mask = MaskMode::Normal;
        }
        if stepped {
            st.layers.slide.back = true;
            self.push_step(&mut st, before);
        }
        self.commit(&mut st)
    }

    /// OpenLP's "Replace Background": `path` behind the live item's text instead of its theme's
    /// background, until another item goes live, its theme changes or `reset_live_background`.
    /// None: no song, passage or custom slide is live.
    pub fn set_live_background(&self, path: &std::path::Path) -> Option<AppSnapshot> {
        let v = crate::pictures::version_of(path);
        let mut st = self.inner.lock().unwrap();
        let kind = st.layers.slide.item.as_ref().map(|i| i.kind);
        if !matches!(kind, Some(ServiceItemKind::Song | ServiceItemKind::Bible | ServiceItemKind::Custom)) {
            return None;
        }
        st.layers.slide.background = Some(LiveBackground { v, path: path.to_string_lossy().into_owned() });
        Some(self.commit(&mut st))
    }

    pub fn reset_live_background(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.layers.slide.background = None;
        self.commit(&mut st)
    }

    /// The file of the replaced background, if it is still the one the page asks for.
    pub fn live_background_file(&self, v: &str) -> Option<PathBuf> {
        let st = self.inner.lock().unwrap();
        st.layers.slide.background.as_ref().filter(|b| b.v == v).map(|b| PathBuf::from(&b.path))
    }

    /// Change settings that may give the live item another theme: that theme then comes with its
    /// own background, as in OpenLP.
    fn with_live_theme_check(&self, st: &mut InnerState, change: impl FnOnce(&mut InnerState)) {
        let theme = |st: &InnerState| {
            st.layers.slide.background.as_ref()?;
            Some(self.resolve_theme(st.layers.slide.item.as_ref(), &st.settings).map(|t| t.name))
        };
        let before = theme(st);
        change(st);
        if theme(st) != before {
            st.layers.slide.background = None;
        }
    }

    pub fn set_mask(&self, mode: MaskMode) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.layers.mask = mode;
        st.mask_chosen();
        self.commit(&mut st)
    }

    pub fn clear_layer(&self, layer: &str) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        match layer {
            "text" => {
                st.layers.mask = MaskMode::ClearText;
                st.mask_chosen();
            }
            "media" => {
                st.layers.media = MediaLayer::default();
                st.layers.slide.background = None;
                self.background_audio_for.lock().unwrap().take();
                self.stop_mpv_async();
            }
            "props" => {
                st.layers.props.logo_visible = false;
                st.layers.props.countdown_target = None;
                st.layers.props.alert_text = None;
            }
            "all" => {
                self.push_undo_all(&mut st);
                st.layers.slide = SlideLayer::default();
                st.layers.props.logo_visible = false;
                st.layers.props.countdown_target = None;
                st.layers.props.alert_text = None;
                st.layers.mask = MaskMode::Black;
                self.background_audio_for.lock().unwrap().take();
                self.stop_mpv_async();
            }
            _ => {}
        }
        self.repaginate_active_bibles(&mut st);
        self.commit(&mut st)
    }

    pub fn update_media_layer(&self, media: MediaLayer) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.layers.media = media;
        self.commit(&mut st)
    }

    pub fn update_props(&self, props: PropsLayer) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.layers.props = props;
        self.commit(&mut st)
    }

    pub fn update_stage(&self, stage: StageState) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.stage = stage;
        self.commit(&mut st)
    }

    pub fn set_song_usage_tracking(&self, enabled: bool) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.settings.song_usage_tracking = enabled;
        st.settings_dirty = true;
        self.commit(&mut st)
    }

    /// In dual-Bible mode, give a stepped-to verse its second-version text too.
    fn attach_second_version(&self, from: &crate::model::BibleVerseRef, slide: &mut crate::model::Slide) {
        let Some(second_id) = from.second_bible_id.clone() else {
            return;
        };
        if let Some(m) = slide.bible_meta.as_mut() {
            m.second_bible_id = Some(second_id);
            let m = m.clone();
            slide.second_text = Some(self.db.bibles.second_text_for(&m).unwrap_or_default());
        }
    }

    /// Re-flow a Bible item for the current theme/layout from the exact verses it already
    /// shows, so a passage never gains or loses verses when settings change.
    fn repaginate_bible_item(&self, item: &mut ServiceItem, settings: &AppSettings) {
        if item.kind != ServiceItemKind::Bible {
            return;
        }
        let Some(bible_id) = item
            .slides
            .iter()
            .find_map(|s| s.bible_meta.as_ref().map(|m| m.bible_id.clone()))
        else {
            return;
        };
        let keys = crate::db::bibles::item_verse_keys(item);
        if keys.is_empty() {
            return;
        }
        let second_id = if settings.bible_display_second {
            item.slides
                .iter()
                .find_map(|s| s.bible_meta.as_ref().and_then(|m| m.second_bible_id.clone()))
        } else {
            None
        };
        let theme = self.resolve_theme(Some(item), settings);
        let metrics = crate::db::bibles::SlideBoxMetrics::from_theme_and_settings(
            theme.as_ref(),
            settings,
        );
        if let Ok(Some(fresh)) = self.db.bibles.passage_from_keys_dual(
            &bible_id,
            second_id.as_deref(),
            &keys,
            settings.bible_layout_style,
            &metrics,
        ) {
            item.slides = fresh.slides;
            item.title = fresh.title;
        }
    }

    fn repaginate_active_bibles(&self, st: &mut InnerState) {
        let settings = st.settings.clone();
        if let Some(ref mut item) = st.layers.slide.item {
            self.repaginate_bible_item(item, &settings);
            st.layers.slide.slide_index = st
                .layers
                .slide
                .slide_index
                .min(item.slides.len().saturating_sub(1));
        }
        if let Some(ref mut item) = st.preview.item {
            self.repaginate_bible_item(item, &settings);
            st.preview.slide_index = st
                .preview
                .slide_index
                .min(item.slides.len().saturating_sub(1));
        }
        for item in &mut st.service {
            self.repaginate_bible_item(item, &settings);
        }
        InnerState::each_remembered(&mut st.undo_stack, &mut st.interrupted, |i| self.repaginate_bible_item(i, &settings));
        st.history.layout_changed();
    }

    /// A media item going Live starts playing in mpv (OpenLP's media items play when sent live).
    /// Like OpenLP: a song's linked audio starts when the song goes live and stops when another
    /// item does, and any playing video stops whenever another item goes live (even if started
    /// directly via `/api/mpv/play`, so a video can never stay stuck over slides). Only manual
    /// audio-only playback continues across slide changes.
    fn background_audio_on_live(&self, item: &ServiceItem, settings: &AppSettings) {
        let mut playing_for = self.background_audio_for.lock().unwrap();
        if playing_for.as_deref() == Some(item.id.as_str()) {
            return;
        }
        let was_playing = playing_for.take().is_some();
        let playing_video = self.mpv.is_playing_video();
        if item.kind == ServiceItemKind::Media {
            // It replaces the playback itself (start_media_if_needed).
            *playing_for = Some(item.id.clone());
        } else if !item.background_audio.is_empty() {
            *playing_for = Some(item.id.clone());
            self.spawn_tracks(item.background_audio.clone(), settings.background_audio_paused, settings.effective_video_screen());
        } else if was_playing || playing_video {
            self.stop_mpv_async();
        }
    }

    // Each takes its number (`ask_for`) here, with the state locked, so the last thing the operator
    // did wins whichever task runs first.
    fn stop_mpv_async(&self) {
        let mpv = Arc::clone(&self.mpv);
        let request = mpv.ask_for();
        let me = self.me.clone();
        tokio::spawn(async move {
            let _ = mpv.stop(request).await;
            if let Some(state) = me.upgrade() {
                state.broadcast_now();
            }
        });
    }

    /// Something was started by hand (the Media tab): it plays on when the next item goes live.
    pub fn media_started_by_hand(&self) {
        self.background_audio_for.lock().unwrap().take();
    }

    fn spawn_tracks(&self, tracks: Vec<String>, paused: bool, screen: u32) {
        let mpv = Arc::clone(&self.mpv);
        let request = mpv.ask_to_play(true);
        let me = self.me.clone();
        tokio::spawn(async move {
            if let Err(e) = mpv.play_tracks(request, &tracks, paused, screen).await {
                tracing::warn!("Could not play the song's audio: {e}");
            }
            if let Some(state) = me.upgrade() {
                state.broadcast_now();
            }
        });
    }

    /// "Play" for the live item after it was stopped: its video or audio, or the song's own audio.
    pub fn replay_live_media(&self) -> bool {
        let st = self.inner.lock().unwrap();
        let has = |i: &&ServiceItem| i.kind == ServiceItemKind::Media || !i.background_audio.is_empty();
        let Some(item) = st.layers.slide.item.as_ref().filter(has) else {
            return false;
        };
        let screen = st.settings.effective_video_screen();
        *self.background_audio_for.lock().unwrap() = Some(item.id.clone());
        if item.kind == ServiceItemKind::Media {
            self.start_media_if_needed(item, screen);
        } else {
            self.spawn_tracks(item.background_audio.clone(), false, screen);
        }
        true
    }

    /// Loop was switched in the player: the live video or audio does so until it is sent live again.
    pub fn live_media_loops(&self, repeat: bool) {
        let mut st = self.inner.lock().unwrap();
        let mpv = self.mpv.status();
        if let Some(item) = st.layers.slide.item.as_mut().filter(|i| i.kind == ServiceItemKind::Media)
            && (!mpv.playing || mpv.file == item.media_path)
        {
            item.play.repeat = repeat;
        }
    }

    fn start_media_if_needed(&self, item: &ServiceItem, screen: u32) {
        if item.kind != ServiceItemKind::Media {
            return;
        }
        if let Some(path) = item.media_path.clone().filter(|p| !p.is_empty()) {
            let mpv = Arc::clone(&self.mpv);
            let (loop_file, audio_only) = (item.play.repeat, item.sound_only());
            let request = mpv.ask_to_play(audio_only);
            let me = self.me.clone();
            tokio::spawn(async move {
                if let Err(e) = mpv.play(request, &path, loop_file, audio_only, screen).await {
                    tracing::warn!("Could not play {}: {}", path, e);
                }
                // The live change went out before mpv started: tell every console it's playing.
                if let Some(state) = me.upgrade() {
                    state.broadcast_now();
                }
            });
        }
    }

    /// Show an alert on the projector (OpenLP Alerts). It clears itself after the configured
    /// timeout; `None` clears it now.
    pub fn show_alert(self: &Arc<Self>, text: Option<String>) -> AppSnapshot {
        use std::sync::atomic::Ordering;
        let seq = self.alert_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let (snap, timeout) = {
            let mut st = self.inner.lock().unwrap();
            st.layers.props.alert_text = text.clone().filter(|t| !t.trim().is_empty());
            (self.commit(&mut st), st.settings.alert_timeout_secs)
        };
        if text.is_some() && timeout > 0 {
            let me = Arc::clone(self);
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(timeout)).await;
                if me.alert_seq.load(Ordering::SeqCst) == seq {
                    let mut st = me.inner.lock().unwrap();
                    st.layers.props.alert_text = None;
                    me.commit(&mut st);
                }
            });
        }
        snap
    }

    /// The service was saved to a file.
    pub fn mark_service_saved(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.history.mark_saved();
        self.commit(&mut st)
    }

    /// A theme was renamed: follow it everywhere the old name was used.
    pub fn theme_renamed(&self, old: &str, new: &str) {
        let _ = self.db.songs.rename_theme_refs(old, new);
        let _ = self.db.custom.rename_theme_refs(old, new);
        let mut st = self.inner.lock().unwrap();
        let mut settings_changed = false;
        let rename = |slot: &mut Option<String>| -> bool {
            if slot.as_deref() == Some(old) {
                *slot = Some(new.to_string());
                true
            } else {
                false
            }
        };
        settings_changed |= rename(&mut st.settings.default_theme);
        settings_changed |= rename(&mut st.settings.bible_theme);
        if settings_changed {
            st.settings_dirty = true;
        }
        if let Some(item) = st.layers.slide.item.as_mut() {
            rename(&mut item.theme_name);
        }
        if let Some(item) = st.preview.item.as_mut() {
            rename(&mut item.theme_name);
        }
        for item in &mut st.service {
            rename(&mut item.theme_name);
        }
        let InnerState { undo_stack, interrupted, .. } = &mut *st;
        InnerState::each_remembered(undo_stack, interrupted, |i| {
            rename(&mut i.theme_name);
        });
        st.history.theme_renamed(old, new);
        self.commit(&mut st);
    }

    pub fn set_default_theme(&self, theme_name: Option<String>) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        self.with_live_theme_check(&mut st, |st| st.settings.default_theme = theme_name.filter(|s| !s.trim().is_empty()));
        st.settings_dirty = true;
        self.repaginate_active_bibles(&mut st);
        self.commit(&mut st)
    }

    pub fn set_all_caps(&self, all_caps: bool) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.settings.all_caps = all_caps;
        st.settings_dirty = true;
        self.repaginate_active_bibles(&mut st);
        self.commit(&mut st)
    }

    pub fn get_settings(&self) -> AppSettings {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn update_settings(&self, settings: AppSettings) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        self.apply_settings(&mut st, settings)
    }

    /// On a first start the console speaks the language of the system it is on. Only the first page
    /// opened decides; after that it is the user's choice in Settings.
    pub fn set_first_language(&self, language: &str) {
        if self.language_open.swap(false, std::sync::atomic::Ordering::SeqCst) {
            let settings = AppSettings { language: language.into(), ..self.get_settings() };
            self.update_settings(settings);
        }
    }

    /// Change only the fields in `changes`. Two consoles that save at the same moment (or a
    /// console that hasn't heard of the other's change yet) don't undo each other's work, as they
    /// would by sending all the settings back.
    pub fn patch_settings(&self, changes: serde_json::Map<String, serde_json::Value>) -> Result<AppSnapshot, serde_json::Error> {
        let mut st = self.inner.lock().unwrap();
        let mut all = serde_json::to_value(&st.settings)?;
        if let Some(all) = all.as_object_mut() {
            all.extend(changes);
        }
        let settings = serde_json::from_value(all)?;
        Ok(self.apply_settings(&mut st, settings))
    }

    fn apply_settings(&self, st: &mut InnerState, settings: AppSettings) -> AppSnapshot {
        self.language_open.store(false, std::sync::atomic::Ordering::SeqCst);
        st.stage.show_chords = settings.stage_show_chords;
        self.db.bibles.set_preferred(settings.default_bible_id.clone());
        self.db.bibles.set_ui_language(&settings.language);
        // The OBS text folder is changed only by set_obs_text_folder (local console only).
        let mut settings = settings;
        settings.obs_text_folder = st.settings.obs_text_folder.clone();
        // So are the backup settings (set_backup_settings, local console only).
        settings.backup = st.settings.backup.clone();
        // And the audio output (set_audio_device, local console only).
        settings.audio_device = st.settings.audio_device.clone();
        settings.audio_device_description = st.settings.audio_device_description.clone();
        settings.within_limits();
        self.mpv.prefer_decoding(settings.video_decoding);
        // Logo image filename is managed via /api/settings/logo.
        settings.logo_image = st.settings.logo_image.clone();
        if !st.auto_loop.enabled {
            st.auto_loop.interval_secs = settings.default_loop_interval_secs.clamp(1, 180);
        }
        self.with_live_theme_check(st, |st| st.settings = settings);
        st.settings_dirty = true;
        self.repaginate_active_bibles(st);
        self.commit(st)
    }

    pub fn set_logo_image(&self, filename: Option<String>) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.settings.logo_image = filename;
        st.settings_dirty = true;
        self.commit(&mut st)
    }

    /// Where the OBS text files go (`None` = the default folder). Only for the console on this
    /// computer: the API route checks that.
    pub fn set_obs_text_folder(&self, folder: Option<String>) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.settings.obs_text_folder = folder.filter(|f| !f.trim().is_empty());
        st.settings_dirty = true;
        self.commit(&mut st)
    }

    /// The audio output for videos and song audio (mpv's device name, "auto" = the system
    /// default) and its description. Only for the console on this computer: the API route
    /// checks that, and then sends it to a running mpv.
    pub fn set_audio_device(&self, name: &str, description: &str) -> AppSnapshot {
        let name = name.trim();
        let name = if name.is_empty() { crate::mpv::AUTO_DEVICE } else { name };
        let description = if name == crate::mpv::AUTO_DEVICE { "" } else { description.trim() };
        self.mpv.prefer_audio_device(name, description);
        let mut st = self.inner.lock().unwrap();
        st.settings.audio_device = name.to_string();
        st.settings.audio_device_description = description.to_string();
        st.settings_dirty = true;
        self.commit(&mut st)
    }

    /// The backup settings (folder, how many to keep, on/off). Only for the console on this
    /// computer: the API route checks that.
    pub fn set_backup_settings(&self, backup: crate::backup::BackupSettings) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.settings.backup = backup;
        st.settings_dirty = true;
        self.commit(&mut st)
    }

    pub fn refresh_song_everywhere(&self, song_id: i64) -> AppSnapshot {
        let settings = self.get_settings();
        let fresh = self.db.songs.get_service_item_with_opts(song_id, settings.song_add_first_slide, &settings.ccli_number).ok().flatten();
        let mut st = self.inner.lock().unwrap();
        let Some(f) = fresh.filter(|_| st.settings.update_service_on_song_edit) else { return self.build_snapshot(&st) };
        // The verse that is on stays on when the verses change places.
        let refresh = |item: &mut ServiceItem, at: &mut usize| {
            if item.kind == ServiceItemKind::Song && item.source_id == Some(song_id) {
                item.title = f.title.clone();
                item.theme_name = f.theme_name.clone();
                if !item.own_words {
                    *at = own_words::same_verse(*at, &item.slides, &f.slides);
                    item.slides = f.slides.clone();
                }
            }
        };
        let InnerState { layers, preview, service, history, undo_stack, interrupted, .. } = &mut *st;
        for shown in [preview, &mut layers.slide] {
            if let Some(item) = shown.item.as_mut() {
                refresh(item, &mut shown.slide_index);
            }
        }
        service.iter_mut().chain(history.items_mut()).for_each(|i| refresh(i, &mut 0));
        InnerState::each_remembered_slide(undo_stack, interrupted, refresh);
        self.commit(&mut st)
    }

    /// After a song's linked audio was edited: the service, Preview and Live (and what Undo brings
    /// back) name its files as they are now. What is playing plays on. With "Update service from song edit" off they keep their
    /// own list, less the files that are gone.
    pub fn refresh_song_audio(&self, song_id: i64) {
        let Some(fresh) = self.db.songs.get_service_item(song_id).ok().flatten().map(|i| i.background_audio) else { return };
        let mut st = self.inner.lock().unwrap();
        let follow = st.settings.update_service_on_song_edit;
        let InnerState { layers, preview, service, history, undo_stack, interrupted, .. } = &mut *st;
        let mut changed = false;
        let mut refresh = |item: &mut ServiceItem| {
            if item.kind != ServiceItemKind::Song || item.source_id != Some(song_id) {
                return;
            }
            let mut now = if follow { fresh.clone() } else { item.background_audio.clone() };
            if !follow {
                now.retain(|p| std::path::Path::new(p).exists());
            }
            if now != item.background_audio {
                item.background_audio = now;
                changed = true;
            }
        };
        layers.slide.item.iter_mut().chain(preview.item.iter_mut()).chain(service.iter_mut()).chain(history.items_mut()).for_each(&mut refresh);
        InnerState::each_remembered(undo_stack, interrupted, refresh);
        if changed {
            self.commit(&mut st);
        }
    }

    /// OpenLP's live controller: a new item going live stops "Play Slides"; an item with its
    /// own "Auto play slides" (service item menu) starts it with its delay. Going live again
    /// with the same item (a slide change) leaves the timer alone.
    fn auto_play_on_live(&self, st: &mut InnerState, item: &ServiceItem) {
        if st.layers.slide.item.as_ref().is_some_and(|cur| cur.id == item.id) {
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        let (enabled, once) = match item.auto_play.mode {
            AutoPlayMode::Off => (false, false),
            AutoPlayMode::Loop => (true, false),
            AutoPlayMode::Once => (true, true),
        };
        if !enabled && !st.auto_loop.enabled {
            return;
        }
        let secs = if item.auto_play.interval_secs > 0 { item.auto_play.interval_secs } else { st.auto_loop.interval_secs };
        let secs = secs.clamp(1, 180);
        me.restart_loop_task(enabled, secs);
        st.auto_loop = LoopState { enabled, interval_secs: secs, once };
    }

    fn restart_loop_task(self: &Arc<Self>, enabled: bool, secs: u64) {
        let mut task_guard = self.loop_task.lock().unwrap();
        if let Some(handle) = task_guard.take() {
            handle.abort();
        }
        if enabled {
            let state = Arc::clone(self);
            let handle = tokio::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(secs));
                ticker.tick().await; // skip immediate first tick
                loop {
                    ticker.tick().await;
                    if !state.live_advance_wrap() {
                        break;
                    }
                }
            });
            *task_guard = Some(handle);
        }
    }

    /// Start or stop auto-advancing Live slides: in a loop back to slide 0 (announcements), or
    /// `once` up to the last slide (OpenLP's "Play Slides in Loop" / "Play Slides to End").
    pub fn set_auto_loop(self: &Arc<Self>, enabled: bool, interval_secs: u64, once: bool) -> AppSnapshot {
        let secs = interval_secs.clamp(1, 180);
        self.restart_loop_task(enabled, secs);
        let mut st = self.inner.lock().unwrap();
        st.auto_loop = LoopState {
            enabled,
            interval_secs: secs,
            once,
        };
        self.commit(&mut st)
    }

    /// One "Play Slides" step. Returns false when the timer should stop (end of a "once").
    fn live_advance_wrap(&self) -> bool {
        let mut st = self.inner.lock().unwrap();
        let once = st.auto_loop.once;
        let Some(len) = st.layers.slide.item.as_ref().map(|i| i.slides.len()).filter(|n| *n > 0) else {
            return true;
        };
        let cur = st.layers.slide.slide_index;
        if once && cur + 1 >= len {
            st.auto_loop.enabled = false;
            self.commit(&mut st);
            return false;
        }
        st.layers.slide.slide_index = (cur + 1) % len;
        st.layers.slide.back = false;
        self.commit(&mut st);
        true
    }

    // --- Service Playlist ---

    /// Every change to the list goes through here (or `replace_service`), so it can be undone and
    /// the live mark stays on its row.
    fn change_service(st: &mut InnerState, what: StepKind, title: &str, change: Change) {
        st.history.change(&mut st.service, &mut st.active_service_index, what, title, change);
    }

    /// Another service in place of this one; `saved`: it is as in its file.
    fn replace_service(st: &mut InnerState, what: StepKind, items: Vec<ServiceItem>, saved: bool) {
        // New Service on an empty, untouched one: nothing to undo.
        if !(st.service.is_empty() && items.is_empty() && !st.history.modified()) {
            st.history.replace(&mut st.service, &mut st.active_service_index, what, items, saved);
        }
    }

    /// Undo or redo the last change to the service list. What is live stays as it is.
    pub fn service_undo(&self, redo: bool) -> AppSnapshot {
        let mut guard = self.inner.lock().unwrap();
        let st = &mut *guard;
        let live_id = st.layers.slide.item.as_ref().map(|i| i.id.as_str());
        let (service, active) = (&mut st.service, &mut st.active_service_index);
        let step = if redo { st.history.redo_label() } else { st.history.undo_label() };
        let rows = if redo { st.history.redo(service, active, live_id) } else { st.history.undo(service, active, live_id) };
        let Some(rows) = rows else { return self.build_snapshot(st) };
        for item in st.service.get_mut(rows).unwrap_or_default() {
            self.repaginate_bible_item(item, &st.settings);
        }
        if step.is_some_and(|s| s.what == StepKind::Play) {
            self.follow_play_choices(st);
        }
        self.commit(st)
    }

    /// No two rows have the same id: what is in the service already (added once more from Preview,
    /// or its file opened twice) comes as another item.
    fn own_ids(service: &[ServiceItem], mut items: Vec<ServiceItem>) -> Vec<ServiceItem> {
        let mut seen: std::collections::HashSet<String> = service.iter().map(|i| i.id.clone()).collect();
        for item in &mut items {
            if !seen.insert(item.id.clone()) {
                item.id = uuid::Uuid::new_v4().to_string();
                seen.insert(item.id.clone());
            }
        }
        items
    }

    pub fn service_add(&self, item: ServiceItem) -> AppSnapshot {
        self.service_insert(usize::MAX, item)
    }

    pub fn service_insert(&self, index: usize, item: ServiceItem) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        Self::record_recent_passage(&mut st, &item);
        let at = index.min(st.service.len());
        let title = item.title.clone();
        let item = Self::own_ids(&st.service, vec![item]).remove(0);
        Self::change_service(&mut st, StepKind::Add, &title, Change::Splice { at, len: 0, items: vec![item] });
        self.commit(&mut st)
    }

    pub fn apply_theme_to_target(
        &self,
        target: &str,
        row: Option<Row>,
        theme_name: Option<String>,
    ) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        let cleaned = theme_name.filter(|s| !s.trim().is_empty());
        match target {
            "live" => {
                if let Some(ref mut item) = st.layers.slide.item {
                    item.theme_name = cleaned;
                    st.layers.slide.background = None;
                }
            }
            "preview" => {
                if let Some(ref mut item) = st.preview.item {
                    item.theme_name = cleaned;
                }
            }
            "service" => {
                if let Some((at, item)) = row.and_then(|r| r.find(&st.service)).map(|at| (at, &st.service[at])) {
                    if item.theme_name != cleaned {
                        let title = item.title.clone();
                        Self::change_service(&mut st, StepKind::Theme, &title, Change::Theme { at, theme: cleaned });
                    }
                }
            }
            _ => {}
        }
        self.repaginate_active_bibles(&mut st);
        self.commit(&mut st)
    }

    pub fn service_remove(&self, row: impl Into<Row>) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(index) = row.into().find(&st.service) {
            let title = st.service[index].title.clone();
            Self::change_service(&mut st, StepKind::Remove, &title, Change::Splice { at: index, len: 1, items: Vec::new() });
        }
        self.commit(&mut st)
    }

    pub fn service_move(&self, row: impl Into<Row>, to: usize) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(from) = row.into().find(&st.service).filter(|from| to < st.service.len() && *from != to) {
            let title = st.service[from].title.clone();
            Self::change_service(&mut st, StepKind::Move, &title, Change::Move { from, to });
        }
        self.commit(&mut st)
    }

    pub fn service_clear(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        Self::replace_service(&mut st, StepKind::New, Vec::new(), true);
        self.commit(&mut st)
    }

    /// Items from a file or Planning Center (`what`): the service (clean, as in the file), or
    /// more at the end of this one (which modifies it).
    pub fn service_replace_or_append(&self, items: Vec<ServiceItem>, replace: bool, what: StepKind) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if replace {
            Self::replace_service(&mut st, what, Self::own_ids(&[], items), true);
        } else if !items.is_empty() {
            let at = st.service.len();
            let items = Self::own_ids(&st.service, items);
            Self::change_service(&mut st, what, "", Change::Splice { at, len: 0, items });
        }
        self.commit(&mut st)
    }

    /// A new service from a template: it is in no file yet, so it counts as unsaved.
    pub fn service_from_template(&self, items: Vec<ServiceItem>) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        Self::replace_service(&mut st, StepKind::Template, items, false);
        self.commit(&mut st)
    }

    pub fn service_set_notes(&self, row: impl Into<Row>, notes: String) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(index) = row.into().find(&st.service).filter(|at| st.service[*at].notes != notes) {
            let title = st.service[index].title.clone();
            Self::change_service(&mut st, StepKind::Note, &title, Change::Notes { at: index, notes });
        }
        self.commit(&mut st)
    }

    /// Web page item `id` becomes `new` (which keeps its place, id, note and theme) in the service,
    /// Preview and Live.
    pub fn change_web_item(&self, id: &str, new: ServiceItem) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        let is_it = |i: &ServiceItem| i.id == id && i.kind == ServiceItemKind::Web;
        let changed = |old: &ServiceItem| ServiceItem {
            id: old.id.clone(),
            notes: old.notes.clone(),
            theme_name: old.theme_name.clone(),
            auto_play: old.auto_play.clone(),
            ..new.clone()
        };
        if let Some(at) = st.service.iter().position(is_it) {
            let item = changed(&st.service[at]);
            Self::change_service(&mut st, StepKind::Edit, &new.title, Change::Item { at, item: Box::new(item) });
        }
        let change = |item: &mut ServiceItem| {
            if is_it(item) {
                *item = changed(item);
            }
        };
        let InnerState { preview, layers, undo_stack, interrupted, .. } = &mut *st;
        [&mut preview.item, &mut layers.slide.item].into_iter().flatten().for_each(change);
        InnerState::each_remembered(undo_stack, interrupted, change);
        self.commit(&mut st)
    }

    /// OpenLP's "Auto play slides" for a service item (Loop / Once / delay).
    pub fn service_set_auto_play(&self, row: impl Into<Row>, auto_play: AutoPlay) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(index) = row.into().find(&st.service).filter(|at| st.service[*at].auto_play != auto_play) {
            let title = st.service[index].title.clone();
            Self::change_service(&mut st, StepKind::AutoPlay, &title, Change::AutoPlay { at: index, auto_play });
        }
        self.commit(&mut st)
    }

    /// "Audio only" and "Loop" for a video or audio in the service.
    pub fn service_set_play(&self, row: impl Into<Row>, play: PlayChoices) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        let is_it = |i: &ServiceItem| i.kind == ServiceItemKind::Media && i.play != play;
        if let Some(index) = row.into().find(&st.service).filter(|at| is_it(&st.service[*at])) {
            let title = st.service[index].title.clone();
            Self::change_service(&mut st, StepKind::Play, &title, Change::Play { at: index, play });
            self.follow_play_choices(&mut st);
        }
        self.commit(&mut st)
    }

    /// The service's videos in Preview, in Live and in what "Undo live" brings back are to be played
    /// as it now says there: a video that is only to be heard must not show its picture from a copy.
    fn follow_play_choices(&self, st: &mut InnerState) {
        let InnerState { service, preview, layers, undo_stack, interrupted, .. } = st;
        let change = |copy: &mut ServiceItem| {
            let copy = Some(copy).filter(|i| i.kind == ServiceItemKind::Media)?;
            let play = service.iter().find(|i| i.id == copy.id).map(|i| i.play).filter(|p| *p != copy.play)?;
            copy.play = play;
            Some(copy.clone())
        };
        preview.item.as_mut().map(change);
        InnerState::each_remembered(undo_stack, interrupted, |i| drop(change(i)));
        if let Some(live) = layers.slide.item.as_mut().and_then(change) {
            let mpv = Arc::clone(&self.mpv);
            tokio::spawn(async move {
                mpv.change_choices(live.media_path.as_deref().unwrap_or_default(), live.play.repeat, live.sound_only()).await;
            });
        }
    }

    /// A picture shown by an item in the service, Preview or Live (so it may be served).
    pub fn uses_picture(&self, path: &str) -> bool {
        let st = self.inner.lock().unwrap();
        let has = |i: &ServiceItem| i.slides.iter().any(|s| s.image.as_deref() == Some(path));
        st.service.iter().any(has)
            || st.preview.item.as_ref().is_some_and(has)
            || st.layers.slide.item.as_ref().is_some_and(has)
    }

    pub fn service_select(&self, row: impl Into<Row>, live: bool) -> AppSnapshot {
        let found = {
            let st = self.inner.lock().unwrap();
            row.into().find(&st.service).map(|at| st.service[at].clone())
        };
        if let Some(item) = found {
            if live {
                self.go_live(item, 0)
            } else {
                self.set_preview(item, 0)
            }
        } else {
            self.snapshot()
        }
    }

    /// Item `id` gets these words, wherever it is (src/own_words.rs). `had`: its words as they were
    /// read; another console may have changed them since.
    pub fn change_words(&self, id: &str, had: &[String], words: &[Words]) -> Result<AppSnapshot, StatusCode> {
        let mut st = self.inner.lock().unwrap();
        st.item(id).filter(|i| own_words::can_have(i)).ok_or(StatusCode::NOT_FOUND)?;
        // After Ctrl+U in the service, Live still has the other words: the ones that were read.
        let read = |i: &&ServiceItem| i.id == id && i.slides.iter().map(|s| &s.raw_text).eq(had);
        let base = st.service.iter().chain(&st.preview.item).chain(&st.layers.slide.item).find(read).ok_or(StatusCode::CONFLICT)?.slides.clone();
        let (from, slides): (Vec<usize>, Vec<Slide>) = own_words::changed(&base, words).ok_or(StatusCode::BAD_REQUEST)?.into_iter().unzip();
        if slides == base {
            return Ok(self.build_snapshot(&st));
        }
        Ok(self.put_words(&mut st, id, &slides, true, |at, old| if old == base { own_words::follow(at, &from) } else { own_words::same_verse(at, old, &slides) }))
    }

    /// Item `id` as it is in the library again.
    pub fn library_words(&self, id: &str) -> Result<AppSnapshot, StatusCode> {
        let (kind, source, settings) = {
            let st = self.inner.lock().unwrap();
            let item = st.item(id).ok_or(StatusCode::NOT_FOUND)?;
            (item.kind, item.source_id.ok_or(StatusCode::NOT_FOUND)?, st.settings.clone())
        };
        let fresh = match kind {
            ServiceItemKind::Song => self.db.songs.get_service_item_with_opts(source, settings.song_add_first_slide, &settings.ccli_number),
            ServiceItemKind::Custom => self.db.custom.get_service_item(source),
            _ => Ok(None),
        };
        let slides = fresh.ok().flatten().ok_or(StatusCode::NOT_FOUND)?.slides;
        let mut st = self.inner.lock().unwrap();
        st.item(id).ok_or(StatusCode::NOT_FOUND)?;
        Ok(self.put_words(&mut st, id, &slides, false, |at, old| own_words::same_verse(at, old, &slides)))
    }

    /// `place`: where the slide that was at this place among the old ones is now.
    fn put_words(&self, st: &mut InnerState, id: &str, slides: &[Slide], own: bool, place: impl Fn(usize, &[Slide]) -> usize) -> AppSnapshot {
        let change = |item: &mut ServiceItem, at: &mut usize| {
            if item.id == id {
                *at = place(*at, &item.slides);
                (item.slides, item.own_words) = (slides.to_vec(), own);
            }
        };
        if let Some(at) = st.service.iter().position(|i| i.id == id) {
            let mut item = st.service[at].clone();
            change(&mut item, &mut 0);
            let title = item.title.clone();
            Self::change_service(st, StepKind::Edit, &title, Change::Item { at, item: Box::new(item) });
        }
        let InnerState { preview, layers, undo_stack, interrupted, .. } = &mut *st;
        for shown in [preview, &mut layers.slide] {
            if let Some(item) = shown.item.as_mut() {
                change(item, &mut shown.slide_index);
            }
        }
        InnerState::each_remembered_slide(undo_stack, interrupted, change);
        self.commit(st)
    }

    pub fn create_macro(
        &self,
        name: String,
        color: String,
        actions: Vec<MacroAction>,
    ) -> Result<AppSnapshot, String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Macro name cannot be empty".into());
        }
        let color = sanitize_macro_color(&color);
        let id = format!("m-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let mut st = self.inner.lock().unwrap();
        st.macros.push(MacroDef { id, name, color, actions });
        Ok(self.commit(&mut st))
    }

    pub fn update_macro(
        &self,
        id: &str,
        name: String,
        color: String,
        actions: Vec<MacroAction>,
    ) -> Result<AppSnapshot, String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Macro name cannot be empty".into());
        }
        let color = sanitize_macro_color(&color);
        let mut st = self.inner.lock().unwrap();
        let Some(m) = st.macros.iter_mut().find(|m| m.id == id) else {
            return Err("Macro not found".into());
        };
        m.name = name;
        m.color = color;
        m.actions = actions;
        Ok(self.commit(&mut st))
    }

    pub fn delete_macro(&self, id: &str) -> Result<AppSnapshot, String> {
        let mut st = self.inner.lock().unwrap();
        let Some(pos) = st.macros.iter().position(|m| m.id == id) else {
            return Err("Macro not found".into());
        };
        st.macros.remove(pos);
        Ok(self.commit(&mut st))
    }

    pub fn reset_macros(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.macros = default_macros();
        self.commit(&mut st)
    }

    /// The services opened last, newest first. They name folders on this computer, so they are not
    /// part of the state sent to every phone and screen.
    pub fn recent_services(&self) -> Vec<RecentService> {
        self.inner.lock().unwrap().recent_services.clone()
    }

    pub fn record_recent_service(&self, path: &str) -> AppSnapshot {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return self.snapshot();
        }
        let name = std::path::Path::new(trimmed)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(trimmed)
            .to_string();
        let rec = RecentService {
            path: trimmed.to_string(),
            name,
            opened_at: chrono::Utc::now().to_rfc3339(),
        };
        let mut st = self.inner.lock().unwrap();
        st.recent_services.retain(|r| r.path != rec.path);
        st.recent_services.insert(0, rec);
        st.recent_services.truncate(MAX_RECENT_SERVICES);
        self.commit(&mut st)
    }

    pub fn clear_recent_services(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        st.recent_services.clear();
        self.commit(&mut st)
    }

    /// Execute a Macro (supports both instant layer transitions and async mpv fades).
    pub async fn run_macro(&self, macro_id: &str) -> AppSnapshot {
        let actions = {
            let st = self.inner.lock().unwrap();
            st.macros
                .iter()
                .find(|m| m.id == macro_id)
                .map(|m| m.actions.clone())
                .unwrap_or_default()
        };

        for action in actions {
            match action {
                MacroAction::SetMask { mode } => {
                    self.set_mask(mode);
                }
                MacroAction::ClearText => {
                    self.clear_layer("text");
                }
                MacroAction::ClearMedia => {
                    self.clear_layer("media");
                }
                MacroAction::ClearProps => {
                    self.clear_layer("props");
                }
                MacroAction::ClearAll => {
                    self.clear_layer("all");
                }
                MacroAction::SetBackground { kind, value, dim } => {
                    let mut st = self.inner.lock().unwrap();
                    st.layers.media.kind = kind;
                    st.layers.media.value = value;
                    st.layers.media.dim = (dim as f32) / 100.0;
                    self.commit(&mut st);
                }
                MacroAction::SetLogo { visible } => {
                    let mut st = self.inner.lock().unwrap();
                    st.layers.props.logo_visible = visible;
                    self.commit(&mut st);
                }
                MacroAction::ClearCountdown => {
                    let mut st = self.inner.lock().unwrap();
                    st.layers.props.countdown_target = None;
                    self.commit(&mut st);
                }
                MacroAction::MpvFadeOut { duration_ms } => {
                    let _ = self.mpv.fade_out(duration_ms).await;
                    self.broadcast_now();
                }
                MacroAction::MpvFadeIn {
                    duration_ms,
                    target_volume,
                } => {
                    let _ = self.mpv.fade_in(duration_ms, target_volume as f64).await;
                    self.broadcast_now();
                }
                MacroAction::MpvStop => {
                    let _ = self.mpv.stop(self.mpv.ask_for()).await;
                    self.broadcast_now();
                }
            }
        }
        self.snapshot()
    }

    pub fn broadcast_now(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        self.commit(&mut st)
    }
}

fn sanitize_macro_color(color: &str) -> String {
    let trimmed = color.trim();
    let valid_hex = trimmed.starts_with('#')
        && matches!(trimmed.len(), 4 | 7)
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit());
    if valid_hex {
        trimmed.to_string()
    } else {
        "#3b82f6".to_string()
    }
}

fn default_macros() -> Vec<MacroDef> {
    vec![
        MacroDef {
            id: "start-worship".to_string(),
            name: "Start Worship".to_string(),
            color: "#3b82f6".to_string(),
            actions: vec![
                MacroAction::MpvFadeOut { duration_ms: 1500 },
                MacroAction::ClearCountdown,
                MacroAction::SetLogo { visible: false },
                MacroAction::SetBackground {
                    kind: BackgroundKind::Gradient,
                    value: "radial-gradient(ellipse at 30% 20%, #1b2a4a 0%, #0b1020 65%, #05070e 100%)".to_string(),
                    dim: 25,
                },
                MacroAction::SetMask {
                    mode: MaskMode::Normal,
                },
            ],
        },
        MacroDef {
            id: "sermon-mode".to_string(),
            name: "Sermon Mode".to_string(),
            color: "#8b5cf6".to_string(),
            actions: vec![
                MacroAction::SetBackground {
                    kind: BackgroundKind::Gradient,
                    value: "linear-gradient(160deg, #161822 0%, #090b10 100%)".to_string(),
                    dim: 35,
                },
                MacroAction::SetLogo { visible: false },
                MacroAction::SetMask {
                    mode: MaskMode::Normal,
                },
            ],
        },
        MacroDef {
            id: "pre-service".to_string(),
            name: "Pre-Service".to_string(),
            color: "#10b981".to_string(),
            actions: vec![
                MacroAction::ClearText,
                MacroAction::SetLogo { visible: true },
                MacroAction::SetMask {
                    mode: MaskMode::Theme,
                },
            ],
        },
        MacroDef {
            id: "all-clear".to_string(),
            name: "Clear All".to_string(),
            color: "#ef4444".to_string(),
            actions: vec![MacroAction::ClearAll, MacroAction::MpvStop],
        },
    ]
}

/// Where a section key ("V2", "C", "C1") jumps from slide `current`: the first slide of the
/// closest repetition of that section at or before `current` (the one you are in, or the last one
/// sung), unless the very next slide starts a repetition of it: then there. With none before,
/// the first one after. A tag that some slide has exactly is matched exactly; otherwise it
/// matches tags starting with it, so "C" reaches C1 and C2. Tags compare in ASCII upper case.
/// A repetition starts where a matching slide follows a slide with another tag.
pub fn section_jump_target(tags: &[&str], key: &str, current: usize) -> Option<usize> {
    let needle = key.trim().to_ascii_uppercase();
    if needle.is_empty() {
        return None;
    }
    let upper: Vec<String> = tags.iter().map(|t| t.trim().to_ascii_uppercase()).collect();
    let exact = upper.iter().any(|t| *t == needle);
    let hit = |t: &String| if exact { *t == needle } else { t.starts_with(&needle) };
    let starts: Vec<usize> = (0..upper.len())
        .filter(|&i| hit(&upper[i]) && (i == 0 || upper[i - 1] != upper[i]))
        .collect();
    if starts.contains(&(current + 1)) {
        return Some(current + 1);
    }
    starts
        .iter()
        .copied()
        .filter(|&i| i <= current)
        .last()
        .or_else(|| starts.first().copied())
}

#[cfg(test)]
mod tests {
    use super::{PersistedState, StatePersister, default_macros, section_jump_target};
    use crate::model::{AppSettings, LayersState, MaskMode, StageState};

    fn sample_persisted(mask: MaskMode, modified: bool) -> PersistedState {
        let mut layers = LayersState::default();
        layers.mask = mask;
        PersistedState {
            layers,
            service: Vec::new(),
            active_service_index: None,
            stage: StageState::default(),
            macros: default_macros(),
            recent_passages: Vec::new(),
            recent_services: Vec::new(),
            song_usage_tracking: false,
            default_theme: None,
            all_caps: false,
            settings: AppSettings::default(),
            service_modified: modified,
        }
    }

    #[test]
    fn persister_writes_atomically_and_skips_unchanged_settings() {
        let dir = tempfile::tempdir().unwrap();
        let state_file = dir.path().join("openworship_state.json");
        let settings_file = dir.path().join("openworship_settings.json");
        let persister = StatePersister::new(state_file.clone(), settings_file.clone());

        // Slide/state-only change must NOT write openworship_settings.json.
        persister.enqueue(sample_persisted(MaskMode::Black, true), None);
        persister.flush();

        assert!(state_file.exists());
        assert!(!settings_file.exists(), "unchanged settings must not touch disk");
        let saved: PersistedState = serde_json::from_str(&std::fs::read_to_string(&state_file).unwrap()).unwrap();
        assert_eq!(saved.layers.mask, MaskMode::Black);
        assert!(saved.service_modified);
        // No stray .tmp files left behind.
        assert!(!std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));

        // One that was changed by hand is brought within the limits.
        let mut wild = AppSettings { transition_ms: 9_000_000, fade_out_secs: 900, ..AppSettings::default() };
        wild.within_limits();
        assert_eq!((wild.transition_ms, wild.fade_out_secs), (3000, 10));

        // Settings change writes openworship_settings.json atomically.
        let mut s = AppSettings::default();
        s.all_caps = true;
        persister.enqueue(sample_persisted(MaskMode::Normal, false), Some(s));
        persister.flush();

        let saved_settings: AppSettings = serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
        assert!(saved_settings.all_caps);
        assert!(!std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn settings_that_could_not_be_written_are_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let settings_file = dir.path().join("openworship_settings.json");
        let persister = StatePersister::new(dir.path().join("openworship_state.json"), settings_file.clone());
        // Something in the way: a folder that isn't empty can't be replaced by a file.
        std::fs::create_dir_all(settings_file.join("x")).unwrap();
        let mut s = AppSettings::default();
        s.all_caps = true;
        persister.enqueue(sample_persisted(MaskMode::Normal, false), Some(s));
        persister.flush();
        assert!(settings_file.is_dir());
        std::fs::remove_dir_all(&settings_file).unwrap();
        // The next slide click has no settings of its own.
        persister.enqueue(sample_persisted(MaskMode::Normal, false), None);
        persister.flush();
        let saved: AppSettings = serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
        assert!(saved.all_caps);
    }

    #[test]
    fn persister_coalesces_rapid_writes_and_preserves_settings() {
        let dir = tempfile::tempdir().unwrap();
        let state_file = dir.path().join("openworship_state.json");
        let settings_file = dir.path().join("openworship_settings.json");
        let persister = StatePersister::new(state_file.clone(), settings_file.clone());

        for i in 0..25 {
            let mut p = sample_persisted(MaskMode::Normal, i % 2 == 0);
            p.active_service_index = Some(i);
            let settings = if i == 7 {
                let mut s = AppSettings::default();
                s.default_theme = Some("SundayTheme".into());
                Some(s)
            } else {
                None
            };
            persister.enqueue(p, settings);
        }
        persister.flush();

        let saved: PersistedState = serde_json::from_str(&std::fs::read_to_string(&state_file).unwrap()).unwrap();
        assert_eq!(saved.active_service_index, Some(24), "final state must win after coalescing");
        let saved_settings: AppSettings = serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
        assert_eq!(saved_settings.default_theme.as_deref(), Some("SundayTheme"), "settings write in the middle of a burst must not be dropped");
    }

    #[test]
    fn section_keys_jump_to_the_nearest_repetition() {
        // 0  1  2  3  4  5  6  7  8  9
        // V1 C1 C1 V2 C1 C1 V3 V3 V3 C1
        let tags = ["V1", "C1", "C1", "V2", "C1", "C1", "V3", "V3", "V3", "C1"];
        assert_eq!(section_jump_target(&tags, "C1", 0), Some(1), "next slide is the chorus");
        assert_eq!(section_jump_target(&tags, "C1", 3), Some(4), "end of V2: next slide is it");
        assert_eq!(section_jump_target(&tags, "c", 6), Some(4), "in V3: the chorus before");
        assert_eq!(section_jump_target(&tags, "C1", 7), Some(4), "2 slides before C1: still back");
        assert_eq!(section_jump_target(&tags, "C1", 8), Some(9), "last slide of V3: on to it");
        assert_eq!(section_jump_target(&tags, "C1", 5), Some(4), "inside a chorus: its start");
        assert_eq!(section_jump_target(&tags, "C1", 9), Some(9));
        assert_eq!(section_jump_target(&tags, "V2", 9), Some(3));
        assert_eq!(section_jump_target(&tags, "V3", 0), Some(6), "none before: the first after");
        assert_eq!(section_jump_target(&tags, "V4", 0), None);
        // Exact before prefix: V1 never lands on V10.
        assert_eq!(section_jump_target(&["V10", "V1"], "V1", 0), Some(1));
        // Prefix: C1 and C2 are both choruses; adjacent different tags are separate repetitions.
        assert_eq!(section_jump_target(&["V1", "C1", "C2", "V2"], "C", 1), Some(2));
    }
}
