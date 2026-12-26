//! AV-booth integrations, all optional and off by default:
//!
//! - control endpoints for Bitfocus Companion / Stream Deck and other scripts
//!   (`/api/control/...`, src/integrations/companion.rs, docs/control-api.md);
//! - OpenLP 3's remote API on its own port (4316), so Companion's OpenLP module works as it
//!   does with OpenLP (src/integrations/openlp_api.rs);
//! - OBS WebSocket v5: switch OBS scenes when a song, Bible passage, video or a blank screen
//!   goes live (src/integrations/obs_ws.rs);
//! - MIDI notes and OSC messages as triggers for the same actions (cargo features `midi` and
//!   `osc`; src/integrations/midi.rs, osc.rs).
//!
//! Every trigger ends in [`perform`], so a Stream Deck button, a MIDI pad, an OSC message and the
//! OpenLP API all do exactly what the console's own buttons do.
//!
//! When a part is off nothing of it runs: no listener, no task, no connection. The settings are
//! kept in `integrations.json` in OpenWorship's own app-data folder (next to auth.json), not in
//! the OpenLP Data folder, because they hold the OBS password and the Data folder gets copied to
//! other computers.

#[cfg(test)]
mod api_tests;
pub mod companion;
pub mod midi;
pub mod obs_ws;
pub mod openlp_api;
pub mod osc;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::model::{AppSnapshot, MaskMode};
use crate::state::AppState;

/// One thing a button, pad or message can do. As JSON: `{"action": "next-slide"}`,
/// `{"action": "item", "n": 3}`, `{"action": "section", "tag": "C"}`,
/// `{"action": "alert", "text": "..."}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum Action {
    /// Next slide of the live item (with OpenLP's wrap / next-item setting, like the console).
    NextSlide,
    PrevSlide,
    /// The next service item goes live.
    NextItem,
    PrevItem,
    /// Service item `n` (counted from 1) goes live.
    Item { n: usize },
    /// Slide `n` (counted from 1) of the live item.
    Slide { n: usize },
    /// A section of the live song: "V1", "C", "B", "P", "I", "E" (as the console's keys).
    Section { tag: String },
    /// Blank the screen to black / to the theme / to the desktop (set, not toggled).
    Blank,
    Theme,
    Desktop,
    /// Show the slide again (unblank).
    Show,
    /// Black screen on, or off again (the console's "." key).
    ToggleBlank,
    ToggleTheme,
    ToggleDesktop,
    /// Hide only the text (the background stays).
    ClearText,
    /// Show an alert on the projector (it clears itself after the alert timeout).
    Alert { text: String },
    ClearAlert,
    /// What is in Preview goes live.
    GoLive,
    /// Back to the slide shown before the last change.
    Undo,
}

/// Every action name, for docs, the settings page and the presets.
pub const ACTION_NAMES: [&str; 19] = [
    "next-slide",
    "prev-slide",
    "next-item",
    "prev-item",
    "item",
    "slide",
    "section",
    "blank",
    "theme",
    "desktop",
    "show",
    "toggle-blank",
    "toggle-theme",
    "toggle-desktop",
    "clear-text",
    "alert",
    "clear-alert",
    "go-live",
    "undo",
];

impl Action {
    /// An action from its name and, for those that need one, an argument (the item or slide
    /// number, the section tag, the alert text). Accepts a few other common spellings
    /// ("next", "previous", "unblank", "black"...). Case and `_` vs `-` don't matter.
    pub fn from_name(name: &str, arg: Option<&str>) -> Option<Action> {
        let name = name.trim().to_ascii_lowercase().replace('_', "-");
        let arg = arg.map(str::trim).filter(|a| !a.is_empty());
        let number = || arg.and_then(|a| a.parse::<f64>().ok()).filter(|n| *n >= 1.0).map(|n| n as usize);
        Some(match name.as_str() {
            "next-slide" | "next" | "slide-next" => Action::NextSlide,
            "prev-slide" | "prev" | "previous" | "previous-slide" | "slide-prev" => Action::PrevSlide,
            "next-item" | "item-next" | "next-service-item" => Action::NextItem,
            "prev-item" | "previous-item" | "item-prev" | "prev-service-item" => Action::PrevItem,
            "item" | "go-to-item" | "goto-item" => Action::Item { n: number()? },
            "slide" | "go-to-slide" | "goto-slide" => Action::Slide { n: number()? },
            "section" | "tag" | "jump" => Action::Section { tag: arg?.to_string() },
            "blank" | "black" => Action::Blank,
            "theme" => Action::Theme,
            "desktop" | "hide" => Action::Desktop,
            "show" | "unblank" => Action::Show,
            "toggle-blank" | "toggle" => Action::ToggleBlank,
            "toggle-theme" => Action::ToggleTheme,
            "toggle-desktop" => Action::ToggleDesktop,
            "clear-text" | "hide-text" => Action::ClearText,
            "alert" => Action::Alert { text: arg?.to_string() },
            "clear-alert" | "alert-clear" => Action::ClearAlert,
            "go-live" | "live" | "preview-to-live" => Action::GoLive,
            "undo" => Action::Undo,
            _ => return None,
        })
    }

    /// The action's name, as in [`ACTION_NAMES`].
    pub fn name(&self) -> &'static str {
        match self {
            Action::NextSlide => "next-slide",
            Action::PrevSlide => "prev-slide",
            Action::NextItem => "next-item",
            Action::PrevItem => "prev-item",
            Action::Item { .. } => "item",
            Action::Slide { .. } => "slide",
            Action::Section { .. } => "section",
            Action::Blank => "blank",
            Action::Theme => "theme",
            Action::Desktop => "desktop",
            Action::Show => "show",
            Action::ToggleBlank => "toggle-blank",
            Action::ToggleTheme => "toggle-theme",
            Action::ToggleDesktop => "toggle-desktop",
            Action::ClearText => "clear-text",
            Action::Alert { .. } => "alert",
            Action::ClearAlert => "clear-alert",
            Action::GoLive => "go-live",
            Action::Undo => "undo",
        }
    }
}

/// Which service item `delta` steps from the live one lands on, like the console's
/// Shift+Down / Shift+Up: from nothing live, forward starts at the first item and back at the
/// last; it stops at the ends. `None`: nowhere to go.
pub fn step_item(active: Option<usize>, len: usize, delta: i64) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let cur = match active {
        Some(i) => i as i64,
        None if delta > 0 => -1,
        None => len as i64,
    };
    let next = (cur + delta).clamp(0, len as i64 - 1) as usize;
    (Some(next) != active).then_some(next)
}

/// Do it, as the console's own button or key would.
pub fn perform(state: &Arc<AppState>, action: &Action) -> AppSnapshot {
    let toggle = |mode: MaskMode| {
        let now = state.snapshot().layers.mask;
        state.set_mask(if now == mode { MaskMode::Normal } else { mode })
    };
    match action {
        Action::NextSlide => state.live_next(),
        Action::PrevSlide => state.live_prev(),
        Action::NextItem | Action::PrevItem => {
            let snap = state.snapshot();
            let delta = if *action == Action::NextItem { 1 } else { -1 };
            match step_item(snap.active_service_index, snap.service.len(), delta) {
                Some(i) => state.service_select(i, true),
                None => snap,
            }
        }
        Action::Item { n } => {
            let snap = state.snapshot();
            if *n >= 1 && *n <= snap.service.len() { state.service_select(n - 1, true) } else { snap }
        }
        Action::Slide { n } => match n.checked_sub(1) {
            Some(i) => state.live_select_slide(i),
            None => state.snapshot(),
        },
        Action::Section { tag } => state.live_jump_tag(tag),
        Action::Blank => state.set_mask(MaskMode::Black),
        Action::Theme => state.set_mask(MaskMode::Theme),
        Action::Desktop => state.set_mask(MaskMode::Desktop),
        Action::Show => state.set_mask(MaskMode::Normal),
        Action::ToggleBlank => toggle(MaskMode::Black),
        Action::ToggleTheme => toggle(MaskMode::Theme),
        Action::ToggleDesktop => toggle(MaskMode::Desktop),
        Action::ClearText => state.clear_layer("text"),
        Action::Alert { text } => state.show_alert(Some(text.clone())),
        Action::ClearAlert => state.show_alert(None),
        Action::GoLive => state.preview_to_live(),
        Action::Undo => state.live_undo(),
    }
}

// ---------------------------------------------------------------------------------------------
// Settings

fn yes_port<const P: u16>() -> u16 {
    P
}
fn default_obs_host() -> String {
    "127.0.0.1".into()
}

/// OpenLP 3's remote API (for Companion's OpenLP module).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenLpApiConfig {
    #[serde(default)]
    pub enabled: bool,
    /// OpenLP's own port; Companion's OpenLP module always uses 4316 for OpenLP 3.
    #[serde(default = "yes_port::<4316>")]
    pub port: u16,
}
impl Default for OpenLpApiConfig {
    fn default() -> Self {
        Self { enabled: false, port: 4316 }
    }
}

/// The OBS scene for each kind of thing that goes live; empty = leave OBS as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObsScenes {
    pub song: String,
    pub bible: String,
    pub custom: String,
    pub video: String,
    pub image: String,
    pub presentation: String,
    pub web: String,
    /// Black, theme or desktop screen, or nothing live.
    pub blank: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObsConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_obs_host")]
    pub host: String,
    #[serde(default = "yes_port::<4455>")]
    pub port: u16,
    /// OBS → Tools → WebSocket Server Settings → Server Password. Kept only in this computer's
    /// app-data folder and never sent to a browser.
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub scenes: ObsScenes,
}
impl Default for ObsConfig {
    fn default() -> Self {
        Self { enabled: false, host: default_obs_host(), port: 4455, password: String::new(), scenes: ObsScenes::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MidiKind {
    /// Note On (velocity above 0).
    Note,
    /// Control Change with a value of 64 or more (a pressed button).
    Cc,
    /// Program Change.
    Program,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiMapping {
    pub kind: MidiKind,
    /// MIDI channel 1-16; none = any channel.
    #[serde(default)]
    pub channel: Option<u8>,
    /// Note, controller or program number (0-127).
    pub number: u8,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiConfig {
    pub enabled: bool,
    /// Part of the MIDI input's name (case doesn't matter); empty = the first input.
    pub port: String,
    pub mappings: Vec<MidiMapping>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OscMapping {
    /// An OSC address such as `/1/push3`, matched exactly.
    pub address: String,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OscConfig {
    #[serde(default)]
    pub enabled: bool,
    /// UDP port.
    #[serde(default = "yes_port::<8000>")]
    pub port: u16,
    /// Other computers allowed to send (IP addresses). OSC has no password, so with this empty
    /// only programs on this computer (Companion, TouchOSC bridge) are listened to.
    #[serde(default)]
    pub allow_from: Vec<String>,
    /// Extra addresses for devices that send fixed ones; `/openworship/<action>` always works.
    #[serde(default)]
    pub mappings: Vec<OscMapping>,
}
impl Default for OscConfig {
    fn default() -> Self {
        Self { enabled: false, port: 8000, allow_from: Vec::new(), mappings: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IntegrationsConfig {
    pub openlp_api: OpenLpApiConfig,
    pub obs: ObsConfig,
    pub midi: MidiConfig,
    pub osc: OscConfig,
}

impl IntegrationsConfig {
    /// For the browser: everything but the OBS password.
    pub fn public_json(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(obs) = v.get_mut("obs").and_then(|o| o.as_object_mut()) {
            obs.remove("password");
            obs.insert("password_set".into(), (!self.obs.password.is_empty()).into());
        }
        v
    }
}

/// What is running and the last problem of each part, for the settings page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub openlp_api_listening: Option<u16>,
    pub openlp_api_error: Option<String>,
    pub obs_connected: bool,
    pub obs_scene: Option<String>,
    pub obs_error: Option<String>,
    pub midi_port: Option<String>,
    pub midi_error: Option<String>,
    pub osc_listening: Option<u16>,
    pub osc_error: Option<String>,
}

/// What runs while a part is on; dropping or aborting it stops that part.
#[derive(Default)]
struct Running {
    openlp_api: Option<openlp_api::Server>,
    obs: Option<tokio::task::JoinHandle<()>>,
    osc: Option<tokio::task::JoinHandle<()>>,
    #[cfg_attr(not(feature = "midi"), allow(dead_code))]
    midi: Option<midi::Connection>,
}

impl Running {
    fn stop_all(&mut self) {
        if let Some(s) = self.openlp_api.take() {
            s.stop();
        }
        if let Some(t) = self.obs.take() {
            t.abort();
        }
        if let Some(t) = self.osc.take() {
            t.abort();
        }
        self.midi = None;
    }
}

pub struct Integrations {
    path: Option<PathBuf>,
    config: Mutex<IntegrationsConfig>,
    status: Arc<Mutex<Status>>,
    running: Mutex<Running>,
    /// The address the main server listens on (`--host`); the OpenLP API listens there too.
    bind_host: Mutex<String>,
    /// OpenLP's "service" counter in the API's state: bumped when the service list changes.
    pub(crate) service_counter: Mutex<(u64, u64)>,
}

/// Where the settings are kept. Unit tests keep them in memory unless the app-data override is
/// set, like auth.json.
pub fn default_store_path() -> Option<PathBuf> {
    if cfg!(test) && std::env::var_os("OPENWORSHIP_APP_DATA_DIR").is_none() {
        return None;
    }
    crate::auth::app_data_dir().map(|d| d.join("integrations.json"))
}

impl Integrations {
    pub fn open(path: Option<PathBuf>) -> Self {
        let config = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| match serde_json::from_str::<IntegrationsConfig>(&s) {
                Ok(c) => Some(c),
                Err(e) => {
                    tracing::warn!("integrations.json is not readable ({e}); integrations are off");
                    None
                }
            })
            .unwrap_or_default();
        Self {
            path,
            config: Mutex::new(config),
            status: Arc::new(Mutex::new(Status::default())),
            running: Mutex::new(Running::default()),
            bind_host: Mutex::new("0.0.0.0".into()),
            service_counter: Mutex::new((0, 0)),
        }
    }

    pub fn config(&self) -> IntegrationsConfig {
        self.config.lock().unwrap().clone()
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub(crate) fn status_handle(&self) -> Arc<Mutex<Status>> {
        Arc::clone(&self.status)
    }

    /// Saves new settings. The OBS password: `None` keeps the saved one, `Some("")` clears it.
    pub fn save(&self, mut new: IntegrationsConfig, obs_password: Option<String>) -> Result<IntegrationsConfig, String> {
        let mut cfg = self.config.lock().unwrap();
        new.obs.password = obs_password.unwrap_or_else(|| cfg.obs.password.clone());
        new.obs.host = new.obs.host.trim().to_string();
        if new.obs.host.is_empty() {
            new.obs.host = default_obs_host();
        }
        if let Some(p) = &self.path {
            let json = serde_json::to_string_pretty(&new).map_err(|e| e.to_string())?;
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let tmp = p.with_extension("json.tmp");
            std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, p).map_err(|e| e.to_string())?;
        }
        *cfg = new.clone();
        Ok(new)
    }
}

/// Starts what is switched on (at startup, after the main server is listening).
pub fn start(state: &Arc<AppState>, bind_host: &str) {
    *state.integrations.bind_host.lock().unwrap() = bind_host.to_string();
    apply(state);
}

/// Stops everything and starts again what the settings switch on.
pub fn apply(state: &Arc<AppState>) {
    let me = &state.integrations;
    let cfg = me.config();
    let mut run = me.running.lock().unwrap();
    run.stop_all();
    *me.status.lock().unwrap() = Status::default();
    if cfg.openlp_api.enabled {
        let host = me.bind_host.lock().unwrap().clone();
        run.openlp_api = Some(openlp_api::Server::start(Arc::clone(state), host, cfg.openlp_api.port, me.status_handle()));
    }
    if cfg.obs.enabled {
        run.obs = Some(tokio::spawn(obs_ws::run_scene_switcher(Arc::clone(state), cfg.obs.clone(), me.status_handle())));
    }
    if cfg.osc.enabled {
        run.osc = osc::start(Arc::clone(state), cfg.osc.clone(), me.status_handle());
    }
    if cfg.midi.enabled {
        run.midi = midi::start(Arc::clone(state), cfg.midi.clone(), me.status_handle());
    }
}

/// Stops everything (when OpenWorship quits).
pub fn stop(state: &AppState) {
    state.integrations.running.lock().unwrap().stop_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_names_round_trip() {
        for name in ACTION_NAMES {
            let a = Action::from_name(name, Some("2")).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(a.name(), name);
            let json = serde_json::to_value(&a).unwrap();
            assert_eq!(json["action"], name);
            assert_eq!(serde_json::from_value::<Action>(json).unwrap(), a);
        }
        assert_eq!(Action::from_name("Next", None), Some(Action::NextSlide));
        assert_eq!(Action::from_name("PREVIOUS", None), Some(Action::PrevSlide));
        assert_eq!(Action::from_name("next_item", None), Some(Action::NextItem));
        assert_eq!(Action::from_name("item", Some("3")), Some(Action::Item { n: 3 }));
        assert_eq!(Action::from_name("item", Some("3.0")), Some(Action::Item { n: 3 }));
        assert_eq!(Action::from_name("item", Some("0")), None, "items count from 1");
        assert_eq!(Action::from_name("item", None), None);
        assert_eq!(Action::from_name("section", Some("c")), Some(Action::Section { tag: "c".into() }));
        assert_eq!(Action::from_name("unblank", None), Some(Action::Show));
        assert_eq!(Action::from_name("explode", None), None);
    }

    #[test]
    fn the_settings_page_knows_every_action() {
        let js = include_str!("../../web/src/lib/integrations.js");
        for name in ACTION_NAMES {
            assert!(js.contains(&format!("'{name}'")), "{name} missing from web/src/lib/integrations.js");
        }
    }

    #[test]
    fn stepping_items_like_the_console() {
        assert_eq!(step_item(None, 0, 1), None);
        assert_eq!(step_item(None, 3, 1), Some(0));
        assert_eq!(step_item(None, 3, -1), Some(2));
        assert_eq!(step_item(Some(0), 3, 1), Some(1));
        assert_eq!(step_item(Some(2), 3, 1), None, "stops at the last item");
        assert_eq!(step_item(Some(0), 3, -1), None, "stops at the first item");
    }

    #[test]
    fn settings_hide_the_obs_password_and_keep_it() {
        let i = Integrations::open(None);
        let mut c = IntegrationsConfig::default();
        c.obs.enabled = true;
        i.save(c.clone(), Some("s3cret".into())).unwrap();
        let v = i.config().public_json();
        assert!(v["obs"].get("password").is_none());
        assert_eq!(v["obs"]["password_set"], true);
        // Saving again without a password keeps it; an empty one clears it.
        i.save(c.clone(), None).unwrap();
        assert_eq!(i.config().obs.password, "s3cret");
        i.save(c, Some(String::new())).unwrap();
        assert_eq!(i.config().obs.password, "");
    }

    #[test]
    fn settings_file_defaults() {
        let c: IntegrationsConfig = serde_json::from_str("{}").unwrap();
        assert!(!c.openlp_api.enabled && !c.obs.enabled && !c.midi.enabled && !c.osc.enabled);
        assert_eq!(c.openlp_api.port, 4316);
        assert_eq!(c.obs.port, 4455);
        assert_eq!(c.obs.host, "127.0.0.1");
        assert_eq!(c.osc.port, 8000);
        let m: MidiMapping = serde_json::from_str(r#"{"kind":"note","number":60,"action":"item","n":2}"#).unwrap();
        assert_eq!(m.action, Action::Item { n: 2 });
        assert_eq!(m.channel, None);
    }
}
