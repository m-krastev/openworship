//! CCLI SongSelect files, ported from OpenLP's `CCLIFileImport` (importers/cclifile.py):
//! the `.usr` (and `.bin`) key=value format and the `.txt` lyrics format, including the 2023
//! footer layout.

use super::{ImportedSong, SongBuilder, err};

pub fn parse(file_name: &str, text: &str) -> Result<Vec<ImportedSong>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    // Python's readlines() keeps line ends; with them normalised the logic is the same.
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<String> = normalized.split_inclusive('\n').map(String::from).collect();
    let song = match ext.as_str() {
        "usr" | "bin" => import_usr(&lines),
        "txt" => import_txt(&lines),
        _ => return Err(err("bad_extension", "")),
    };
    Ok(song.into_iter().collect())
}

fn import_usr(lines: &[String]) -> Option<ImportedSong> {
    let mut b = SongBuilder::new();
    let mut song_author = String::new();
    let mut song_fields = String::new();
    let mut song_topics = String::new();
    let mut song_words = String::new();
    for raw in lines {
        let mut line = raw.as_str();
        if line.starts_with("[S ") {
            if let Some((ccli, rest)) = line.split_once(']') {
                b.ccli_number = if let Some(n) = ccli.strip_prefix("[S A") { n.trim().to_string() } else { ccli[3..].trim().to_string() };
                line = rest;
            }
        }
        if let Some(v) = line.strip_prefix("Title=") {
            b.title = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Author=") {
            song_author = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Copyright=") {
            b.add_copyright(v.trim());
        } else if let Some(v) = line.strip_prefix("Themes=") {
            song_topics = v.trim().replace(" | ", "/t");
        } else if let Some(v) = line.strip_prefix("Fields=") {
            song_fields = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Words=") {
            song_words = v.trim().to_string();
        }
    }
    let fields: Vec<&str> = song_fields.split("/t").collect();
    let words: Vec<&str> = song_words.split("/t").collect();
    for (i, field) in fields.iter().enumerate() {
        let Some(w) = words.get(i) else { break };
        let mut check_first_line = false;
        let mut verse_type = if field.starts_with("Ver") {
            "v"
        } else if field.starts_with("Ch") {
            "c"
        } else if field.starts_with("Br") {
            "b"
        } else {
            check_first_line = true;
            "o"
        };
        let mut verse_text = w.replace("/n", "\n").replace(" | ", "\n");
        if check_first_line {
            let (first, rest) = verse_text.split_once('\n').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((verse_text.clone(), String::new()));
            if first.starts_with("(PRE-CHORUS") {
                verse_type = "p";
                verse_text = rest;
            } else if first.starts_with("(BRIDGE") {
                verse_type = "b";
                verse_text = rest;
            } else if first.starts_with('(') {
                verse_type = "o";
                verse_text = rest;
            }
        }
        if !verse_text.is_empty() {
            b.add_verse(&verse_text, verse_type, None);
        }
    }
    // Several authors: "Last, First / Last, First" or "Last, First | Last, First".
    let mut author_list: Vec<&str> = song_author.split('/').collect();
    if author_list.len() < 2 {
        author_list = song_author.split('|').collect();
    }
    for author in author_list {
        let separated: Vec<&str> = author.split(',').collect();
        let name = if separated.len() > 1 {
            separated.iter().rev().map(|s| s.trim()).collect::<Vec<_>>().join(" ")
        } else {
            author.to_string()
        };
        if !name.trim().is_empty() {
            b.add_author(name.trim(), "");
        }
    }
    b.topics = song_topics.split("/t").map(|t| t.trim().to_string()).collect();
    b.finish()
}

fn import_txt(lines: &[String]) -> Option<ImportedSong> {
    let mut b = SongBuilder::new();
    let mut line_number = 0;
    let mut check_first_verse_line = false;
    let mut verse_text = String::new();
    let mut verse_type = "v";
    let mut song_author = String::new();
    let mut verse_start = false;
    for (idx, line) in lines.iter().enumerate() {
        let clean = line.trim();
        let next_clean = lines.get(idx + 1).map(|l| l.trim());
        if clean.is_empty() {
            if line_number == 0 {
                continue;
            } else if verse_start && !verse_text.is_empty() {
                b.add_verse(&verse_text, verse_type, None);
                verse_text.clear();
                verse_type = "v";
                verse_start = false;
            }
        } else if line_number == 0 {
            b.title = clean.to_string();
            line_number += 1;
        } else if line_number == 1 {
            if clean.starts_with("CCLI") {
                line_number += 1;
                if let Some(n) = first_number(clean) {
                    b.ccli_number = n;
                }
            } else if next_clean.is_some_and(|n| n.starts_with("CCLI")) {
                // 2023 format: the authors come right before the CCLI line.
                line_number += 1;
                song_author = clean.to_string();
            } else if !verse_start {
                // The verse descriptor ("Verse 1", "Chorus", "Куплет 2", ...)
                let first = clean.split(' ').next().unwrap_or("").to_uppercase();
                verse_type = if first.starts_with("VER") {
                    "v"
                } else if first.starts_with("CH") {
                    "c"
                } else if first.starts_with("BR") {
                    "b"
                } else if first.starts_with("END") {
                    "e"
                } else {
                    check_first_verse_line = true;
                    "o"
                };
                verse_start = true;
            } else if check_first_verse_line {
                if line.starts_with("(PRE-CHORUS") {
                    verse_type = "p";
                } else if line.starts_with("(BRIDGE") {
                    verse_type = "b";
                } else if line.starts_with('(') {
                    verse_type = "o";
                } else {
                    verse_text.push_str(line);
                }
                check_first_verse_line = false;
            } else {
                verse_text.push_str(line);
            }
        } else if line_number == 2 {
            line_number += 1;
            if clean.starts_with('©') {
                b.add_copyright(clean);
            } else if clean.starts_with("CCLI") {
                if let Some(n) = first_number(clean) {
                    b.ccli_number = n;
                }
            } else {
                song_author = clean.to_string();
            }
        } else if line_number == 3 {
            line_number += 1;
            if !song_author.is_empty() {
                b.add_copyright(clean);
            } else {
                song_author = clean.to_string();
            }
        } else if line_number == 4 && !clean.starts_with("CCL") {
            b.comments.push_str(clean);
        }
    }
    b.parse_author(&song_author, "");
    b.finish()
}

fn first_number(s: &str) -> Option<String> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    Some(s[start..].chars().take_while(|c| c.is_ascii_digit()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const USR: &str = "[File]\r\nType=SongSelect Import File\r\nVersion=3.0\r\n[S A2672885]\r\nTitle=Above All\r\nAuthor=LeBlanc, Lenny | Baloche, Paul\r\nCopyright=1999 Integrity's Hosanna! Music | LenSongs Publishing\r\nAdmin=Integrity Music\r\nThemes=Cross/tKingship/tMajesty\r\nKeys=A\r\nFields=Verse 1/tVerse 2/tChorus 1/tMisc 1\r\nWords=Above all powers/nAbove all kings/tAbove all nature/nAnd all created things/tCrucified/nLaid behind a stone/t(PRE-CHORUS)/nLike a rose\r\n";

    #[test]
    fn parses_usr() {
        let songs = parse("song.usr", USR).unwrap();
        let s = &songs[0];
        assert_eq!(s.title, "Above All");
        assert_eq!(s.ccli_number.as_deref(), Some("2672885"));
        assert_eq!(s.copyright.as_deref(), Some("1999 Integrity's Hosanna! Music | LenSongs Publishing"));
        let authors: Vec<&str> = s.authors.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(authors, ["Lenny LeBlanc", "Paul Baloche"]);
        assert_eq!(s.topics, ["Cross", "Kingship", "Majesty"]);
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "v2", "c1", "p1"]);
        assert_eq!(s.verses[0].text, "Above all powers\nAbove all kings");
        assert_eq!(s.verses[3].text, "Like a rose");
    }

    const TXT_2023: &str = "\u{feff}Велик е нашият Бог\r\n\r\nVerse 1\r\nВелик е нашият Бог\r\nНебето и земята\r\n\r\n\r\nChorus\r\nАлилуя, алилуя\r\nХвала на Царя\r\n\r\n\r\nVerse 2\r\nВтори куплет тук\r\nи още един ред\r\n\r\n\r\nChorus\r\nАлилуя, алилуя\r\nХвала на Царя\r\n\r\n\r\nChris Tomlin | Jesse Reeves\r\nCCLI Song # 4348399\r\n© 2004 worshiptogether.com songs\r\nFor use solely with the SongSelect® Terms of Use.  All rights reserved. www.ccli.com\r\nCCLI License # 1234\r\n";

    #[test]
    fn parses_txt_2023_with_repeated_chorus() {
        let s = &parse("song.txt", TXT_2023).unwrap()[0];
        assert_eq!(s.title, "Велик е нашият Бог");
        assert_eq!(s.ccli_number.as_deref(), Some("4348399"));
        assert_eq!(s.copyright.as_deref(), Some("© 2004 worshiptogether.com songs"));
        let authors: Vec<&str> = s.authors.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(authors, ["Chris Tomlin", "Jesse Reeves"]);
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "c1", "v2"]);
        assert_eq!(s.verses[1].text, "Алилуя, алилуя\nХвала на Царя");
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1"));
        assert_eq!(s.comments.as_deref(), Some("For use solely with the SongSelect® Terms of Use.  All rights reserved. www.ccli.com"));
    }

    #[test]
    fn rejects_unknown_extension() {
        assert!(parse("song.doc", "x").is_err());
    }
}
