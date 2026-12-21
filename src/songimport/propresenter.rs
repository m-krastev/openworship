//! ProPresenter 4, 5 and 6 documents (XML with base64 RTF slide text), ported from OpenLP's
//! `ProPresenterImport` (importers/propresenter.py). ProPresenter 7's `.pro` files are protocol
//! buffers, which OpenLP doesn't read either.
//!
//! One difference: OpenLP numbers every slide as a verse (v1, v2, ...). Here a ProPresenter 5/6
//! group called "Chorus", "Bridge", "Припев", ... gives its slides that verse type, so a chorus
//! sung twice is stored once and repeated in the verse order (OpenLP's own duplicate folding).

use base64::Engine;

use super::rtf::strip_rtf;
use super::xmltree::{self, Element};
use super::{ImportedSong, SongBuilder, err};

fn b64(s: &str) -> Option<Vec<u8>> {
    let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(cleaned).ok()
}

fn rtf_text(data: &[u8], codepage: &str) -> String {
    let rtf = String::from_utf8_lossy(data);
    strip_rtf(&rtf, codepage).trim().to_string()
}

/// Verse type from a ProPresenter group name.
fn group_type(name: &str) -> &'static str {
    let n = name.trim().to_lowercase();
    let starts = |w: &[&str]| w.iter().any(|p| n.starts_with(p));
    if starts(&["pre-chorus", "pre chorus", "prechorus", "предприпев"]) {
        "p"
    } else if starts(&["chorus", "припев", "рефрен"]) {
        "c"
    } else if starts(&["bridge", "мост", "бридж"]) {
        "b"
    } else if starts(&["intro", "интро"]) {
        "i"
    } else if starts(&["ending", "outro", "end", "край", "завършек"]) {
        "e"
    } else {
        "v"
    }
}

pub fn parse(file_name: &str, xml: &str, codepage: &str) -> Result<Vec<ImportedSong>, String> {
    let root = xmltree::parse(xml, true).map_err(super::xml_error("xml_syntax"))?;
    let version: u32 = root
        .attr("versionNumber")
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| err("propresenter_invalid", ""))?;
    let mut b = SongBuilder::new();
    b.title = root.attr("CCLISongTitle").unwrap_or("").to_string();
    if b.title.is_empty() {
        let stem = file_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_name);
        b.title = stem.rsplit(['/', '\\']).next().unwrap_or(stem).to_string();
    }
    b.comments = root.attr("notes").unwrap_or("").to_string();
    for key in ["author", "CCLIAuthor", "artist", "CCLIArtistCredits"] {
        if let Some(a) = root.attr(key).filter(|a| !a.is_empty()) {
            b.parse_author(a, "");
        }
    }
    let mut count = 0;
    match version {
        400..=499 => {
            b.copyright = root.attr("CCLICopyrightInfo").unwrap_or("").to_string();
            b.ccli_number = root.attr("CCLILicenseNumber").unwrap_or("").to_string();
            let slides = root.child("slides").ok_or_else(|| err("propresenter_invalid", ""))?;
            for slide in slides.children_named("RVDisplaySlide") {
                count += 1;
                let Some(te) = slide.child("displayElements").and_then(|d| d.child("RVTextElement")) else { continue };
                if let Some(data) = te.attr("RTFData").and_then(b64) {
                    b.add_verse(&rtf_text(&data, codepage), &format!("v{count}"), None);
                }
            }
        }
        500..=599 => {
            b.copyright = root.attr("CCLICopyrightInfo").unwrap_or("").to_string();
            b.ccli_number = root.attr("CCLILicenseNumber").unwrap_or("").to_string();
            let groups = root.child("groups").ok_or_else(|| err("propresenter_invalid", ""))?;
            for group in groups.children_named("RVSlideGrouping") {
                let ty = group_type(group.attr("name").unwrap_or(""));
                let Some(slides) = group.child("slides") else { continue };
                for slide in slides.children_named("RVDisplaySlide") {
                    count += 1;
                    let Some(te) = slide.child("displayElements").and_then(|d| d.child("RVTextElement")) else { continue };
                    if let Some(data) = te.attr("RTFData").and_then(b64) {
                        add_slide(&mut b, &rtf_text(&data, codepage), ty, count);
                    }
                }
            }
        }
        600..=699 => {
            b.copyright = root.attr("CCLICopyrightYear").unwrap_or("").to_string();
            b.ccli_number = root.attr("CCLISongNumber").unwrap_or("").to_string();
            let groups = named_array(&root, "groups").ok_or_else(|| err("propresenter_invalid", ""))?;
            for group in groups.children_named("RVSlideGrouping") {
                let ty = group_type(group.attr("name").unwrap_or(""));
                let Some(slides) = named_array(group, "slides") else { continue };
                for slide in slides.children_named("RVDisplaySlide") {
                    count += 1;
                    if let Some(words) = pro6_slide_text(slide, codepage) {
                        add_slide(&mut b, &words, ty, count);
                    }
                }
            }
        }
        _ => return Err(err("propresenter_version", version)),
    }
    // OpenLP copies these attributes as they are: a missing one is stored as NULL.
    let (copyright_attr, ccli_attr) = if version >= 600 { ("CCLICopyrightYear", "CCLISongNumber") } else { ("CCLICopyrightInfo", "CCLILicenseNumber") };
    Ok(b
        .finish()
        .map(|mut s| {
            if root.attr("notes").is_none() {
                s.comments = None;
            }
            if root.attr(copyright_attr).is_none() {
                s.copyright = None;
            }
            if root.attr(ccli_attr).is_none() {
                s.ccli_number = None;
            }
            s
        })
        .into_iter()
        .collect())
}

/// The `<array rvXMLIvarName="name">` child, or the first `<array>` (what OpenLP's objectify
/// attribute access picks).
fn named_array<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    e.children_named("array").find(|a| a.attr("rvXMLIvarName") == Some(name)).or_else(|| e.child("array"))
}

/// Slides are numbered per type (v1, c1, v2, ...); identical slides become repeats.
fn add_slide(b: &mut SongBuilder, words: &str, ty: &str, _count: usize) {
    if !words.is_empty() {
        b.add_verse(words, ty, None);
    }
}

fn pro6_slide_text(slide: &Element, codepage: &str) -> Option<String> {
    for arr in slide.children_named("array") {
        if arr.attr("rvXMLIvarName") != Some("displayElements") {
            continue;
        }
        let te = arr.child("RVTextElement")?;
        for s in te.children_named("NSString") {
            if s.attr("rvXMLIvarName") == Some("RTFData") {
                let data = b64(&s.text_content())?;
                let words = rtf_text(&data, codepage);
                return (!words.is_empty()).then_some(words);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(rtf: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(rtf)
    }

    #[test]
    fn parses_pro6_with_groups_and_unicode_rtf() {
        let v1 = enc(r"{\rtf1\ansi\ansicpg1252{\fonttbl\f0\fswiss Helvetica;}\f0\pard \u1057?\u1083?\u1072?\u1074?\u1072?\par \u1053?\u1072? \u1041?\u1086?\u1075?\u1072?}");
        let ch = enc(r"{\rtf1\ansi\ansicpg1251{\fonttbl\f0\fnil\fcharset204 Arial;}\f0 \'c0\'eb\'e8\'eb\'f3\'ff}");
        let xml = format!(
            r#"<RVPresentationDocument height="768" width="1024" versionNumber="600" CCLISongTitle="Слава" CCLIAuthor="Иван Петров" CCLISongNumber="7654321" CCLICopyrightYear="2015" notes="">
  <RVTimeline><array rvXMLIvarName="timeCues"/></RVTimeline>
  <array rvXMLIvarName="groups">
    <RVSlideGrouping name="Verse 1" uuid="a"><array rvXMLIvarName="slides">
      <RVDisplaySlide uuid="s1"><array rvXMLIvarName="cues"/><array rvXMLIvarName="displayElements">
        <RVTextElement><NSString rvXMLIvarName="PlainText">x</NSString><NSString rvXMLIvarName="RTFData">{v1}</NSString></RVTextElement>
      </array></RVDisplaySlide>
    </array></RVSlideGrouping>
    <RVSlideGrouping name="Chorus" uuid="b"><array rvXMLIvarName="slides">
      <RVDisplaySlide uuid="s2"><array rvXMLIvarName="displayElements">
        <RVTextElement><NSString rvXMLIvarName="RTFData">{ch}</NSString></RVTextElement>
      </array></RVDisplaySlide>
      <RVDisplaySlide uuid="s3"><array rvXMLIvarName="displayElements"/></RVDisplaySlide>
      <RVDisplaySlide uuid="s4"><array rvXMLIvarName="displayElements">
        <RVTextElement><NSString rvXMLIvarName="RTFData">{ch}</NSString></RVTextElement>
      </array></RVDisplaySlide>
    </array></RVSlideGrouping>
  </array>
</RVPresentationDocument>"#
        );
        let s = &parse("x.pro6", &xml, "cp1252").unwrap()[0];
        assert_eq!(s.title, "Слава");
        assert_eq!(s.ccli_number.as_deref(), Some("7654321"));
        assert_eq!(s.copyright.as_deref(), Some("2015"));
        assert_eq!(s.authors[0].name, "Иван Петров");
        assert_eq!(s.verses.len(), 2);
        assert_eq!(s.verses[0].text, "Слава\nНа Бога");
        assert_eq!((s.verses[1].verse_type.as_str(), s.verses[1].text.as_str()), ("c", "Алилуя"));
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 c1"));
    }

    #[test]
    fn title_from_file_name_and_bad_version() {
        let x = r#"<RVPresentationDocument versionNumber="400"><slides><RVDisplaySlide><displayElements><RVTextElement RTFData="e1xydGYxIEhlbGxvfQ=="/></displayElements></RVDisplaySlide></slides></RVPresentationDocument>"#;
        let s = &parse("C:\\songs\\Hello song.pro4", x, "cp1252").unwrap()[0];
        assert_eq!(s.title, "Hello song");
        assert_eq!(s.verses[0].text, "Hello");
        assert!(parse("a.pro6", r#"<RVPresentationDocument versionNumber="700"/>"#, "cp1252").is_err());
    }
}
