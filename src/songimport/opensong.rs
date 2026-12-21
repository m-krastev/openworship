//! OpenSong song files (XML without an extension), ported from OpenLP's `OpenSongImport`
//! (importers/opensong.py): `[V1]`-style section markers, `.`-chord lines, `|` line breaks,
//! `||` optional splits, and the `<presentation>` order.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::builder::{VERSE_TAGS, normalize_str};
use super::xmltree;
use super::{ImportedSong, SongBuilder, err};

/// OpenLP's `VerseType.from_loose_input` → tag letter (Other when unknown).
fn loose_tag(name: &str) -> char {
    const NAMES: [&str; 7] = ["verse", "chorus", "bridge", "pre-chorus", "intro", "ending", "other"];
    let n = name.to_lowercase();
    if n.chars().count() > 1 {
        NAMES.iter().position(|x| *x == n).map(|i| VERSE_TAGS[i]).unwrap_or('o')
    } else if let Some(c) = n.chars().next() {
        if VERSE_TAGS.contains(&c) { c } else { 'o' }
    } else {
        'o'
    }
}

fn type_index(tag: char) -> usize {
    VERSE_TAGS.iter().position(|t| *t == tag).unwrap_or(6)
}

pub fn parse(text: &str) -> Result<Vec<ImportedSong>, String> {
    let root = xmltree::parse(text, true).map_err(super::xml_error("xml_syntax"))?;
    if root.name != "song" {
        return Err(err("opensong_invalid", ""));
    }
    let field = |name: &str| root.child(name).map(|e| e.text_content());
    let mut b = SongBuilder::new();
    if let Some(v) = field("copyright") {
        b.add_copyright(&v);
    }
    if let Some(v) = field("ccli") {
        b.ccli_number = v.chars().filter(|c| c.is_ascii_digit()).collect::<String>().trim_start_matches('0').to_string();
        if b.ccli_number.is_empty() && v.chars().any(|c| c.is_ascii_digit()) {
            b.ccli_number = "0".into();
        }
    }
    if let Some(v) = field("author") {
        b.parse_author(&v, "");
    }
    if let Some(v) = field("title") {
        b.title = v;
    }
    if let Some(v) = field("aka") {
        b.alternate_title = v;
    }
    if let Some(v) = field("hymn_number") {
        b.parse_song_book_name_and_number(&v);
    }
    for u in ["user1", "user2", "user3"] {
        if let Some(v) = field(u) {
            b.add_comment(&v);
        }
    }
    // Themes look like "God: Awe/Wonder": keep "Awe" and "Wonder", once each, sorted.
    let mut topics: BTreeSet<String> = BTreeSet::new();
    for t in ["theme", "alttheme"] {
        if let Some(theme) = field(t) {
            let after = theme.find(':').map(|i| &theme[i + 1..]).unwrap_or(&theme);
            for topic in after.split('/') {
                topics.insert(topic.trim().to_string());
            }
        }
    }
    b.topics = topics.into_iter().collect();

    let lyrics = field("lyrics").unwrap_or_default();
    // verses[tag][num][inst] = lines
    let mut verses: HashMap<char, HashMap<String, HashMap<u32, Vec<String>>>> = HashMap::new();
    let mut order: Vec<(char, String, u32)> = Vec::new();
    // `order` as a set: a crafted file with hundreds of thousands of sections must not take
    // minutes of `Vec::contains`.
    let mut in_order: HashSet<(char, String, u32)> = HashSet::new();
    let mut verse_tag = 'v';
    let mut verse_num = "1".to_string();
    let mut inst: u32 = 1;
    let mut chords: Vec<(usize, String)> = Vec::new();
    for raw in lyrics.split('\n') {
        let mut line = raw.trim_end_matches('\r').to_string();
        if line.trim().is_empty() || line.starts_with(';') || line.starts_with("---") || line.starts_with("-!!") {
            continue;
        }
        if let Some(chord_line) = line.strip_prefix('.') {
            chords.clear();
            let cl: Vec<char> = chord_line.chars().collect();
            let mut i = 0;
            while i < cl.len() {
                if cl[i] != ' ' {
                    let pos = i;
                    let mut chord = String::new();
                    while i < cl.len() && cl[i] != ' ' {
                        chord.push(cl[i]);
                        i += 1;
                    }
                    chords.push((pos, chord));
                }
                i += 1;
            }
            continue;
        }
        if line.starts_with('[') {
            let content = line[1..line.find(']').unwrap_or(line.len())].to_lowercase();
            // (\D*)(\d+): the number is the digits after the type; anything after is ignored.
            let digit_at = content.find(|c: char| c.is_ascii_digit());
            let (tag_s, num) = match digit_at {
                Some(i) => (content[..i].to_string(), content[i..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>()),
                None => (content.clone(), "1".to_string()),
            };
            verse_tag = if tag_s.is_empty() { 'v' } else { loose_tag(&tag_s) };
            verse_num = num;
            inst = 1;
            if in_order.contains(&(verse_tag, verse_num.clone(), inst)) {
                if let Some(insts) = verses.get(&verse_tag).and_then(|m| m.get(&verse_num)) {
                    inst = insts.len() as u32 + 1;
                }
            }
            continue;
        }
        // A digit at the start of the line is the verse number (line-grouped verses).
        if line.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            verse_num = line.chars().next().unwrap().to_string();
            line = line.chars().skip(1).collect();
        }
        let entry = verses.entry(verse_tag).or_default().entry(verse_num.clone()).or_default();
        if !entry.contains_key(&inst) {
            entry.insert(inst, Vec::new());
            order.push((verse_tag, verse_num.clone(), inst));
            in_order.insert((verse_tag, verse_num.clone(), inst));
        }
        if !chords.is_empty() {
            // Each chord goes in at its column of the lyric line (or at its end), as OpenLP's
            // insert-with-offset does; built in one pass (columns only grow).
            let chars: Vec<char> = line.chars().collect();
            let mut with_chords = String::with_capacity(line.len() + chords.len() * 4);
            let mut copied = 0;
            for (column, chord) in &chords {
                let at = (*column).clamp(copied, chars.len());
                with_chords.extend(&chars[copied..at]);
                copied = at;
                with_chords.push('[');
                with_chords.push_str(chord);
                with_chords.push(']');
            }
            with_chords.extend(&chars[copied..]);
            line = with_chords;
            // OpenLP keeps applying a chord line to every following line; it belongs to one.
            chords.clear();
        }
        let mut l = normalize_str(&line).replace('_', "").replace("||", "\n[---]\n").trim().to_string();
        l = if l == "|" { String::new() } else { l.replace('|', "\n") };
        entry.get_mut(&inst).unwrap().push(l);
    }
    // Join instances of the same verse with an optional split.
    let mut joints: Vec<(String, String)> = Vec::new();
    let mut joint_at: HashMap<String, usize> = HashMap::new();
    for (tag, num, inst) in &order {
        let lines = verses[tag][num][inst].join("\n");
        let digits: String = num.chars().take_while(|c| c.is_numeric()).collect();
        let def = format!("{tag}{digits}");
        if let Some(&j) = joint_at.get(&def) {
            let text = &mut joints[j].1;
            text.push_str("\n[---]\n");
            text.push_str(&lines);
        } else {
            joint_at.insert(def.clone(), joints.len());
            joints.push((def, lines));
        }
    }
    joints.sort_by_key(|(d, _)| {
        let tag = d.chars().next().unwrap_or('v');
        (type_index(tag), d[1..].parse::<u64>().unwrap_or(0))
    });
    for (def, lines) in &joints {
        b.add_verse(lines, def, None);
    }
    if !b.has_verses() {
        b.add_verse("", "v", None);
    }
    if let Some(order_text) = field("presentation").filter(|p| !p.trim().is_empty()) {
        for def in order_text.to_lowercase().split_whitespace() {
            let digit_at = def.find(|c: char| c.is_ascii_digit());
            let (tag_s, num) = match digit_at {
                Some(i) => (&def[..i], def[i..].to_string()),
                None => (def, "1".to_string()),
            };
            let tag = if tag_s.is_empty() { 'v' } else { loose_tag(tag_s) };
            if verses.get(&tag).is_some_and(|m| m.contains_key(&num)) {
                b.verse_order_list.push(format!("{tag}{num}"));
            }
        }
    }
    Ok(b.finish().into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<song>
  <title>Благодат</title>
  <author>Джон Нютън</author>
  <copyright>Обществено достояние</copyright>
  <presentation>V1 C V2 C</presentation>
  <hymn_number>Песнарка 45</hymn_number>
  <ccli>22025</ccli>
  <theme>Бог: Благодат/Спасение</theme>
  <aka>Amazing Grace</aka>
  <lyrics>[V1]
.G          C       G
 Благодат чудесна, Бог|
 спаси ме мен

[C]
 Алилуя, алилуя||
 Слава на Бога

[V2]
 Втори куплет
 и ред две</lyrics>
</song>"#;

    #[test]
    fn parses_opensong() {
        let s = &parse(SONG).unwrap()[0];
        assert_eq!(s.title, "Благодат");
        assert_eq!(s.alternate_title.as_deref(), Some("Amazing Grace"));
        assert_eq!(s.ccli_number.as_deref(), Some("22025"));
        assert_eq!(s.topics, ["Благодат", "Спасение"]);
        assert_eq!(s.songbooks[0].name, "Песнарка");
        assert_eq!(s.songbooks[0].entry, "45");
        assert_eq!(s.authors[0].name, "Джон Нютън");
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "v2", "c1"]);
        assert_eq!(s.verses[0].text, "[G] Благодат ч[C]удесна, [G]Бог\n\nспаси ме мен");
        assert_eq!(s.verses[2].text, "Алилуя, алилуя\n[---]\nСлава на Бога");
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1"));
    }
}
