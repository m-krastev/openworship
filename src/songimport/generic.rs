//! Plain-text, Word (.docx) and OpenDocument (.odt) lyrics: OpenWorship's take on OpenLP's
//! "Generic Document/Presentation" importer (importers/openoffice.py), which needs LibreOffice.
//! Like OpenLP, each page is a song, blank lines separate verses and copyright lines go to the
//! copyright. Unlike OpenLP, the first one-line paragraph is the title (OpenLP would take it for
//! an author and use the first lyric line as the title), one-line verses stay verses unless they
//! start with "Words:", "Музика:" and the like, and section labels such as "Припев", "Chorus" or
//! "Куплет 2" set the verse type (a label on its own repeats that section).

use super::builder::normalize_str;
use super::xmltree::{self, Element, Node};
use super::{ImportedSong, SongBuilder, err, text};

pub fn parse(file_name: &str, bytes: &[u8], codepage: &str) -> Result<Vec<ImportedSong>, String> {
    let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let content = match ext.as_str() {
        "docx" => docx_text(bytes)?,
        "odt" => odt_text(bytes)?,
        "doc" | "rtf" | "ppt" | "pptx" | "odp" => return Err(err("generic_unsupported", "")),
        _ => text::decode_text(bytes, codepage),
    };
    Ok(songs_from_text(&content))
}

/// Split a document into songs (page breaks) and read each one.
pub fn songs_from_text(content: &str) -> Vec<ImportedSong> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content).replace("\r\n", "\n").replace('\r', "\n");
    content.split('\u{0c}').filter(|s| !s.trim().is_empty()).filter_map(song_from_text).collect()
}

/// A section label line: (verse type, number). "Припев:", "Chorus 2", "[Куплет 1]", "V3".
fn section_label(line: &str) -> Option<(char, String)> {
    let l = line.trim().trim_matches(|c| matches!(c, '[' | ']' | '(' | ')' | '{' | '}')).trim();
    let l = l.trim_end_matches([':', '.']).trim().to_lowercase();
    if l.is_empty() || l.chars().count() > 20 {
        return None;
    }
    let digits_at = l.find(|c: char| c.is_ascii_digit()).unwrap_or(l.len());
    let (word, num) = (l[..digits_at].trim().trim_end_matches(['.', ' ']), l[digits_at..].trim());
    if !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let tag = match word {
        "verse" | "v" | "куплет" | "стих" | "строфа" | "к" => 'v',
        "chorus" | "c" | "ch" | "припев" | "пр" | "рефрен" => 'c',
        "bridge" | "b" | "мост" | "бридж" => 'b',
        "pre-chorus" | "prechorus" | "pre chorus" | "предприпев" | "пред-припев" => 'p',
        "intro" | "интро" | "въведение" => 'i',
        "ending" | "end" | "outro" | "tag" | "край" | "завършек" | "кода" | "финал" => 'e',
        _ => return None,
    };
    Some((tag, num.to_string()))
}

const AUTHOR_PREFIXES: &[&str] = &[
    "words", "music", "lyrics", "author", "composer", "arranged", "translated", "translation", "written by", "текст",
    "музика", "автор", "композитор", "превод", "аранжимент", "думи",
];

fn looks_like_author_line(line: &str) -> bool {
    let l = line.trim().to_lowercase();
    AUTHOR_PREFIXES.iter().any(|p| l.starts_with(p) && (l[p.len()..].starts_with(':') || l[p.len()..].starts_with(" by") || l[p.len()..].starts_with(" от") || *p == "written by"))
}

fn song_from_text(page: &str) -> Option<ImportedSong> {
    let text = normalize_str(page);
    let mut b = SongBuilder::new();
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                blocks.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(line.trim_end());
        }
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }
    let mut seen_labels: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (i, block) in blocks.iter().enumerate() {
        let joined = block.join("\n");
        if joined.to_lowercase().contains("copyright") || joined.contains('©') {
            // As OpenLP: lines before the copyright line are authors.
            let mut found = false;
            for line in block {
                if found || line.to_lowercase().contains("copyright") || line.contains('©') {
                    found = true;
                    b.add_copyright(line.trim());
                } else {
                    b.parse_author(line, "");
                }
            }
            continue;
        }
        if i == 0 && block.len() == 1 && section_label(block[0]).is_none() {
            b.title = block[0].trim().to_string();
            continue;
        }
        if block.iter().all(|l| looks_like_author_line(l)) {
            for line in block {
                b.parse_author(line, "");
            }
            continue;
        }
        let mut lines: &[&str] = block;
        let mut def = "v".to_string();
        if let Some((tag, num)) = section_label(block[0]) {
            let key = format!("{tag}{}", if num.is_empty() { "1" } else { &num });
            if block.len() == 1 {
                // A label on its own: sing that section again.
                if seen_labels.contains(&key) {
                    b.repeat_verse(Some(&key));
                }
                continue;
            }
            lines = &block[1..];
            def = if num.is_empty() && !seen_labels.contains(&key) { tag.to_string() } else { key.clone() };
            seen_labels.insert(key);
        }
        if b.title.is_empty() {
            b.title = lines[0].trim().to_string();
        }
        b.add_verse(&lines.join("\n"), &def, None);
    }
    b.finish()
}

fn zip_entry(bytes: &[u8], name: &str) -> Result<String, String> {
    let data = super::read_zip_part(bytes, name, super::MAX_UNPACKED_TEXT, "bad_document", false)?;
    String::from_utf8(data).map_err(|e| err("bad_document", e))
}

/// `<text:s text:c="n"/>`: n spaces. Real documents use a handful; a crafted
/// `text:c="9999999999"` must not allocate gigabytes.
const MAX_ODT_SPACES: usize = 100;


/// Text of a .docx: one line per paragraph, `\f` for page breaks.
pub fn docx_text(bytes: &[u8]) -> Result<String, String> {
    let xml = zip_entry(bytes, "word/document.xml")?;
    let root = xmltree::parse(&xml, false).map_err(super::xml_error("bad_document"))?;
    let mut out = String::new();
    fn walk(e: &Element, out: &mut String) {
        for n in &e.children {
            let Node::Element(c) = n else { continue };
            match c.name.as_str() {
                "p" => {
                    let page_before = c.child("pPr").and_then(|p| p.child("pageBreakBefore")).is_some_and(|b| b.attr("val").is_none_or(|v| v != "0" && v != "false"));
                    if page_before {
                        out.push('\u{0c}');
                    }
                    para(c, out);
                    out.push('\n');
                }
                // Drawing fallbacks repeat text-box contents.
                "Fallback" => {}
                _ => walk(c, out),
            }
        }
    }
    fn para(e: &Element, out: &mut String) {
        for n in &e.children {
            let Node::Element(c) = n else { continue };
            match c.name.as_str() {
                "t" => out.push_str(&c.text_content()),
                "tab" if e.name == "r" => out.push('\t'),
                "br" => out.push(if c.attr("type") == Some("page") { '\u{0c}' } else { '\n' }),
                "cr" => out.push('\n'),
                "pPr" | "rPr" | "instrText" | "delText" | "Fallback" | "txbxContent" => {}
                _ => para(c, out),
            }
        }
    }
    walk(&root, &mut out);
    Ok(out)
}

/// Text of an .odt: one line per paragraph or heading, `\f` before paragraphs whose style
/// starts a new page.
pub fn odt_text(bytes: &[u8]) -> Result<String, String> {
    let xml = zip_entry(bytes, "content.xml")?;
    let root = xmltree::parse(&xml, false).map_err(super::xml_error("bad_document"))?;
    let mut page_styles: Vec<String> = Vec::new();
    if let Some(styles) = root.child("automatic-styles") {
        for st in styles.children_named("style") {
            if st.child("paragraph-properties").and_then(|p| p.attr("break-before")) == Some("page") {
                page_styles.extend(st.attr("name").map(String::from));
            }
        }
    }
    let mut out = String::new();
    fn inline(e: &Element, out: &mut String) {
        for n in &e.children {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Element(c) => match c.name.as_str() {
                    "s" => out.push_str(&" ".repeat(c.attr("c").and_then(|v| v.parse().ok()).unwrap_or(1).min(MAX_ODT_SPACES))),
                    "tab" => out.push('\t'),
                    "line-break" => out.push('\n'),
                    "note" | "annotation" => {}
                    _ => inline(c, out),
                },
            }
        }
    }
    fn walk(e: &Element, out: &mut String, page_styles: &[String]) {
        for c in e.elements() {
            match c.name.as_str() {
                "p" | "h" => {
                    if c.attr("style-name").is_some_and(|s| page_styles.iter().any(|p| p == s)) {
                        out.push('\u{0c}');
                    }
                    inline(c, out);
                    out.push('\n');
                }
                "automatic-styles" | "font-face-decls" | "scripts" => {}
                _ => walk(c, out, page_styles),
            }
        }
    }
    walk(&root, &mut out, &page_styles);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_songs_with_labels_and_pages() {
        let text = "Велик е Господ\n\n1. Велик е Господ\nи славен е Той\n\nПрипев:\nАлилуя, алилуя\nхвала на Бога\n\n2. Втори куплет\nс два реда\n\nПрипев\n\nТекст: Иван Петров\nМузика: Георги Иванов\n\nТекст: Иван Петров\n© 2001 Църква\n\u{0c}Втора песен\n\nРед едно\nред две\n";
        let songs = songs_from_text(text);
        assert_eq!(songs.len(), 2);
        let s = &songs[0];
        assert_eq!(s.title, "Велик е Господ");
        let defs: Vec<String> = s.verses.iter().map(|v| format!("{}{}", v.verse_type, v.label)).collect();
        assert_eq!(defs, ["v1", "c1", "v2"]);
        assert_eq!(s.verses[1].text, "Алилуя, алилуя\nхвала на Бога");
        assert_eq!(s.verse_order.as_deref(), Some("v1 c1 v2 c1"));
        assert_eq!(s.copyright.as_deref(), Some("© 2001 Църква"));
        assert_eq!(s.authors[0].name, "Иван Петров");
        assert_eq!(s.authors[0].author_type, "words");
        assert_eq!((s.authors[1].name.as_str(), s.authors[1].author_type.as_str()), ("Георги Иванов", "music"));
        assert_eq!(songs[1].title, "Втора песен");
    }

    #[test]
    fn reads_docx_paragraphs_and_page_breaks() {
        let doc = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>Песен едно</w:t></w:r></w:p>
<w:p/>
<w:p><w:r><w:t xml:space="preserve">Първи </w:t></w:r><w:r><w:t>ред</w:t></w:r><w:r><w:br/><w:t>втори ред</w:t></w:r></w:p>
<w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>Песен две</w:t></w:r></w:p>
<w:p/>
<w:p><w:r><w:t>Хвала</w:t></w:r></w:p>
<w:p><w:r><w:t>още</w:t></w:r></w:p>
</w:body></w:document>"#;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, doc.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let songs = parse("songs.docx", &buf.into_inner(), "cp1251").unwrap();
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].title, "Песен едно");
        assert_eq!(songs[0].verses[0].text, "Първи ред\nвтори ред");
        assert_eq!(songs[1].title, "Песен две");
        assert_eq!(songs[1].verses[0].text, "Хвала\nоще");
    }

    #[test]
    fn reads_odt_paragraphs() {
        let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
<office:automatic-styles><style:style style:name="P2" style:family="paragraph"><style:paragraph-properties fo:break-before="page"/></style:style></office:automatic-styles>
<office:body><office:text><text:h>Заглавие</text:h><text:p/><text:p>Ред<text:s text:c="2"/>едно<text:line-break/>ред две</text:p><text:p text:style-name="P2">Друга</text:p><text:p/><text:p>а</text:p><text:p>б</text:p></office:text></office:body></office:document-content>"#;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("content.xml", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, content.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let songs = parse("songs.odt", &buf.into_inner(), "cp1251").unwrap();
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].title, "Заглавие");
        // normalize_str collapses the double space, as OpenLP does.
        assert_eq!(songs[0].verses[0].text, "Ред едно\nред две");
        assert_eq!(songs[1].verses[0].text, "а\nб");
    }

    fn zipped(name: &str, data: &[u8]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, data).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn refuses_zip_bombs_and_huge_space_runs() {
        // A small .docx whose text unpacks to more than the limit.
        let mut doc = String::from(r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>"#);
        doc.push_str(&"а".repeat((crate::songimport::MAX_UNPACKED_TEXT / 2) as usize + 10));
        doc.push_str("</w:t></w:r></w:p></w:body></w:document>");
        let bomb = zipped("word/document.xml", doc.as_bytes());
        assert!(bomb.len() < 1 << 20, "compresses well: {}", bomb.len());
        let e = parse("bomb.docx", &bomb, "cp1251").unwrap_err();
        assert!(e.starts_with("err:too_large"), "{e}");
        // The zip's own size field can lie: the reader stops at the limit anyway.
        let mut lying = bomb.clone();
        let small = 1000u32.to_le_bytes();
        for sig in [[0x50u8, 0x4b, 0x03, 0x04], [0x50, 0x4b, 0x01, 0x02]] {
            let at = lying.windows(4).position(|w| w == sig).unwrap();
            let off = if sig[2] == 3 { 22 } else { 24 };
            lying[at + off..at + off + 4].copy_from_slice(&small);
        }
        let e = parse("lying.docx", &lying, "cp1251").unwrap_err();
        assert!(e.starts_with("err:too_large") || e.starts_with("err:bad_document"), "{e}");
        // <text:s text:c="9999999999"/> gives at most MAX_ODT_SPACES spaces.
        let odt = r#"<office:document-content xmlns:office="o" xmlns:text="t"><office:body><office:text><text:p>Заглавие</text:p><text:p/><text:p>ред<text:s text:c="9999999999"/>ред</text:p></office:text></office:body></office:document-content>"#;
        let t = odt_text(&zipped("content.xml", odt.as_bytes())).unwrap();
        assert!(t.len() < 200, "{}", t.len());
        // Nested too deep: a clear error, not a stack overflow.
        let deep = format!("<w:document xmlns:w=\"w\"><w:body>{}{}</w:body></w:document>", "<w:p>".repeat(100_000), "</w:p>".repeat(100_000));
        let e = parse("deep.docx", &zipped("word/document.xml", deep.as_bytes()), "cp1251").unwrap_err();
        assert!(e.starts_with("err:too_large"), "{e}");
    }
}
