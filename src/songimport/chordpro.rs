//! ChordPro, ported from OpenLP's `ChordProImport` (importers/chordpro.py). Chords stay in the
//! lyrics as `[G]` (OpenLP's default "enable chords" setting). Several songs in one file are
//! separated by `{new_song}`.

use super::{ImportedSong, SongBuilder};

/// `{name: value}` → (name, value)
fn parse_tag(line: &str) -> (String, Option<String>) {
    let inner = line[1..].trim();
    match inner.find(':') {
        None => (inner.strip_suffix('}').unwrap_or(inner).trim().to_ascii_lowercase(), None),
        Some(i) => {
            let value = &inner[i + 1..];
            let value = value.strip_suffix('}').unwrap_or(value);
            (inner[..i].trim().to_ascii_lowercase(), Some(value.trim().to_string()))
        }
    }
}

/// CCLI-style " - [G]" / "[G] - " spacing removed, as OpenLP does when keeping chords:
/// `re.sub(r' +- +\[', '[', text)` then `re.sub(r'\] +- +', ']', text)`. Each is one pass
/// from left to right like Python's `re.sub` (rescanning from the start after every
/// replacement took minutes on a file full of " - [").
fn clean_chord_spacing(text: &str) -> String {
    sub_spaced_dash(&sub_spaced_dash(text, true), false)
}

/// One `re.sub` pass of ' +- +\[' -> '[' (before=true) or '\] +- +' -> ']' (before=false).
fn sub_spaced_dash(s: &str, before: bool) -> String {
    let b = s.as_bytes();
    let spaces = |mut k: usize| {
        while k < b.len() && b[k] == b' ' {
            k += 1;
        }
        k
    };
    let mut out = String::with_capacity(s.len());
    let mut copied = 0;
    let mut i = 0;
    while i < b.len() {
        let found = if before {
            // Leftmost match starts at the first space of a run.
            let j = spaces(i);
            let k = if j > i && b.get(j) == Some(&b'-') { spaces(j + 1) } else { j };
            (j > i && k > j + 1 && b.get(k) == Some(&b'[')).then_some((k + 1, "["))
        } else if b[i] == b']' {
            let j = spaces(i + 1);
            let k = if j > i + 1 && b.get(j) == Some(&b'-') { spaces(j + 1) } else { j };
            (j > i + 1 && k > j + 1).then_some((k, "]"))
        } else {
            None
        };
        match found {
            Some((end, with)) => {
                out.push_str(&s[copied..i]);
                out.push_str(with);
                copied = end;
                i = end;
            }
            // Not a match here: skip the whole run of spaces (no match can start inside it).
            None if before && b[i] == b' ' => i = spaces(i),
            None => i += 1,
        }
    }
    out.push_str(&s[copied..]);
    out
}

fn add_chordpro_verse(b: &mut SongBuilder, text: &str, verse_type: &str) {
    let text = clean_chord_spacing(text);
    b.add_verse(text.trim_end(), verse_type, None);
}

/// Section names used in `{comment: ...}` markers, English (OpenLP) and Bulgarian.
fn section_type(lower: &str) -> Option<&'static str> {
    if lower.starts_with("chorus") || lower.starts_with("припев") {
        Some("c")
    } else if lower.starts_with("verse") || lower.starts_with("куплет") || lower.starts_with("стих") {
        Some("v")
    } else if lower.starts_with("bridge") || lower.starts_with("мост") || lower.starts_with("бридж") {
        Some("b")
    } else if lower.starts_with("ending") || lower.starts_with("край") || lower.starts_with("завършек") {
        Some("e")
    } else {
        None
    }
}


/// No `{title}`: use the first lyric line, without chords and one trailing punctuation mark.
fn title_from_first_line(b: &mut SongBuilder) {
    if !b.title.is_empty() {
        return;
    }
    if let Some(first) = b.first_verse_text() {
        // Title from the first line, without chords and a trailing punctuation mark.
        let line = first.split('\n').next().unwrap_or("");
        let mut title = String::new();
        let mut in_chord = false;
        for c in line.chars() {
            match c {
                '[' => in_chord = true,
                ']' if in_chord => in_chord = false,
                _ if !in_chord => title.push(c),
                _ => {}
            }
        }
        if title.chars().last().is_some_and(|c| !c.is_alphanumeric() && c != '_' && !c.is_whitespace()) {
            title.pop();
        }
        b.title = title;
    }
}

pub fn parse(content: &str) -> Result<Vec<ImportedSong>, String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut songs = Vec::new();
    let mut b = SongBuilder::new();
    let mut current_verse = String::new();
    let mut current_type = "v";
    let mut skip_block = false;
    // After a CCLI / © footer line: the rest of this song isn't lyrics.
    let mut in_footer = false;
    let mut chorus_added: Vec<String> = Vec::new();

    for raw in content.lines() {
        let line = raw.trim_end();
        if line.starts_with('{') {
            let (tag, value) = parse_tag(line);
            let value_s = value.clone().unwrap_or_default();
            match tag.as_str() {
                "title" | "t" => b.title = value_s,
                "subtitle" | "su" | "st" => b.alternate_title = value_s,
                "composer" => b.parse_author(&value_s, "music"),
                "lyricist" | "author" => b.parse_author(&value_s, "words"),
                "artist" => b.parse_author(&value_s, ""),
                "meta" => {
                    let Some((name, val)) = value_s.split_once(' ') else { continue };
                    let val = val.trim();
                    if val.is_empty() {
                        continue;
                    }
                    match name {
                        "title" | "t" => b.title = val.to_string(),
                        "subtitle" | "su" | "st" => b.alternate_title = val.to_string(),
                        "composer" => b.parse_author(val, "music"),
                        "lyricist" | "author" => b.parse_author(val, "words"),
                        "artist" => b.parse_author(val, ""),
                        "topic" | "topics" => b.topics.extend(val.split(',').map(|t| t.trim().to_string())),
                        n if n.contains("ccli") => b.ccli_number = val.to_string(),
                        _ => {}
                    }
                }
                "ccli" => b.ccli_number = value_s,
                "copyright" => b.add_copyright(&value_s),
                "comment" | "c" | "comment_italic" | "ci" | "comment_box" | "cb" => {
                    let lower = value_s.to_lowercase();
                    if let Some(section) = section_type(&lower) {
                        if !current_verse.trim().is_empty() {
                            add_chordpro_verse(&mut b, &current_verse, current_type);
                            current_type = "v";
                            current_verse.clear();
                        }
                        if section == "c" {
                            if let Some(i) = chorus_added.iter().position(|c| *c == lower) {
                                b.repeat_verse(Some(&format!("c{}", i + 1)));
                            } else {
                                chorus_added.push(lower);
                                current_type = "c";
                            }
                        } else {
                            current_type = section;
                        }
                    } else {
                        b.add_comment(&value_s);
                    }
                }
                "start_of_chorus" | "soc" => current_type = "c",
                "end_of_chorus" | "eoc" => {
                    add_chordpro_verse(&mut b, &current_verse, current_type);
                    chorus_added.push("chorus".into());
                    current_type = "v";
                    current_verse.clear();
                }
                "start_of_tab" | "sot" => {
                    if !current_verse.trim().is_empty() {
                        add_chordpro_verse(&mut b, &current_verse, current_type);
                        current_type = "v";
                        current_verse.clear();
                    }
                    skip_block = true;
                }
                "end_of_tab" | "eot" => skip_block = false,
                "new_song" | "ns" => {
                    if !current_verse.trim().is_empty() {
                        add_chordpro_verse(&mut b, &current_verse, current_type);
                    }
                    // OpenLP drops a song without a {title} here; give it the first-line title
                    // it would get at the end of the file instead.
                    title_from_first_line(&mut b);
                    if b.has_verses() && !b.title.is_empty() {
                        if let Some(s) = b.finish() {
                            songs.push(s);
                        }
                    }
                    b.reset();
                    chorus_added.clear();
                    current_type = "v";
                    current_verse.clear();
                    in_footer = false;
                }
                _ => {}
            }
        } else if line.starts_with('#') || line == "['|]" {
            continue;
        } else if line.starts_with("CCLI") || line.starts_with('©') {
            // CCLI or copyright footer: this song's lyrics end here. OpenLP stops reading the
            // file, which loses every later {new_song} in a multi-song file.
            if !current_verse.trim().is_empty() {
                add_chordpro_verse(&mut b, &current_verse, current_type);
                current_type = "v";
                current_verse.clear();
            }
            in_footer = true;
        } else if skip_block || in_footer {
            continue;
        } else if line.is_empty() && !current_verse.trim().is_empty() && current_type != "c" {
            add_chordpro_verse(&mut b, &current_verse, current_type);
            current_type = "v";
            current_verse.clear();
        } else if current_verse.trim().is_empty() {
            current_verse = format!("{line}\n");
        } else {
            current_verse.push_str(line);
            current_verse.push('\n');
        }
    }
    if !current_verse.trim().is_empty() {
        add_chordpro_verse(&mut b, &current_verse, current_type);
    }
    title_from_first_line(&mut b);
    if let Some(s) = b.finish() {
        songs.push(s);
    }
    Ok(songs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_spacing_matches_pythons_re_sub() {
        // Expected values from Python: re.sub(r'\] +- +', ']', re.sub(r' +- +\[', '[', s)).
        for (input, want) in [
            ("a - [G]b [C] - c", "a[G]b [C]c"),
            ("a  -   [G]x", "a[G]x"),
            ("a -[G] b- [C] c", "a -[G] b- [C] c"),
            ("a - - [G]", "a -[G]"),
            ("[G] - - x", "[G]- x"),
            ("Слава - [G]на - [D]Бог", "Слава[G]на[D]Бог"),
            ("  - ", "  - "),
            ("]  -  ", "]"),
        ] {
            assert_eq!(clean_chord_spacing(input), want, "{input:?}");
        }
    }

    const SONG: &str = "{title: Велик си Ти}\n{subtitle: How Great Thou Art}\n{composer: Карл Боберг}\n{lyricist: Стюарт Хайн}\n{meta: topic Хваление, Поклонение}\n{ccli: 14181}\n# a comment line\n\n{c: Куплет 1}\n[G]Господи мой, ко[C]гато аз с бла[G]гоговение\nсъзерцавам [D]всички Твои [G]дела\n\n{soc}\nТогава пее [C]мойта душа на [G]Теб\n\nВелик си [D]Ти, велик си [G]Ти!\n{eoc}\n\n[G]Когато в гората - [C]из полята скитам\nи слушам птичките\n\n{c: Chorus}\n";

    #[test]
    fn parses_chordpro_with_cyrillic_and_chords() {
        let songs = parse(SONG).unwrap();
        assert_eq!(songs.len(), 1);
        let s = &songs[0];
        assert_eq!(s.title, "Велик си Ти");
        assert_eq!(s.alternate_title.as_deref(), Some("How Great Thou Art"));
        assert_eq!(s.ccli_number.as_deref(), Some("14181"));
        assert_eq!(s.topics, ["Хваление", "Поклонение"]);
        let authors: Vec<(&str, &str)> = s.authors.iter().map(|a| (a.name.as_str(), a.author_type.as_str())).collect();
        assert_eq!(authors, [("Карл Боберг", "music"), ("Стюарт Хайн", "words")]);
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "c1", "v2"]);
        assert_eq!(s.verses[0].text, "[G]Господи мой, ко[C]гато аз с бла[G]гоговение\nсъзерцавам [D]всички Твои [G]дела");
        // The chorus keeps its blank line (soc/eoc block); " - [C]" loses the dash.
        assert_eq!(s.verses[1].text, "Тогава пее [C]мойта душа на [G]Теб\n\nВелик си [D]Ти, велик си [G]Ти!");
        assert_eq!(s.verses[2].text, "[G]Когато в гората[C]из полята скитам\nи слушам птичките");
    }

    #[test]
    fn several_songs_and_title_from_first_line() {
        let text = "[C]Аз имам радост, [G]радост!\nв сърцето си\n{new_song}\n{t: Втора}\nРед\nдруг ред\nCCLI 123\nне се чете";
        let songs = parse(text).unwrap();
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].title, "Аз имам радост, радост");
        assert_eq!(songs[1].title, "Втора");
        assert_eq!(songs[1].verses.len(), 1);
    }

    #[test]
    fn ccli_footer_ends_only_its_own_song() {
        // SongSelect-style ChordPro with several songs: each song's CCLI / © footer used to end
        // the whole file (as in OpenLP), losing every song after the first.
        let text = "{title: Първа}\n[G]Първи ред\n\nCCLI Song # 1111\n© 2001 Издател\nCCLI License # 2222\n{new_song}\n{title: Втора}\n[D]Втори ред\n\n© 2005 Друг\nтова е от футъра\n{new_song}\n{title: Трета}\nТрети ред\n";
        let songs = parse(text).unwrap();
        let titles: Vec<&str> = songs.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Първа", "Втора", "Трета"]);
        assert_eq!(songs[0].verses.len(), 1);
        assert_eq!(songs[1].verses.len(), 1, "lines after the footer aren't lyrics");
        assert_eq!(songs[2].verses[0].text, "Трети ред");
    }
}
