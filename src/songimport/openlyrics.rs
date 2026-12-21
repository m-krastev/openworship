//! OpenLyrics → song, ported from OpenLP's `OpenLyrics.xml_to_song` (plugins/songs/lib/
//! openlyricsxml.py) and the whitespace clean-up its importer does first
//! (importers/openlyrics.py). Used for OpenLyrics files and for songs embedded in `.osz` services.

use super::xmltree::{self, Element, Node};
use super::{ImportedAuthor, ImportedSong, ImportedVerse, err};
use crate::model::SongbookEntry;

/// Parse an OpenLyrics file the way OpenLP's OpenLyrics importer does (it trims the whitespace
/// that pretty-printed files have around `<lines>` and `<br/>`).
pub fn parse_file(xml: &str) -> Result<ImportedSong, String> {
    let mut root = xmltree::parse(xml, true).map_err(super::xml_error("xml_syntax"))?;
    for_each_lines(&mut root);
    // OpenLyricsImport hands the cleaned-up file to xml_to_song as `etree.tostring(root)`, which
    // parses it again: blank text between chords that the first parse kept can go here.
    let root = xmltree::parse(&root.to_ascii_xml(), true).map_err(super::xml_error("xml_syntax"))?;
    xml_to_song(&root)?.ok_or_else(|| super::NO_SONGS.to_string())
}

/// Parse the OpenLyrics copy that OpenLP puts in a service file (`xml_version`), as
/// `ServiceManager` → `SongMediaItem.service_load` → `xml_to_song` does (no whitespace trimming).
pub fn parse_service_xml(xml: &str) -> Result<Option<ImportedSong>, String> {
    if xml.trim().is_empty() {
        return Ok(None);
    }
    let root = xmltree::parse(xml, true).map_err(super::xml_error("xml_syntax"))?;
    xml_to_song(&root)
}

// ---- whitespace clean-up (OpenLyricsImport._strip_whitespace) ----

fn strip_start(s: &mut String) {
    let t = s.trim_start().to_string();
    *s = t;
}
fn strip_end(s: &mut String) {
    let t = s.trim_end().to_string();
    *s = t;
}

fn for_each_lines(el: &mut Element) {
    for n in el.children.iter_mut() {
        if let Node::Element(child) = n {
            if child.name == "lines" {
                strip_lines(child);
            } else {
                for_each_lines(child);
            }
        }
    }
}

fn strip_lines(lines: &mut Element) {
    let has_children = lines.children.iter().any(|n| matches!(n, Node::Element(_)));
    // lines.text
    if let Some(Node::Text(t)) = lines.children.first_mut() {
        if has_children { strip_start(t) } else { *t = t.trim().to_string() }
    }
    // no tail (blank tails are dropped by the parser): the last child's tail loses trailing space
    if has_children {
        if let Some(Node::Text(t)) = lines.children.last_mut() {
            strip_end(t);
        }
    }
    strip_brs(lines);
    lines.children.retain(|n| !matches!(n, Node::Text(t) if t.is_empty()));
}

/// Every `<br/>` below `el`: trim its tail, but keep the spaces before a following `<chord>`.
fn strip_brs(el: &mut Element) {
    let n = el.children.len();
    for i in 0..n {
        let is_br = matches!(&el.children[i], Node::Element(e) if e.name == "br");
        if is_br {
            let next_is_chord = el.children[i + 1..]
                .iter()
                .find_map(|n| match n {
                    Node::Element(e) => Some(e.name.ends_with("chord")),
                    Node::Text(_) => None,
                });
            if let Some(Node::Text(tail)) = el.children.get_mut(i + 1) {
                match next_is_chord {
                    Some(true) => {
                        if tail.starts_with('\n') {
                            strip_start(tail);
                        }
                    }
                    _ => *tail = tail.trim().to_string(),
                }
            }
        } else if let Node::Element(child) = &mut el.children[i] {
            strip_brs(child);
        }
    }
}

// ---- lines → OpenLP text (OpenLyrics._process_lines_mixed_content) ----

fn mixed(el: &Element, newlines: bool) -> String {
    let mut text = String::new();
    match el.name.as_str() {
        // Comments in lyrics aren't supported by OpenLP: skip them (their tail is kept by the caller).
        "comment" => return text,
        "chord" => {
            // OpenLP only writes the chord's name; OpenLyrics 0.9 may also put lyrics inside it.
            let name = el.attr("name").or_else(|| el.attr("root")).unwrap_or("");
            if !name.is_empty() {
                text.push_str(&format!("[{name}]"));
            }
            text.push_str(&children_text(el, newlines));
            return text;
        }
        "br" if newlines => return "\n".into(),
        "p" if newlines && el.attrs.iter().any(|(_, v)| v.contains("page-break-after")) => return "[--}{--]".into(),
        _ => {}
    }
    if el.name == "tag" {
        let name = el.attr("name").unwrap_or("");
        text.push_str(&format!("{{{name}}}"));
        text.push_str(&children_text(el, newlines));
        text.push_str(&format!("{{/{name}}}"));
        return text;
    }
    text.push_str(&children_text(el, newlines));
    text
}

fn children_text(el: &Element, newlines: bool) -> String {
    let mut text = String::new();
    for n in &el.children {
        match n {
            Node::Text(t) => text.push_str(t),
            Node::Element(c) => text.push_str(&mixed(c, newlines)),
        }
    }
    text
}

fn verse_lines(lines: &Element, version: &str) -> String {
    if version > "0.7" {
        children_text(lines, true)
    } else {
        // OpenLyrics <= 0.7: one <line> element per line.
        let mut text = String::new();
        for line in lines.elements() {
            if line.name == "comment" {
                continue;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&mixed(line, false));
        }
        text
    }
}

/// `VERSE_TAG_SPLITTER = ([a-zA-Z]+)([0-9]*)([a-zA-Z]?)`, searched anywhere in the name.
fn split_verse_name(name: &str) -> (String, String, String) {
    let chars: Vec<char> = name.chars().collect();
    let Some(start) = chars.iter().position(|c| c.is_ascii_alphabetic()) else {
        let digits: String = chars.iter().filter(|c| c.is_ascii_digit()).collect();
        return ("v".into(), digits, String::new());
    };
    let mut i = start;
    let mut tag = String::new();
    while i < chars.len() && chars[i].is_ascii_alphabetic() {
        tag.push(chars[i]);
        i += 1;
    }
    let mut num = String::new();
    while i < chars.len() && chars[i].is_ascii_digit() {
        num.push(chars[i]);
        i += 1;
    }
    let part = if i < chars.len() && chars[i].is_ascii_alphabetic() { chars[i].to_string() } else { String::new() };
    (tag, num, part)
}

fn text_of(el: &Element) -> String {
    el.text_content()
}

/// OpenLP's `xml_to_song` without the database part. `Ok(None)` when there is no
/// `<properties>` (OpenLP silently ignores such documents).
pub fn xml_to_song(root: &Element) -> Result<Option<ImportedSong>, String> {
    let Some(properties) = root.child("properties") else {
        return Ok(None);
    };
    let version = root.attr("version").unwrap_or("0.8").to_string();
    let mut song = ImportedSong::default();

    if let Some(c) = properties.child("copyright") {
        song.copyright = Some(text_of(c));
    }
    if let Some(c) = properties.child("ccliNo") {
        song.ccli_number = Some(text_of(c));
    }
    // Titles: the first is the title, the last other one the alternate title.
    let mut alternate = None;
    if let Some(titles) = properties.child("titles") {
        for t in titles.children_named("title") {
            if song.title.is_empty() {
                song.title = text_of(t);
                alternate = Some(String::new());
            } else {
                alternate = Some(text_of(t));
            }
        }
    }
    song.alternate_title = alternate;

    // Lyrics and verse order.
    let mut verse_order: Vec<String> = properties
        .child("verseOrder")
        .map(|v| text_of(v).split(' ').map(String::from).collect())
        .unwrap_or_default();
    let lyrics = root.child("lyrics").ok_or_else(|| err("lyrics_missing", ""))?;
    let verse_list: Vec<&Element> = lyrics.children_named("verse").collect();
    if verse_list.is_empty() {
        return Err(err("verse_missing", ""));
    }
    type Key = (String, String, Option<String>, Option<String>, String);
    let mut keys: Vec<Key> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for verse in verse_list {
        let mut text = String::new();
        for lines in verse.children_named("lines") {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&verse_lines(lines, &version));
            if lines.attr("break").is_some() {
                text.push_str("\n[---]");
            }
        }
        let verse_def = verse.attr("name").unwrap_or(" ").to_lowercase();
        let (mut tag, mut num, part) = split_verse_name(&verse_def);
        if !(tag.chars().count() == 1 && super::builder::VERSE_TAGS.contains(&tag.chars().next().unwrap())) {
            // VerseType.tags are single letters; "verse"/"chorus" etc. aren't, so they become Other.
            tag = "o".into();
        }
        if num.is_empty() {
            num = "1".into();
        }
        let key: Key = (tag.clone(), num.clone(), verse.attr("lang").map(String::from), verse.attr("translit").map(String::from), part.clone());
        if let Some(pos) = keys.iter().position(|k| *k == key) {
            texts[pos].push('\n');
            texts[pos].push_str(&text);
        } else {
            keys.push(key);
            texts.push(text);
        }
        let renamed = format!("{tag}{num}{part}");
        if verse_def != renamed {
            for v in verse_order.iter_mut() {
                if *v == verse_def {
                    *v = renamed.clone();
                }
            }
        }
    }
    song.verses = keys
        .into_iter()
        .zip(texts)
        .map(|((tag, num, lang, _, _), text)| ImportedVerse { verse_type: tag, label: num, text, lang })
        .collect();
    song.verse_order = Some(verse_order.join(" "));

    if let Some(comments) = properties.child("comments") {
        let list: Vec<String> = comments.children_named("comment").map(text_of).filter(|c| !c.is_empty()).collect();
        song.comments = Some(list.join("\n"));
    }
    if let Some(authors) = properties.child("authors") {
        let mut list: Vec<(String, String)> = Vec::new();
        for a in authors.children_named("author") {
            let name = text_of(a);
            let mut ty = a.attr("type").unwrap_or("").to_string();
            if !matches!(ty.as_str(), "words" | "music" | "translation") {
                ty = String::new();
            }
            if name.is_empty() {
                continue;
            }
            let other = |t: &str| (name.clone(), t.to_string());
            if ty == "words" && list.contains(&other("music")) {
                list.retain(|x| *x != other("music"));
                list.push(other("words+music"));
            } else if ty == "music" && list.contains(&other("words")) {
                list.retain(|x| *x != other("words"));
                list.push(other("words+music"));
            } else {
                list.push((name.clone(), ty));
            }
        }
        for (name, ty) in list {
            let a = ImportedAuthor { name, author_type: ty };
            if !song.authors.contains(&a) {
                song.authors.push(a);
            }
        }
    }
    if let Some(books) = properties.child("songbooks") {
        for b in books.children_named("songbook") {
            let name = b.attr("name").unwrap_or("");
            if !name.is_empty() {
                let entry = SongbookEntry { name: name.to_string(), entry: b.attr("entry").unwrap_or("").to_string() };
                if !song.songbooks.contains(&entry) {
                    song.songbooks.push(entry);
                }
            }
        }
    }
    if let Some(themes) = properties.child("themes") {
        for t in themes.children_named("theme") {
            let name = text_of(t);
            if !name.is_empty() {
                song.topics.push(name);
            }
        }
    }
    if song.title.is_empty() {
        return Err(super::NO_SONGS.to_string());
    }
    Ok(Some(song))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_text_between_chords_as_openlp_3_1_7() {
        // Found by importing OpenLP's own OpenLyrics export of the church's songs and comparing
        // with OpenLP's import of the same files (lxml 5.3.0 / libxml2 2.12, as OpenLP ships).
        let song = |lines: &str| {
            format!(
                r#"<?xml version='1.0' encoding='UTF-8'?>
<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.8"><properties><titles><title>T</title></titles></properties><lyrics><verse name="v1"><lines>{lines}</lines></verse></lyrics></song>"#
            )
        };
        let text = |s: ImportedSong| s.verses[0].text.clone();
        // Words without spaces between them: OpenLP's file import (which parses the file a
        // second time as ASCII) loses the space between two chords; a service file keeps it.
        let x = song(r#"<chord name="Dm"/>СЛА<chord name="C7"/>ВА,<br/><chord name="B"/>НОСТ<chord name="Gm"/><chord name="Dm"/> <chord name="C7"/>СА"#);
        assert_eq!(text(parse_file(&x).unwrap()), "[Dm]СЛА[C7]ВА,\n[B]НОСТ[Gm][Dm][C7]СА");
        assert_eq!(text(parse_service_xml(&x).unwrap().unwrap()), "[Dm]СЛА[C7]ВА,\n[B]НОСТ[Gm][Dm] [C7]СА");
        // A space between words earlier in the line keeps it in both.
        let x = song(r#"<chord name="D"/>ДА, ТОЙ Е<chord name="A"/> <chord name="D"/>БОГ!"#);
        assert_eq!(text(parse_file(&x).unwrap()), "[D]ДА, ТОЙ Е[A] [D]БОГ!");
        assert_eq!(text(parse_service_xml(&x).unwrap().unwrap()), "[D]ДА, ТОЙ Е[A] [D]БОГ!");
    }

    const PRETTY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.8" createdIn="OpenLP 3.1.3" modifiedIn="OpenLP 3.1.3" modifiedDate="2024-04-21T12:52:00">
  <properties>
    <titles>
      <title>Велик е Господ</title>
      <title>Great Is the Lord</title>
    </titles>
    <copyright>2001 Песни на хваление</copyright>
    <verseOrder>v1 c v2 c</verseOrder>
    <ccliNo>1234567</ccliNo>
    <authors>
      <author type="words">Иван Петров</author>
      <author type="music">Иван Петров</author>
      <author type="translation">Мария Георгиева</author>
      <author>Anonymous</author>
    </authors>
    <songbooks>
      <songbook name="Песнарка" entry="12"/>
    </songbooks>
    <themes>
      <theme>Хваление</theme>
    </themes>
    <comments><comment>Бавно</comment></comments>
  </properties>
  <lyrics>
    <verse name="v1">
      <lines>
        <chord name="G"/>Велик е Господ, <chord name="D"/>славен е Той,<br/>
        <chord name="Em"/>в града на нашия Бог
      </lines>
    </verse>
    <verse name="c">
      <lines>Алилуя, <tag name="r">алилуя</tag></lines>
      <lines break="optional">Слава на Бога</lines>
    </verse>
    <verse name="v2a" lang="bg">
      <lines>Втори куплет<br/>ред две</lines>
    </verse>
    <verse name="v2a" lang="bg">
      <lines>продължение</lines>
    </verse>
  </lyrics>
</song>"#;

    #[test]
    fn parses_pretty_printed_openlyrics_like_openlp() {
        let s = parse_file(PRETTY).unwrap();
        assert_eq!(s.title, "Велик е Господ");
        assert_eq!(s.alternate_title.as_deref(), Some("Great Is the Lord"));
        assert_eq!(s.copyright.as_deref(), Some("2001 Песни на хваление"));
        assert_eq!(s.ccli_number.as_deref(), Some("1234567"));
        assert_eq!(s.comments.as_deref(), Some("Бавно"));
        assert_eq!(s.theme_name, None);
        // "c" is renamed to "c1" in the verse order; "v2a" keeps its name there.
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1"));
        assert_eq!(s.verses.len(), 3);
        assert_eq!(s.verses[0].text, "[G]Велик е Господ, [D]славен е Той,\n[Em]в града на нашия Бог");
        assert_eq!((s.verses[1].verse_type.as_str(), s.verses[1].label.as_str()), ("c", "1"));
        assert_eq!(s.verses[1].text, "Алилуя, {r}алилуя{/r}\nСлава на Бога\n[---]");
        assert_eq!(s.verses[2].text, "Втори куплет\nред две\nпродължение");
        assert_eq!(s.verses[2].lang.as_deref(), Some("bg"));
        let authors: Vec<(&str, &str)> = s.authors.iter().map(|a| (a.name.as_str(), a.author_type.as_str())).collect();
        assert_eq!(authors, [("Иван Петров", "words+music"), ("Мария Георгиева", "translation"), ("Anonymous", "")]);
        assert_eq!(s.songbooks, vec![SongbookEntry { name: "Песнарка".into(), entry: "12".into() }]);
        assert_eq!(s.topics, ["Хваление"]);
    }

    #[test]
    fn parses_openlyrics_07_line_elements() {
        let xml = r#"<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.7"><properties><titles><title>Amazing Grace</title></titles></properties>
<lyrics><verse name="v1"><lines><line>Amazing grace how sweet the sound</line><line>That saved a wretch like me</line></lines></verse></lyrics></song>"#;
        let s = parse_file(xml).unwrap();
        assert_eq!(s.verses[0].text, "Amazing grace how sweet the sound\nThat saved a wretch like me");
        assert_eq!(s.verse_order.as_deref(), Some(""));
        assert_eq!(s.copyright, None);
    }

    #[test]
    fn reports_missing_lyrics_and_bad_xml() {
        let no_lyrics = r#"<song version="0.8"><properties><titles><title>X</title></titles></properties></song>"#;
        assert!(parse_file(no_lyrics).unwrap_err().starts_with("err:lyrics_missing"));
        assert!(parse_file("<song><properties>").unwrap_err().starts_with("err:xml_syntax"));
    }

    #[test]
    fn reads_what_osz_export_writes() {
        // The shape src/osz.rs writes for services (one line, no whitespace).
        let xml = "<?xml version='1.0' encoding='UTF-8'?>\n<song xmlns=\"http://openlyrics.info/namespace/2009/song\" version=\"0.8\" createdIn=\"OpenWorship\" modifiedIn=\"OpenWorship\" modifiedDate=\"\"><properties><titles><title>Тест &amp; песен</title></titles><verseOrder>v1 c1 v1</verseOrder><authors><author type=\"words\">А Б</author></authors></properties><lyrics><verse name=\"v1a\"><lines>Ред 1<br/>Ред 2</lines></verse><verse name=\"c1a\"><lines>Припев</lines></verse></lyrics></song>";
        let s = parse_service_xml(xml).unwrap().unwrap();
        assert_eq!(s.title, "Тест & песен");
        assert_eq!(s.verses[0].text, "Ред 1\nРед 2");
        assert_eq!(s.verses[1].verse_type, "c");
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v1"));
    }
}
