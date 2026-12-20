use quick_xml::events::{BytesCData, BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};
use std::collections::HashMap;
use std::io::Cursor;

use crate::model::{SectionType, Slide};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedVerse {
    pub verse_type: String,
    pub label: String,
    pub raw_text: String,
}

impl ParsedVerse {
    pub fn key(&self) -> String {
        format!("{}{}", self.verse_type.to_ascii_lowercase(), self.label)
    }

    pub fn display_tag(&self) -> String {
        let prefix = match self.verse_type.to_ascii_lowercase().as_str() {
            "v" => "V",
            "c" => "C",
            "b" => "B",
            "p" => "P",
            "i" => "I",
            "e" => "E",
            "custom" => "",
            _ => "O",
        };
        if prefix.is_empty() {
            self.label.clone()
        } else {
            format!("{}{}", prefix, self.label)
        }
    }
}

/// Strip inline ChordPro chords like `[G]`, `[Em7]`, `[C#m/G#]`, `[D7]` while leaving
/// ordinary bracketed text (like Cyrillic notes) intact.
pub fn strip_chords(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '[' {
            let mut buf = String::new();
            let mut closed = false;
            for nc in chars.by_ref() {
                if nc == ']' {
                    closed = true;
                    break;
                }
                buf.push(nc);
            }
            if closed && is_chord_token(&buf) {
                continue;
            }
            out.push('[');
            out.push_str(&buf);
            if closed {
                out.push(']');
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn is_chord_token(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.len() > 12 {
        return false;
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !matches!(first, 'A'..='G' | 'H') {
        return false;
    }
    chars.all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '#' | 'b' | '/' | '+' | '-' | '°' | 'Δ' | '(' | ')')
    })
}

/// Parse OpenLP song or custom_slide XML into verses.
pub fn parse_openlp_xml(xml: &str) -> Vec<ParsedVerse> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut verses = Vec::new();
    let mut current_type = String::new();
    let mut current_label = String::new();
    let mut current_text = String::new();
    let mut in_verse = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == b"verse" => {
                in_verse = true;
                current_type.clear();
                current_label.clear();
                current_text.clear();
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    let val = attr.unescape_value().unwrap_or_default().into_owned();
                    if key == b"type" {
                        current_type = val;
                    } else if key == b"label" {
                        current_label = val;
                    }
                }
                if current_type.is_empty() {
                    current_type = "v".to_string();
                }
                if current_label.is_empty() {
                    current_label = (verses.len() + 1).to_string();
                }
            }
            Ok(Event::CData(e)) if in_verse => {
                if let Ok(text) = std::str::from_utf8(e.as_ref()) {
                    current_text.push_str(text);
                }
            }
            Ok(Event::Text(e)) if in_verse => {
                if let Ok(text) = e.unescape() {
                    current_text.push_str(&text);
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == b"verse" => {
                in_verse = false;
                verses.push(ParsedVerse {
                    verse_type: current_type.clone(),
                    label: current_label.clone(),
                    raw_text: current_text.trim().to_string(),
                });
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    // Fallback if XML was plain text or malformed
    if verses.is_empty() && !xml.trim().is_empty() && !xml.trim_start().starts_with('<') {
        for (idx, chunk) in xml.split("\n\n").enumerate() {
            let trimmed = chunk.trim();
            if !trimmed.is_empty() {
                verses.push(ParsedVerse {
                    verse_type: "v".to_string(),
                    label: (idx + 1).to_string(),
                    raw_text: trimmed.to_string(),
                });
            }
        }
    }

    verses
}

/// Expand parsed verses according to OpenLP `verse_order` (e.g. "v1 c1 v2 c1").
pub fn build_song_slides(
    song_id: i64,
    xml: &str,
    verse_order: &str,
    footer: Option<String>,
) -> Vec<Slide> {
    let parsed = parse_openlp_xml(xml);
    let mut by_key: HashMap<String, &ParsedVerse> = HashMap::new();
    for v in &parsed {
        by_key.entry(v.key()).or_insert(v);
    }

    let ordered: Vec<&ParsedVerse> = if !verse_order.trim().is_empty() {
        let mut list = Vec::new();
        for tok in verse_order.split_whitespace() {
            let key = tok.to_ascii_lowercase();
            if let Some(v) = by_key.get(&key) {
                list.push(*v);
            }
        }
        if list.is_empty() {
            parsed.iter().collect()
        } else {
            list
        }
    } else {
        parsed.iter().collect()
    };

    ordered
        .into_iter()
        .enumerate()
        .map(|(idx, v)| {
            let clean = strip_chords(&v.raw_text);
            Slide {
                id: format!("song-{}-{}", song_id, idx),
                tag: v.display_tag(),
                openlp_key: Some(v.key()),
                section_type: SectionType::from_openlp_type(&v.verse_type),
                text: clean,
                raw_text: v.raw_text.clone(),
                footer: footer.clone(),
                verse_ref: None,
                bible_meta: None,
            }
        })
        .collect()
}

/// Update a single verse (by `openlp_key` like `"v1"`) inside OpenLP XML and re-serialize.
pub fn update_verse_in_xml(xml: &str, openlp_key: &str, new_raw_text: &str) -> String {
    let mut verses = parse_openlp_xml(xml);
    let target = openlp_key.to_ascii_lowercase();
    let mut updated = false;
    for v in &mut verses {
        if v.key() == target {
            v.raw_text = new_raw_text.to_string();
            updated = true;
        }
    }
    if !updated {
        verses.push(ParsedVerse {
            verse_type: "v".to_string(),
            label: (verses.len() + 1).to_string(),
            raw_text: new_raw_text.to_string(),
        });
    }
    serialize_openlp_xml(&verses)
}

/// Serialize verses back into canonical OpenLP `<song version="1.0"><lyrics>...</lyrics></song>` XML.
pub fn serialize_openlp_xml(verses: &[ParsedVerse]) -> String {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let _ = writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new(
        "1.0",
        Some("UTF-8"),
        None,
    )));
    let mut song = BytesStart::new("song");
    song.push_attribute(("version", "1.0"));
    let _ = writer.write_event(Event::Start(song));
    let _ = writer.write_event(Event::Start(BytesStart::new("lyrics")));

    for v in verses {
        let mut verse = BytesStart::new("verse");
        verse.push_attribute(("type", v.verse_type.as_str()));
        verse.push_attribute(("label", v.label.as_str()));
        let _ = writer.write_event(Event::Start(verse));
        let _ = writer.write_event(Event::CData(BytesCData::new(&v.raw_text)));
        let _ = writer.write_event(Event::End(BytesEnd::new("verse")));
    }

    let _ = writer.write_event(Event::End(BytesEnd::new("lyrics")));
    let _ = writer.write_event(Event::End(BytesEnd::new("song")));

    String::from_utf8(writer.into_inner().into_inner()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_chordpro_preserves_cyrillic() {
        let raw = "[G]Хвалете с [Em]възторг не[Am]бесния [D7]Цар!\n[припев] остава";
        let clean = strip_chords(raw);
        assert_eq!(clean, "Хвалете с възторг небесния Цар!\n[припев] остава");
    }

    #[test]
    fn parses_and_orders_openlp_xml() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?>
<song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[[G]Line 1]]></verse><verse type="c" label="1"><![CDATA[Chorus line]]></verse></lyrics></song>"#;
        let slides = build_song_slides(1, xml, "v1 c1 v1", None);
        assert_eq!(slides.len(), 3);
        assert_eq!(slides[0].tag, "V1");
        assert_eq!(slides[0].text, "Line 1");
        assert_eq!(slides[0].raw_text, "[G]Line 1");
        assert_eq!(slides[1].tag, "C1");
        assert_eq!(slides[1].section_type, SectionType::Chorus);
        assert_eq!(slides[2].tag, "V1");
    }

    #[test]
    fn updates_verse_roundtrip() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?><song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[Old]]></verse></lyrics></song>"#;
        let updated = update_verse_in_xml(xml, "v1", "New [G]text");
        let parsed = parse_openlp_xml(&updated);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].raw_text, "New [G]text");
    }
}
