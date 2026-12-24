//! What the projector shows, taken from the server's state snapshot (the JSON every `/ws`
//! message carries, see `AppSnapshot` in the server's src/model.rs). Only the fields the
//! browser display (web/src/views/Display.svelte + SlideCanvas.svelte) draws are read; every
//! field has a default, so a server that adds or drops fields doesn't break the projector.

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub layers: Layers,
    pub live_theme: Option<Theme>,
    pub settings: Settings,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Layers {
    pub media: Media,
    pub slide: SlideLayer,
    pub props: Props,
    pub mask: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SlideLayer {
    pub item: Option<Item>,
    pub slide_index: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Item {
    pub kind: String,
    pub slides: Vec<Slide>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Slide {
    pub id: String,
    pub text: String,
    pub footer: Option<String>,
    pub second_text: Option<String>,
    pub image: Option<String>,
    pub section_type: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Media {
    pub kind: String,
    pub value: String,
    pub dim: f32,
    pub scrim: bool,
}

impl Default for Media {
    fn default() -> Self {
        Self { kind: "gradient".into(), value: String::new(), dim: 0.25, scrim: true }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Props {
    pub logo_visible: bool,
    pub logo_text: String,
    pub countdown_target: Option<String>,
    pub countdown_label: String,
    pub alert_text: Option<String>,
}

/// An OpenLP theme as the server sends it (`OpenLpTheme`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub background_type: String,
    pub background_color: String,
    pub background_start_color: String,
    pub background_end_color: String,
    pub background_direction: String,
    pub bg_url: Option<String>,
    pub font_main_name: String,
    pub font_main_size: f32,
    pub font_main_color: String,
    pub font_main_bold: bool,
    pub font_main_italics: bool,
    pub font_main_line_adjustment: f32,
    pub font_main_letter_adjustment: f32,
    pub font_main_x: f32,
    pub font_main_y: f32,
    pub font_main_width: f32,
    pub font_main_height: f32,
    pub font_main_outline: bool,
    pub font_main_outline_color: String,
    pub font_main_outline_size: f32,
    pub font_main_shadow: bool,
    pub font_main_shadow_color: String,
    pub font_main_shadow_size: f32,
    pub font_footer_name: String,
    pub font_footer_size: f32,
    pub font_footer_color: String,
    pub font_footer_bold: bool,
    pub font_footer_italics: bool,
    pub font_footer_override: bool,
    pub font_footer_x: f32,
    pub font_footer_y: f32,
    pub font_footer_width: f32,
    pub font_footer_height: f32,
    pub font_footer_outline: bool,
    pub font_footer_outline_color: String,
    pub font_footer_outline_size: f32,
    pub font_footer_shadow: bool,
    pub font_footer_shadow_color: String,
    pub font_footer_shadow_size: f32,
    pub horizontal_align: u8,
    pub vertical_align: u8,
    pub horizontal_align_footer: u8,
    pub vertical_align_footer: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct FormatTag {
    pub start_tag: String,
    pub end_tag: String,
    pub start_html: String,
    pub end_html: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub all_caps: bool,
    pub custom_format_tags: Vec<FormatTag>,
    pub slide_transitions: bool,
    /// Low-power mode: no fades.
    pub low_power: bool,
    pub alert_location: String,
    pub alert_background_color: String,
    pub alert_font_color: String,
    pub alert_font_size: f32,
    pub image_background_color: String,
    pub include_slide_number_in_footer: bool,
    pub balance_lines: bool,
    pub logo_image: Option<String>,
    pub logo_background_color: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            all_caps: false,
            custom_format_tags: Vec::new(),
            slide_transitions: true,
            low_power: false,
            alert_location: "bottom".into(),
            alert_background_color: "#660000".into(),
            alert_font_color: "#ffffff".into(),
            alert_font_size: 40.0,
            image_background_color: "#000000".into(),
            include_slide_number_in_footer: false,
            balance_lines: false,
            logo_image: None,
            logo_background_color: "#000000".into(),
        }
    }
}

/// The slide part of what is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct SlideView {
    pub id: String,
    pub text: String,
    pub second_text: Option<String>,
    /// Footer with the slide number appended when that setting is on.
    pub footer: String,
    /// A picture slide (Images, Presentations): the file on the server's computer.
    pub image: Option<String>,
    /// "Display song lyrics in ALL CAPS" applies to this slide.
    pub caps: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mask {
    Normal,
    /// Black screen (also used for "desktop": a fullscreen window can't show the desktop
    /// behind it, the same as the browser display).
    Black,
    /// Theme background without the text (OpenLP "Blank to theme", also "clear text").
    Theme,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlertStyle {
    pub location: String,
    pub background: String,
    pub color: String,
    pub size_pt: f32,
}

/// Everything one frame depends on. Two equal scenes draw the same picture, so a state
/// change that doesn't touch the projector (the operator's preview, the service list) draws
/// nothing at all.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub theme: Option<Theme>,
    pub media: Media,
    pub slide: Option<SlideView>,
    pub mask: Mask,
    pub props: Props,
    pub alert: AlertStyle,
    pub image_background: String,
    pub custom_tags: Vec<FormatTag>,
    pub logo_image: Option<String>,
    pub logo_background: String,
    pub animate: bool,
    /// Low-power mode: not even the black screen fades.
    pub instant: bool,
    /// "Even out wrapped lines".
    pub balance: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Scene::from_snapshot(&Snapshot::default())
    }
}

/// Section types whose slides are not song lyrics (web/src/lib/caps.js).
fn caps_for(all_caps: bool, slide: &Slide) -> bool {
    all_caps && slide.image.is_none() && !matches!(slide.section_type.as_str(), "bible" | "custom")
}

impl Scene {
    pub fn from_json(json: &str) -> serde_json::Result<Scene> {
        let snap: Snapshot = serde_json::from_str(json)?;
        Ok(Scene::from_snapshot(&snap))
    }

    pub fn from_snapshot(snap: &Snapshot) -> Scene {
        let s = &snap.settings;
        let item = snap.layers.slide.item.as_ref();
        let idx = snap.layers.slide.slide_index;
        let slide = item.and_then(|i| i.slides.get(idx).map(|sl| (i, sl))).map(|(item, sl)| {
            let number = (s.include_slide_number_in_footer && !item.slides.is_empty())
                .then(|| format!("{}/{}", idx + 1, item.slides.len()));
            let base = sl.footer.clone().unwrap_or_default();
            let footer = match number {
                None => base,
                Some(n) if base.is_empty() => n,
                Some(n) => format!("{base} ({n})"),
            };
            SlideView {
                id: sl.id.clone(),
                text: sl.text.clone(),
                second_text: sl.second_text.clone(),
                footer,
                image: sl.image.clone(),
                caps: caps_for(s.all_caps, sl),
            }
        });
        let mask = match snap.layers.mask.as_str() {
            "black" | "desktop" => Mask::Black,
            "" | "normal" => Mask::Normal,
            _ => Mask::Theme,
        };
        Scene {
            theme: snap.live_theme.clone(),
            media: snap.layers.media.clone(),
            slide,
            mask,
            props: snap.layers.props.clone(),
            alert: AlertStyle {
                location: s.alert_location.clone(),
                background: s.alert_background_color.clone(),
                color: s.alert_font_color.clone(),
                size_pt: if s.alert_font_size > 0.0 { s.alert_font_size } else { 40.0 },
            },
            image_background: s.image_background_color.clone(),
            custom_tags: s.custom_format_tags.clone(),
            logo_image: s.logo_image.clone(),
            logo_background: if s.logo_background_color.is_empty() {
                "#000000".into()
            } else {
                s.logo_background_color.clone()
            },
            animate: s.slide_transitions,
            instant: s.low_power,
            balance: s.balance_lines,
        }
    }

    /// The slide text (or picture) is on screen.
    pub fn shows_slide(&self) -> bool {
        self.mask == Mask::Normal && self.slide.is_some()
    }

    /// How long the change from `old` to this scene fades, as the browser display does it:
    /// the black screen fades in and out in 200 ms, a new slide fades in in 180 ms when "slide
    /// transitions" are on (neither in low-power mode); anything else (an alert, the countdown
    /// ticking, a new background) changes at once.
    pub fn fade_ms_from(&self, old: &Scene) -> u32 {
        if self.instant {
            return 0;
        }
        if (self.mask == Mask::Black) != (old.mask == Mask::Black) {
            return 200;
        }
        let slide_changed = self.shows_slide() != old.shows_slide() || (self.shows_slide() && self.slide != old.slide);
        if self.animate && slide_changed {
            180
        } else {
            0
        }
    }
}

/// Seconds since 1970 for an ISO-8601 time like `2026-12-21T10:30:00.000Z` or
/// `2026-12-21T12:30:00+02:00` (the countdown target).
pub fn parse_iso8601(s: &str) -> Option<f64> {
    let s = s.trim();
    let (date, rest) = s.split_once(['T', ' '])?;
    let mut d = date.split('-');
    let y: i64 = d.next()?.parse().ok()?;
    let mo: i64 = d.next()?.parse().ok()?;
    let da: i64 = d.next()?.parse().ok()?;
    // Time, then an optional zone: Z, +hh:mm, -hh:mm.
    let (time, offset_secs) = if let Some(t) = rest.strip_suffix(['Z', 'z']) {
        (t, 0)
    } else if let Some(pos) = rest.rfind(['+', '-']) {
        let (t, z) = rest.split_at(pos);
        let sign = if z.starts_with('-') { -1 } else { 1 };
        let z = &z[1..];
        let (zh, zm) = z.split_once(':').unwrap_or((z.get(..2)?, z.get(2..).unwrap_or("0")));
        let zh: i64 = zh.parse().ok()?;
        let zm: i64 = if zm.is_empty() { 0 } else { zm.parse().ok()? };
        (t, sign * (zh * 3600 + zm * 60))
    } else {
        (rest, 0)
    };
    let mut t = time.split(':');
    let h: i64 = t.next()?.parse().ok()?;
    let mi: i64 = t.next()?.parse().ok()?;
    let sec: f64 = t.next().unwrap_or("0").parse().ok()?;
    // Days from civil (Howard Hinnant's algorithm).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + da - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + h * 3600 + mi * 60 - offset_secs) as f64 + sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601() {
        assert_eq!(parse_iso8601("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse_iso8601("2026-12-21T10:30:00.500Z"), Some(1_797_849_000.5));
        assert_eq!(parse_iso8601("2026-12-21T12:30:00+02:00"), Some(1_797_849_000.0));
        assert_eq!(parse_iso8601("nonsense"), None);
    }

    #[test]
    fn scene_from_snapshot_json() {
        let json = r##"{
            "version": 3, "service": [], "unknown_field": {"x": 1},
            "layers": {
                "media": {"kind": "gradient", "value": "x", "dim": 0.25, "blur": 0, "scrim": true},
                "slide": {"item": {"id": "a", "kind": "song", "title": "T", "slides": [
                    {"id": "s1", "tag": "V1", "section_type": "verse", "text": "Едно\nдве", "raw_text": "", "footer": "Автор"},
                    {"id": "s2", "tag": "C", "section_type": "chorus", "text": "Припев", "raw_text": "", "footer": null}
                ]}, "slide_index": 0},
                "props": {"logo_visible": false, "logo_text": "OW", "countdown_target": null, "countdown_label": "", "alert_text": null},
                "mask": "normal"
            },
            "live_theme": null,
            "settings": {"all_caps": true, "include_slide_number_in_footer": true, "slide_transitions": true}
        }"##;
        let scene = Scene::from_json(json).unwrap();
        let slide = scene.slide.clone().unwrap();
        assert_eq!(slide.text, "Едно\nдве");
        assert_eq!(slide.footer, "Автор (1/2)");
        assert!(slide.caps);
        assert_eq!(scene.mask, Mask::Normal);
        assert!(scene.shows_slide());

        let mut black = scene.clone();
        black.mask = Mask::Black;
        assert_eq!(black.fade_ms_from(&scene), 200);
        let mut next = scene.clone();
        next.slide.as_mut().unwrap().text = "Припев".into();
        assert_eq!(next.fade_ms_from(&scene), 180);
        next.animate = false;
        assert_eq!(next.fade_ms_from(&scene), 0);
        assert_eq!(scene.fade_ms_from(&scene), 0);
        black.instant = true;
        assert_eq!(black.fade_ms_from(&scene), 0, "low-power mode");
    }

    #[test]
    fn bible_slides_keep_their_spelling() {
        let sl = Slide { section_type: "bible".into(), ..Default::default() };
        assert!(!caps_for(true, &sl));
    }
}
