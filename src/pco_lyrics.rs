//! Turning Planning Center Services text into OpenLP song data.
//!
//! The lyrics parser is a port of OpenLP 3's `PlanningCenterSongImport._split_lyrics_into_verses`
//! and `SongImport.add_verse` (openlp/plugins/planningcenter/lib/songimport.py,
//! openlp/plugins/songs/lib/importers/songimport.py), so a song comes out with the same verse
//! tags OpenLP would give it. Differences from OpenLP are marked "Unlike OpenLP".

use std::collections::HashMap;

use crate::xml::ParsedVerse;

/// A song split into OpenLP verses, plus what is needed to order them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PcoLyrics {
    pub verses: Vec<ParsedVerse>,
    /// OpenLP's `verse_order_list_generated`: the order the sections appeared in, repeats included.
    pub generated_order: Vec<String>,
    /// OpenLP's `verse_order_list_generated_useful`: true when a section was repeated, so the
    /// generated order says more than the verse list itself.
    pub generated_useful: bool,
    /// Section heading as written in the lyrics ("chorus", "verse 2") -> verse key ("c1", "v2").
    labels: HashMap<String, String>,
    /// Sections stored so far (verse key, stanzas), to spot a repeated section.
    seen: Vec<(String, Vec<String>)>,
}

/// OpenLP's PCO marker word -> OpenLP verse type. OpenLP accepts `v|verse|c|chorus|bridge|
/// prechorus|instrumental|intro|outro|vamp|breakdown|ending|interlude|tag|misc` and maps the
/// ones it doesn't know to Other. Unlike OpenLP this also accepts "pre-chorus"/"pre chorus"
/// (how Planning Center itself spells it) and the Bulgarian words a Bulgarian church would type.
fn marker_type(word: &str) -> Option<&'static str> {
    let w = word.trim().to_lowercase();
    let w = w.trim_end_matches(':').trim();
    Some(match w {
        "v" | "verse" | "куплет" | "стих" | "строфа" => "v",
        "c" | "chorus" | "припев" => "c",
        "prechorus" | "pre-chorus" | "pre chorus" | "предприпев" | "пред-припев" | "пре-припев" => "p",
        "bridge" | "мост" | "бридж" => "b",
        "intro" | "интро" | "въведение" => "i",
        "ending" | "край" | "завършек" => "e",
        "instrumental" | "outro" | "vamp" | "breakdown" | "interlude" | "tag" | "misc" | "аутро" | "таг" => "o",
        _ => return None,
    })
}

/// A section heading line: marker word plus an optional number ("Verse 2", "CHORUS", "c1",
/// "Припев:"). Returns (OpenLP type, number or "").
fn parse_marker(line: &str) -> Option<(&'static str, String)> {
    let line = line.trim().trim_end_matches(':').trim();
    if line.is_empty() {
        return None;
    }
    let digits_start = line
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(i, _)| i)
        .unwrap_or(line.len());
    let (word, number) = line.split_at(digits_start);
    let word = word.trim();
    if word.is_empty() {
        return None;
    }
    marker_type(word).map(|t| (t, number.to_string()))
}

fn normalize_label(s: &str) -> String {
    s.trim().trim_end_matches(':').split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// OpenLP's `{END}` marker (optionally wrapped in tags): nothing after it is part of the song.
fn is_end_marker(line: &str) -> bool {
    let t = strip_angle_tags(line.trim());
    t.trim() == "{END}"
}

/// `re.sub('{.*?}+', '', line)`: drop `{...}` codes (Planning Center's special codes).
fn strip_brace_codes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('{') {
        match rest[start..].find('}') {
            Some(end) => {
                out.push_str(&rest[..start]);
                rest = &rest[start + end + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// `re.sub('<.*?>', '', line)`.
fn strip_angle_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('<') {
        match rest[start..].find('>') {
            Some(end) => {
                out.push_str(&rest[..start]);
                rest = &rest[start + end + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

impl PcoLyrics {
    /// One section of lyrics (a heading and every stanza under it, or one stanza before any
    /// heading), as `SongImport.add_verse` would store it: a section identical to an earlier one
    /// (all its stanzas) is not stored again, only repeated in the order. Otherwise each stanza
    /// becomes a verse with the section's type and label, so the section's verse key shows all
    /// of them where the order names it (OpenLP does the same; the church library has such songs).
    fn add_section(&mut self, counts: &mut HashMap<String, u32>, section: &Section) {
        let blocks: Vec<String> =
            section.blocks.iter().map(|b| b.trim_end().to_string()).filter(|b| !b.trim().is_empty()).collect();
        if blocks.is_empty() {
            return;
        }
        if let Some(key) = self.seen.iter().find(|(_, b)| *b == blocks).map(|(k, _)| k.clone()) {
            self.generated_order.push(key.clone());
            self.generated_useful = true;
            if !section.heading.is_empty() {
                self.labels.entry(section.heading.clone()).or_insert(key);
            }
            return;
        }
        let t = if section.verse_type.is_empty() { "v" } else { section.verse_type.as_str() };
        let count = counts.entry(t.to_string()).or_insert(0);
        *count += 1;
        let mut label = if section.number.is_empty() {
            count.to_string()
        } else {
            let n: u32 = section.number.parse().unwrap_or(*count);
            if n > *count {
                *count = n;
            }
            n.to_string()
        };
        // A heading that repeats a number already used ("VERSE 1" twice) gets the next free one.
        while self.verses.iter().any(|v| v.verse_type == t && v.label == label) {
            *count += 1;
            label = count.to_string();
        }
        let key = format!("{t}{label}");
        for text in &blocks {
            self.verses.push(ParsedVerse { verse_type: t.to_string(), label: label.clone(), raw_text: text.clone(), lang: None });
        }
        if !section.heading.is_empty() {
            self.labels.entry(section.heading.clone()).or_insert(key.clone());
        }
        if !self.generated_order.contains(&key) {
            self.generated_order.push(key.clone());
        }
        self.seen.push((key, blocks));
    }

    /// The OpenLP verse key for a Planning Center sequence entry ("Verse 1", "Chorus", "C2", "Tag").
    pub fn key_for_sequence_label(&self, label: &str) -> Option<String> {
        let norm = normalize_label(label);
        if let Some(k) = self.labels.get(&norm) {
            return Some(k.clone());
        }
        let (t, n) = parse_marker(&norm)?;
        // "Other" covers tags, instrumentals, outros...: only an exact heading identifies one.
        if t == "o" {
            return None;
        }
        let wanted = format!("{}{}", t, if n.is_empty() { "1" } else { n.as_str() });
        if self.verses.iter().any(|v| v.key() == wanted) {
            return Some(wanted);
        }
        if n.is_empty() {
            return self.verses.iter().find(|v| v.verse_type == t).map(|v| v.key());
        }
        None
    }

    /// OpenLP verse order for a Planning Center arrangement sequence. Sections the lyrics don't
    /// have (an instrumental, a tag with no words) are skipped. `None` when nothing matched.
    pub fn order_from_sequence(&self, sequence: &[String]) -> Option<String> {
        let keys: Vec<String> = sequence.iter().filter_map(|s| self.key_for_sequence_label(s)).collect();
        if keys.is_empty() { None } else { Some(keys.join(" ")) }
    }

    /// The verse order to use: the arrangement's sequence when it matches the lyrics, else the
    /// order OpenLP would generate (only when it carries repeats, like OpenLP's `finish()`).
    pub fn verse_order(&self, sequence: &[String]) -> String {
        if let Some(o) = self.order_from_sequence(sequence) {
            return o;
        }
        if self.generated_useful { self.generated_order.join(" ") } else { String::new() }
    }
}

/// `_split_lyrics_into_verses` + `add_verse`, as OpenLP's Planning Center import runs them.
/// Text without any lyrics gives one verse holding `fallback_title` (OpenLP's
/// "song has no lyrics" case).
pub fn parse_pco_lyrics(lyrics: &str, fallback_title: &str) -> PcoLyrics {
    let lyrics = lyrics.replace("\r\n", "\n").replace('\r', "\n");
    // Sections first: a heading owns every stanza up to the next heading; before any heading,
    // every stanza is a section of its own.
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<Section> = None;
    let mut text = String::new();
    let flush = |text: &mut String, current: &mut Option<Section>, sections: &mut Vec<Section>| {
        if text.is_empty() {
            return;
        }
        let block = std::mem::take(text);
        match current {
            Some(s) => s.blocks.push(block),
            None => sections.push(Section { blocks: vec![block], ..Section::default() }),
        }
    };
    'blocks: for block in lyrics.split("\n\n") {
        for raw_line in block.split('\n') {
            if is_end_marker(raw_line) {
                // Unlike OpenLP, which still reads the rest of this block, stop right here.
                flush(&mut text, &mut current, &mut sections);
                break 'blocks;
            }
            let line = strip_angle_tags(&strip_brace_codes(raw_line));
            let line = line.trim();
            if let Some((t, n)) = parse_marker(line) {
                flush(&mut text, &mut current, &mut sections);
                sections.extend(current.take());
                current = Some(Section { verse_type: t.to_string(), number: n, heading: normalize_label(line), blocks: Vec::new() });
                continue;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
        flush(&mut text, &mut current, &mut sections);
    }
    flush(&mut text, &mut current, &mut sections);
    sections.extend(current.take());

    let mut out = PcoLyrics::default();
    let mut counts: HashMap<String, u32> = HashMap::new();
    for section in &sections {
        out.add_section(&mut counts, section);
    }
    if out.verses.is_empty() && !fallback_title.trim().is_empty() {
        let title = Section { blocks: vec![fallback_title.trim().to_string()], ..Section::default() };
        out.add_section(&mut counts, &title);
    }
    out
}

/// A heading ("Verse 1": type, number, normalized heading) and the stanzas under it.
#[derive(Default)]
struct Section {
    verse_type: String,
    number: String,
    heading: String,
    blocks: Vec<String>,
}

/// Lyrics from a chord chart when an arrangement has no plain lyrics: drops chord-only lines
/// (chords written above the words) and inline ChordPro `[G]` chords.
pub fn lyrics_from_chord_chart(chart: &str) -> String {
    chart
        .replace("\r\n", "\n")
        .split('\n')
        .filter(|l| !is_chord_line(l))
        .map(|l| crate::xml::strip_chords(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_chord_line(line: &str) -> bool {
    let toks: Vec<&str> = line.split_whitespace().collect();
    !toks.is_empty() && toks.iter().all(|t| is_chord_token(t.trim_matches(|c| c == '(' || c == ')' || c == '|')))
}

fn is_chord_token(t: &str) -> bool {
    if t.is_empty() {
        return true; // a bare "|" or "()"
    }
    let mut chars = t.chars();
    let Some(first) = chars.next() else { return false };
    if !matches!(first, 'A'..='G') {
        return false;
    }
    let rest: String = chars.collect();
    // Root accidentals, quality and an optional bass note: G, F#m7, Bbsus4, C/E, Dadd9, Em7b5.
    let allowed = ["maj", "min", "dim", "aug", "sus", "add", "#", "b", "m", "M", "+", "-", "°", "ø"];
    let mut r = rest.as_str();
    while !r.is_empty() {
        if let Some(c) = r.chars().next().filter(|c| c.is_ascii_digit()) {
            r = &r[c.len_utf8()..];
            continue;
        }
        if r.starts_with('/') {
            let after = &r[1..];
            match after.chars().next() {
                Some('A'..='G') => {
                    r = &after[1..];
                    continue;
                }
                _ => return false,
            }
        }
        match allowed.iter().find(|a| r.starts_with(*a)) {
            Some(a) => r = &r[a.len()..],
            None => return false,
        }
    }
    true
}

/// `PlanningCenterCustomImport._process_details`: an item's HTML details as slide text, with
/// bold/italic/underline kept as OpenLP formatting tags and everything else dropped.
pub fn html_details_to_text(html: &str) -> String {
    let mut s = html.to_string();
    for br in ["<br>", "<br/>", "<br />", "<BR>", "<Br>"] {
        s = s.replace(br, "\n");
    }
    for (open, close, tag) in [
        ("<strong>", "</strong>", "st"),
        ("<b>", "</b>", "st"),
        ("<em>", "</em>", "it"),
        ("<i>", "</i>", "it"),
        ("<span style=\"text-decoration: underline;\">", "</span>", "u"),
    ] {
        s = replace_pair(&s, open, close, &format!("{{{tag}}}"), &format!("{{/{tag}}}"));
    }
    // Paragraphs and list items end a line.
    for end in ["</p>", "</div>", "</li>"] {
        s = s.replace(end, "\n");
    }
    // Comments and the remaining tags.
    while let Some(start) = s.find("<!--") {
        match s[start..].find("-->") {
            Some(end) => s.replace_range(start..start + end + 3, ""),
            None => break,
        }
    }
    let s = strip_angle_tags(&s);
    let s = s
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    s.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// Replace `open`…`close` pairs (non-greedy, like OpenLP's `(.*?)` regexes).
fn replace_pair(s: &str, open: &str, close: &str, new_open: &str, new_close: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(open) {
        let after = &rest[i + open.len()..];
        match after.find(close) {
            Some(j) => {
                out.push_str(&rest[..i]);
                out.push_str(new_open);
                out.push_str(&after[..j]);
                out.push_str(new_close);
                rest = &after[j + close.len()..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// `SongImport.parse_author`: one Planning Center author string -> OpenLP author names.
/// "John Smith & Jane Doe, Bob" -> ["John Smith", "Jane Doe", "Bob"]; "John & Jane Smith" ->
/// ["John Smith", "Jane Smith"].
pub fn split_authors(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(',') {
        // re.split(r';|&| and |/|\|', author)
        let mut pieces: Vec<String> = vec![part.to_string()];
        for sep in [";", "&", " and ", "/", "|"] {
            pieces = pieces.iter().flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>()).collect();
        }
        for i in 0..pieces.len() {
            let mut a = pieces[i].trim().to_string();
            if !a.contains(' ') && i + 1 < pieces.len() {
                if let Some(last) = pieces[i + 1].trim().split(' ').last() {
                    a = format!("{} {}", a, last);
                }
            }
            if a.ends_with('.') {
                a.pop();
            }
            if !a.is_empty() && !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(p: &PcoLyrics) -> Vec<String> {
        p.verses.iter().map(|v| v.key()).collect()
    }

    #[test]
    fn splits_marked_sections_like_openlp() {
        let lyrics = "VERSE 1\nAmazing grace\nhow sweet\n\nCHORUS\nMy chains are gone\n\nVerse 2\n'Twas grace\n\nCHORUS\nMy chains are gone";
        let p = parse_pco_lyrics(lyrics, "T");
        assert_eq!(keys(&p), vec!["v1", "c1", "v2"]);
        assert_eq!(p.verses[0].raw_text, "Amazing grace\nhow sweet");
        // The repeated chorus is stored once and makes the generated order useful.
        assert_eq!(p.generated_order, vec!["v1", "c1", "v2", "c1"]);
        assert!(p.generated_useful);
        assert_eq!(p.verse_order(&[]), "v1 c1 v2 c1");
    }

    #[test]
    fn cyrillic_and_bulgarian_headings() {
        let lyrics = "Куплет 1\nВелик е нашият Бог\n\nПрипев:\nСвят, свят, свят\n\nКуплет 2\nТой царува";
        let p = parse_pco_lyrics(lyrics, "T");
        assert_eq!(keys(&p), vec!["v1", "c1", "v2"]);
        assert_eq!(p.verses[1].raw_text, "Свят, свят, свят");
    }

    #[test]
    fn unmarked_blocks_are_numbered_verses() {
        let p = parse_pco_lyrics("Line a\nLine b\n\nLine c\n\n", "T");
        assert_eq!(keys(&p), vec!["v1", "v2"]);
        assert!(!p.generated_useful);
        assert_eq!(p.verse_order(&[]), "");
    }

    #[test]
    fn strips_codes_tags_and_stops_at_end() {
        let p = parse_pco_lyrics("Verse 1\n<b>Hello</b> {sb}world\n\n{END}\nignored\n\nChorus\nnope", "T");
        assert_eq!(keys(&p), vec!["v1"]);
        assert_eq!(p.verses[0].raw_text, "Hello world");
    }

    #[test]
    fn no_lyrics_gives_title_verse() {
        let p = parse_pco_lyrics("", "Само заглавие");
        assert_eq!(p.verses.len(), 1);
        assert_eq!(p.verses[0].raw_text, "Само заглавие");
    }

    #[test]
    fn sequence_orders_verses() {
        let lyrics = "Verse 1\nедно\n\nChorus\nдве\n\nVerse 2\nтри\n\nBridge\nчетири\n\nTag\nпет";
        let p = parse_pco_lyrics(lyrics, "T");
        let seq: Vec<String> = ["Intro", "Verse 1", "Chorus", "Verse 2", "Chorus 1", "Bridge", "Chorus", "Tag", "Instrumental"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // Intro/Instrumental have no words here, so they are skipped.
        assert_eq!(p.verse_order(&seq), "v1 c1 v2 c1 b1 c1 o1");
        let short: Vec<String> = ["V1", "C", "V2", "C"].iter().map(|s| s.to_string()).collect();
        assert_eq!(p.verse_order(&short), "v1 c1 v2 c1");
    }

    #[test]
    fn second_block_under_one_heading_continues_that_verse() {
        let p = parse_pco_lyrics("VERSE 1\nfirst\n\nsecond", "T");
        assert_eq!(keys(&p), vec!["v1", "v1"]);
        assert_eq!(p.verses[1].raw_text, "second");
    }

    #[test]
    fn two_identical_stanzas_in_one_section_are_both_kept() {
        let p = parse_pco_lyrics("VERSE 1\nСлава\n\nСлава", "T");
        assert_eq!(keys(&p), vec!["v1", "v1"]);
    }

    #[test]
    fn repeated_heading_with_a_changed_stanza_is_a_new_section() {
        // The second chorus changes its last stanza: the first chorus keeps its own two slides.
        let p = parse_pco_lyrics("CHORUS\nа\n\nб\n\nVERSE 2\nв\n\nCHORUS\nа\n\nб2", "T");
        assert_eq!(keys(&p), vec!["c1", "c1", "v2", "c2", "c2"]);
        assert_eq!(p.verse_order(&[]), "");
        let texts: Vec<&str> = p.verses.iter().filter(|v| v.key() == "c1").map(|v| v.raw_text.as_str()).collect();
        assert_eq!(texts, vec!["а", "б"]);
        // An exact repeat of the whole section is stored once and repeated in the order.
        let p = parse_pco_lyrics("CHORUS\nа\n\nб\n\nVERSE 2\nв\n\nCHORUS\nа\n\nб", "T");
        assert_eq!(keys(&p), vec!["c1", "c1", "v2"]);
        assert_eq!(p.verse_order(&[]), "c1 v2 c1");
    }

    #[test]
    fn a_verse_equal_to_another_sections_second_stanza_keeps_its_own_key() {
        let p = parse_pco_lyrics("VERSE 1\nа\n\nб\n\nVERSE 2\nб", "T");
        assert_eq!(keys(&p), vec!["v1", "v1", "v2"]);
        let seq: Vec<String> = ["Verse 1", "Verse 2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(p.verse_order(&seq), "v1 v2");
    }

    #[test]
    fn two_stanza_sections_keep_every_line_in_sequence_order() {
        // As the church's Planning Center songs are typed: sections of two stanzas, an empty
        // INTRO, and a repeated chorus.
        let lyrics = "INTRO\n\nVERSE 1\nа1\nа2\n\nб1\nб2\n\nCHORUS\nв1\n\nг1\n\nVERSE 2\nд1\n\nе1\n\nCHORUS\nв1\n\nг1";
        let p = parse_pco_lyrics(lyrics, "T");
        assert_eq!(keys(&p), vec!["v1", "v1", "c1", "c1", "v2", "v2"]);
        let seq: Vec<String> = ["Intro", "Verse 1", "Chorus", "Verse 2", "Chorus"].iter().map(|s| s.to_string()).collect();
        let order = p.verse_order(&seq);
        assert_eq!(order, "v1 c1 v2 c1");
        let xml = crate::xml::serialize_openlp_xml(&p.verses);
        let texts: Vec<String> =
            crate::xml::build_song_slides(0, &xml, &order, None).into_iter().map(|s| s.raw_text).collect();
        assert_eq!(texts, vec!["а1\nа2", "б1\nб2", "в1", "г1", "д1", "е1", "в1", "г1"]);
    }

    #[test]
    fn chord_chart_fallback() {
        let chart = "VERSE 1\nG       D/F#   Em\nAmazing grace how sweet\n[C]the [G]sound";
        let text = lyrics_from_chord_chart(chart);
        assert_eq!(text, "VERSE 1\nAmazing grace how sweet\nthe sound");
    }

    #[test]
    fn html_details_become_openlp_tags() {
        let t = html_details_to_text("<p>Молитва за <strong>деца</strong><br>и <em>семейства</em> &amp; гости</p>");
        assert_eq!(t, "Молитва за {st}деца{/st}\nи {it}семейства{/it} & гости");
    }

    #[test]
    fn authors_split_like_openlp() {
        assert_eq!(split_authors("Chris Tomlin, Jesse Reeves & Ed Cash"), vec!["Chris Tomlin", "Jesse Reeves", "Ed Cash"]);
        assert_eq!(split_authors("John & Jane Smith"), vec!["John Smith", "Jane Smith"]);
        assert_eq!(split_authors("Иван Петров"), vec!["Иван Петров"]);
        assert!(split_authors("").is_empty());
    }
}
