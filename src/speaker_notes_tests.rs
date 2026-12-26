use super::*;
use std::io::Write;

fn zipped(path: &Path, parts: &[(&str, String)]) {
    let mut z = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, xml) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(xml.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn relations(list: &[(&str, &str, &str)]) -> String {
    let all: String =
        list.iter().map(|(id, kind, target)| format!(r#"<Relationship Id="{id}" Type="{R}/{kind}" Target="{target}"/>"#)).collect();
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{all}</Relationships>"#)
}

fn shape(kind: &str, body: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="x"/><p:cNvSpPr/><p:nvPr><p:ph type="{kind}" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{body}</p:txBody></p:sp>"#
    )
}

/// A .pptx as PowerPoint writes it: the slides' file numbers are not their order, and a notes
/// page also has the slide's picture and its number. `slides`: file number, hidden, notes.
pub fn pptx(path: &Path, slides: &[(usize, bool, Option<&str>)]) {
    let ns = format!(r#"xmlns:a="a" xmlns:r="{R}" xmlns:p="p""#);
    let ids: Vec<(String, String)> = slides.iter().map(|(n, ..)| (format!("rId{}", n + 1), format!("slides/slide{n}.xml"))).collect();
    let mut rels: Vec<(&str, &str, &str)> = ids.iter().map(|(id, t)| (id.as_str(), "slide", t.as_str())).collect();
    rels.push(("rId1", "slideMaster", "slideMasters/slideMaster1.xml"));
    let list: String = ids.iter().enumerate().map(|(i, (id, _))| format!(r#"<p:sldId id="{}" r:id="{id}"/>"#, 256 + i)).collect();
    let mut parts = vec![
        ("_rels/.rels".to_string(), relations(&[("rId1", "officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml".into(), format!("<p:presentation {ns}><p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx=\"1\" cy=\"1\"/></p:presentation>")),
        ("ppt/_rels/presentation.xml.rels".into(), relations(&rels)),
    ];
    for (n, hidden, notes) in slides {
        let show = if *hidden { r#" show="0""# } else { "" };
        parts.push((format!("ppt/slides/slide{n}.xml"), format!("<p:sld {ns}{show}><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>", shape("body", "<a:p><a:r><a:t>ON THE SLIDE</a:t></a:r></a:p>"))));
        let mut rels = vec![("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml".to_string())];
        if let Some(text) = notes {
            rels.push(("rId2", "notesSlide", format!("../notesSlides/notesSlide{n}.xml")));
            let lines: String = text.lines().map(|l| format!(r#"<a:p><a:r><a:rPr lang="bg-BG"/><a:t>{l}</a:t></a:r></a:p>"#)).collect();
            let page = [
                shape("sldImg", ""),
                shape("body", &lines),
                shape("sldNum", r#"<a:p><a:fld id="{1}" type="slidenum"><a:t>77</a:t></a:fld></a:p>"#),
            ];
            parts.push((format!("ppt/notesSlides/notesSlide{n}.xml"), format!("<p:notes {ns}><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:notes>", page.concat())));
        }
        let rels: Vec<(&str, &str, &str)> = rels.iter().map(|(a, b, c)| (*a, *b, c.as_str())).collect();
        parts.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), relations(&rels)));
    }
    let parts: Vec<(&str, String)> = parts.iter().map(|(n, x)| (n.as_str(), x.clone())).collect();
    zipped(path, &parts);
}

#[test]
fn powerpoint_notes_in_the_order_of_the_show() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("a.pptx");
    pptx(&doc, &[(3, false, Some("Първо\nпоздрави")), (1, false, None), (2, false, Some("Накрая"))]);
    assert_eq!(read(&doc, 3).unwrap(), ["Първо\nпоздрави", "", "Накрая"]);
    let e = read(&doc, 4).unwrap_err().to_string();
    assert!(e.contains("4 pages for 3 slides"), "{e}");
}

#[test]
fn hidden_slides_never_shift_the_notes() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("a.ppsx");
    pptx(&doc, &[(1, false, Some("one")), (2, true, Some("two, hidden")), (3, false, Some("three")), (4, true, None)]);
    // LibreOffice leaves hidden slides out of the PDF, another program may not.
    assert_eq!(read(&doc, 2).unwrap(), ["one", "three"]);
    assert_eq!(read(&doc, 4).unwrap(), ["one", "two, hidden", "three", ""]);
    // Any other number of pages: nobody knows, so none.
    assert!(read(&doc, 3).is_err() && read(&doc, 1).is_err());
}

#[test]
fn impress_notes() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("a.odp");
    let page = |style: &str, notes: &str| {
        format!(
            r#"<draw:page draw:name="p" draw:style-name="{style}" draw:master-page-name="Default"><draw:frame presentation:class="title"><draw:text-box><text:p>ON THE SLIDE</text:p></draw:text-box></draw:frame>
            <presentation:notes draw:style-name="dp2"><draw:page-thumbnail draw:page-number="1" presentation:class="page"/>{notes}<draw:frame presentation:class="page-number"><draw:text-box><text:p><text:page-number>77</text:page-number></text:p></draw:text-box></draw:frame></presentation:notes></draw:page>"#
        )
    };
    let frame = |extra: &str, text: &str| format!(r#"<draw:frame presentation:class="notes" {extra}><draw:text-box>{text}</draw:text-box></draw:frame>"#);
    let pages = [
        page("dp1", &frame("", r#"<text:p>Добре<text:s text:c="2"/>дошли<text:line-break/>втори ред</text:p><text:list><text:list-item><text:p>точка</text:p></text:list-item></text:list>"#)),
        page("dp3", &frame("", "<text:p>hidden</text:p>")),
        page("dp1", &frame(r#"presentation:placeholder="true""#, "<text:p>Click to add notes</text:p>")),
        page("dp1", &frame("", r#"<text:p>край<text:s text:c="99999999999"/></text:p>"#)),
    ]
    .concat();
    let xml = format!(
        r#"<office:document-content xmlns:office="o" xmlns:draw="d" xmlns:text="t" xmlns:style="s" xmlns:presentation="p"><office:automatic-styles>
        <style:style style:name="dp1" style:family="drawing-page"><style:drawing-page-properties presentation:background-visible="true"/></style:style>
        <style:style style:name="dp3" style:family="drawing-page"><style:drawing-page-properties presentation:visibility="hidden"/></style:style>
        </office:automatic-styles><office:body><office:presentation>{pages}<presentation:settings/></office:presentation></office:body></office:document-content>"#
    );
    zipped(&doc, &[("mimetype", "application/vnd.oasis.opendocument.presentation".into()), ("content.xml", xml)]);
    assert_eq!(read(&doc, 3).unwrap(), ["Добре  дошли\nвтори ред\nточка", "", "край"]);
    assert_eq!(read(&doc, 4).unwrap()[1], "hidden");
}

#[test]
fn other_documents_and_damaged_ones_have_none() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.pdf", "a.ppt", "a.pps"] {
        assert!(read(&dir.path().join(name), 1).unwrap().is_empty());
    }
    let doc = dir.path().join("a.pptx");
    std::fs::write(&doc, "not a zip").unwrap();
    assert!(read(&doc, 1).is_err());
    // A notes page that would unpack to more than is ever read.
    let huge = format!("<p>{}</p>", " ".repeat(PART_MAX as usize));
    zipped(&doc, &[("ppt/presentation.xml", huge)]);
    let e = read(&doc, 1).unwrap_err().to_string();
    assert!(e.contains("too big"), "{e}");
}

#[test]
fn notes_go_with_the_pages_they_were_drawn_with() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("a.pptx");
    pptx(&doc, &[(1, false, Some("one")), (2, false, Some("two"))]);
    let pages = dir.path().join(crate::db::media::sha256_file(&doc).unwrap());
    std::fs::create_dir(&pages).unwrap();
    std::fs::write(pages.join("pages.txt"), "2").unwrap();
    assert_eq!(page_of(&pages.join("page-002.jpg").to_string_lossy()), Some((pages.clone(), 1)));
    assert_eq!(page_of("/elsewhere/page-002.jpg"), None);
    assert_eq!(page_of(&pages.join("page-000.jpg").to_string_lossy()), None);
    // Drawn by an older version, and the document has been changed since.
    let as_drawn = std::fs::read(&doc).unwrap();
    pptx(&doc, &[(2, false, Some("two")), (1, false, Some("one"))]);
    assert!(load(Some(&doc), &pages).is_empty());
    std::fs::write(&doc, as_drawn).unwrap();
    assert_eq!(load(Some(&doc), &pages), ["one", "two"]);
    // Kept with the pages from now on: the document may go.
    std::fs::remove_file(&doc).unwrap();
    assert_eq!(load(Some(&doc), &pages), ["one", "two"]);
}

#[test]
fn small_files_that_ask_for_a_lot_of_work_get_none() {
    let dir = tempfile::tempdir().unwrap();
    // One slide listed over and over.
    let doc = dir.path().join("a.pptx");
    let list = r#"<p:sldId id="256" r:id="rId2"/>"#.repeat(MAX_SLIDES + 1);
    let deck = format!(r#"<p:presentation xmlns:r="{R}" xmlns:p="p"><p:sldIdLst>{list}</p:sldIdLst></p:presentation>"#);
    zipped(&doc, &[("ppt/presentation.xml", deck)]);
    let e = read(&doc, MAX_SLIDES + 1).unwrap_err().to_string();
    assert!(e.contains("too many slides"), "{e}");

    // Runs of spaces, each a few letters in the file and a hundred in the memory.
    let mut page = Element::default();
    let spaces = Element { name: "s".into(), attrs: vec![("c".into(), "100".into())], children: vec![] };
    let p = Element { name: "p".into(), attrs: vec![], children: vec![Node::Element(spaces); 5000] };
    page.children = vec![Node::Element(p); 5];
    let mut out = String::new();
    impress_text(&page, &mut out);
    assert!(out.len() < 5 * MAX_CHARS, "{} bytes", out.len());
}
