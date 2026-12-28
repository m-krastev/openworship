//! The speaker notes of PowerPoint (.pptx, .pptm, .ppsx) and Impress (.odp) presentations, for the
//! stage view (Settings → "Show a presentation's speaker notes…", off by default).
//!
//! A presentation plays as one picture per page (src/presentations.rs), and hidden slides may or
//! may not have a page, depending on the program that made the PDF. Notes are kept only when the
//! pages are exactly all slides, or exactly the visible ones; else there are none, because notes
//! under the wrong slide are worse than no notes. They lie next to the page pictures
//! (`notes.json`), in a folder named after the document's contents.
//!
//! They are for the speaker: `NotesFor` in src/api.rs decides who gets them, and the projector,
//! OBS, screens opened without logging in and /lyrics never do.

use anyhow::{Result, anyhow, bail};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use zip::ZipArchive;

use crate::model::{ServiceItem, ServiceItemKind, SlideLayer};
use crate::songimport::xmltree::{self, Element, Node};
use crate::state::AppState;
use crate::sync::Mutex;
use crate::zip_limits::{self, MB};

const FILE: &str = "notes.json";
/// One part of the document (a slide, its notes, Impress' whole text), and all that are read.
const PART_MAX: u64 = 32 * MB;
const TOTAL_MAX: u64 = 256 * MB;
const MAX_ENTRIES: usize = 50_000;
const MAX_CHARS: usize = 10_000;
/// As many slides as a PDF may have pages (src/pdf.rs): with more, no notes are read. A small file
/// can list a million slides, all of them the same one.
const MAX_SLIDES: usize = 2000;

/// A slide as the document has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SlideNotes {
    hidden: bool,
    notes: String,
}

/// The parts of a document, read with limits: it may have come with somebody else's service.
struct Parts {
    zip: ZipArchive<File>,
    left: u64,
}

impl Parts {
    fn open(doc: &Path) -> Result<Self> {
        let zip = ZipArchive::new(File::open(doc)?)?;
        if zip.len() > MAX_ENTRIES {
            bail!("too many parts");
        }
        Ok(Self { zip, left: TOTAL_MAX })
    }

    fn has(&self, name: &str) -> bool {
        self.zip.index_for_name(name).is_some()
    }

    fn xml(&mut self, name: &str) -> Result<Element> {
        let mut part = self.zip.by_name(name)?;
        let size = part.size();
        let bytes = zip_limits::read_entry(&mut part, size, PART_MAX.min(self.left))?;
        self.left -= bytes.len() as u64;
        xmltree::parse(&String::from_utf8(bytes)?, false).map_err(|e| anyhow!(e))
    }

    /// What a PowerPoint part refers to: id, kind and full name of each.
    fn relations(&mut self, part: &str) -> Result<Vec<(String, String, String)>> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let rels = format!("{dir}/_rels/{file}.rels");
        let rels = rels.trim_start_matches('/');
        if !self.has(rels) {
            return Ok(Vec::new());
        }
        Ok(self
            .xml(rels)?
            .children_named("Relationship")
            .filter(|r| r.attr("TargetMode") != Some("External"))
            .filter_map(|r| {
                let kind = r.attr("Type")?.rsplit('/').next()?;
                Some((r.attr("Id")?.to_string(), kind.to_string(), resolve(dir, r.attr("Target")?)))
            })
            .collect())
    }
}

/// "../notesSlides/notesSlide1.xml" as seen from "ppt/slides".
fn resolve(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') { Vec::new() } else { dir.split('/').collect() };
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.retain(|p| !p.is_empty());
    parts.join("/")
}

fn powerpoint(parts: &mut Parts) -> Result<Vec<SlideNotes>> {
    let main = parts
        .relations("")?
        .into_iter()
        .find(|(_, kind, _)| kind == "officeDocument")
        .map_or_else(|| "ppt/presentation.xml".to_string(), |(_, _, name)| name);
    let relations: HashMap<String, String> = parts.relations(&main)?.into_iter().map(|(id, _, name)| (id, name)).collect();
    let mut slides = Vec::new();
    let deck = parts.xml(&main)?;
    // The order they are shown in, which the files' numbers don't tell.
    if deck.child("sldIdLst").is_some_and(|l| l.children_named("sldId").count() > MAX_SLIDES) {
        bail!("too many slides");
    }
    for s in deck.child("sldIdLst").into_iter().flat_map(|l| l.children_named("sldId")) {
        // Two attributes: "id", a number, and "r:id", the one that names the part.
        let part = s.attrs.iter().filter(|(k, _)| k == "id").find_map(|(_, v)| relations.get(v));
        let part = part.ok_or_else(|| anyhow!("a slide without a file"))?;
        let hidden = matches!(parts.xml(part)?.attr("show"), Some("0" | "false"));
        let notes = match parts.relations(part)?.into_iter().find(|(_, kind, _)| kind == "notesSlide") {
            Some((_, _, notes)) => tidy(&powerpoint_notes(&parts.xml(&notes)?)),
            None => String::new(),
        };
        slides.push(SlideNotes { hidden, notes });
    }
    Ok(slides)
}

/// The text of the notes themselves: the page also has the slide's picture, and may have a
/// header, a date and the slide number.
fn powerpoint_notes(page: &Element) -> String {
    fn shapes(e: &Element, out: &mut String) {
        for c in e.elements() {
            match c.name.as_str() {
                "sp" => {
                    let place = c.child("nvSpPr").and_then(|p| p.child("nvPr")).and_then(|p| p.child("ph"));
                    if place.is_some_and(|p| p.attr("type") == Some("body")) {
                        for p in c.child("txBody").into_iter().flat_map(|b| b.children_named("p")) {
                            text(p, out);
                            out.push('\n');
                        }
                    }
                }
                // The same again for older programs.
                "Fallback" => {}
                _ => shapes(c, out),
            }
        }
    }
    fn text(e: &Element, out: &mut String) {
        for c in e.elements() {
            match c.name.as_str() {
                "t" => out.push_str(&c.text_content()),
                "br" => out.push('\n'),
                "Fallback" => {}
                _ => text(c, out),
            }
        }
    }
    let mut out = String::new();
    shapes(page, &mut out);
    out
}

fn impress(parts: &mut Parts) -> Result<Vec<SlideNotes>> {
    let doc = parts.xml("content.xml")?;
    let hidden: HashSet<&str> = doc
        .child("automatic-styles")
        .into_iter()
        .flat_map(|s| s.children_named("style"))
        .filter(|s| s.child("drawing-page-properties").and_then(|p| p.attr("visibility")) == Some("hidden"))
        .filter_map(|s| s.attr("name"))
        .collect();
    let deck = doc.child("body").and_then(|b| b.child("presentation")).ok_or_else(|| anyhow!("not a presentation"))?;
    Ok(deck
        .children_named("page")
        .map(|page| {
            let mut notes = String::new();
            let frames = page.child("notes").into_iter().flat_map(|n| n.children_named("frame"));
            for f in frames.filter(|f| f.attr("class") == Some("notes") && f.attr("placeholder") != Some("true")) {
                impress_text(f, &mut notes);
            }
            SlideNotes { hidden: page.attr("style-name").is_some_and(|s| hidden.contains(s)), notes: tidy(&notes) }
        })
        .collect())
}

fn impress_text(e: &Element, out: &mut String) {
    fn line(e: &Element, out: &mut String) {
        for n in &e.children {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Element(_) if out.len() > 4 * MAX_CHARS => return,
                Node::Element(c) => match c.name.as_str() {
                    // A number written in the file decides how many: not more than a line holds.
                    "s" => out.push_str(&" ".repeat(c.attr("c").and_then(|v| v.parse().ok()).unwrap_or(1).min(100))),
                    "tab" => out.push('\t'),
                    "line-break" => out.push('\n'),
                    "annotation" => {}
                    _ => line(c, out),
                },
            }
        }
    }
    for c in e.elements() {
        // More than is ever shown (a letter has at most 4 bytes): don't fill the memory with it.
        if out.len() > 4 * MAX_CHARS {
            return;
        }
        if matches!(c.name.as_str(), "p" | "h") {
            line(c, out);
            out.push('\n');
        } else {
            impress_text(c, out);
        }
    }
}

/// Notes as shown: no spaces at the ends of lines, no empty lines around, not without end.
fn tidy(notes: &str) -> String {
    let lines: Vec<&str> = notes.lines().map(str::trim_end).collect();
    lines.join("\n").trim().chars().take(MAX_CHARS).collect()
}

/// The notes of each of the `pages` pages; none when it can't be said which slide a page is.
fn for_pages(slides: Vec<SlideNotes>, pages: usize) -> Option<Vec<String>> {
    let shown: Vec<SlideNotes> =
        if slides.len() == pages { slides } else { slides.into_iter().filter(|s| !s.hidden).collect() };
    (shown.len() == pages).then(|| shown.into_iter().map(|s| s.notes).collect())
}

fn read(doc: &Path, pages: usize) -> Result<Vec<String>> {
    let ext = doc.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let slides = match ext.as_str() {
        "pptx" | "pptm" | "ppsx" => powerpoint(&mut Parts::open(doc)?)?,
        "odp" => impress(&mut Parts::open(doc)?)?,
        // A PDF has none, and the old binary .ppt isn't read.
        _ => return Ok(Vec::new()),
    };
    let count = slides.len();
    for_pages(slides, pages).ok_or_else(|| anyhow!("{pages} pages for {count} slides: whose notes are whose is not known"))
}

/// Keep the notes of a document next to its page pictures, which were just drawn.
pub fn keep(doc: &Path, dir: &Path, pages: usize) {
    let notes = read(doc, pages).unwrap_or_else(|e| {
        tracing::info!("No speaker notes from {}: {e:#}", doc.display());
        Vec::new()
    });
    if let Err(e) = std::fs::write(dir.join(FILE), serde_json::json!(notes).to_string()) {
        tracing::warn!("Could not keep the speaker notes of {}: {e}", doc.display());
    }
}

/// The notes in a folder of page pictures. One drawn by an older version has none yet: they are
/// read now, if the document is still the one the pages were drawn from (the folder's name).
fn load(doc: Option<&Path>, dir: &Path) -> Vec<String> {
    let kept = || -> Option<Vec<String>> { serde_json::from_slice(&std::fs::read(dir.join(FILE)).ok()?).ok() };
    if let Some(notes) = kept() {
        return notes;
    }
    let pages = std::fs::read_to_string(dir.join("pages.txt")).ok().and_then(|n| n.trim().parse().ok());
    let same = |doc: &Path| crate::db::media::sha256_file(doc).is_ok_and(|h| dir.file_name().is_some_and(|n| n == h.as_str()));
    if let (Some(pages), Some(doc)) = (pages, doc.filter(|d| same(d))) {
        keep(doc, dir, pages);
    }
    kept().unwrap_or_default()
}

/// "…/<sha256>/page-007.jpg": the folder, and 6.
fn page_of(picture: &str) -> Option<(PathBuf, usize)> {
    let p = Path::new(picture);
    let page: usize = p.file_name()?.to_str()?.strip_prefix("page-")?.strip_suffix(".jpg")?.parse().ok()?;
    let dir = p.parent()?;
    let name = dir.file_name()?.to_str()?;
    (name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())).then_some((dir.to_path_buf(), page.checked_sub(1)?))
}

/// The notes of each page of a presentation, for printing.
pub fn of_item(item: &ServiceItem) -> Vec<String> {
    let first = item.slides.first().and_then(|s| s.image.as_deref()).filter(|_| item.kind == ServiceItemKind::Presentation);
    match first.and_then(page_of) {
        Some((dir, _)) => load(item.media_path.as_deref().map(Path::new), &dir),
        None => Vec::new(),
    }
}

/// The notes of the presentations shown so far.
#[derive(Default)]
pub struct SpeakerNotes {
    /// By folder of page pictures; none while they are being read.
    decks: Mutex<HashMap<PathBuf, Option<Arc<Vec<String>>>>>,
}

impl SpeakerNotes {
    /// The notes of the live page. The first time a presentation is live they are read in the
    /// background, and the screens told when they are there: a slide never waits for them.
    pub fn live(&self, live: &SlideLayer, state: &Weak<AppState>) -> Option<String> {
        let item = live.item.as_ref().filter(|i| i.kind == ServiceItemKind::Presentation)?;
        let (dir, page) = page_of(item.slides.get(live.slide_index)?.image.as_deref()?)?;
        let mut decks = self.decks.lock().unwrap();
        if let Some(notes) = decks.get(&dir) {
            return notes.as_ref()?.get(page).filter(|n| !n.is_empty()).cloned();
        }
        decks.insert(dir.clone(), None);
        let (doc, state) = (item.media_path.clone(), state.clone());
        std::thread::spawn(move || {
            let notes = load(doc.as_deref().map(Path::new), &dir);
            let Some(state) = state.upgrade() else { return };
            let some = !notes.is_empty();
            state.speaker_notes.decks.lock().unwrap().insert(dir, Some(Arc::new(notes)));
            if some {
                state.broadcast_now();
            }
        });
        None
    }
}

#[cfg(test)]
#[path = "speaker_notes_tests.rs"]
pub mod tests;
