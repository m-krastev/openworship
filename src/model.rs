use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionType {
    Verse,
    Chorus,
    Bridge,
    PreChorus,
    Intro,
    Ending,
    Other,
    Bible,
    Custom,
}

impl SectionType {
    pub fn from_openlp_type(t: &str) -> Self {
        match t.to_ascii_lowercase().as_str() {
            "v" => Self::Verse,
            "c" => Self::Chorus,
            "b" => Self::Bridge,
            "p" => Self::PreChorus,
            "i" => Self::Intro,
            "e" => Self::Ending,
            "custom" => Self::Custom,
            _ => Self::Other,
        }
    }

    pub fn to_openlp_type(self) -> &'static str {
        match self {
            Self::Verse => "v",
            Self::Chorus => "c",
            Self::Bridge => "b",
            Self::PreChorus => "p",
            Self::Intro => "i",
            Self::Ending => "e",
            Self::Custom => "custom",
            Self::Other | Self::Bible => "o",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BibleVerseRef {
    pub bible_id: String,
    pub bible_name: String,
    pub book_id: i64,
    pub book_name: String,
    pub chapter: i64,
    /// Last verse shown on this slide.
    pub verse: i64,
    /// First verse shown on this slide (same chapter). `None` means the slide holds only `verse`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_verse: Option<i64>,
    /// Second Bible version shown alongside (OpenLP "Second" Bible).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_bible_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slide {
    pub id: String,
    /// Short tag like "V1", "C", "B", "1"
    pub tag: String,
    /// OpenLP verse key like "v1", "c1" for Quick Edit round-tripping
    pub openlp_key: Option<String>,
    pub section_type: SectionType,
    /// Display-ready text (inline [Chord] markers stripped)
    pub text: String,
    /// Raw text preserving inline [Chord] markers for /stage and Quick Edit
    pub raw_text: String,
    pub footer: Option<String>,
    pub verse_ref: Option<String>,
    pub bible_meta: Option<BibleVerseRef>,
    /// Parallel text from a second Bible version (OpenLP "Second" Bible), shown side by side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_text: Option<String>,
    /// Image and presentation slides: the picture shown full screen (a file on this computer).
    /// The projector gets a copy scaled to its size from `/api/pictures/file`, never the original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceItemKind {
    Song,
    Bible,
    Custom,
    Media,
    /// Pictures from the Images library: one slide per picture (OpenLP's Images plugin).
    Image,
    /// A PDF/PowerPoint/Impress document shown as one picture per page; `media_path` is the
    /// document (OpenLP's Presentations plugin).
    Presentation,
    /// A web page (`ServiceItem::web`, src/webpage.rs). Its one slide holds the title and the
    /// address, for every screen but the projector.
    Web,
}

/// The page of a web page item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPage {
    /// As `webpage::address` writes it, wherever it came from; empty when it was no web address.
    #[serde(deserialize_with = "crate::webpage::read_address")]
    pub url: String,
    /// In a browser window of its own over the slides, for a site that doesn't let itself be shown
    /// inside another page; else in the projector page (`/display`).
    #[serde(default)]
    pub window: bool,
    /// In percent, one of `web_control::ZOOMS`: an ordinary site's letters are too small for the
    /// back rows.
    #[serde(default = "crate::webpage::no_zoom", deserialize_with = "crate::webpage::read_zoom", skip_serializing_if = "crate::webpage::is_no_zoom")]
    pub zoom: u16,
}

/// OpenLP's per-item "Auto play slides" (service item context menu): play the slides in a
/// loop or once to the end, `interval_secs` apart, starting when the item goes live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPlayMode {
    #[default]
    Off,
    Loop,
    Once,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AutoPlay {
    #[serde(default)]
    pub mode: AutoPlayMode,
    #[serde(default)]
    pub interval_secs: u64,
}

impl AutoPlay {
    pub fn is_off(&self) -> bool {
        self.mode == AutoPlayMode::Off
    }
}

/// How a video or audio item is to be played, as chosen in the Media tab or in the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayChoices {
    /// A video that is only to be heard: nothing of it reaches the projector.
    pub audio_only: bool,
    #[serde(rename = "loop")]
    pub repeat: bool,
}

impl PlayChoices {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A row of the service: the item itself, wherever it is by now, or a place in the list. The
/// console and the phone name the item: another device may have moved it since they drew it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Row {
    At(usize),
    Id(String),
}

impl Row {
    /// As a part of an address: a place (`3`) or `id:` and the item's id.
    pub fn in_path(text: &str) -> Option<Self> {
        match text.strip_prefix("id:") {
            Some(id) => Some(Row::Id(id.to_string())),
            None => text.parse().ok().map(Row::At),
        }
    }

    pub fn find(&self, service: &[ServiceItem]) -> Option<usize> {
        match self {
            Row::At(at) => Some(*at).filter(|at| *at < service.len()),
            Row::Id(id) => service.iter().position(|i| i.id == *id),
        }
    }
}

impl From<usize> for Row {
    fn from(at: usize) -> Self {
        Row::At(at)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceItem {
    pub id: String,
    pub kind: ServiceItemKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub slides: Vec<Slide>,
    #[serde(default)]
    pub notes: String,
    pub theme_name: Option<String>,
    pub source_id: Option<i64>,
    pub authors: Option<String>,
    pub copyright: Option<String>,
    pub ccli_number: Option<String>,
    pub media_path: Option<String>,
    pub macro_id: Option<String>,
    /// Songs: OpenLP's linked audio (e.g. an instrumental track), played while the song is live.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background_audio: Vec<String>,
    /// OpenLP "Auto play slides" for this item.
    #[serde(default, skip_serializing_if = "AutoPlay::is_off")]
    pub auto_play: AutoPlay,
    /// Videos and audio.
    #[serde(default, skip_serializing_if = "PlayChoices::is_default")]
    pub play: PlayChoices,
    /// Web pages: what to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<WebPage>,
    /// Its words were changed for this service only (src/own_words.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_words: bool,
}

impl ServiceItem {
    /// Only the sound of its file is played: it is an audio file, or "Audio only" was chosen.
    pub fn sound_only(&self) -> bool {
        self.play.audio_only || self.media_path.as_deref().is_some_and(|p| crate::db::media::kind_of(p) == "audio")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundKind {
    Solid,
    Gradient,
    Image,
    Video,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaLayer {
    pub kind: BackgroundKind,
    /// CSS color, CSS gradient, or media URL/path
    pub value: String,
    /// 0.0..=0.85 automatic readability scrim opacity
    pub dim: f32,
    /// px blur behind text
    pub blur: f32,
    pub scrim: bool,
}

impl Default for MediaLayer {
    fn default() -> Self {
        Self {
            kind: BackgroundKind::Gradient,
            value: "radial-gradient(ellipse at 30% 20%, #1b2a4a 0%, #0b1020 65%, #05070e 100%)"
                .to_string(),
            dim: 0.25,
            blur: 0.0,
            scrim: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SlideLayer {
    pub item: Option<ServiceItem>,
    pub slide_index: usize,
    /// Live only: OpenLP's "Replace Background", a picture behind the text instead of the
    /// theme's background. It belongs to the item on Live and goes when another one comes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<LiveBackground>,
    /// Live only: the last step went back (Previous, an earlier slide or item, Undo), so the
    /// projector's transition goes the other way. The slide's number doesn't tell: a Bible's verse
    /// before the first becomes number one itself, and after the last slide the first may follow.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
}

impl SlideLayer {
    /// This layer with `item` on it: a replaced background stays only while the item does.
    pub fn with_item(&self, item: ServiceItem, slide_index: usize) -> Self {
        let same = self.item.as_ref().is_some_and(|cur| cur.id == item.id);
        Self { background: self.background.clone().filter(|_| same), item: Some(item), slide_index, back: false }
    }
}

/// The picture in place of the live theme's background.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveBackground {
    /// Names the picture in `/api/live/background?v=`, the only way pages get it.
    pub v: String,
    /// The file. Kept in the state file only: snapshots go out without it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropsLayer {
    pub logo_visible: bool,
    pub logo_text: String,
    /// ISO-8601 UTC timestamp for pre-service countdown
    pub countdown_target: Option<String>,
    pub countdown_label: String,
    pub alert_text: Option<String>,
}

fn default_alert_location() -> String {
    "bottom".to_string()
}
fn default_alert_timeout() -> u64 {
    5
}
fn default_alert_bg() -> String {
    "#660000".to_string()
}
fn default_alert_fg() -> String {
    "#ffffff".to_string()
}
fn default_alert_size() -> u32 {
    40
}

impl Default for PropsLayer {
    fn default() -> Self {
        Self {
            logo_visible: false,
            logo_text: "OpenWorship".to_string(),
            countdown_target: None,
            countdown_label: "Starting in".to_string(),
            alert_text: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskMode {
    #[default]
    Normal,
    Black,
    Theme,
    Desktop,
    ClearText,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LayersState {
    pub media: MediaLayer,
    pub slide: SlideLayer,
    pub props: PropsLayer,
    pub mask: MaskMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageState {
    pub message: Option<String>,
    /// When the stage timer reaches zero (ISO-8601): amber 5 minutes before, red from then.
    /// None with `timer_started` set: an elapsed timer with no planned length.
    pub timer_target: Option<String>,
    pub timer_label: String,
    pub show_chords: bool,
    /// When the timer was started (ISO-8601); an elapsed timer counts from here.
    #[serde(default)]
    pub timer_started: Option<String>,
    /// Show the time since `timer_started` (a sermon's length) instead of the time left.
    #[serde(default)]
    pub timer_count_up: bool,
}

impl Default for StageState {
    fn default() -> Self {
        Self {
            message: None,
            timer_target: None,
            timer_label: "Sermon".to_string(),
            show_chords: false,
            timer_started: None,
            timer_count_up: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MacroAction {
    SetMask { mode: MaskMode },
    ClearText,
    ClearMedia,
    ClearProps,
    ClearAll,
    SetBackground { kind: BackgroundKind, value: String, dim: u8 },
    SetLogo { visible: bool },
    ClearCountdown,
    MpvFadeOut { duration_ms: u64 },
    MpvFadeIn { duration_ms: u64, target_volume: u8 },
    MpvStop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroDef {
    pub id: String,
    pub name: String,
    pub color: String,
    pub actions: Vec<MacroAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentPassage {
    pub bible_id: String,
    pub bible_name: String,
    pub reference: String,
    pub book_id: i64,
    pub book_name: String,
    pub chapter: i64,
    pub start_verse: i64,
    pub end_verse: i64,
    /// Exact verses of the passage as `[book_id, chapter, verse]`, so non-contiguous and
    /// multi-chapter passages reopen exactly as they were.
    #[serde(default)]
    pub verses: Vec<[i64; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentService {
    pub path: String,
    pub name: String,
    pub opened_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MpvStatus {
    pub available: bool,
    pub playing: bool,
    pub paused: bool,
    pub file: Option<String>,
    /// Seconds into the file at `position_at` (server clock, ms). While it plays, the time now is
    /// `position` plus what has passed since: the consoles count on by themselves, and nothing is
    /// sent every second.
    pub position: f64,
    #[serde(default)]
    pub position_at: i64,
    /// The file's length in seconds; 0 = not known (yet), or a stream without one.
    pub duration: f64,
    /// Of what was asked for last: one of the two after it.
    pub volume: f64,
    /// Music (what plays as sound only: playlists, a song's audio) and videos have a volume each.
    #[serde(default = "full_volume")]
    pub music_volume: f64,
    #[serde(default = "full_volume")]
    pub video_volume: f64,
    pub loop_file: bool,
    pub muted: bool,
    /// True when the active playback is sound-only (video output disabled); videos stop whenever
    /// another item goes live, while manual background music can keep playing across slides.
    #[serde(default)]
    pub audio_only: bool,
    /// The mpv program in use (the package's copy next to OpenWorship, or an installed one).
    #[serde(default)]
    pub path: Option<String>,
    /// The files that make up mpv in the OpenWorship package ("mpv.exe, vulkan-1.dll" on
    /// Windows), for the console's "mpv not found" message.
    #[serde(default)]
    pub expected_files: String,
    /// Why mpv could not be started, if it couldn't.
    #[serde(default)]
    pub error: Option<String>,
    /// mpv didn't start with the extra options from Settings, or ended: it does without them now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub options_failed: bool,
    /// The audio output chosen in Settings, as mpv names it ("auto" = the system default).
    #[serde(default = "default_audio_device")]
    pub audio_device: String,
    /// Set when the chosen audio output was not connected the last time mpv played or looked
    /// (a USB sound card unplugged), so mpv uses the system default instead: the output's
    /// description, for the console's warning.
    #[serde(default)]
    pub audio_device_missing: Option<String>,
    /// The music playlist that plays, if it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist: Option<PlaylistStatus>,
    /// Someone pressed Fade out: it gets quieter now, and then stops.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fading: bool,
    /// Files of what was started last that didn't play. A playlist goes on without them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_played: Vec<NotPlayed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotPlayed {
    pub path: String,
    /// It isn't there; otherwise mpv can't play it.
    pub missing: bool,
}

/// Where a music playlist is. No paths: it goes to phones and screens too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistStatus {
    pub id: String,
    pub name: String,
    /// The track's id and file name.
    pub track: String,
    pub title: String,
    /// Its place in the order they are played, from 1, and how many there are.
    pub position: usize,
    pub count: usize,
    pub repeat: bool,
}

fn default_audio_device() -> String {
    crate::mpv::AUTO_DEVICE.to_string()
}

fn full_volume() -> f64 {
    100.0
}

impl MpvStatus {
    pub fn volume_of(&mut self, music: bool) -> &mut f64 {
        if music { &mut self.music_volume } else { &mut self.video_volume }
    }

    /// Seconds into the file at `now` (server clock, ms).
    pub fn position_now(&self, now: i64) -> f64 {
        let moved = if self.playing && !self.paused { (now - self.position_at).max(0) as f64 / 1000.0 } else { 0.0 };
        let pos = (self.position + moved).max(0.0);
        if self.duration > 0.0 { pos.min(self.duration) } else { pos }
    }

    pub fn set_position(&mut self, position: f64, now: i64) {
        self.position = position.max(0.0);
        self.position_at = now;
    }

    /// Pause or go on, keeping the place in the file.
    pub fn set_paused(&mut self, paused: bool, now: i64) {
        let pos = self.position_now(now);
        self.set_position(pos, now);
        self.paused = paused;
    }
}

impl Default for MpvStatus {
    fn default() -> Self {
        Self {
            available: false,
            playing: false,
            paused: false,
            file: None,
            position: 0.0,
            position_at: 0,
            duration: 0.0,
            volume: full_volume(),
            music_volume: full_volume(),
            video_volume: full_volume(),
            loop_file: false,
            muted: false,
            audio_only: false,
            path: None,
            expected_files: String::new(),
            error: None,
            options_failed: false,
            audio_device: default_audio_device(),
            audio_device_missing: None,
            playlist: None,
            fading: false,
            not_played: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongSummary {
    pub id: i64,
    pub title: String,
    pub alternate_title: Option<String>,
    pub authors: String,
    pub theme_name: Option<String>,
    pub verse_order: String,
    pub snippet: String,
    /// "Песнарка #12, Песни #4" (OpenLP songbook entries)
    #[serde(default)]
    pub songbooks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BibleInfo {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub book_count: usize,
    pub verse_count: usize,
    /// Set for OpenLP web Bibles (BibleGateway, BibleServer, Crosswalk...). OpenLP downloads
    /// their chapters on demand, so the database only holds chapters someone already opened.
    #[serde(default)]
    pub download_source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookInfo {
    pub id: i64,
    pub book_reference_id: i64,
    pub name: String,
    pub chapters: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomSummary {
    pub id: i64,
    pub title: String,
    pub credits: Option<String>,
    pub theme_name: Option<String>,
    pub slide_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongUsageRecord {
    pub id: i64,
    pub usage_date: String,
    pub usage_time: String,
    pub title: String,
    pub authors: String,
    pub copyright: String,
    pub ccl_number: String,
    pub plugin_name: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenLpTheme {
    pub name: String,
    pub background_type: String,
    pub background_color: String,
    pub background_start_color: String,
    pub background_end_color: String,
    pub background_direction: String,
    pub bg_url: Option<String>,
    pub font_main_name: String,
    pub font_main_size: u16,
    pub font_main_color: String,
    pub font_main_bold: bool,
    pub font_main_italics: bool,
    pub font_main_line_adjustment: i32,
    pub font_main_letter_adjustment: i32,
    pub font_main_override: bool,
    pub font_main_x: i32,
    pub font_main_y: i32,
    pub font_main_width: i32,
    pub font_main_height: i32,
    pub font_main_outline: bool,
    pub font_main_outline_color: String,
    pub font_main_outline_size: u16,
    pub font_main_shadow: bool,
    pub font_main_shadow_color: String,
    pub font_main_shadow_size: u16,
    pub font_footer_name: String,
    pub font_footer_size: u16,
    pub font_footer_color: String,
    pub font_footer_bold: bool,
    pub font_footer_italics: bool,
    pub font_footer_override: bool,
    pub font_footer_x: i32,
    pub font_footer_y: i32,
    pub font_footer_width: i32,
    pub font_footer_height: i32,
    pub font_footer_outline: bool,
    pub font_footer_outline_color: String,
    pub font_footer_outline_size: u16,
    pub font_footer_shadow: bool,
    pub font_footer_shadow_color: String,
    pub font_footer_shadow_size: u16,
    pub horizontal_align: u8,
    pub vertical_align: u8,
    /// OpenLP 3.1 `display_horizontal_align_footer`: 0 left, 1 right, 2 centre, 3 justify
    /// (the same codes as `horizontal_align`). Themes from before 3.1 lack it: 0.
    #[serde(default)]
    pub horizontal_align_footer: u8,
    /// OpenLP 3.1 `display_vertical_align_footer`: 0 top, 1 middle, 2 bottom. Missing: 0.
    #[serde(default)]
    pub vertical_align_footer: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeSummary {
    pub name: String,
    pub background_type: String,
    pub thumb_url: Option<String>,
    pub bg_url: Option<String>,
    pub background_color: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeLevel {
    /// Global theme overrides every song/item theme
    Global,
    /// Each song's theme_name overrides the default theme (OpenLP default)
    #[default]
    Song,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomFormatTag {
    pub desc: String,
    pub start_tag: String,
    pub end_tag: String,
    pub start_html: String,
    pub end_html: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BibleLayoutStyle {
    #[default]
    VersePerSlide,
    VersePerLine,
    Continuous,
    ContinuousWholeVerses,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BibleVerseDisplayStyle {
    #[default]
    NoBrackets,
    Round,
    Curly,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideTransition {
    #[default]
    Fade,
    FadeOutIn,
    Slide,
    Float,
    Wipe,
    ZoomIn,
    ZoomOut,
    Convex,
    Concave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionDirection {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideWrapMode {
    #[default]
    Remain,
    Wrap,
    NextItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChordNotation {
    #[default]
    English,
    German,
    NeoLatin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SongFirstSlide {
    #[default]
    None,
    Title,
}

/// What to do with OpenLP web Bibles (BibleGateway, BibleServer, Crosswalk), whose databases
/// only hold the chapters that were already downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebBibleMode {
    /// Download a missing chapter once and keep it in the Bible database (what OpenLP does).
    #[default]
    Keep,
    /// Download each chapter again the first time it is used after start-up, so text revisions
    /// on the website show up; the saved copy is used when there is no internet.
    Refresh,
    /// Never go online; use only what is already in the database.
    Off,
}

/// What decodes videos. The names people see are in Settings; `hwdec` has mpv's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoDecoding {
    #[default]
    Auto,
    /// For an old graphics chip that has DXVA2 but no Direct3D 11 decoding (Intel GMA 4500).
    /// Windows only.
    Dxva2,
    Software,
}

impl VideoDecoding {
    pub fn hwdec(self) -> &'static str {
        match self {
            Self::Dxva2 if cfg!(windows) => "dxva2-copy",
            Self::Software => "no",
            // Hardware decoding where mpv trusts it.
            _ => "auto-safe",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default)]
    pub theme_level: ThemeLevel,
    #[serde(default)]
    pub default_theme: Option<String>,
    #[serde(default)]
    pub all_caps: bool,
    #[serde(default = "default_true")]
    pub slide_transitions: bool,
    /// How one slide gives way to the next while they are on, and how long it takes
    /// (web/src/lib/slideTransition.js).
    #[serde(default)]
    pub transition: SlideTransition,
    #[serde(default)]
    pub transition_direction: TransitionDirection,
    #[serde(default = "default_transition_ms")]
    pub transition_ms: u32,
    /// "Even out wrapped lines": the projector (and the console's previews) give slide text
    /// CSS `text-wrap: balance`, so a long line wraps into two even halves. Explicit line
    /// breaks stay. Off by default (OpenLP wraps greedily).
    #[serde(default)]
    pub balance_lines: bool,
    #[serde(default = "default_true")]
    pub seamless_verse_stepping: bool,
    #[serde(default)]
    pub default_bible_id: Option<String>,
    #[serde(default)]
    pub bible_theme: Option<String>,
    #[serde(default)]
    pub bible_layout_style: BibleLayoutStyle,
    #[serde(default)]
    pub web_bible_mode: WebBibleMode,
    /// Screen number (1 = main screen) where mpv shows videos fullscreen, or 0 for the same
    /// screen as the projector window. mpv uses the main screen when the number doesn't exist.
    #[serde(default)]
    pub video_screen: u32,
    #[serde(default)]
    pub video_decoding: VideoDecoding,
    /// How long the consoles' "Fade out" takes, in seconds (0 to 10).
    #[serde(default = "default_fade_out")]
    pub fade_out_secs: u32,
    /// The monitor the projector window was last opened on, so it can open there by itself.
    #[serde(default)]
    pub display_screen: Option<SavedScreen>,
    /// More screens with the slides, besides that one (a TV in the foyer). Windows only.
    #[serde(default)]
    pub display_extra: Vec<SavedScreen>,
    /// When OpenWorship starts: open the console in the browser, and the projector window on
    /// the remembered monitor (if it is connected).
    #[serde(default = "default_true")]
    pub open_on_start: bool,
    /// Look for a new version of OpenWorship once a day (src/updates.rs).
    #[serde(default = "default_true")]
    pub check_updates: bool,
    /// OpenLP's "Start background audio paused": a song's audio waits for Play.
    #[serde(default)]
    pub background_audio_paused: bool,
    #[serde(default = "default_true")]
    pub song_usage_tracking: bool,
    /// OpenLP's "Add missing songs when opening service" (songs/add song from service, on by
    /// default): a song in an opened .osz that isn't in the library is saved to it.
    #[serde(default = "default_true")]
    pub add_song_from_service: bool,
    #[serde(default)]
    pub stage_show_chords: bool,
    /// The time of day in the corner of /stage (off by default: phones and watches have one).
    #[serde(default)]
    pub stage_show_clock: bool,
    /// The speaker notes of a PowerPoint/Impress slide on /stage (src/speaker_notes.rs).
    #[serde(default)]
    pub stage_speaker_notes: bool,
    #[serde(default)]
    pub custom_format_tags: Vec<CustomFormatTag>,
    // View dock visibility (persisted just like OpenLP)
    #[serde(default = "default_true")]
    pub show_library: bool,
    #[serde(default = "default_true")]
    pub show_preview: bool,
    #[serde(default = "default_true")]
    pub show_live: bool,
    #[serde(default = "default_true")]
    pub show_service: bool,
    /// OpenLP Alerts settings: where the alert shows, how long (0 = until cleared) and its look.
    #[serde(default = "default_alert_location")]
    pub alert_location: String,
    #[serde(default = "default_alert_timeout")]
    pub alert_timeout_secs: u64,
    #[serde(default = "default_alert_bg")]
    pub alert_background_color: String,
    #[serde(default = "default_alert_fg")]
    pub alert_font_color: String,
    #[serde(default = "default_alert_size")]
    pub alert_font_size: u32,
    /// File → Print Service options (OpenLP's Print Service dialog).
    #[serde(default)]
    pub print: crate::print::PrintSettings,
    /// Settings → Configure Shortcuts: the console actions whose keys the operator changed,
    /// as action id → [primary, alternate] ("" = no key). Missing actions keep their defaults,
    /// which live with the action list in web/src/lib/shortcuts.js.
    #[serde(default)]
    pub shortcuts: std::collections::BTreeMap<String, Vec<String>>,
    /// OpenLP Images settings: the colour around a picture that doesn't fill the screen
    /// (OpenLP's "Use blank theme" is black)...
    #[serde(default = "default_image_bg")]
    pub image_background_color: String,
    /// ...or a theme whose background shows around it instead (OpenLP's "Custom theme").
    #[serde(default)]
    pub image_theme: Option<String>,
    /// OBS text files (src/obs_text.rs): keep current.txt, next.txt, title.txt, reference.txt
    /// and footer.txt up to date for OBS text sources that read from a file. Off by default.
    #[serde(default)]
    pub obs_text_files: bool,
    /// Low-power mode for old graphics chips: the console, projector and other screens draw no
    /// shadows, blur, transitions or animations (html.ow-low-power, web/src/app.css). Off by
    /// default.
    #[serde(default)]
    pub low_power: bool,
    /// Where those files go; `None` = the default folder (obs_text::default_folder). Only the
    /// console on this computer can change it (POST /api/obs/text/folder): a saved settings
    /// object never changes it, so no device on the network can point writes elsewhere.
    #[serde(default)]
    pub obs_text_folder: Option<String>,
    /// Automatic backups (src/backup). Like the OBS folder, changed only from the console on
    /// this computer (POST /api/backup/settings); a saved settings object never changes it.
    #[serde(default)]
    pub backup: crate::backup::BackupSettings,
    /// The audio output mpv plays videos and song audio through, as mpv names it ("auto" = the
    /// system default; e.g. "wasapi/{...}" for a USB sound card on Windows). Like the OBS folder,
    /// changed only from the console on this computer (POST /api/mpv/audio-device); a saved
    /// settings object never changes it.
    #[serde(default = "default_audio_device")]
    pub audio_device: String,
    /// Its description as mpv gave it ("Speakers (USB Audio CODEC)"), to name it while it is
    /// unplugged.
    #[serde(default)]
    pub audio_device_description: String,

    // --- OpenLP Parity: Service & Slide Controller ---
    #[serde(default)]
    pub unblank_on_live: bool,
    #[serde(default)]
    pub unblank_on_slide_change: bool,
    #[serde(default)]
    pub slide_wrap_mode: SlideWrapMode,
    #[serde(default)]
    pub auto_preview_next: bool,
    #[serde(default = "default_loop_interval")]
    pub default_loop_interval_secs: u64,
    #[serde(default)]
    pub double_click_to_live: bool,
    #[serde(default)]
    pub preview_on_library_click: bool,
    #[serde(default = "default_true")]
    pub preview_on_service_click: bool,
    #[serde(default)]
    pub expand_new_service_items: bool,
    #[serde(default)]
    pub confirm_service_delete: bool,
    #[serde(default = "default_true")]
    pub default_service_name_enabled: bool,
    #[serde(default = "default_service_name_format")]
    pub default_service_name_format: String,
    #[serde(default = "default_true")]
    pub auto_open_last_service: bool,
    #[serde(default)]
    pub ccli_number: String,
    #[serde(default)]
    pub include_slide_number_in_footer: bool,

    // --- OpenLP Parity: Bibles ---
    #[serde(default = "default_true")]
    pub bible_show_verse_numbers: bool,
    #[serde(default)]
    pub bible_only_new_chapters: bool,
    #[serde(default)]
    pub bible_verse_display_style: BibleVerseDisplayStyle,
    #[serde(default = "default_true")]
    pub bible_display_second: bool,

    // --- OpenLP Parity: Songs ---
    #[serde(default)]
    pub chord_notation: ChordNotation,
    #[serde(default = "default_true")]
    pub update_service_on_song_edit: bool,
    #[serde(default)]
    pub song_add_first_slide: SongFirstSlide,
    #[serde(default)]
    pub ignore_chords_on_import: bool,

    // --- OpenLP Parity: Screens & Logo ---
    #[serde(default)]
    pub display_custom_geometry: bool,
    #[serde(default)]
    pub display_left: i32,
    #[serde(default)]
    pub display_top: i32,
    #[serde(default = "default_display_width")]
    pub display_width: u32,
    #[serde(default = "default_display_height")]
    pub display_height: u32,
    /// Uploaded logo filename inside `data_dir` (managed via `/api/settings/logo`).
    #[serde(default)]
    pub logo_image: Option<String>,
    #[serde(default = "default_image_bg")]
    pub logo_background_color: String,
    #[serde(default)]
    pub show_logo_on_startup: bool,
}

fn default_fade_out() -> u32 {
    3
}

fn default_loop_interval() -> u64 {
    5
}

fn default_service_name_format() -> String {
    "Service %Y-%m-%d %H-%M".to_string()
}

fn default_display_width() -> u32 {
    1920
}

fn default_display_height() -> u32 {
    1080
}

fn default_image_bg() -> String {
    "#000000".to_string()
}

fn default_lang() -> String {
    "en".to_string()
}

/// A monitor as the browser's Window Management API describes it (CSS pixels, desktop
/// coordinates), plus its position in that list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedScreen {
    pub index: u32,
    #[serde(default)]
    pub label: String,
    /// Windows' id of the monitor (src/screens.rs); empty when the browser listed the screens.
    #[serde(default)]
    pub device: String,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// What it shows: the slides (empty), "stage", "chords", or an output's id (src/outputs.rs).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub view: String,
}

impl SavedScreen {
    /// For the team, not the hall: it stays on when the hall sees the desktop.
    pub fn is_stage(view: &str) -> bool {
        matches!(view, "stage" | "chords")
    }
}

impl AppSettings {
    /// Also for a settings file that was changed by hand.
    pub fn within_limits(&mut self) {
        self.fade_out_secs = self.fade_out_secs.min(10);
        self.transition_ms = self.transition_ms.clamp(50, 3000);
    }

    /// The 1-based screen mpv should use: the chosen one, or the projector's.
    pub fn effective_video_screen(&self) -> u32 {
        match self.video_screen {
            0 => self.display_screen.as_ref().map(|s| s.index + 1).unwrap_or(2),
            n => n,
        }
    }
}

fn default_transition_ms() -> u32 {
    200
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            theme_level: ThemeLevel::Song,
            default_theme: None,
            all_caps: false,
            slide_transitions: true,
            transition: SlideTransition::Fade,
            transition_direction: TransitionDirection::Left,
            transition_ms: default_transition_ms(),
            balance_lines: false,
            seamless_verse_stepping: true,
            default_bible_id: None,
            bible_theme: None,
            bible_layout_style: BibleLayoutStyle::VersePerSlide,
            web_bible_mode: WebBibleMode::Keep,
            video_screen: 0,
            video_decoding: VideoDecoding::Auto,
            fade_out_secs: default_fade_out(),
            display_screen: None,
            display_extra: Vec::new(),
            open_on_start: true,
            check_updates: true,
            background_audio_paused: false,
            song_usage_tracking: true,
            add_song_from_service: true,
            stage_show_chords: false,
            stage_show_clock: false,
            stage_speaker_notes: false,
            custom_format_tags: Vec::new(),
            show_library: true,
            show_preview: true,
            show_live: true,
            show_service: true,
            alert_location: default_alert_location(),
            alert_timeout_secs: default_alert_timeout(),
            alert_background_color: default_alert_bg(),
            alert_font_color: default_alert_fg(),
            alert_font_size: default_alert_size(),
            print: Default::default(),
            shortcuts: Default::default(),
            image_background_color: default_image_bg(),
            image_theme: None,
            obs_text_files: false,
            low_power: false,
            obs_text_folder: None,
            backup: Default::default(),
            audio_device: default_audio_device(),
            audio_device_description: String::new(),
            unblank_on_live: false,
            unblank_on_slide_change: false,
            slide_wrap_mode: SlideWrapMode::Remain,
            auto_preview_next: false,
            default_loop_interval_secs: default_loop_interval(),
            double_click_to_live: false,
            preview_on_library_click: false,
            preview_on_service_click: true,
            expand_new_service_items: false,
            confirm_service_delete: false,
            default_service_name_enabled: true,
            default_service_name_format: default_service_name_format(),
            auto_open_last_service: true,
            ccli_number: String::new(),
            include_slide_number_in_footer: false,
            bible_show_verse_numbers: true,
            bible_only_new_chapters: false,
            bible_verse_display_style: BibleVerseDisplayStyle::NoBrackets,
            bible_display_second: true,
            chord_notation: ChordNotation::English,
            update_service_on_song_edit: true,
            song_add_first_slide: SongFirstSlide::None,
            ignore_chords_on_import: false,
            display_custom_geometry: false,
            display_left: 0,
            display_top: 0,
            display_width: default_display_width(),
            display_height: default_display_height(),
            logo_image: None,
            logo_background_color: default_image_bg(),
            show_logo_on_startup: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditableVerse {
    pub verse_type: String,
    pub label: String,
    pub raw_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongArrangement {
    pub name: String,
    pub verse_order: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditableSong {
    pub id: Option<i64>,
    pub title: String,
    pub alternate_title: Option<String>,
    pub authors: Vec<String>,
    pub verse_order: String,
    pub copyright: Option<String>,
    pub ccli_number: Option<String>,
    pub theme_name: Option<String>,
    pub comments: Option<String>,
    pub verses: Vec<EditableVerse>,
    #[serde(default)]
    pub arrangements: Vec<SongArrangement>,
    /// OpenLP author type per entry of `authors` ("", "words", "music", "words+music",
    /// "translation"). Missing entries keep whatever role the author already had.
    #[serde(default)]
    pub author_types: Vec<String>,
    /// Songbook entries. `None` (an older client) leaves the song's songbooks untouched.
    #[serde(default)]
    pub songbooks: Option<Vec<SongbookEntry>>,
    /// Topic names. `None` leaves the song's topics untouched.
    #[serde(default)]
    pub topics: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SongbookEntry {
    pub name: String,
    #[serde(default)]
    pub entry: String,
}

/// Existing authors, topics and songbooks, for the song editor's pickers.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SongLibraryMeta {
    pub authors: Vec<String>,
    pub topics: Vec<String>,
    pub songbooks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoopState {
    pub enabled: bool,
    pub interval_secs: u64,
    /// OpenLP "Play Slides to End": stop at the last slide instead of starting over.
    #[serde(default)]
    pub once: bool,
}

impl Default for LoopState {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_secs: 8,
            once: false,
        }
    }
}

/// The service item to go back to after an interruption, and its slide's tag ("V2").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReturnTo {
    pub title: String,
    pub tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub version: u64,
    pub layers: LayersState,
    pub preview: SlideLayer,
    pub service: Vec<ServiceItem>,
    #[serde(default)]
    pub service_modified: bool,
    /// What Undo and Redo of the service list would do now (src/service_history.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_undo: Option<crate::service_history::StepLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_redo: Option<crate::service_history::StepLabel>,
    pub active_service_index: Option<usize>,
    pub stage: StageState,
    pub macros: Vec<MacroDef>,
    pub recent_passages: Vec<RecentPassage>,
    pub mpv: MpvStatus,
    /// How the live web page is doing (absent: none is to be on the projector).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<crate::webpage::PageStatus>,
    /// The same for the one in Preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_preview: Option<crate::webpage::PageStatus>,
    pub song_usage_tracking: bool,
    pub can_undo: bool,
    /// Something from outside the service is live over one of its items: where the way back goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_to: Option<ReturnTo>,
    /// What the projector loads before it is asked for: the next item's background (its theme's
    /// `bg_url`), and the next slide's picture.
    pub next_background: Option<String>,
    pub next_picture: Option<String>,
    pub default_theme: Option<String>,
    pub live_theme: Option<OpenLpTheme>,
    pub preview_theme: Option<OpenLpTheme>,
    pub all_caps: bool,
    pub settings: AppSettings,
    pub auto_loop: LoopState,
    /// Overlays that are on, and the items of the live and Preview slides (src/overlays.rs).
    #[serde(default)]
    pub overlays: crate::overlays::OverlaySnapshot,
    /// Bumped when the named outputs or the overlays' outputs change (src/outputs.rs): the
    /// console reloads its list.
    #[serde(default)]
    pub outputs_version: u64,
    /// Bumped when a music playlist is changed: the Media tab reloads its list.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub playlists_version: u64,
    /// Overlay id -> the outputs it shows on (absent: all), so the console's Live picture
    /// shows only what the projector shows.
    #[serde(default)]
    pub prop_targets: std::collections::BTreeMap<String, Vec<String>>,
    /// Starred songs (openworship_favourites.json), so every console and phone shows the star.
    #[serde(default)]
    pub favourite_songs: Vec<i64>,
    /// Team notes of the slides in Preview, Live and the service (openworship_slide_notes.json).
    /// Shown in the console and on /stage; /display and /obs never draw them.
    #[serde(default)]
    pub team_notes: TeamNotes,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Slide index -> note, per place an item is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamNotes {
    #[serde(default)]
    pub preview: std::collections::BTreeMap<usize, String>,
    #[serde(default)]
    pub live: std::collections::BTreeMap<usize, String>,
    /// One map per service item, in service order.
    #[serde(default)]
    pub service: Vec<std::collections::BTreeMap<usize, String>>,
    /// The live presentation page's speaker notes, when the setting is on. Left out of every
    /// answer; `NotesFor` in src/api.rs copies them to `speaker_shown` for those who may see them.
    #[serde(skip)]
    pub speaker: Option<String>,
    #[serde(default, rename = "speaker", skip_serializing_if = "Option::is_none")]
    pub speaker_shown: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_follow_the_projector_screen() {
        let mut s = AppSettings::default();
        assert_eq!(s.effective_video_screen(), 2, "no projector chosen yet: screen 2");
        s.display_screen = Some(SavedScreen { index: 2, label: "Epson".into(), device: String::new(), left: 1280, top: 0, width: 1024, height: 768, view: String::new() });
        assert_eq!(s.effective_video_screen(), 3);
        s.video_screen = 1;
        assert_eq!(s.effective_video_screen(), 1, "an explicit choice wins");
    }

    #[test]
    fn even_line_wrapping_is_off_by_default_and_saved() {
        assert!(!AppSettings::default().balance_lines);
        let old: AppSettings = serde_json::from_str(r#"{"language":"bg","all_caps":true}"#).unwrap();
        assert!(!old.balance_lines, "a settings file from before the option: off");
        let on = AppSettings { balance_lines: true, ..Default::default() };
        let back: AppSettings = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
        assert!(back.balance_lines);
    }

    #[test]
    fn custom_shortcuts_survive_a_save_and_old_files_still_load() {
        // A settings file from before shortcuts were configurable has no "shortcuts" key.
        let old: AppSettings = serde_json::from_str(r#"{"language":"bg"}"#).unwrap();
        assert!(old.shortcuts.is_empty());
        assert!(old.add_song_from_service, "OpenLP's default: add missing songs when opening a service");
        let mut s = AppSettings::default();
        s.shortcuts.insert("blank".into(), vec!["B".into(), String::new()]);
        s.shortcuts.insert("next_slide".into(), vec!["Ctrl+Shift+ArrowDown".into(), "PageDown".into()]);
        let back: AppSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.shortcuts, s.shortcuts);
    }

    #[test]
    fn audio_output_defaults_to_the_system_one() {
        let old: AppSettings = serde_json::from_str(r#"{"language":"bg"}"#).unwrap();
        assert_eq!(old.audio_device, "auto");
        assert_eq!(old.audio_device_description, "");
        assert_eq!(AppSettings::default().audio_device, "auto");
        // A status from before the audio output setting (and with the old download fields).
        let st: MpvStatus = serde_json::from_str(
            r#"{"available":false,"playing":false,"paused":false,"file":null,"position":0.0,"duration":0.0,
                "volume":100.0,"loop_file":false,"muted":false,"downloadable":true,"downloading":false}"#,
        )
        .unwrap();
        assert_eq!(st.audio_device, "auto");
        assert_eq!(st.audio_device_missing, None);
    }

    #[test]
    fn openlp_parity_settings_default_and_round_trip() {
        let old: AppSettings = serde_json::from_str(r#"{"language":"en"}"#).unwrap();
        assert!(!old.unblank_on_live);
        assert_eq!(old.slide_wrap_mode, SlideWrapMode::Remain);
        assert_eq!(old.default_loop_interval_secs, 5);
        assert!(old.preview_on_service_click);
        assert!(old.auto_open_last_service);
        assert!(old.bible_show_verse_numbers);
        assert!(old.bible_display_second);
        assert_eq!(old.chord_notation, ChordNotation::English);
        assert!(old.update_service_on_song_edit);
        assert_eq!(old.song_add_first_slide, SongFirstSlide::None);

        let mut s = AppSettings::default();
        s.unblank_on_live = true;
        s.slide_wrap_mode = SlideWrapMode::NextItem;
        s.bible_layout_style = BibleLayoutStyle::ContinuousWholeVerses;
        s.bible_verse_display_style = BibleVerseDisplayStyle::Round;
        s.chord_notation = ChordNotation::NeoLatin;
        s.song_add_first_slide = SongFirstSlide::Title;
        s.ccli_number = "987654".into();
        let back: AppSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
