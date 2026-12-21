//! One frame of the projector, drawn on the CPU from a [`Scene`]: the same layers, in the same
//! order and at the same 1920x1080 coordinates as web/src/components/SlideCanvas.svelte,
//! scaled to the screen and letterboxed in black like the browser display.

use crate::scene::{Mask, Scene, Theme};
use crate::text::{
    parse_color, parse_tagged, HAlign, Rect, Rgba, Shadow, Span, SpanStyle, TextPainter, TextStyle, VAlign,
};
use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, SpreadMode,
    Transform,
};

/// A finished frame in the window's pixel format (0x00RRGGBB).
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u32>,
}

/// Pictures and backgrounds come from the OpenWorship server, like the browser display's.
pub struct Http {
    base: String,
    agent: ureq::Agent,
}

impl Http {
    pub fn new(port: u16) -> Http {
        Http {
            base: format!("http://127.0.0.1:{port}"),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout(Duration::from_secs(20))
                .build(),
        }
    }

    pub fn get(&self, path: &str) -> Result<Vec<u8>, String> {
        let url = format!("{}{}", self.base, path);
        let resp = self.agent.get(&url).call().map_err(|e| format!("{url}: {e}"))?;
        let mut bytes = Vec::new();
        resp.into_reader().take(256 << 20).read_to_end(&mut bytes).map_err(|e| format!("{url}: {e}"))?;
        Ok(bytes)
    }
}

/// `encodeURIComponent`.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    /// Fill the box, cropping (CSS background-size: cover).
    Cover,
    /// Whole picture inside the box (object-fit: contain).
    Contain,
}

type Key = (String, u32, u32, Fit);

/// Decoded pictures, already scaled to the size they are drawn at. A few at most: the
/// current background and picture, and the ones just before (going back a slide).
struct ImageCache {
    entries: Vec<(Key, Option<Arc<Pixmap>>, Instant)>,
}

const IMAGE_CACHE_SIZE: usize = 4;
/// A picture that failed to load is tried again after this long.
const RETRY_FAILED: Duration = Duration::from_secs(10);

impl ImageCache {
    fn get(&mut self, http: &Http, path: &str, bw: u32, bh: u32, fit: Fit) -> Option<Arc<Pixmap>> {
        let key: Key = (path.to_string(), bw, bh, fit);
        if let Some(pos) = self.entries.iter().position(|(k, _, _)| *k == key) {
            let (_, img, at) = &self.entries[pos];
            if img.is_some() || at.elapsed() < RETRY_FAILED {
                let e = self.entries.remove(pos);
                let img = e.1.clone();
                self.entries.push(e);
                return img;
            }
            self.entries.remove(pos);
        }
        let img = match load_scaled(http, path, bw, bh, fit) {
            Ok(p) => Some(Arc::new(p)),
            Err(e) => {
                eprintln!("openworship-projector: picture {path}: {e}");
                None
            }
        };
        self.entries.push((key, img.clone(), Instant::now()));
        while self.entries.len() > IMAGE_CACHE_SIZE {
            self.entries.remove(0);
        }
        img
    }
}

fn load_scaled(http: &Http, path: &str, bw: u32, bh: u32, fit: Fit) -> Result<Pixmap, String> {
    let bytes = http.get(path)?;
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    // Photos taken sideways are shown upright, as browsers do.
    let orientation =
        image::ImageDecoder::orientation(&mut decoder).unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
    let scale = match fit {
        Fit::Cover => (bw as f32 / iw).max(bh as f32 / ih),
        Fit::Contain => (bw as f32 / iw).min(bh as f32 / ih),
    };
    let dw = ((iw * scale).round() as u32).max(1);
    let dh = ((ih * scale).round() as u32).max(1);
    // Triangle filtering averages every source pixel when shrinking: no shimmer or jaggies.
    let rgba = image::imageops::resize(&img.into_rgba8(), dw, dh, image::imageops::FilterType::Triangle);
    let mut data = rgba.into_raw();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(dw, dh).ok_or("empty picture")?)
        .ok_or_else(|| "bad picture".into())
}

pub struct Renderer {
    pub text: TextPainter,
    images: ImageCache,
    http: Http,
    ui_family: String,
}

/// Canvas sizes the server keeps scaled copies of (SlideCanvas.svelte's BG_WIDTHS, PIC_WIDTHS).
fn bucket(px: u32, widths: &[u32]) -> u32 {
    widths.iter().copied().find(|w| *w >= px).unwrap_or(*widths.last().unwrap())
}

fn color_or(s: &str, fallback: Rgba) -> Rgba {
    parse_color(s).unwrap_or(fallback)
}

/// OpenLP's text-box alignment codes (themeAlign.js).
fn h_align(code: u8, fallback: HAlign) -> HAlign {
    match code {
        0 => HAlign::Left,
        1 => HAlign::Right,
        2 => HAlign::Center,
        3 => HAlign::Justify,
        _ => fallback,
    }
}
fn v_align(code: u8, fallback: VAlign) -> VAlign {
    match code {
        0 => VAlign::Top,
        1 => VAlign::Middle,
        2 => VAlign::Bottom,
        _ => fallback,
    }
}

/// A CSS point on the 1920x1080 stage is 4/3 of a CSS pixel.
const PT: f32 = 4.0 / 3.0;

/// The first frame drawn while nothing is known yet (no server).
pub fn black_frame(w: u32, h: u32) -> Frame {
    Frame { w, h, pixels: vec![0; (w as usize) * (h as usize)] }
}

impl Renderer {
    pub fn new(port: u16, font_dirs: &[std::path::PathBuf]) -> Renderer {
        let mut text = TextPainter::new(font_dirs);
        // The page's own font (app.css: system-ui, "Segoe UI") for alerts, logo text, countdown.
        let ui_family = text.first_family(&["Segoe UI", "Helvetica Neue", "Arial"]);
        Renderer { text, images: ImageCache { entries: Vec::new() }, http: Http::new(port), ui_family }
    }

    /// Draw `scene` for a `w` x `h` window. `now` is seconds since 1970 (for the countdown).
    pub fn render(&mut self, scene: &Scene, w: u32, h: u32, now: f64) -> Frame {
        let w = w.max(1);
        let h = h.max(1);
        let s = (w as f32 / 1920.0).min(h as f32 / 1080.0);
        let sw = ((1920.0 * s).round() as u32).clamp(1, w);
        let sh = ((1080.0 * s).round() as u32).clamp(1, h);
        let mut pix = Pixmap::new(sw, sh).expect("stage size");
        pix.fill(tiny_skia::Color::BLACK);
        self.draw_stage(&mut pix, scene, s, now);

        let ox = ((w - sw) / 2) as usize;
        let oy = ((h - sh) / 2) as usize;
        let mut pixels = vec![0u32; (w as usize) * (h as usize)];
        let src = pix.data();
        for y in 0..sh as usize {
            let row = &src[y * sw as usize * 4..(y + 1) * sw as usize * 4];
            let out = &mut pixels[(oy + y) * w as usize + ox..(oy + y) * w as usize + ox + sw as usize];
            for (o, p) in out.iter_mut().zip(row.chunks_exact(4)) {
                *o = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
            }
        }
        Frame { w, h, pixels }
    }

    fn draw_stage(&mut self, pix: &mut Pixmap, scene: &Scene, s: f32, now: f64) {
        let theme = scene.theme.as_ref();
        let slide = scene.slide.as_ref();
        let is_picture = slide.is_some_and(|sl| sl.image.is_some());
        let (sw, sh) = (pix.width(), pix.height());

        // Layer 1: the background.
        match theme {
            None if is_picture => fill_solid(pix, color_or(&scene.image_background, Rgba::BLACK)),
            None => self.media_background(pix, scene),
            Some(t) => self.theme_background(pix, t, s),
        }
        // The readability scrim of a background without a theme.
        if theme.is_none() && !is_picture && scene.media.scrim && scene.mask != Mask::Black && scene.media.dim > 0.0 {
            fill_solid(pix, Rgba::BLACK.with_alpha(scene.media.dim));
        }

        // Layer 2: the slide.
        if scene.shows_slide() {
            let slide = slide.unwrap();
            if let Some(image) = &slide.image {
                let px_w = (1920.0 * s).ceil() as u32;
                let path =
                    format!("/api/pictures/file?w={}&path={}", bucket(px_w, &[960, 1280, 1920]), url_encode(image));
                if let Some(img) = self.images.get(&self.http, &path, sw, sh, Fit::Contain) {
                    draw_centered(pix, &img, 0, 0, sw, sh);
                }
            } else {
                self.main_text(pix, scene, s);
                self.footer(pix, scene, s);
            }
        }

        // Layer 3: logo, countdown, alert (not under the black screen).
        if scene.mask != Mask::Black {
            let p = &scene.props;
            if p.logo_visible {
                if let Some(logo) = &scene.logo_image {
                    fill_solid(pix, color_or(&scene.logo_background, Rgba::BLACK));
                    let pad = (48.0 * s).round() as u32;
                    let (bw, bh) = (sw.saturating_sub(2 * pad).max(1), sh.saturating_sub(2 * pad).max(1));
                    let path = format!("/api/settings/logo?v={}", url_encode(logo));
                    if let Some(img) = self.images.get(&self.http, &path, bw, bh, Fit::Contain) {
                        draw_centered(pix, &img, pad as i32, pad as i32, bw, bh);
                    }
                } else {
                    let text = if p.logo_text.is_empty() { "OpenWorship" } else { &p.logo_text };
                    let style = self.ui_style(
                        28.0 * PT * s,
                        Rgba::WHITE.with_alpha(0.8),
                        HAlign::Right,
                        Some(800),
                        s,
                        3.0,
                        12.0,
                        0.85,
                    );
                    let spans = plain(text);
                    self.text.draw(
                        pix,
                        Rect { x: 0.0, y: 36.0 * s, w: (1920.0 - 54.0) * s, h: 120.0 * s },
                        &[&spans],
                        0.0,
                        &style,
                    );
                }
            }
            if let Some(cd) = countdown_text(p.countdown_target.as_deref(), now) {
                self.countdown(pix, &p.countdown_label, &cd, s);
            }
            if let Some(alert) = p.alert_text.as_deref().filter(|a| !a.is_empty()) {
                self.alert(pix, scene, alert, s);
            }
        }
        // Layer 4: the black screen covers everything.
        if scene.mask == Mask::Black {
            fill_solid(pix, Rgba::BLACK);
        }
    }

    fn media_background(&mut self, pix: &mut Pixmap, scene: &Scene) {
        let m = &scene.media;
        if m.kind == "solid" {
            if let Some(c) = parse_color(&m.value) {
                return fill_solid(pix, c);
            }
        }
        // OpenWorship's default: radial-gradient(ellipse at 30% 20%, #1b2a4a 0%, #0b1020 65%, #05070e 100%).
        let (w, h) = (pix.width() as f32, pix.height() as f32);
        let c = Point::from_xy(0.3 * w, 0.2 * h);
        let r = ((0.7 * w).powi(2) + (0.8 * h).powi(2)).sqrt();
        let stops = vec![
            GradientStop::new(0.0, Rgba::rgb(0x1b, 0x2a, 0x4a).skia()),
            GradientStop::new(0.65, Rgba::rgb(0x0b, 0x10, 0x20).skia()),
            GradientStop::new(1.0, Rgba::rgb(0x05, 0x07, 0x0e).skia()),
        ];
        if let Some(shader) = RadialGradient::new(c, c, r, stops, SpreadMode::Pad, Transform::identity()) {
            fill_shader(pix, shader);
        }
    }

    fn theme_background(&mut self, pix: &mut Pixmap, t: &Theme, s: f32) {
        let (sw, sh) = (pix.width(), pix.height());
        match t.background_type.as_str() {
            "image" if t.bg_url.is_some() => {
                fill_solid(pix, color_or(&t.background_color, Rgba::BLACK));
                let url = t.bg_url.as_deref().unwrap();
                let w = bucket((1920.0 * s).ceil() as u32, &[960, 1920]);
                let path = format!("{url}{}w={w}", if url.contains('?') { '&' } else { '?' });
                if let Some(img) = self.images.get(&self.http, &path, sw, sh, Fit::Cover) {
                    draw_centered(pix, &img, 0, 0, sw, sh);
                }
            }
            // Video backgrounds aren't played here (see projector/README.md): the theme colour.
            "gradient" => {
                let start = color_or(&t.background_start_color, Rgba::BLACK).skia();
                let end = color_or(&t.background_end_color, Rgba::BLACK).skia();
                let stops = vec![GradientStop::new(0.0, start), GradientStop::new(1.0, end)];
                let (w, h) = (sw as f32, sh as f32);
                let shader = if t.background_direction == "circular" {
                    // radial-gradient(circle, ...): farthest corner from the centre.
                    let c = Point::from_xy(w / 2.0, h / 2.0);
                    RadialGradient::new(
                        c,
                        c,
                        (w * w + h * h).sqrt() / 2.0,
                        stops,
                        SpreadMode::Pad,
                        Transform::identity(),
                    )
                } else {
                    let deg: f32 = match t.background_direction.as_str() {
                        "horizontal" => 90.0,
                        "leftTop" => 135.0,
                        "leftBottom" => 45.0,
                        _ => 180.0,
                    };
                    let (a, b) = css_gradient_line(deg, w, h);
                    LinearGradient::new(a, b, stops, SpreadMode::Pad, Transform::identity())
                };
                match shader {
                    Some(sh) => fill_shader(pix, sh),
                    None => fill_solid(pix, color_or(&t.background_start_color, Rgba::BLACK)),
                }
            }
            _ => fill_solid(pix, color_or(&t.background_color, Rgba::BLACK)),
        }
    }

    fn main_text(&mut self, pix: &mut Pixmap, scene: &Scene, s: f32) {
        let slide = scene.slide.as_ref().unwrap();
        let theme = scene.theme.as_ref();
        let (x, y, w, h) = match theme {
            Some(t) => (
                t.font_main_x,
                t.font_main_y,
                if t.font_main_width > 0.0 { t.font_main_width } else { 1760.0 },
                if t.font_main_height > 0.0 { t.font_main_height } else { 920.0 },
            ),
            None => (80.0, 60.0, 1760.0, 920.0),
        };
        let style = match theme {
            Some(t) => {
                let size = t.font_main_size * PT * s;
                let outline_pt = if t.font_main_outline { t.font_main_outline_size.clamp(0.0, 8.0) } else { 0.0 };
                let mut shadows = Vec::new();
                if t.font_main_shadow && t.font_main_shadow_size > 0.0 {
                    let off = t.font_main_shadow_size * PT * s;
                    shadows.push(Shadow {
                        color: color_or(&t.font_main_shadow_color, Rgba::BLACK),
                        dx: off,
                        dy: off,
                        spread: outline_pt * PT * s,
                        blur: 0.0,
                    });
                }
                TextStyle {
                    family: self.text.resolve_family(&t.font_main_name),
                    size,
                    line_height: size * (100.0 + t.font_main_line_adjustment) / 100.0,
                    letter_spacing: t.font_main_letter_adjustment * s,
                    bold: t.font_main_bold,
                    italic: t.font_main_italics,
                    color: color_or(&t.font_main_color, Rgba::WHITE),
                    align: match t.horizontal_align {
                        0 => HAlign::Left,
                        1 => HAlign::Right,
                        3 => HAlign::Justify,
                        _ => HAlign::Center,
                    },
                    valign: match t.vertical_align {
                        0 => VAlign::Top,
                        2 => VAlign::Bottom,
                        _ => VAlign::Middle,
                    },
                    outline: (outline_pt > 0.0)
                        .then(|| (color_or(&t.font_main_outline_color, Rgba::BLACK), outline_pt * PT * s)),
                    shadows,
                    pad_bottom: 0.0,
                    weight: None,
                    balance: scene.balance,
                }
            }
            None => {
                let size = 54.0 * PT * s;
                TextStyle {
                    family: self.text.resolve_family("Arial"),
                    size,
                    line_height: size * 1.2,
                    letter_spacing: 0.0,
                    bold: true,
                    italic: false,
                    color: Rgba::WHITE,
                    align: HAlign::Center,
                    valign: VAlign::Middle,
                    outline: None,
                    // 0 4px 18px rgba(0,0,0,0.9), 0 2px 4px rgba(0,0,0,0.95)
                    shadows: vec![
                        Shadow {
                            color: Rgba::BLACK.with_alpha(0.9),
                            dx: 0.0,
                            dy: 4.0 * s,
                            spread: 0.0,
                            blur: 18.0 * s,
                        },
                        Shadow {
                            color: Rgba::BLACK.with_alpha(0.95),
                            dx: 0.0,
                            dy: 2.0 * s,
                            spread: 0.0,
                            blur: 4.0 * s,
                        },
                    ],
                    pad_bottom: 0.0,
                    weight: None,
                    balance: scene.balance,
                }
            }
        };
        let rect = Rect { x: x * s, y: y * s, w: w * s, h: h * s };
        let first = parse_tagged(&slide.text, &scene.custom_tags, slide.caps);
        match &slide.second_text {
            Some(second) => {
                let second = parse_tagged(second, &scene.custom_tags, slide.caps);
                self.text.draw(pix, rect, &[&first, &second], 40.0 * s, &style);
            }
            None => self.text.draw(pix, rect, &[&first], 0.0, &style),
        }
    }

    fn footer(&mut self, pix: &mut Pixmap, scene: &Scene, s: f32) {
        let slide = scene.slide.as_ref().unwrap();
        if slide.footer.is_empty() {
            return;
        }
        let (rect, style) = match scene.theme.as_ref() {
            None => {
                let size = 16.0 * PT * s;
                (
                    Rect { x: 40.0 * s, y: 1000.0 * s, w: 1840.0 * s, h: 60.0 * s },
                    TextStyle {
                        family: self.text.resolve_family("Arial"),
                        size,
                        line_height: size * 1.15,
                        letter_spacing: 0.0,
                        bold: false,
                        italic: false,
                        color: Rgba::WHITE.with_alpha(0.75),
                        align: HAlign::Center,
                        valign: VAlign::Top,
                        outline: None,
                        shadows: Vec::new(),
                        pad_bottom: 0.0,
                        weight: None,
                        balance: false,
                    },
                )
            }
            Some(t) => {
                // SlideCanvas.svelte's showFooter: the theme can hide the footer.
                if t.font_footer_size <= 0.0
                    || (t.font_footer_override && (t.font_footer_height <= 0.0 || t.font_footer_width <= 0.0))
                    || t.font_footer_y >= 1080.0
                    || t.font_footer_y + t.font_footer_height.max(1.0) <= 0.0
                {
                    return;
                }
                let size = t.font_footer_size * PT * s;
                let outline_pt = if t.font_footer_outline { t.font_footer_outline_size.clamp(0.0, 8.0) } else { 0.0 };
                let mut shadows = Vec::new();
                if t.font_footer_shadow && t.font_footer_shadow_size > 0.0 {
                    let off = t.font_footer_shadow_size * PT * s;
                    shadows.push(Shadow {
                        color: color_or(&t.font_footer_shadow_color, Rgba::BLACK),
                        dx: off,
                        dy: off,
                        spread: outline_pt * PT * s,
                        blur: 0.0,
                    });
                }
                let valign = v_align(t.vertical_align_footer, VAlign::Top);
                (
                    Rect {
                        x: t.font_footer_x * s,
                        y: t.font_footer_y * s,
                        w: if t.font_footer_width > 0.0 { t.font_footer_width } else { 1900.0 } * s,
                        h: if t.font_footer_height > 0.0 { t.font_footer_height } else { 80.0 } * s,
                    },
                    TextStyle {
                        family: self.text.resolve_family(&t.font_footer_name),
                        size,
                        line_height: size * 1.15,
                        letter_spacing: 0.0,
                        bold: t.font_footer_bold,
                        italic: t.font_footer_italics,
                        color: color_or(&t.font_footer_color, Rgba::WHITE),
                        align: h_align(t.horizontal_align_footer, HAlign::Left),
                        valign,
                        outline: (outline_pt > 0.0)
                            .then(|| (color_or(&t.font_footer_outline_color, Rgba::BLACK), outline_pt * PT * s)),
                        shadows,
                        pad_bottom: if valign == VAlign::Bottom { t.font_main_size / 8.0 * s } else { 0.0 },
                        weight: None,
                        balance: false,
                    },
                )
            }
        };
        let spans = plain(&slide.footer.replace('\n', " "));
        self.text.draw(pix, rect, &[&spans], 0.0, &style);
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_style(
        &self,
        size: f32,
        color: Rgba,
        align: HAlign,
        weight: Option<u16>,
        s: f32,
        dy: f32,
        blur: f32,
        alpha: f32,
    ) -> TextStyle {
        TextStyle {
            family: self.ui_family.clone(),
            size,
            line_height: size * 1.2,
            letter_spacing: 0.0,
            bold: false,
            italic: false,
            color,
            align,
            valign: VAlign::Top,
            outline: None,
            shadows: if alpha > 0.0 {
                vec![Shadow { color: Rgba::BLACK.with_alpha(alpha), dx: 0.0, dy: dy * s, spread: 0.0, blur: blur * s }]
            } else {
                Vec::new()
            },
            pad_bottom: 0.0,
            weight,
            balance: false,
        }
    }

    fn countdown(&mut self, pix: &mut Pixmap, label: &str, time: &str, s: f32) {
        let label = if label.is_empty() { "Starting in" } else { label };
        let mut ls =
            self.ui_style(40.0 * PT * s, Rgba::WHITE.with_alpha(0.9), HAlign::Center, Some(600), s, 4.0, 16.0, 0.85);
        ls.letter_spacing = 0.14 * ls.size;
        let ts = self.ui_style(160.0 * PT * s, Rgba::WHITE, HAlign::Center, Some(800), s, 8.0, 36.0, 0.9);
        let label_spans = vec![Span { text: label.to_uppercase(), style: SpanStyle::default() }];
        let time_spans = plain(time);
        let full = 1920.0 * s;
        let lh = self.text.measure(&label_spans, &ls, full);
        let th = self.text.measure(&time_spans, &ts, full);
        let top = (1080.0 * s - (lh + 24.0 * s + th)) / 2.0;
        self.text.draw(pix, Rect { x: 0.0, y: top, w: full, h: lh }, &[&label_spans], 0.0, &ls);
        self.text.draw(pix, Rect { x: 0.0, y: top + lh + 24.0 * s, w: full, h: th }, &[&time_spans], 0.0, &ts);
    }

    fn alert(&mut self, pix: &mut Pixmap, scene: &Scene, text: &str, s: f32) {
        let a = &scene.alert;
        let style = TextStyle {
            bold: true,
            ..self.ui_style(a.size_pt * PT * s, color_or(&a.color, Rgba::WHITE), HAlign::Center, None, s, 0.0, 0.0, 0.0)
        };
        let spans = plain(text);
        let inner_w = (1920.0 - 80.0) * s;
        let text_h = self.text.measure(&spans, &style, inner_w);
        let band_h = text_h + 28.0 * s;
        let full_h = 1080.0 * s;
        let y = match a.location.as_str() {
            "top" => 0.0,
            "middle" => (full_h - band_h) / 2.0,
            _ => full_h - band_h,
        };
        let bg = color_or(&a.background, Rgba::rgb(0x66, 0, 0));
        fill_rect(pix, 0.0, y, 1920.0 * s, band_h, bg);
        self.text.draw(pix, Rect { x: 40.0 * s, y: y + 14.0 * s, w: inner_w, h: text_h }, &[&spans], 0.0, &style);
    }
}

fn plain(text: &str) -> Vec<Span> {
    vec![Span { text: text.to_string(), style: SpanStyle::default() }]
}

/// `MM:SS` left until the countdown target, as the browser display shows it.
pub fn countdown_text(target: Option<&str>, now: f64) -> Option<String> {
    let t = crate::scene::parse_iso8601(target?)?;
    let diff = (t - now).floor().max(0.0) as u64;
    Some(format!("{:02}:{:02}", diff / 60, diff % 60))
}

/// Start and end of a CSS `linear-gradient(<deg>)` on a w x h box: the gradient line goes
/// through the centre, long enough that the corners get the end colours.
fn css_gradient_line(deg: f32, w: f32, h: f32) -> (Point, Point) {
    let a = deg.to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let half = (w * a.sin().abs() + h * a.cos().abs()) / 2.0;
    let (cx, cy) = (w / 2.0, h / 2.0);
    (Point::from_xy(cx - dx * half, cy - dy * half), Point::from_xy(cx + dx * half, cy + dy * half))
}

fn fill_solid(pix: &mut Pixmap, c: Rgba) {
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    fill_rect(pix, 0.0, 0.0, w, h, c);
}

fn fill_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
    if c.a == 0 {
        return;
    }
    if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w, h) {
        let mut paint = Paint::default();
        paint.set_color(c.skia());
        paint.anti_alias = false;
        pix.fill_rect(r, &paint, Transform::identity(), None);
    }
}

fn fill_shader(pix: &mut Pixmap, shader: tiny_skia::Shader) {
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    let paint = Paint { shader, ..Paint::default() };
    if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, w, h) {
        let path = PathBuilder::from_rect(r);
        pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Draw a picture (already at its drawn size) centred in the box at (x, y).
fn draw_centered(pix: &mut Pixmap, img: &Pixmap, x: i32, y: i32, bw: u32, bh: u32) {
    let ox = x + (bw as i32 - img.width() as i32) / 2;
    let oy = y + (bh as i32 - img.height() as i32) / 2;
    pix.draw_pixmap(ox, oy, img.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_lines_match_css() {
        let (a, b) = css_gradient_line(180.0, 100.0, 50.0);
        assert!((a.x - 50.0).abs() < 1e-3 && a.y.abs() < 1e-3);
        assert!((b.x - 50.0).abs() < 1e-3 && (b.y - 50.0).abs() < 1e-3);
        let (a, b) = css_gradient_line(90.0, 100.0, 50.0);
        assert!(a.x.abs() < 1e-3 && (b.x - 100.0).abs() < 1e-3);
    }

    #[test]
    fn countdown() {
        assert_eq!(countdown_text(Some("1970-01-01T00:02:05Z"), 0.0).as_deref(), Some("02:05"));
        assert_eq!(countdown_text(Some("1970-01-01T00:00:05Z"), 10.0).as_deref(), Some("00:00"));
        assert_eq!(countdown_text(None, 0.0), None);
    }

    #[test]
    fn encodes_like_encode_uri_component() {
        assert_eq!(url_encode("C:\\Снимки\\a b.jpg"), "C%3A%5C%D0%A1%D0%BD%D0%B8%D0%BC%D0%BA%D0%B8%5Ca%20b.jpg");
    }
}
