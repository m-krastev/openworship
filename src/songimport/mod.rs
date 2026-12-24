//! Song import, like OpenLP's File > Import > Song wizard (plugins/songs/lib/importer.py and
//! importers/*.py). Each format turns files into [`ImportedSong`]s; the song store then writes them
//! into OpenLP's `songs.sqlite` the way OpenLP's `SongImport.finish` / `OpenLyrics.xml_to_song`
//! do (see `db::songs::import_write`).

pub mod api;
mod builder;
mod ccli;
pub(crate) mod chordpro;
mod dupes;
mod easyworship;
#[cfg(test)]
mod fuzz_tests;
mod generic;
pub mod openlyrics;
mod openlp_db;
mod opensong;
mod propresenter;
pub mod rtf;
pub mod text;
pub mod xmltree;

pub use builder::SongBuilder;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::SongbookEntry;
use crate::xml::ParsedVerse;

/// One verse as OpenLP stores it in `songs.lyrics`: `<verse type="v" label="1" lang="..">`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportedVerse {
    pub verse_type: String,
    pub label: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportedAuthor {
    pub name: String,
    /// OpenLP's AuthorType: "", "words", "music", "words+music", "translation".
    #[serde(default)]
    pub author_type: String,
}

/// A song read from another program's file, ready to be written to OpenLP's database.
/// Optional text fields are `None` where OpenLP leaves the column NULL (OpenLyrics import) and
/// `Some("")` where its `SongImport` writes an empty string.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ImportedSong {
    pub title: String,
    #[serde(default)]
    pub alternate_title: Option<String>,
    #[serde(default)]
    pub authors: Vec<ImportedAuthor>,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub songbooks: Vec<SongbookEntry>,
    #[serde(default)]
    pub copyright: Option<String>,
    #[serde(default)]
    pub comments: Option<String>,
    #[serde(default)]
    pub ccli_number: Option<String>,
    #[serde(default)]
    pub theme_name: Option<String>,
    pub verses: Vec<ImportedVerse>,
    #[serde(default)]
    pub verse_order: Option<String>,
    /// Lyrics XML to store unchanged (another OpenLP database); `verses` is then for display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_lyrics: Option<String>,
}

impl ImportedSong {
    pub fn parsed_verses(&self) -> Vec<ParsedVerse> {
        self.verses
            .iter()
            .map(|v| ParsedVerse { verse_type: v.verse_type.clone(), label: v.label.clone(), raw_text: v.text.clone(), lang: v.lang.clone() })
            .collect()
    }
}

/// The formats offered in the wizard, named after OpenLP's `SongFormat` entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// OpenLyrics or OpenLP 2+ exported song (*.xml)
    OpenLyrics,
    /// Another OpenLP 2/3 song database (songs.sqlite)
    OpenLp,
    /// CCLI SongSelect (*.usr, *.bin, *.txt)
    Ccli,
    /// ChordPro (*.cho, *.crd, *.chordpro, *.chopro, *.pro, *.txt)
    ChordPro,
    /// OpenSong song files (no extension)
    OpenSong,
    /// Plain text / Word / OpenDocument lyrics (OpenLP's "Generic Document")
    Generic,
    /// ProPresenter 4, 5 and 6 (*.pro4, *.pro5, *.pro6)
    ProPresenter,
    /// EasyWorship 6/7 song data folder (Songs.db + SongWords.db)
    EasyWorshipDb,
    /// EasyWorship 6/7 service file (*.ewsx)
    EasyWorshipService,
}

impl Format {
    /// File extensions for the picker; empty = any file.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::OpenLyrics => &["xml"],
            Format::OpenLp => &["sqlite"],
            Format::Ccli => &["usr", "bin", "txt"],
            Format::ChordPro => &["cho", "crd", "chordpro", "chopro", "pro", "txt"],
            Format::OpenSong => &[],
            Format::Generic => &["txt", "docx", "odt"],
            Format::ProPresenter => &["pro4", "pro5", "pro6"],
            Format::EasyWorshipDb => &["db"],
            Format::EasyWorshipService => &["ewsx"],
        }
    }

    /// Whether the source is a folder (EasyWorship's data directory) rather than files.
    pub fn wants_folder(self) -> bool {
        matches!(self, Format::EasyWorshipDb)
    }
}

/// What one source file gave: songs, or why it failed (OpenLP's per-file error report).
#[derive(Debug, Clone, Serialize)]
pub struct FileResult {
    pub file: String,
    pub songs: Vec<ImportedSong>,
    pub errors: Vec<String>,
}

impl FileResult {
    fn new(path: &Path) -> Self {
        Self { file: path.to_string_lossy().into_owned(), songs: Vec::new(), errors: Vec::new() }
    }
}

/// Expand chosen paths: a folder means the matching files inside it (and its subfolders), as
/// OpenLP's folder sources do; files are kept as they are.
pub fn expand_sources(format: Format, paths: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        let path = PathBuf::from(p);
        if path.is_dir() && !format.wants_folder() {
            let mut stack = vec![path];
            let mut found = Vec::new();
            while let Some(dir) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                for entry in rd.flatten() {
                    let ep = entry.path();
                    if ep.is_dir() {
                        stack.push(ep);
                    } else if matches_format(format, &ep) {
                        found.push(ep);
                    }
                }
                if found.len() > 20_000 {
                    break;
                }
            }
            found.sort();
            out.extend(found);
        } else {
            out.push(path);
        }
    }
    out.dedup();
    out
}

fn matches_format(format: Format, path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if name.starts_with('.') {
        return false;
    }
    let exts = format.extensions();
    if exts.is_empty() {
        return true;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    exts.contains(&ext.as_str())
}

/// Read every source with the chosen format. `codepage` is used for text that isn't Unicode
/// (OpenLP asks for it with its "Character Encoding" dialog).
pub fn read_sources(format: Format, paths: &[PathBuf], codepage: &str) -> Vec<FileResult> {
    paths.iter().map(|p| read_one(format, p, codepage)).collect()
}

fn read_one(format: Format, path: &Path, codepage: &str) -> FileResult {
    let mut res = FileResult::new(path);
    if format == Format::EasyWorshipDb {
        match easyworship::read_folder(path, codepage) {
            Ok((songs, errors)) => {
                res.songs = songs;
                res.errors = errors;
            }
            Err(e) => res.errors.push(e),
        }
        return res;
    }
    if format == Format::OpenLp {
        match openlp_db::read(path) {
            Ok(songs) => res.songs = songs,
            Err(e) => res.errors.push(e),
        }
        return res;
    }
    let is_archive = format == Format::EasyWorshipService
        || (format == Format::Generic
            && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx") || e.eq_ignore_ascii_case("odt")));
    let max = if is_archive { MAX_ARCHIVE_FILE } else { MAX_TEXT_FILE };
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > max {
            res.errors.push(err("too_large", format!("> {}", mb(max))));
            return res;
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            res.errors.push(e.to_string());
            return res;
        }
    };
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let outcome: Result<Vec<ImportedSong>, String> = match format {
        Format::OpenLyrics => {
            let text = text::decode_text(&bytes, codepage);
            openlyrics::parse_file(&text).map(|s| vec![s])
        }
        Format::Ccli => ccli::parse(&name, &text::decode_text(&bytes, codepage)),
        Format::ChordPro => chordpro::parse(&text::decode_text(&bytes, codepage)),
        Format::OpenSong => opensong::parse(&text::decode_text(&bytes, codepage)),
        Format::Generic => generic::parse(&name, &bytes, codepage),
        Format::ProPresenter => propresenter::parse(&name, &text::decode_text(&bytes, codepage), codepage),
        Format::EasyWorshipService => easyworship::read_ewsx(&bytes, codepage),
        Format::EasyWorshipDb | Format::OpenLp => unreachable!(),
    };
    match outcome {
        Ok(songs) if songs.is_empty() => res.errors.push(NO_SONGS.to_string()),
        Ok(songs) => res.songs = songs,
        Err(e) => res.errors.push(e),
    }
    res
}

/// Limits for files from outside: a crafted or broken file must give a clear error, not use up
/// the memory of a 4 GB computer (or crash the server for everyone).
/// A song file read whole (text, XML, ProPresenter).
pub const MAX_TEXT_FILE: u64 = 32 << 20;
/// A .docx / .odt / .ewsx file (it may also hold pictures, which aren't read).
pub const MAX_ARCHIVE_FILE: u64 = 256 << 20;
/// The one part read from inside a .docx / .odt (the document text) once unpacked.
pub const MAX_UNPACKED_TEXT: u64 = 32 << 20;
/// An .ewsx schedule's main.db once unpacked.
pub const MAX_UNPACKED_DB: u64 = 128 << 20;

fn mb(n: u64) -> String {
    format!("{} MB", n >> 20)
}

/// One part of a zip file (.docx, .odt, .ewsx), unpacked up to `limit` bytes. `ignore_crc`
/// reads on past a checksum error once the whole part is in (EasyWorship writes .ewsx files
/// with a wrong CRC for main.db; OpenLP doesn't check it either).
pub(crate) fn read_zip_part(bytes: &[u8], name: &str, limit: u64, err_key: &str, ignore_crc: bool) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| err(err_key, e))?;
    let f = zip.by_name(name).map_err(|e| err(err_key, e))?;
    // The size in the zip's directory is only a claim: check it, then never read past the limit.
    let size = f.size();
    if size > limit {
        return Err(err("too_large", format!("{name} > {}", mb(limit))));
    }
    let mut out = Vec::with_capacity(size as usize);
    let mut part = f.take(limit + 1);
    let mut buf = [0u8; 64 * 1024];
    loop {
        match part.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if ignore_crc && out.len() as u64 >= size => {
                tracing::debug!("{name}: ignoring zip error after full read: {e}");
                break;
            }
            Err(e) => return Err(err(err_key, e)),
        }
    }
    if out.len() as u64 > limit {
        return Err(err("too_large", format!("{name} > {}", mb(limit))));
    }
    Ok(out)
}

/// For `map_err` on `xmltree::parse`: its own limit errors (`err:too_large`) pass through,
/// anything else becomes `err:<key>: <detail>`.
pub(crate) fn xml_error(key: &'static str) -> impl Fn(String) -> String {
    move |e| if e.starts_with("err:") { e } else { err(key, e) }
}

/// Error messages the console translates: "err:<key>" optionally followed by ": <detail>".
/// OpenLP's `SongStrings().SongIncomplete` ("Title and/or verses not found").
pub const NO_SONGS: &str = "err:incomplete";

pub fn err(key: &str, detail: impl std::fmt::Display) -> String {
    let d = detail.to_string();
    if d.is_empty() { format!("err:{key}") } else { format!("err:{key}: {d}") }
}
