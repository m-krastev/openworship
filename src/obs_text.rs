//! Text files for OBS's "Text (GDI+)" and "Text (FreeType 2)" sources with "Read from file":
//! the live slide, the next slide, the item's title, the scripture reference and the footer,
//! each in its own small file, rewritten whenever what's live changes.
//!
//! Encoding: UTF-8 without a byte order mark, "\n" line breaks. That is what both OBS text
//! sources read. Text (GDI+) reads files with `os_quick_read_utf8_file`, which skips a UTF-8
//! BOM if there is one; Text (FreeType 2) treats a file as UTF-16 only when it starts with an
//! FF FE mark and otherwise converts it from UTF-8 (on Windows `utf8_to_wchar` drops a BOM,
//! elsewhere it would be shown), and it removes "\r". UTF-16 would break Text (GDI+), and a
//! BOM buys nothing, so plain UTF-8 it is; Cyrillic comes through either source.
//! (obs-studio: plugins/obs-text/gdiplus/obs-text.cpp `LoadFileText`, libobs/util/platform.c
//! `os_fread_utf8`, plugins/text-freetype2/text-functionality.c `load_text_from_file`,
//! libobs/util/utf8.c.)
//!
//! Both sources look at the file's modification time once a second and read it a second
//! later, so a file is replaced whole: written next to it under a temporary name, then
//! renamed over it. OBS never sees half a file. Writing happens on its own thread, and only
//! files whose text changed are written.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use crate::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use crate::model::{AppSettings, CustomFormatTag, LayersState, MaskMode, Slide, ServiceItem, ServiceItemKind};

/// The files, in the order they are written (current.txt last, so the others are already
/// there when the new slide text appears).
pub const FILE_NAMES: [&str; 5] = ["title.txt", "reference.txt", "footer.txt", "next.txt", "current.txt"];

/// What goes into the files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObsTexts {
    /// The live slide's text; empty when the screen is blanked (black, theme, desktop, text
    /// hidden), or a picture or video is live.
    pub current: String,
    /// The next slide of the live item (empty after the last one). Kept while blanked: it is
    /// a cue for the operator, not something on screen.
    pub next: String,
    /// The live item's title (song title, Bible passage, custom slide title). Kept while blanked.
    pub title: String,
    /// The scripture reference of the live Bible slide (e.g. "Йоан 3:16"); empty otherwise and
    /// when blanked.
    pub reference: String,
    /// The live slide's footer as the projector has it (song authors, copyright and CCLI
    /// number, or the Bible reference and version); empty when blanked.
    pub footer: String,
}

impl ObsTexts {
    /// The files' contents, from what is live.
    pub fn from_live(layers: &LayersState, settings: &AppSettings) -> Self {
        let Some(item) = layers.slide.item.as_ref() else {
            return Self::default();
        };
        let tags = &settings.custom_format_tags;
        // ALL CAPS is for song lyrics only; Bible verses and custom slides keep their spelling.
        let caps = settings.all_caps && item.kind == crate::model::ServiceItemKind::Song;
        let idx = layers.slide.slide_index;
        let shown = layers.mask == MaskMode::Normal;
        let slide = item.slides.get(idx).filter(|s| has_text(item, s));
        let next = item.slides.get(idx + 1).filter(|s| has_text(item, s));
        let on_screen = |f: &dyn Fn(&Slide) -> String| match slide {
            Some(s) if shown => f(s),
            _ => String::new(),
        };
        Self {
            current: on_screen(&|s| plain_text(&s.text, tags, caps)),
            next: next.map(|s| plain_text(&s.text, tags, caps)).unwrap_or_default(),
            title: one_line(&item.title),
            reference: on_screen(&|s| {
                if item.kind == ServiceItemKind::Bible { one_line(s.verse_ref.as_deref().unwrap_or("")) } else { String::new() }
            }),
            footer: on_screen(&|s| one_line(s.footer.as_deref().unwrap_or(""))),
        }
    }

    fn get(&self, file: &str) -> &str {
        match file {
            "current.txt" => &self.current,
            "next.txt" => &self.next,
            "title.txt" => &self.title,
            "reference.txt" => &self.reference,
            "footer.txt" => &self.footer,
            _ => "",
        }
    }
}

/// Slides that carry words: not pictures, presentation pages, videos or web pages (their slide
/// text is a name or nothing).
fn has_text(item: &ServiceItem, slide: &Slide) -> bool {
    slide.image.is_none() && !matches!(item.kind, ServiceItemKind::Media | ServiceItemKind::Image | ServiceItemKind::Presentation | ServiceItemKind::Web)
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// OpenLP's built-in formatting tags (openlp/core/lib/formattingtags.py), as in
/// web/src/lib/formatTags.js.
const BUILTIN_TAGS: [&str; 16] = ["r", "b", "bl", "y", "g", "pk", "o", "pp", "w", "su", "sb", "p", "st", "it", "u", "uc"];

/// Slide text as plain text: formatting tags and chords removed, `{br}` as a line break,
/// `{uc}…{/uc}` (and "all caps") in capitals, line breaks kept, OpenLP's split markers and
/// blank lines and spaces at line ends dropped.
pub fn plain_text(text: &str, custom_tags: &[CustomFormatTag], all_caps: bool) -> String {
    // Tag strings, longest first so "{bl}" isn't taken for a shorter tag.
    let mut tags: Vec<(String, i32)> = Vec::new();
    for t in BUILTIN_TAGS {
        let depth = if t == "uc" { 1 } else { 0 };
        tags.push((format!("{{{t}}}"), depth));
        tags.push((format!("{{/{t}}}"), -depth));
    }
    tags.push(("{br}".into(), 0));
    for t in custom_tags {
        for s in [&t.start_tag, &t.end_tag] {
            if !s.is_empty() && !tags.iter().any(|(k, _)| k == s) {
                tags.push((s.clone(), 0));
            }
        }
    }
    tags.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));

    // OpenLP's slide-split markers ("[---]" optional split, "[--}{--]" page break) are line breaks here.
    let text = text.replace("\r\n", "\n").replace('\r', "\n").replace("[--}{--]", "\n").replace("[---]", "\n");
    let text = crate::xml::strip_chords(&text);
    let mut out = String::with_capacity(text.len());
    let mut upper = 0i32;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if let Some((tag, depth)) = tags.iter().find(|(k, _)| rest.starts_with(k.as_str())) {
            if tag == "{br}" {
                out.push('\n');
            }
            upper = (upper + depth).max(0);
            i += tag.len();
            continue;
        }
        let c = rest.chars().next().unwrap();
        if all_caps || upper > 0 {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        i += c.len_utf8();
    }
    out.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

/// Numbers the temporary files of [`write_atomic`].
static TMP_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Replace `path` with `contents` in one step: write a temporary file in the same folder, then
/// rename it over the old one (a rename within a folder is atomic on NTFS and Unix file
/// systems, so a reader sees the old file or the new one, never half of either).
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().ok_or_else(|| std::io::Error::other("no folder"))?;
    let name = path.file_name().ok_or_else(|| std::io::Error::other("no file name"))?;
    // A new file with a name nobody else uses, created only if nothing (not even a symlink) is
    // there yet, so the write can't land in some other file.
    let mut attempts = 0;
    let (tmp, mut file) = loop {
        let n = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = dir.join(format!(".{}.{}-{n}.tmp", name.to_string_lossy(), std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempts < 1000 => attempts += 1,
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = file.write_all(contents.as_bytes()) {
        drop(file);
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    drop(file);
    // Windows refuses to replace a file another program has open; OBS keeps it open only for
    // the moment it takes to read it, so try again a few times.
    let mut tries = 0;
    loop {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) if tries < 10 && is_busy(&e) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
    }
}

/// Another program has the file open: worth trying again in a moment. On Windows that is
/// ERROR_ACCESS_DENIED (5, what `PermissionDenied` stands for), ERROR_SHARING_VIOLATION (32)
/// or ERROR_LOCK_VIOLATION (33), raised while OBS or a virus scanner reads the file.
fn is_busy(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        return true;
    }
    #[cfg(windows)]
    {
        matches!(e.raw_os_error(), Some(32) | Some(33))
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// The folder used when none was chosen: `%LOCALAPPDATA%\OpenWorship\obs` on Windows,
/// `~/Library/Application Support/OpenWorship/obs` on macOS, `~/.local/share/OpenWorship/obs`
/// on Linux.
pub fn default_folder() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("OpenWorship").join("obs")
}

/// The folder the files go to with these settings.
pub fn folder_for(settings: &AppSettings) -> PathBuf {
    settings
        .obs_text_folder
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_folder)
}

enum Job {
    /// Write the texts there; `retry`: keep trying (every two seconds) while it fails. Off for
    /// emptying the files when the output is switched off or OpenWorship closes: tried once.
    Write { folder: PathBuf, texts: ObsTexts, retry: bool },
    /// Write what is queued, then answer.
    Flush(mpsc::Sender<()>),
}

/// Keeps the files up to date: [`ObsTextOutput::update`] is called with every state change and
/// hands changed texts to a writer thread.
pub struct ObsTextOutput {
    tx: Mutex<Option<mpsc::Sender<Job>>>,
    /// What was last handed to the writer (folder and texts), to skip unchanged states.
    queued: Mutex<Option<(PathBuf, ObsTexts)>>,
    /// The last write error, for the settings dialog; cleared by the next good write.
    error: std::sync::Arc<Mutex<Option<String>>>,
    /// How long a failed write waits before it is tried again.
    retry_every: Duration,
}

impl Default for ObsTextOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl ObsTextOutput {
    pub fn new() -> Self {
        Self { tx: Mutex::new(None), queued: Mutex::new(None), error: Default::default(), retry_every: Duration::from_secs(2) }
    }

    pub fn last_error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    /// Called whenever the state changes. Cheap when nothing in the files would change.
    /// When the output is switched off the files it wrote are emptied once, so OBS doesn't keep
    /// showing the last slide.
    pub fn update(&self, layers: &LayersState, settings: &AppSettings) {
        let mut queued = self.queued.lock().unwrap();
        let next = if settings.obs_text_files {
            Some((folder_for(settings), ObsTexts::from_live(layers, settings)))
        } else {
            None
        };
        let job = match (&*queued, &next) {
            (a, b) if a == b => return,
            (_, Some((folder, texts))) => Job::Write { folder: folder.clone(), texts: texts.clone(), retry: true },
            // Switched off: empty the files once; if the folder can't be written, give up.
            (Some((folder, _)), None) => Job::Write { folder: folder.clone(), texts: ObsTexts::default(), retry: false },
            (None, None) => return,
        };
        *queued = next;
        self.send(job);
    }

    /// Empty the files (OpenWorship is closing): wait up to two seconds for that to be written.
    pub fn blank_and_flush(&self) {
        let folder = match self.queued.lock().unwrap().take() {
            Some((folder, _)) => folder,
            None => return,
        };
        self.send(Job::Write { folder, texts: ObsTexts::default(), retry: false });
        let (done_tx, done_rx) = mpsc::channel();
        self.send(Job::Flush(done_tx));
        let _ = done_rx.recv_timeout(Duration::from_secs(2));
    }

    fn send(&self, job: Job) {
        let mut tx = self.tx.lock().unwrap();
        if tx.is_none() {
            let (sender, receiver) = mpsc::channel();
            let error = std::sync::Arc::clone(&self.error);
            let retry_every = self.retry_every;
            let spawned = std::thread::Builder::new()
                .name("obs-text-files".into())
                .spawn(move || writer_loop(receiver, error, retry_every));
            if spawned.is_err() {
                return;
            }
            *tx = Some(sender);
        }
        if let Some(t) = tx.as_ref() {
            let _ = t.send(job);
        }
    }
}

fn writer_loop(rx: mpsc::Receiver<Job>, error: std::sync::Arc<Mutex<Option<String>>>, retry_every: Duration) {
    // Text last written to each file, so unchanged files are left alone.
    let mut written: HashMap<PathBuf, String> = HashMap::new();
    // A write that failed is tried again every two seconds until it works or newer text comes
    // (only while the output is on).
    let mut pending: Option<(PathBuf, ObsTexts, bool)> = None;
    loop {
        let first = if pending.is_some() {
            match rx.recv_timeout(retry_every) {
                Ok(j) => Some(j),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(j) => Some(j),
                Err(_) => return,
            }
        };
        // Only the newest state matters: skip states that were already replaced.
        let mut flushes = Vec::new();
        for job in first.into_iter().chain(rx.try_iter()) {
            match job {
                Job::Write { folder, texts, retry } => pending = Some((folder, texts, retry)),
                Job::Flush(done) => flushes.push(done),
            }
        }
        if let Some((folder, texts, retry)) = pending.take() {
            match write_texts(&folder, &texts, &mut written) {
                Ok(()) => *error.lock().unwrap() = None,
                Err(e) => {
                    tracing::warn!("OBS text files in {}: {e}", folder.display());
                    *error.lock().unwrap() = Some(format!("{}: {e}", folder.display()));
                    if retry {
                        pending = Some((folder, texts, retry));
                    }
                }
            }
        }
        for done in flushes {
            let _ = done.send(());
        }
    }
}

/// Write the files whose text differs from what was last written there.
fn write_texts(folder: &Path, texts: &ObsTexts, written: &mut HashMap<PathBuf, String>) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for name in FILE_NAMES {
        let path = folder.join(name);
        let text = texts.get(name);
        if written.get(&path).is_some_and(|w| w == text) && path.exists() {
            continue;
        }
        write_atomic(&path, text)?;
        written.insert(path, text.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BibleVerseRef, SectionType, SlideLayer};

    fn slide(text: &str) -> Slide {
        Slide {
            id: text.into(),
            tag: "V1".into(),
            openlp_key: None,
            section_type: SectionType::Verse,
            text: text.into(),
            raw_text: text.into(),
            footer: Some("John Newton · Public Domain".into()),
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        }
    }

    fn item(kind: ServiceItemKind, title: &str, slides: Vec<Slide>) -> ServiceItem {
        ServiceItem {
            id: "i".into(),
            kind,
            title: title.into(),
            subtitle: None,
            slides,
            notes: String::new(),
            theme_name: None,
            source_id: None,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            play: Default::default(),
            web: None,
            own_words: false,
        }
    }

    fn live(item: ServiceItem, idx: usize, mask: MaskMode) -> LayersState {
        LayersState { slide: SlideLayer { item: Some(item), slide_index: idx, ..Default::default() }, mask, ..Default::default() }
    }

    #[test]
    fn tags_and_chords_are_stripped_and_lines_kept() {
        let s = AppSettings::default();
        let t = "{r}Велик{/r} е [G]Бог{br}{st}наш{/st} [Em7]Господ\n{it}Свят{/it}, [2x]  \n\n";
        assert_eq!(plain_text(t, &s.custom_format_tags, false), "Велик е Бог\nнаш Господ\nСвят, [2x]");
        // Verse numbers in superscript (Bible "verse per line" layout) stay, just as text.
        assert_eq!(plain_text("{su}16{/su} Защото Бог", &[], false), "16 Защото Бог");
        assert_eq!(plain_text("{bl}blue{/bl} {b}black{/b}", &[], false), "blue black");
        // OpenLP's split markers, as in real songs.
        assert_eq!(plain_text("НАД ВСИЧКО ЖИВО;\n[--}{--]\nНАД ВСЯКА МЪДРОСТ[---]\n\nТИ БЕ ТУК", &[], false), "НАД ВСИЧКО ЖИВО;\nНАД ВСЯКА МЪДРОСТ\nТИ БЕ ТУК");
    }

    #[test]
    fn capitals_follow_all_caps_and_the_uc_tag() {
        assert_eq!(plain_text("Свят {uc}си Ти{/uc} Господи", &[], false), "Свят СИ ТИ Господи");
        assert_eq!(plain_text("Свят си\nТи", &[], true), "СВЯТ СИ\nТИ");
    }

    #[test]
    fn custom_tags_are_stripped() {
        let gold = CustomFormatTag {
            desc: "Gold".into(),
            start_tag: "{gold}".into(),
            end_tag: "{/gold}".into(),
            start_html: "<span style=\"color:gold\">".into(),
            end_html: "</span>".into(),
        };
        assert_eq!(plain_text("{gold}Алилуя{/gold} {unknown}", &[gold], false), "Алилуя {unknown}");
    }

    #[test]
    fn song_slides_current_next_title_footer() {
        let settings = AppSettings::default();
        let song = item(ServiceItemKind::Song, "Amazing  Grace", vec![slide("Line one\nLine two"), slide("{it}Second{/it}")]);
        let t = ObsTexts::from_live(&live(song.clone(), 0, MaskMode::Normal), &settings);
        assert_eq!(t.current, "Line one\nLine two");
        assert_eq!(t.next, "Second");
        assert_eq!(t.title, "Amazing Grace");
        assert_eq!(t.reference, "", "songs have no scripture reference");
        assert_eq!(t.footer, "John Newton · Public Domain");
        let last = ObsTexts::from_live(&live(song, 1, MaskMode::Normal), &settings);
        assert_eq!((last.current.as_str(), last.next.as_str()), ("Second", ""));
    }

    #[test]
    fn bible_slides_have_their_reference() {
        let mut v = slide("Защото Бог толкова възлюби света");
        v.verse_ref = Some("Йоан 3:16".into());
        v.footer = Some("Йоан 3:16 (РИ ББД)".into());
        v.bible_meta = Some(BibleVerseRef {
            bible_id: "b".into(),
            bible_name: "РИ ББД".into(),
            book_id: 43,
            book_name: "Йоан".into(),
            chapter: 3,
            verse: 16,
            start_verse: None,
            second_bible_id: None,
        });
        let t = ObsTexts::from_live(&live(item(ServiceItemKind::Bible, "Йоан 3:16", vec![v]), 0, MaskMode::Normal), &AppSettings::default());
        assert_eq!(t.reference, "Йоан 3:16");
        assert_eq!(t.current, "Защото Бог толкова възлюби света");
        assert_eq!(t.footer, "Йоан 3:16 (РИ ББД)");
    }

    #[test]
    fn blanked_screens_empty_what_is_on_screen() {
        let mut v = slide("Text");
        v.verse_ref = Some("Йоан 1:1".into());
        let bible = item(ServiceItemKind::Bible, "Йоан 1:1-2", vec![v, slide("More")]);
        for mask in [MaskMode::Black, MaskMode::Theme, MaskMode::Desktop, MaskMode::ClearText] {
            let t = ObsTexts::from_live(&live(bible.clone(), 0, mask), &AppSettings::default());
            assert_eq!((t.current.as_str(), t.reference.as_str(), t.footer.as_str()), ("", "", ""), "{mask:?}");
            assert_eq!(t.next, "More", "the cue stays");
            assert_eq!(t.title, "Йоан 1:1-2");
        }
        assert_eq!(ObsTexts::from_live(&LayersState::default(), &AppSettings::default()), ObsTexts::default());
    }

    #[test]
    fn pictures_and_videos_have_no_text() {
        let mut pic = slide("IMG_0001.jpg");
        pic.image = Some("/x/IMG_0001.jpg".into());
        pic.footer = None;
        let t = ObsTexts::from_live(&live(item(ServiceItemKind::Image, "Photos", vec![pic]), 0, MaskMode::Normal), &AppSettings::default());
        assert_eq!(t.current, "");
        assert_eq!(t.title, "Photos");
    }

    #[test]
    fn atomic_write_replaces_whole_file_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("current.txt");
        write_atomic(&p, "Старо").unwrap();
        write_atomic(&p, "Ново\nвтори ред").unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(bytes, "Ново\nвтори ред".as_bytes(), "UTF-8, no BOM, \\n line breaks");
        write_atomic(&p, "").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"");
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("current.txt")]);
    }

    #[test]
    fn only_changed_files_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut written = HashMap::new();
        let t = ObsTexts { current: "a".into(), title: "T".into(), ..Default::default() };
        write_texts(dir.path(), &t, &mut written).unwrap();
        for name in FILE_NAMES {
            assert!(dir.path().join(name).exists(), "{name}");
        }
        // Mark title.txt so a rewrite would show.
        std::fs::write(dir.path().join("title.txt"), "untouched").unwrap();
        let t2 = ObsTexts { current: "b".into(), ..t };
        write_texts(dir.path(), &t2, &mut written).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("current.txt")).unwrap(), "b");
        assert_eq!(std::fs::read_to_string(dir.path().join("title.txt")).unwrap(), "untouched");
    }

    #[test]
    fn output_follows_the_live_state_and_empties_when_switched_off() {
        let dir = tempfile::tempdir().unwrap();
        let out = ObsTextOutput::new();
        let mut settings = AppSettings { obs_text_files: true, obs_text_folder: Some(dir.path().to_string_lossy().into()), ..Default::default() };
        let song = item(ServiceItemKind::Song, "Song", vec![slide("One"), slide("Two")]);
        let flush = |out: &ObsTextOutput| {
            let (tx, rx) = mpsc::channel();
            out.send(Job::Flush(tx));
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
        };
        let read = |n: &str| std::fs::read_to_string(dir.path().join(n)).unwrap();
        out.update(&live(song.clone(), 0, MaskMode::Normal), &settings);
        flush(&out);
        assert_eq!((read("current.txt").as_str(), read("next.txt").as_str()), ("One", "Two"));
        out.update(&live(song.clone(), 1, MaskMode::Normal), &settings);
        flush(&out);
        assert_eq!(read("current.txt"), "Two");
        out.update(&live(song.clone(), 1, MaskMode::Black), &settings);
        flush(&out);
        assert_eq!(read("current.txt"), "");
        assert_eq!(read("title.txt"), "Song");
        out.update(&live(song.clone(), 0, MaskMode::Normal), &settings);
        settings.obs_text_files = false;
        out.update(&live(song, 0, MaskMode::Normal), &settings);
        flush(&out);
        assert_eq!((read("current.txt").as_str(), read("title.txt").as_str()), ("", ""));
        assert!(out.last_error().is_none());
    }

    #[test]
    fn temp_files_get_unique_new_names() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("current.txt");
        // Whatever sits at the old fixed temp name is left alone.
        let old_tmp = dir.path().join(".current.txt.tmp");
        std::fs::write(&old_tmp, "someone else's").unwrap();
        write_atomic(&p, "a").unwrap();
        assert_eq!(std::fs::read_to_string(&old_tmp).unwrap(), "someone else's");
        // Two writers at once never share a temp file.
        std::thread::scope(|s| {
            for i in 0..8 {
                let p = &p;
                s.spawn(move || {
                    for _ in 0..20 {
                        write_atomic(p, &format!("writer {i} {}", "x".repeat(4000))).unwrap();
                    }
                });
            }
        });
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("writer ") && text.len() == "writer 0 ".len() + 4000, "a whole file");
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    #[cfg(unix)]
    #[test]
    fn temp_file_never_follows_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("elsewhere.txt");
        std::fs::write(&target, "keep").unwrap();
        // Plant links at the next temp names this process would use.
        let next = TMP_SEQ.load(std::sync::atomic::Ordering::Relaxed);
        for k in next..next + 64 {
            let _ = std::os::unix::fs::symlink(&target, dir.path().join(format!(".current.txt.{}-{k}.tmp", std::process::id())));
        }
        write_atomic(&dir.path().join("current.txt"), "new").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
        assert_eq!(std::fs::read_to_string(dir.path().join("current.txt")).unwrap(), "new");
    }

    #[test]
    fn switched_off_with_an_unwritable_folder_stops_trying() {
        let dir = tempfile::tempdir().unwrap();
        // The folder can't be made: a file has its name.
        let folder = dir.path().join("obs");
        std::fs::write(&folder, "not a folder").unwrap();
        let out = ObsTextOutput { retry_every: Duration::from_millis(30), ..ObsTextOutput::new() };
        let mut settings = AppSettings { obs_text_files: true, obs_text_folder: Some(folder.to_string_lossy().into()), ..Default::default() };
        let flush = |out: &ObsTextOutput| {
            let (tx, rx) = mpsc::channel();
            out.send(Job::Flush(tx));
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
        };
        let song = item(ServiceItemKind::Song, "Song", vec![slide("One")]);
        out.update(&live(song.clone(), 0, MaskMode::Normal), &settings);
        flush(&out);
        assert!(out.last_error().is_some());
        // While on, the write is tried again once the folder can be made.
        std::fs::remove_file(&folder).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !folder.join("current.txt").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(std::fs::read_to_string(folder.join("current.txt")).unwrap(), "One");
        // Unwritable again, then switched off: emptying is tried once, then given up.
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::write(&folder, "not a folder").unwrap();
        settings.obs_text_files = false;
        out.update(&live(song, 0, MaskMode::Normal), &settings);
        flush(&out);
        std::fs::remove_file(&folder).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(!folder.exists(), "no retry while the output is off");
    }
}
