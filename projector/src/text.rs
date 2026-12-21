//! Slide text: OpenLP formatting tags into styled spans, and a text box drawn the way the
//! browser display draws it (web/src/components/SlideCanvas.svelte): wrapped in the theme's
//! box, aligned, with OpenLP's outline and shadow (display.js builds those from many hard
//! CSS text-shadows; here they are the glyph shapes grown by the same amount).

use crate::scene::FormatTag;
use cosmic_text::{
    Align, Attrs, Buffer, Color as CColor, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent,
    Weight, Wrap,
};
use std::collections::HashMap;
use tiny_skia::Pixmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0, g: 0, b: 0, a: 255 };
    pub const WHITE: Rgba = Rgba { r: 255, g: 255, b: 255, a: 255 };
    pub const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r, g, b, a: 255 }
    }
    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a: (self.a as f32 * a.clamp(0.0, 1.0)).round() as u8, ..self }
    }
    pub fn skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

/// A CSS colour as OpenLP themes and settings write them: `#RGB`, `#RRGGBB`, `#RRGGBBAA`,
/// `rgb()`/`rgba()`, or one of the common names.
pub fn parse_color(s: &str) -> Option<Rgba> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        let h = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();
        return match hex.len() {
            3 | 4 => {
                let d = |i| h(i, 1).map(|v| v * 17);
                Some(Rgba { r: d(0)?, g: d(1)?, b: d(2)?, a: if hex.len() == 4 { d(3)? } else { 255 } })
            }
            6 | 8 => {
                Some(Rgba { r: h(0, 2)?, g: h(2, 2)?, b: h(4, 2)?, a: if hex.len() == 8 { h(6, 2)? } else { 255 } })
            }
            _ => None,
        };
    }
    if let Some(inner) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")) {
        let parts: Vec<&str> = inner.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        if parts.len() < 3 {
            return None;
        }
        let c = |p: &str| -> Option<u8> {
            Some(if let Some(pct) = p.strip_suffix('%') {
                (pct.parse::<f32>().ok()? * 2.55).round().clamp(0.0, 255.0) as u8
            } else {
                p.parse::<f32>().ok()?.round().clamp(0.0, 255.0) as u8
            })
        };
        let a = match parts.get(3) {
            Some(p) => {
                let v = if let Some(pct) = p.strip_suffix('%') {
                    pct.parse::<f32>().ok()? / 100.0
                } else {
                    p.parse().ok()?
                };
                (v * 255.0f32).round().clamp(0.0, 255.0) as u8
            }
            None => 255,
        };
        return Some(Rgba { r: c(parts[0])?, g: c(parts[1])?, b: c(parts[2])?, a });
    }
    let named = match s.as_str() {
        "black" => Rgba::rgb(0, 0, 0),
        "white" => Rgba::rgb(255, 255, 255),
        "red" => Rgba::rgb(255, 0, 0),
        "green" => Rgba::rgb(0, 128, 0),
        "lime" => Rgba::rgb(0, 255, 0),
        "blue" => Rgba::rgb(0, 0, 255),
        "yellow" => Rgba::rgb(255, 255, 0),
        "orange" => Rgba::rgb(255, 165, 0),
        "pink" => Rgba::rgb(255, 192, 203),
        "purple" => Rgba::rgb(128, 0, 128),
        "gray" | "grey" => Rgba::rgb(128, 128, 128),
        "silver" => Rgba::rgb(192, 192, 192),
        "maroon" => Rgba::rgb(128, 0, 0),
        "navy" => Rgba::rgb(0, 0, 128),
        "teal" => Rgba::rgb(0, 128, 128),
        "aqua" | "cyan" => Rgba::rgb(0, 255, 255),
        "fuchsia" | "magenta" => Rgba::rgb(255, 0, 255),
        "olive" => Rgba::rgb(128, 128, 0),
        "gold" => Rgba::rgb(255, 215, 0),
        "transparent" => Rgba { r: 0, g: 0, b: 0, a: 0 },
        _ => return None,
    };
    Some(named)
}

/// What a formatting tag changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpanStyle {
    pub color: Option<Rgba>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: bool,
    pub sup: bool,
    pub sub: bool,
    pub upper: bool,
}

impl SpanStyle {
    fn apply(&mut self, d: &SpanStyle) {
        if d.color.is_some() {
            self.color = d.color;
        }
        if d.bold.is_some() {
            self.bold = d.bold;
        }
        if d.italic.is_some() {
            self.italic = d.italic;
        }
        self.underline |= d.underline;
        self.sup |= d.sup;
        self.sub |= d.sub;
        self.upper |= d.upper;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: SpanStyle,
}

/// What a custom tag's start HTML does, read from its markup and inline style (the browser
/// display allows span/strong/em/b/i/u/s/sup/sub/small/br/p with a style; this reads colour,
/// weight, slant, underline, raised/lowered and capitals from them).
fn style_from_html(html: &str) -> SpanStyle {
    let h = html.to_ascii_lowercase();
    let mut st = SpanStyle::default();
    // `color:` but not `background-color:` or `-webkit-text-fill-color:` (the same colour).
    let mut search = 0;
    while let Some(pos) = h[search..].find("color") {
        let at = search + pos;
        search = at + 5;
        let before = h[..at].chars().last();
        if matches!(before, Some('-')) {
            continue;
        }
        let rest = h[at + 5..].trim_start();
        if let Some(v) = rest.strip_prefix(':') {
            let v = v.split([';', '"', '\'']).next().unwrap_or("").trim();
            if let Some(c) = parse_color(v) {
                st.color = Some(c);
                break;
            }
        }
    }
    let has_el = |name: &str| h.contains(&format!("<{name}>")) || h.contains(&format!("<{name} "));
    if has_el("strong")
        || has_el("b")
        || h.contains("font-weight: bold")
        || h.contains("font-weight:bold")
        || h.contains("font-weight: 700")
        || h.contains("font-weight:700")
    {
        st.bold = Some(true);
    }
    if has_el("em") || has_el("i") || h.contains("italic") {
        st.italic = Some(true);
    }
    st.underline = has_el("u") || h.contains("underline");
    st.sup = has_el("sup");
    st.sub = has_el("sub");
    st.upper = h.contains("uppercase");
    st
}

fn builtin(tag: &str) -> Option<SpanStyle> {
    let color = |c| Some(SpanStyle { color: Some(c), ..Default::default() });
    match tag {
        "r" => color(Rgba::rgb(255, 0, 0)),
        "b" => color(Rgba::rgb(0, 0, 0)),
        "bl" => color(Rgba::rgb(0, 0, 255)),
        "y" => color(Rgba::rgb(255, 255, 0)),
        "g" => color(Rgba::rgb(0, 128, 0)),
        "pk" => color(Rgba::rgb(0xFF, 0xC0, 0xCB)),
        "o" => color(Rgba::rgb(0xFF, 0xA5, 0x00)),
        "pp" => color(Rgba::rgb(0x80, 0x00, 0x80)),
        "w" => color(Rgba::rgb(255, 255, 255)),
        "su" => Some(SpanStyle { sup: true, ..Default::default() }),
        "sb" => Some(SpanStyle { sub: true, ..Default::default() }),
        "p" => Some(SpanStyle::default()),
        "st" => Some(SpanStyle { bold: Some(true), ..Default::default() }),
        "it" => Some(SpanStyle { italic: Some(true), ..Default::default() }),
        "u" => Some(SpanStyle { underline: true, ..Default::default() }),
        "uc" => Some(SpanStyle { upper: true, ..Default::default() }),
        _ => None,
    }
}

enum TagKind {
    Start { end: String, style: SpanStyle, paragraph: bool },
    End { paragraph: bool },
    Break,
}

/// The tag table: OpenLP's own tags first, then the custom ones (the first definition of a
/// tag string wins, as in OpenLP), longest first so `{bl}` isn't read as `{b}`.
fn tag_table(custom: &[FormatTag]) -> Vec<(String, TagKind)> {
    let mut v: Vec<(String, TagKind)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for name in ["r", "b", "bl", "y", "g", "pk", "o", "pp", "w", "su", "sb", "p", "st", "it", "u", "uc"] {
        let start = format!("{{{name}}}");
        let end = format!("{{/{name}}}");
        seen.insert(start.clone());
        seen.insert(end.clone());
        v.push((start, TagKind::Start { end: end.clone(), style: builtin(name).unwrap(), paragraph: name == "p" }));
        v.push((end, TagKind::End { paragraph: name == "p" }));
    }
    for t in custom {
        if !t.start_tag.is_empty() && seen.insert(t.start_tag.clone()) {
            let paragraph = t.start_html.to_ascii_lowercase().contains("<p");
            v.push((
                t.start_tag.clone(),
                TagKind::Start { end: t.end_tag.clone(), style: style_from_html(&t.start_html), paragraph },
            ));
        }
        if !t.end_tag.is_empty() && seen.insert(t.end_tag.clone()) {
            let paragraph = t.start_html.to_ascii_lowercase().contains("<p");
            v.push((t.end_tag.clone(), TagKind::End { paragraph }));
        }
    }
    if seen.insert("{br}".into()) {
        v.push(("{br}".into(), TagKind::Break));
    }
    v.sort_by_key(|t| std::cmp::Reverse(t.0.len()));
    v
}

/// Slide text with OpenLP formatting tags as styled spans. Line breaks (`\n`, `{br}`) stay in
/// the text as `\n`; spaces are collapsed and trimmed at line ends the way HTML shows them.
pub fn parse_tagged(text: &str, custom: &[FormatTag], caps: bool) -> Vec<Span> {
    let table = tag_table(custom);
    let mut stack: Vec<(String, SpanStyle)> = Vec::new();
    let mut raw: Vec<Span> = Vec::new();
    let current = |stack: &[(String, SpanStyle)]| {
        let mut s = SpanStyle::default();
        for (_, d) in stack {
            s.apply(d);
        }
        s
    };
    let push = |raw: &mut Vec<Span>, s: &str, style: &SpanStyle| {
        if s.is_empty() {
            return;
        }
        match raw.last_mut() {
            Some(last) if last.style == *style => last.text.push_str(s),
            _ => raw.push(Span { text: s.to_string(), style: style.clone() }),
        }
    };
    let any_without_brace = table.iter().any(|(k, _)| !k.starts_with('{'));
    let mut style = SpanStyle::default();
    let mut i = 0;
    let mut plain_start = 0;
    while i < text.len() {
        let rest = &text[i..];
        let hit = if rest.starts_with('{') || any_without_brace {
            table.iter().find(|(k, _)| rest.starts_with(k.as_str()))
        } else {
            None
        };
        if let Some((key, kind)) = hit {
            push(&mut raw, &text[plain_start..i], &style);
            match kind {
                TagKind::Start { end, style: d, paragraph } => {
                    if *paragraph {
                        push(&mut raw, "\n", &style);
                    }
                    stack.push((end.clone(), d.clone()));
                }
                TagKind::End { paragraph } => {
                    if let Some(pos) = stack.iter().rposition(|(e, _)| e == key) {
                        stack.remove(pos);
                    }
                    if *paragraph {
                        push(&mut raw, "\n", &style);
                    }
                }
                TagKind::Break => push(&mut raw, "\n", &style),
            }
            style = current(&stack);
            i += key.len();
            plain_start = i;
        } else {
            i += rest.chars().next().map(char::len_utf8).unwrap_or(1);
        }
    }
    push(&mut raw, &text[plain_start..], &style);

    // HTML whitespace: runs of spaces become one, none at the start or end of a line.
    let mut out: Vec<Span> = Vec::new();
    let mut at_line_start = true;
    let mut pending_space = false;
    for span in raw {
        let mut t = String::with_capacity(span.text.len());
        for c in span.text.chars() {
            if c == '\n' {
                pending_space = false;
                at_line_start = true;
                t.push('\n');
            } else if c.is_whitespace() {
                if !at_line_start {
                    pending_space = true;
                }
            } else {
                if pending_space {
                    // The space belongs to the text before it (no underline under it when
                    // an underlined word follows), as in HTML.
                    match out.last_mut() {
                        Some(prev) if t.is_empty() => prev.text.push(' '),
                        _ => t.push(' '),
                    }
                    pending_space = false;
                }
                t.push(c);
                at_line_start = false;
            }
        }
        if span.style.upper || caps {
            t = t.to_uppercase();
        }
        if !t.is_empty() {
            match out.last_mut() {
                Some(last) if last.style == span.style => last.text.push_str(&t),
                _ => out.push(Span { text: t, style: span.style }),
            }
        }
    }
    // A last line break shows no empty line in HTML; doubled {p} breaks neither.
    while let Some(last) = out.last_mut() {
        let trimmed = last.text.trim_end_matches('\n').len();
        last.text.truncate(trimmed);
        if last.text.is_empty() {
            out.pop();
        } else {
            break;
        }
    }
    out
}

/// The spans cut at their line breaks: one list of spans per written line.
fn split_lines(spans: &[Span]) -> Vec<Vec<Span>> {
    let mut lines = vec![Vec::new()];
    for span in spans {
        for (i, part) in span.text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
            }
            if !part.is_empty() {
                lines.last_mut().unwrap().push(Span { text: part.to_string(), style: span.style.clone() });
            }
        }
    }
    lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Right,
    Center,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

/// A shadow behind the text: the glyphs grown by `spread`, softened by `blur`, moved by
/// (`dx`, `dy`). Sizes in device pixels.
#[derive(Debug, Clone, Copy)]
pub struct Shadow {
    pub color: Rgba,
    pub dx: f32,
    pub dy: f32,
    pub spread: f32,
    pub blur: f32,
}

#[derive(Debug, Clone)]
pub struct TextStyle {
    /// A family name the font database has, or empty for the default sans-serif.
    pub family: String,
    pub size: f32,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
    pub align: HAlign,
    pub valign: VAlign,
    /// Outline colour and thickness (device pixels).
    pub outline: Option<(Rgba, f32)>,
    pub shadows: Vec<Shadow>,
    pub pad_bottom: f32,
    /// Weight for text without bold (e.g. 800 for the countdown).
    pub weight: Option<u16>,
    /// "Even out wrapped lines": each written line wrapped evenly (CSS text-wrap: balance).
    pub balance: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct TextPainter {
    pub fonts: FontSystem,
    swash: SwashCache,
    families: HashMap<String, String>,
}

/// Grey-level mask with its position on the pixmap.
struct Mask {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    data: Vec<u8>,
}

impl TextPainter {
    pub fn new(extra_font_dirs: &[std::path::PathBuf]) -> TextPainter {
        let mut fonts = FontSystem::new();
        for dir in extra_font_dirs {
            fonts.db_mut().load_fonts_dir(dir);
        }
        let mut p = TextPainter { fonts, swash: SwashCache::new(), families: HashMap::new() };
        // The browser's sans-serif: Arial on Windows; it has Cyrillic.
        let sans = p.resolve_family("Arial");
        if !sans.is_empty() {
            p.fonts.db_mut().set_sans_serif_family(sans);
        }
        p
    }

    fn has_family(&self, lname: &str) -> Option<String> {
        self.fonts
            .db()
            .faces()
            .find_map(|f| f.families.iter().find(|(n, _)| n.to_lowercase() == lname).map(|(n, _)| n.clone()))
    }

    /// The theme's font if this computer has it, else Arial (what the browser display falls
    /// back to), else another common sans-serif; empty means the database's default.
    pub fn resolve_family(&mut self, name: &str) -> String {
        let key = name.trim().to_lowercase();
        if let Some(f) = self.families.get(&key) {
            return f.clone();
        }
        let found = self.has_family(&key).or_else(|| {
            ["arial", "liberation sans", "dejavu sans", "helvetica", "segoe ui"].iter().find_map(|n| self.has_family(n))
        });
        let f = found.unwrap_or_default();
        self.families.insert(key, f.clone());
        f
    }

    /// The first family of `names` this computer has (empty: the default sans-serif).
    pub fn first_family(&mut self, names: &[&str]) -> String {
        for n in names {
            if let Some(f) = self.has_family(&n.to_lowercase()) {
                return f;
            }
        }
        String::new()
    }

    fn layout(&mut self, spans: &[Span], style: &TextStyle, width: f32) -> Buffer {
        let metrics = Metrics::new(style.size.max(1.0), style.line_height.max(1.0));
        let mut buf = Buffer::new(&mut self.fonts, metrics);
        buf.set_wrap(&mut self.fonts, Wrap::WordOrGlyph);
        buf.set_size(&mut self.fonts, Some(width.max(1.0)), None);
        let family = if style.family.is_empty() { Family::SansSerif } else { Family::Name(&style.family) };
        let base_weight = Weight(style.weight.unwrap_or(if style.bold { 700 } else { 400 }));
        let mut base = Attrs::new()
            .family(family)
            .weight(base_weight)
            .style(if style.italic { Style::Italic } else { Style::Normal })
            .color(CColor::rgba(style.color.r, style.color.g, style.color.b, style.color.a));
        if style.letter_spacing != 0.0 {
            base = base.letter_spacing(style.letter_spacing / style.size.max(1.0));
        }
        let attrs: Vec<(&str, Attrs)> = spans
            .iter()
            .map(|s| {
                let mut a = base.clone();
                let st = &s.style;
                if let Some(c) = st.color {
                    a = a.color(CColor::rgba(c.r, c.g, c.b, c.a));
                }
                if let Some(b) = st.bold {
                    a = a.weight(if b { Weight::BOLD } else { Weight::NORMAL });
                }
                if let Some(i) = st.italic {
                    a = a.style(if i { Style::Italic } else { Style::Normal });
                }
                let mut meta = 0;
                if st.sup {
                    meta |= 1;
                    a = a.metrics(Metrics::new(style.size * 0.75, style.line_height));
                } else if st.sub {
                    meta |= 2;
                    a = a.metrics(Metrics::new(style.size * 0.83, style.line_height));
                }
                if st.underline {
                    meta |= 4;
                }
                (s.text.as_str(), a.metadata(meta))
            })
            .collect();
        let align = match style.align {
            HAlign::Left => Align::Left,
            HAlign::Right => Align::Right,
            HAlign::Center => Align::Center,
            HAlign::Justify => Align::Justified,
        };
        buf.set_rich_text(&mut self.fonts, attrs, &base, Shaping::Advanced, Some(align));
        buf
    }

    /// CSS `text-wrap: balance` (Chromium): a line that wraps into two to six lines gets the
    /// narrowest width that keeps that many lines, so the lines come out about even. Returns
    /// the width the buffer is laid out at.
    fn balance_width(&mut self, buf: &mut Buffer, width: f32) -> f32 {
        let lines = buf.layout_runs().count();
        if !(2..=6).contains(&lines) {
            return width;
        }
        let (mut lo, mut hi) = (width / lines as f32 * 0.8, width);
        for _ in 0..12 {
            let mid = (lo + hi) / 2.0;
            buf.set_size(&mut self.fonts, Some(mid), None);
            if buf.layout_runs().count() <= lines {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        buf.set_size(&mut self.fonts, Some(hi), None);
        hi
    }

    fn content_height(buf: &Buffer) -> f32 {
        buf.layout_runs().map(|r| r.line_top + r.line_height).fold(0.0, f32::max)
    }

    /// Height the spans take at this width.
    pub fn measure(&mut self, spans: &[Span], style: &TextStyle, width: f32) -> f32 {
        let buf = self.layout(spans, style, width);
        Self::content_height(&buf)
    }

    /// Draw text columns (one, or two for a second Bible version) in `rect`, clipped to it.
    pub fn draw(&mut self, pix: &mut Pixmap, rect: Rect, columns: &[&[Span]], gap: f32, style: &TextStyle) {
        if columns.iter().all(|c| c.is_empty()) || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let n = columns.len().max(1) as f32;
        let col_w = ((rect.w - gap * (n - 1.0)) / n).max(1.0);
        // Laid-out pieces with their place in the box: one per column, or with "even out
        // wrapped lines" one per written line, each wrapped as evenly as it can.
        let mut pieces: Vec<(Buffer, f32, f32)> = Vec::new();
        let mut content_h: f32 = 0.0;
        for (ci, spans) in columns.iter().enumerate() {
            let col_x = ci as f32 * (col_w + gap);
            if !style.balance {
                let buf = self.layout(spans, style, col_w);
                content_h = content_h.max(Self::content_height(&buf));
                pieces.push((buf, col_x, 0.0));
                continue;
            }
            let mut y = 0.0;
            for line in split_lines(spans) {
                if line.iter().all(|s| s.text.is_empty()) {
                    y += style.line_height;
                    continue;
                }
                let mut buf = self.layout(&line, style, col_w);
                let bw = self.balance_width(&mut buf, col_w);
                let x = match style.align {
                    HAlign::Left | HAlign::Justify => 0.0,
                    HAlign::Right => col_w - bw,
                    HAlign::Center => (col_w - bw) / 2.0,
                };
                let h = Self::content_height(&buf);
                pieces.push((buf, col_x + x, y));
                y += h;
            }
            content_h = content_h.max(y);
        }
        let top = rect.y
            + match style.valign {
                VAlign::Top => 0.0,
                VAlign::Middle => (rect.h - content_h) / 2.0,
                VAlign::Bottom => rect.h - content_h - style.pad_bottom,
            };

        // Working area: the box plus room for the outline and shadows of glyphs just outside it.
        let outline_r = style.outline.map(|(_, r)| r).unwrap_or(0.0);
        let margin = style
            .shadows
            .iter()
            .map(|s| s.spread + s.dx.abs().max(s.dy.abs()) + s.blur * 2.0)
            .fold(outline_r, f32::max)
            .ceil() as i32
            + 2;
        let x0 = rect.x.floor() as i32 - margin;
        let y0 = rect.y.floor() as i32 - margin;
        let w = (rect.w.ceil() as i32 + 2 * margin + 1).max(1) as usize;
        let h = (rect.h.ceil() as i32 + 2 * margin + 1).max(1) as usize;
        let mut mask = Mask { x0, y0, w, h, data: vec![0u8; w * h] };
        let mut fill = vec![[0u8; 4]; w * h];

        let size = style.size;
        for (buf, px, py) in pieces.iter() {
            let col_x = rect.x + px - x0 as f32;
            let top = top + py;
            for run in buf.layout_runs() {
                for g in run.glyphs.iter() {
                    let shift = match g.metadata & 3 {
                        1 => -0.3375 * size,
                        2 => 0.2 * size,
                        _ => 0.0,
                    };
                    let line_y = top - y0 as f32 + run.line_y;
                    let pg = g.physical((col_x, line_y + shift), 1.0);
                    let c = g.color_opt.map(|c| Rgba { r: c.r(), g: c.g(), b: c.b(), a: c.a() }).unwrap_or(style.color);
                    if let Some(img) = self.swash.get_image(&mut self.fonts, pg.cache_key) {
                        let gx = pg.x + img.placement.left;
                        let gy = pg.y - img.placement.top;
                        let (iw, ih) = (img.placement.width as i32, img.placement.height as i32);
                        for yy in 0..ih {
                            let py = gy + yy;
                            if py < 0 || py >= h as i32 {
                                continue;
                            }
                            for xx in 0..iw {
                                let px = gx + xx;
                                if px < 0 || px >= w as i32 {
                                    continue;
                                }
                                let si = (yy * iw + xx) as usize;
                                let (cov, src) = match img.content {
                                    SwashContent::Mask => {
                                        let cov = img.data[si];
                                        (cov, premul(c, cov))
                                    }
                                    SwashContent::SubpixelMask => {
                                        let d = &img.data[si * 4..si * 4 + 4];
                                        let cov = ((d[0] as u16 + d[1] as u16 + d[2] as u16) / 3) as u8;
                                        (cov, premul(c, cov))
                                    }
                                    SwashContent::Color => {
                                        let d = &img.data[si * 4..si * 4 + 4];
                                        let a = d[3];
                                        (a, [mul(d[0], a), mul(d[1], a), mul(d[2], a), a])
                                    }
                                };
                                if cov == 0 {
                                    continue;
                                }
                                let di = py as usize * w + px as usize;
                                mask.data[di] = mask.data[di].saturating_add(cov);
                                fill[di] = over(src, fill[di]);
                            }
                        }
                    }
                    if g.metadata & 4 != 0 {
                        let uy = (line_y + size * 0.11).round() as i32;
                        let th = (size / 16.0).round().max(1.0) as i32;
                        let ux0 = (col_x + g.x).floor() as i32;
                        let ux1 = (col_x + g.x + g.w).ceil() as i32;
                        for py in uy..uy + th {
                            for px in ux0..ux1 {
                                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                                    let di = py as usize * w + px as usize;
                                    mask.data[di] = 255;
                                    fill[di] = premul(c, 255);
                                }
                            }
                        }
                    }
                }
            }
        }
        // Glyph caches grow with every size and font; a few thousand glyphs are plenty.
        if self.swash.image_cache.len() > 4000 {
            self.swash.image_cache.clear();
        }

        let clip = (
            rect.x.floor().max(0.0) as i32,
            rect.y.floor().max(0.0) as i32,
            ((rect.x + rect.w).ceil() as i32).min(pix.width() as i32),
            ((rect.y + rect.h).ceil() as i32).min(pix.height() as i32),
        );
        // Shadows under the outline, the outline under the text (CSS draws text-shadows under
        // the text, the first listed on top: OpenLP lists the outline first).
        let mut dilated_cache: Option<(i32, Vec<u8>)> = None;
        let mut dilated = |r: f32| -> Vec<u8> {
            let ri = r.round() as i32;
            if ri <= 0 {
                return mask.data.clone();
            }
            if let Some((cr, d)) = &dilated_cache {
                if *cr == ri {
                    return d.clone();
                }
            }
            let d = dilate(&mask.data, mask.w, mask.h, ri as usize);
            dilated_cache = Some((ri, d.clone()));
            d
        };
        for s in &style.shadows {
            let mut m = dilated(s.spread);
            if s.blur >= 1.0 {
                box_blur(&mut m, mask.w, mask.h, (s.blur / 2.0).round().max(1.0) as usize);
                box_blur(&mut m, mask.w, mask.h, (s.blur / 2.0).round().max(1.0) as usize);
            }
            composite_mask(pix, clip, &m, &mask, s.color, s.dx.round() as i32, s.dy.round() as i32);
        }
        if let Some((color, r)) = style.outline {
            let m = dilated(r);
            composite_mask(pix, clip, &m, &mask, color, 0, 0);
        }
        // The text itself.
        let stride = pix.width() as usize;
        let data = pix.data_mut();
        for py in clip.1..clip.3 {
            let my = py - mask.y0;
            if my < 0 || my as usize >= mask.h {
                continue;
            }
            for px in clip.0..clip.2 {
                let mx = px - mask.x0;
                if mx < 0 || mx as usize >= mask.w {
                    continue;
                }
                let src = fill[my as usize * mask.w + mx as usize];
                if src[3] == 0 {
                    continue;
                }
                let di = (py as usize * stride + px as usize) * 4;
                let dst = [data[di], data[di + 1], data[di + 2], data[di + 3]];
                data[di..di + 4].copy_from_slice(&over(src, dst));
            }
        }
    }
}

#[inline]
fn mul(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}

#[inline]
fn premul(c: Rgba, cov: u8) -> [u8; 4] {
    let a = mul(c.a, cov);
    [mul(c.r, a), mul(c.g, a), mul(c.b, a), a]
}

/// Premultiplied source over destination.
#[inline]
fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let inv = 255 - src[3];
    [
        src[0].saturating_add(mul(dst[0], inv)),
        src[1].saturating_add(mul(dst[1], inv)),
        src[2].saturating_add(mul(dst[2], inv)),
        src[3].saturating_add(mul(dst[3], inv)),
    ]
}

fn composite_mask(pix: &mut Pixmap, clip: (i32, i32, i32, i32), m: &[u8], geo: &Mask, color: Rgba, dx: i32, dy: i32) {
    let stride = pix.width() as usize;
    let data = pix.data_mut();
    for py in clip.1..clip.3 {
        let my = py - geo.y0 - dy;
        if my < 0 || my as usize >= geo.h {
            continue;
        }
        for px in clip.0..clip.2 {
            let mx = px - geo.x0 - dx;
            if mx < 0 || mx as usize >= geo.w {
                continue;
            }
            let cov = m[my as usize * geo.w + mx as usize];
            if cov == 0 {
                continue;
            }
            let di = (py as usize * stride + px as usize) * 4;
            let dst = [data[di], data[di + 1], data[di + 2], data[di + 3]];
            data[di..di + 4].copy_from_slice(&over(premul(color, cov), dst));
        }
    }
}

/// Maximum over a window of `2r + 1` (van Herk / Gil-Werman: three passes, whatever `r`).
fn max_filter_1d(src: &[u8], out: &mut [u8], r: usize, g: &mut Vec<u8>, hbuf: &mut Vec<u8>) {
    let n = src.len();
    let k = 2 * r + 1;
    let padded = n + 2 * r;
    let len = padded.div_ceil(k) * k;
    g.clear();
    g.resize(len, 0);
    hbuf.clear();
    hbuf.resize(len, 0);
    let at = |i: usize| if i >= r && i - r < n { src[i - r] } else { 0 };
    for i in 0..len {
        let v = at(i);
        g[i] = if i % k == 0 { v } else { g[i - 1].max(v) };
    }
    for i in (0..len).rev() {
        let v = at(i);
        hbuf[i] = if i % k == k - 1 || i == len - 1 { v } else { hbuf[i + 1].max(v) };
    }
    for (x, o) in out.iter_mut().enumerate().take(n) {
        *o = hbuf[x].max(g[x + k - 1]);
    }
}

/// The mask grown by `r` pixels in every direction (a square, like OpenLP's grid of shadows).
pub fn dilate(src: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    let (mut g, mut hb) = (Vec::new(), Vec::new());
    let mut tmp = vec![0u8; w * h];
    for y in 0..h {
        max_filter_1d(&src[y * w..(y + 1) * w], &mut tmp[y * w..(y + 1) * w], r, &mut g, &mut hb);
    }
    let mut out = vec![0u8; w * h];
    let mut col = vec![0u8; h];
    let mut res = vec![0u8; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = tmp[y * w + x];
        }
        max_filter_1d(&col, &mut res, r, &mut g, &mut hb);
        for y in 0..h {
            out[y * w + x] = res[y];
        }
    }
    out
}

/// One box-blur pass of radius `r` across and down (twice in a row is close to a Gaussian).
pub fn box_blur(m: &mut [u8], w: usize, h: usize, r: usize) {
    let mut line = vec![0u8; w.max(h)];
    let div = (2 * r + 1) as u32;
    let mut pass = |get: &dyn Fn(usize) -> usize, n: usize, m: &mut [u8]| {
        let mut sum: u32 = 0;
        for i in 0..n {
            line[i] = m[get(i)];
        }
        for &v in line.iter().take(r.min(n)) {
            sum += v as u32;
        }
        for i in 0..n {
            if i + r < n {
                sum += line[i + r] as u32;
            }
            if i > r {
                sum -= line[i - r - 1] as u32;
            }
            m[get(i)] = (sum / div) as u8;
        }
    };
    for y in 0..h {
        pass(&|i| y * w + i, w, m);
    }
    for x in 0..w {
        pass(&|i| i * w + x, h, m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(spans: &[Span]) -> Vec<&str> {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn colours() {
        assert_eq!(parse_color("#FFFFFF"), Some(Rgba::WHITE));
        assert_eq!(parse_color("#f00"), Some(Rgba::rgb(255, 0, 0)));
        assert_eq!(parse_color("rgba(0, 0, 0, 0.5)"), Some(Rgba { r: 0, g: 0, b: 0, a: 128 }));
        assert_eq!(parse_color("Yellow"), Some(Rgba::rgb(255, 255, 0)));
        assert_eq!(parse_color("nope"), None);
    }

    #[test]
    fn tags_become_spans() {
        let s = parse_tagged("Свят {r}Господ{/r}\n{su}16{/su}Защото", &[], false);
        assert_eq!(texts(&s), vec!["Свят ", "Господ", "\n", "16", "Защото"]);
        assert_eq!(s[1].style.color, Some(Rgba::rgb(255, 0, 0)));
        assert!(s[3].style.sup);
        // {bl} is blue, not {b} followed by "l}".
        let s = parse_tagged("{bl}x{/bl}", &[], false);
        assert_eq!(s[0].style.color, Some(Rgba::rgb(0, 0, 255)));
    }

    #[test]
    fn whitespace_and_caps() {
        let s = parse_tagged("  a   b  \n  в{br}\n", &[], true);
        assert_eq!(texts(&s), vec!["A B\nВ"]);
        let s = parse_tagged("{uc}ъ{/uc} ь", &[], false);
        assert_eq!(texts(&s), vec!["Ъ ", "ь"]);
    }

    #[test]
    fn custom_tags() {
        let custom = vec![FormatTag {
            start_tag: "{gold}".into(),
            end_tag: "{/gold}".into(),
            start_html: r#"<span style="-webkit-text-fill-color: #FFD700; color: #FFD700; font-weight: bold">"#.into(),
            end_html: "</span>".into(),
        }];
        let s = parse_tagged("{gold}Слава{/gold}", &custom, false);
        assert_eq!(s[0].style.color, Some(Rgba::rgb(255, 215, 0)));
        assert_eq!(s[0].style.bold, Some(true));
        // Unknown tags stay as text.
        assert_eq!(texts(&parse_tagged("{zz}a", &[], false)), vec!["{zz}a"]);
    }

    #[test]
    fn dilation_is_a_square() {
        let (w, h) = (7, 5);
        let mut m = vec![0u8; w * h];
        m[2 * w + 3] = 200;
        let d = dilate(&m, w, h, 1);
        for y in 0..h {
            for x in 0..w {
                let inside = (1..=3).contains(&y) && (2..=4).contains(&x);
                assert_eq!(d[y * w + x], if inside { 200 } else { 0 }, "{x},{y}");
            }
        }
        let d = dilate(&m, w, h, 3);
        assert_eq!(d[0], 200);
        assert_eq!(d[w * h - 1], 200);
    }
}
