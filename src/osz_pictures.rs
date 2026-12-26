//! Image, presentation and media items in OpenLP service files (`.osz`), written and read the way OpenLP 3's
//! `ServiceItem.get_service_repr` / `set_from_service` and `ServiceManager.get_write_file_list`
//! do it:
//!
//! - header `name`/`plugin` "images", `type` 2 (ServiceItemType.Image), `theme` -1 (OpenLP's
//!   "no theme": the picture on black) or the images theme;
//! - one data entry per picture: `{"title": file name, "image": Path("images/thumbnails/<sha256><.ext>"),
//!   "file_hash": sha256}`;
//! - the picture itself at the zip root as `<sha256><.ext>` and OpenLP's 88-pixel thumbnail as
//!   `thumbnails/<sha256><.ext>`. (OpenLP needs a thumbnail entry for every picture: saving a
//!   service again crashes in `get_service_repr` without one.)
//!
//! A "lite" service (.oszl) carries `path` (the original file) instead of the zip member.
//!
//! Presentations go as OpenLP's presentation (command) items: `type` 3, `processor` Pdf /
//! Powerpoint / Impress, the document at the zip root as `<sha256><.ext>` (`stored_filename`),
//! and OpenLP's page thumbnails as `<sha256>/slide<n>.png` (360 pixels high). On the other side
//! OpenLP draws a PDF again itself, and runs PowerPoint or Impress for the others.
//!
//! Media items (videos and audio) go as OpenLP's media (command) items: `type` 3, theme -1, one
//! data entry with the file's name and the "clapperboard" picture, and the file at the zip root
//! as `<sha256><.ext>`.

use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::model::{AutoPlay, AutoPlayMode, ServiceItem, ServiceItemKind};

/// Ours, in the header of a video or audio item; OpenLP ignores it.
const PLAY_KEY: &str = "openworship_play";

const CAN_PREVIEW: i64 = 1;
const CAN_MAINTAIN: i64 = 3;
const CAN_LOOP: i64 = 5;
const CAN_APPEND: i64 = 6;
const CAN_EDIT_TITLE: i64 = 17;
const PROVIDES_OWN_DISPLAY: i64 = 10;
const REQUIRES_MEDIA: i64 = 4;
const CAN_AUTO_START_FOR_LIVE: i64 = 16;
const IS_OPTICAL: i64 = 18;
const CAN_STREAM: i64 = 23;
const HAS_DISPLAY_TITLE: i64 = 19;
const HAS_THUMBNAILS: i64 = 21;
const PROVIDES_OWN_THEME: i64 = 26;
/// ServiceItemType.Image
const IMAGE_ITEM: i64 = 2;
/// ServiceItemType.Command (presentations and media)
const COMMAND_ITEM: i64 = 3;

/// Image, presentation and media items for `osz::export`; `None` for every other kind.
pub fn export_item(item: &ServiceItem, files: &mut Vec<(String, ZipEntry)>) -> Option<Value> {
    match item.kind {
        ServiceItemKind::Image => export_image_item(item, files),
        ServiceItemKind::Presentation => export_presentation_item(item, files),
        ServiceItemKind::Media => export_media_item(item, files),
        _ => None,
    }
}

/// An OpenLP "images", "presentations" or "media" service item for `osz::import`; the error is a short
/// reason shown next to the item's title in the list of what couldn't be brought over.
pub fn import_item<R: Read + Seek>(
    plugin: &str,
    header: &Value,
    data: &[Value],
    zip: Option<&mut zip::ZipArchive<R>>,
    allow_local_paths: bool,
) -> Result<ServiceItem, String> {
    match plugin {
        "images" => import_image_item(header, data, zip, allow_local_paths)
            .ok_or_else(|| "image files missing".to_string()),
        "media" => import_media_item(header, data, zip, &crate::pictures::service_files_dir(), allow_local_paths),
        _ => import_presentation_item(header, data, zip, &crate::pictures::service_files_dir(), allow_local_paths),
    }
}

/// A file to put in the zip: from disk, or made in memory (thumbnails).
pub enum ZipEntry {
    File(PathBuf),
    Bytes(Vec<u8>),
}

/// OpenLP's JSON form of a `pathlib.Path` (OpenLPJSONEncoder).
pub fn path_json(parts: &[&str]) -> Value {
    json!({ "parts": parts, "json_meta": { "class": "Path", "version": 1 } })
}

/// OpenLP's auto-play header fields for an item.
pub fn auto_play_header(a: &AutoPlay) -> (bool, bool, u64) {
    match a.mode {
        AutoPlayMode::Off => (false, false, 0),
        AutoPlayMode::Loop => (false, true, a.interval_secs),
        AutoPlayMode::Once => (true, false, a.interval_secs),
    }
}

/// Read OpenLP's `auto_play_slides_loop` / `auto_play_slides_once` / `timed_slide_interval`.
pub fn auto_play_from_header(h: &Value) -> AutoPlay {
    let interval = h["timed_slide_interval"].as_u64().unwrap_or(0);
    let mode = if h["auto_play_slides_loop"].as_bool() == Some(true) {
        AutoPlayMode::Loop
    } else if h["auto_play_slides_once"].as_bool() == Some(true) {
        AutoPlayMode::Once
    } else {
        AutoPlayMode::Off
    };
    AutoPlay { mode, interval_secs: interval }
}

fn suffix(p: &Path) -> String {
    p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()
}

/// An image item as OpenLP writes it, adding its files to `files` (zip name -> content).
pub fn export_image_item(item: &ServiceItem, files: &mut Vec<(String, ZipEntry)>) -> Option<Value> {
    let mut data = Vec::new();
    for slide in &item.slides {
        let Some(path) = slide.image.as_deref().map(PathBuf::from) else { continue };
        let Ok(hash) = crate::db::media::sha256_file(&path) else {
            tracing::warn!("Picture not packed (unreadable): {}", path.display());
            continue;
        };
        let ext = suffix(&path);
        let stored = format!("{hash}{ext}");
        let thumb = format!("{hash}{}", ext.to_lowercase());
        if !files.iter().any(|(n, _)| *n == stored) {
            files.push((stored, ZipEntry::File(path.clone())));
        }
        let thumb_zip = format!("thumbnails/{thumb}");
        if !files.iter().any(|(n, _)| *n == thumb_zip) {
            match crate::pictures::openlp_thumbnail(&path, 88) {
                Ok(bytes) => files.push((thumb_zip, ZipEntry::Bytes(bytes))),
                Err(e) => tracing::warn!("No thumbnail for {}: {e:#}", path.display()),
            }
        }
        let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| slide.text.clone());
        data.push(json!({
            "title": title,
            "image": path_json(&["images", "thumbnails", &thumb]),
            "file_hash": hash
        }));
    }
    if data.is_empty() {
        return None;
    }
    let (once, looped, interval) = auto_play_header(&item.auto_play);
    let header = json!({
        "name": "images",
        "plugin": "images",
        "theme": item.theme_name.as_deref().map(Value::from).unwrap_or(json!(-1)),
        "title": item.title,
        "footer": [],
        "type": IMAGE_ITEM,
        "audit": "",
        "notes": item.notes,
        "from_plugin": false,
        "capabilities": [CAN_MAINTAIN, CAN_PREVIEW, CAN_LOOP, CAN_APPEND, CAN_EDIT_TITLE, HAS_THUMBNAILS, PROVIDES_OWN_THEME],
        "search": "",
        "data": "",
        "xml_version": null,
        "auto_play_slides_once": once,
        "auto_play_slides_loop": looped,
        "timed_slide_interval": interval,
        "start_time": 0,
        "end_time": 0,
        "media_length": 0,
        "background_audio": [],
        "theme_overwritten": false,
        "will_auto_start": false,
        "processor": null,
        "metadata": [],
        "sha256_file_hash": null,
        "stored_filename": null
    });
    Some(json!({ "header": header, "data": data }))
}

/// The OpenLP presentation controller for a document, as OpenLP's "Automatic" picks it on
/// Windows (PowerPoint for PowerPoint files, Impress for the rest, Pdf for PDFs).
fn processor_for(doc: &Path) -> &'static str {
    match doc.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("pdf") => "Pdf",
        Some("odp") => "Impress",
        _ => "Powerpoint",
    }
}

/// A presentation item as OpenLP's presentation plugin writes it into a service file.
pub fn export_presentation_item(item: &ServiceItem, files: &mut Vec<(String, ZipEntry)>) -> Option<Value> {
    let doc = PathBuf::from(item.media_path.as_deref()?);
    let hash = match crate::db::media::sha256_file(&doc) {
        Ok(h) => h,
        Err(_) => {
            tracing::warn!("Presentation not packed (missing): {}", doc.display());
            return None;
        }
    };
    // The document's own name (a copy from a service file is named by its hash; the item
    // title still has the real name).
    let file_name = if crate::presentations::is_presentation(Path::new(&item.title)) {
        item.title.clone()
    } else {
        doc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    };
    let stored = format!("{hash}{}", suffix(Path::new(&file_name)));
    if !files.iter().any(|(n, _)| *n == stored) {
        files.push((stored.clone(), ZipEntry::File(doc.clone())));
    }
    let folder = doc.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut data = Vec::new();
    for (i, slide) in item.slides.iter().enumerate() {
        let n = i + 1;
        let thumb = format!("{hash}/slide{n}.png");
        if let Some(page) = slide.image.as_deref() {
            if !files.iter().any(|(f, _)| *f == thumb) {
                match page_thumbnail(Path::new(page)) {
                    Ok(bytes) => files.push((thumb.clone(), ZipEntry::Bytes(bytes))),
                    Err(e) => tracing::warn!("No thumbnail for page {n} of {}: {e:#}", doc.display()),
                }
            }
        }
        let slide_png = format!("slide{n}.png");
        data.push(json!({
            "title": file_name,
            "image": path_json(&["presentations", "thumbnails", &hash, &slide_png]),
            "path": folder,
            "display_title": "",
            "notes": ""
        }));
    }
    if data.is_empty() {
        return None;
    }
    let (once, looped, interval) = auto_play_header(&item.auto_play);
    let header = json!({
        "name": "presentations",
        "plugin": "presentations",
        "theme": item.theme_name,
        "title": file_name,
        "footer": [],
        "type": COMMAND_ITEM,
        "audit": "",
        "notes": item.notes,
        "from_plugin": false,
        "capabilities": [CAN_EDIT_TITLE, PROVIDES_OWN_DISPLAY, HAS_DISPLAY_TITLE, HAS_THUMBNAILS],
        "search": "",
        "data": "",
        "xml_version": null,
        "auto_play_slides_once": once,
        "auto_play_slides_loop": looped,
        "timed_slide_interval": interval,
        "start_time": 0,
        "end_time": 0,
        "media_length": 0,
        "background_audio": [],
        "theme_overwritten": false,
        "will_auto_start": false,
        "processor": processor_for(&doc),
        "metadata": [],
        "sha256_file_hash": hash,
        "stored_filename": stored
    });
    Some(json!({ "header": header, "data": data }))
}

/// A file out of a service file is named by its content hash; its own name is in the title then.
fn media_file_name(path: &Path, title: &str) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let hashed = path.file_stem().is_some_and(|s| {
        let s = s.to_string_lossy();
        s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
    });
    let title = title.trim();
    if !hashed || title.is_empty() {
        return name;
    }
    let ext = suffix(path);
    if title.to_lowercase().ends_with(&ext.to_lowercase()) { title.to_string() } else { format!("{title}{ext}") }
}

/// A video or audio item as OpenLP's media plugin writes it into a service file; `None` when the
/// file isn't there (OpenLP leaves such items out too).
pub fn export_media_item(item: &ServiceItem, files: &mut Vec<(String, ZipEntry)>) -> Option<Value> {
    let path = PathBuf::from(item.media_path.as_deref()?.trim());
    let hash = match sha256_cached(&path) {
        Ok(h) => h,
        Err(_) => {
            tracing::warn!("Media file not packed (missing): {}", path.display());
            return None;
        }
    };
    let file_name = media_file_name(&path, &item.title);
    let stored = format!("{hash}{}", suffix(Path::new(&file_name)));
    if !files.iter().any(|(n, _)| *n == stored) {
        files.push((stored.clone(), ZipEntry::File(path.clone())));
    }
    let folder = path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let (once, looped, interval) = auto_play_header(&item.auto_play);
    let mut header = json!({
        "name": "media",
        "plugin": "media",
        "theme": -1,
        "title": if item.title.trim().is_empty() { file_name.as_str() } else { item.title.as_str() },
        "footer": [],
        "type": COMMAND_ITEM,
        "audit": "",
        "notes": item.notes,
        "from_plugin": false,
        "capabilities": [CAN_AUTO_START_FOR_LIVE, CAN_EDIT_TITLE, REQUIRES_MEDIA],
        "search": "",
        "data": "",
        "xml_version": null,
        "auto_play_slides_once": once,
        "auto_play_slides_loop": looped,
        "timed_slide_interval": interval,
        "start_time": 0,
        "end_time": 0,
        "media_length": 0,
        "background_audio": [],
        "theme_overwritten": false,
        "will_auto_start": false,
        "processor": "qt6",
        "metadata": [],
        "sha256_file_hash": hash,
        "stored_filename": stored
    });
    let data = json!([{
        "title": file_name,
        "image": "clapperboard",
        "path": folder,
        "display_title": null,
        "notes": null
    }]);
    if !item.play.is_default() {
        header[PLAY_KEY] = json!(item.play);
    }
    Some(json!({ "header": header, "data": data }))
}

/// `sha256_file`, remembered while the file stays the same: a service with a big video is saved
/// more than once, and reading it takes the church laptop many seconds.
fn sha256_cached(path: &Path) -> anyhow::Result<String> {
    use std::collections::HashMap;
    type Known = HashMap<PathBuf, (u64, std::time::SystemTime, String)>;
    static KNOWN: std::sync::Mutex<Option<Known>> = std::sync::Mutex::new(None);
    let meta = std::fs::metadata(path)?;
    anyhow::ensure!(meta.is_file(), "not a file");
    let stamp = meta.modified().ok().map(|m| (meta.len(), m));
    if let (Some((len, modified)), Ok(known)) = (stamp, KNOWN.lock()) {
        if let Some((l, m, hash)) = known.as_ref().and_then(|k| k.get(path)) {
            if *l == len && *m == modified {
                return Ok(hash.clone());
            }
        }
    }
    let hash = crate::db::media::sha256_file(path)?;
    if let (Some((len, modified)), Ok(mut known)) = (stamp, KNOWN.lock()) {
        known.get_or_insert_with(HashMap::new).insert(path.to_path_buf(), (len, modified, hash.clone()));
    }
    Ok(hash)
}

/// An OpenLP media item: the video or audio comes out of the zip into OpenWorship's own folder,
/// or stays where it is when the very same file is already on this computer (a service opened
/// where it was made shouldn't put a second copy of every video on the disk).
fn import_media_item<R: Read + Seek>(
    header: &Value,
    data: &[Value],
    mut zip: Option<&mut zip::ZipArchive<R>>,
    dir: &Path,
    allow_local_paths: bool,
) -> Result<ServiceItem, String> {
    let has = |cap: i64| header["capabilities"].as_array().is_some_and(|a| a.iter().any(|c| c.as_i64() == Some(cap)));
    let first = data.first().unwrap_or(&Value::Null);
    let folder = first["path"].as_str().unwrap_or("");
    if has(CAN_STREAM) || folder.starts_with("devicestream:") || folder.starts_with("networkstream:") {
        return Err("streams aren't supported".into());
    }
    if has(IS_OPTICAL) {
        return Err("CDs and DVDs aren't supported".into());
    }
    let title = header["title"].as_str().unwrap_or("").to_string();
    let file_name = first["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(&title).to_string();
    let playable = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| crate::file_picker::MEDIA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
    };
    let hash = header["sha256_file_hash"].as_str().filter(|h| !h.is_empty());
    // OpenLP writes `stored_filename` with the title's extension, which is gone once the item was
    // given another title; the zip member always has the file's.
    let mut names: Vec<String> = Vec::new();
    if let Some(h) = hash {
        names.push(format!("{h}{}", suffix(Path::new(&file_name))));
    }
    names.extend(header["stored_filename"].as_str().filter(|s| !s.is_empty()).map(String::from));
    names.push(file_name.clone()); // OpenLP 2
    names.retain(|n| playable(Path::new(n)));
    if names.is_empty() {
        return Err("unsupported media type".into());
    }

    let original = Some(Path::new(folder).join(&file_name))
        .filter(|p| allow_local_paths && p.is_absolute() && playable(p) && p.is_file());
    let mut found = None;
    let mut packed = false;
    if let Some(z) = zip.as_deref_mut() {
        if let Some(name) = names.iter().find(|n| z.index_for_name(n).is_some()) {
            packed = true;
            let size = z.by_name(name).map(|f| f.size()).ok();
            let same = original.as_ref().filter(|p| {
                std::fs::metadata(p).ok().map(|m| m.len()) == size && hash.is_some() && sha256_cached(p).ok().as_deref() == hash
            });
            found = match same {
                Some(p) => Some(p.clone()),
                None => extract_member_to(z, name, dir),
            };
        }
    }
    // Lite service: the original file, if it is on this computer.
    let path = match found.or(if packed { None } else { original }) {
        Some(p) => p,
        None if packed => return Err("the media file could not be unpacked; is the disk full?".into()),
        None => return Err("media file missing".into()),
    };
    let mut item = media_item(&path, if title.is_empty() { &file_name } else { &title });
    item.play = serde_json::from_value(header[PLAY_KEY].clone()).unwrap_or_default();
    item.notes = header["notes"].as_str().unwrap_or("").to_string();
    item.auto_play = auto_play_from_header(header);
    Ok(item)
}

/// A video or audio file as a service item (web/src/lib/items.js makes the same).
fn media_item(path: &Path, title: &str) -> ServiceItem {
    let mut item = crate::pictures::picture_item(ServiceItemKind::Media, title, vec![(path.to_path_buf(), String::new())], Some(path));
    for s in &mut item.slides {
        s.tag = "▶".into();
        s.image = None;
        s.section_type = crate::model::SectionType::Other;
        s.text.clear();
        s.raw_text.clear();
        s.footer = None;
    }
    item
}

/// OpenLP's presentation thumbnail: the page scaled to 360 pixels high, as PNG.
fn page_thumbnail(page: &Path) -> anyhow::Result<Vec<u8>> {
    let img = image::ImageReader::open(page)?.with_guessed_format()?.decode()?;
    let h = 360u32.min(img.height().max(1));
    let w = ((img.width() as f64 * h as f64 / img.height().max(1) as f64).round() as u32).max(1);
    let thumb = img.resize_exact(w, h, image::imageops::FilterType::Triangle);
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(thumb.to_rgb8()).write_to(&mut buf, image::ImageFormat::Png)?;
    Ok(buf.into_inner())
}

/// An OpenLP presentation item: the document comes out of the zip (or, in a lite service, from
/// its original folder) and is drawn page by page like one added to the library.
fn import_presentation_item<R: Read + Seek>(
    header: &Value,
    data: &[Value],
    zip: Option<&mut zip::ZipArchive<R>>,
    dir: &Path,
    allow_local_paths: bool,
) -> Result<ServiceItem, String> {
    let title = header["title"].as_str().or_else(|| data.first().and_then(|d| d["title"].as_str())).unwrap_or("").to_string();
    let ext = suffix(Path::new(&title));
    let stored = header["stored_filename"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| header["sha256_file_hash"].as_str().filter(|h| !h.is_empty()).map(|h| format!("{h}{ext}")));
    let mut doc = None;
    if let (Some(z), Some(name)) = (zip, stored.as_deref()) {
        doc = extract_member_to(z, name, dir);
    }
    if doc.is_none() && allow_local_paths {
        // Lite service, or an OpenLP 2 file: `path` is the folder the document was in.
        doc = data
            .first()
            .and_then(|d| d["path"].as_str())
            .map(|folder| Path::new(folder).join(&title))
            .filter(|p| p.is_file());
    }
    let doc = doc.ok_or_else(|| "presentation file missing".to_string())?;
    if !crate::presentations::is_presentation(Path::new(&title)) && !crate::presentations::is_presentation(&doc) {
        return Err("unsupported presentation type".into());
    }
    // The extracted copy is named by hash; give the converters the real extension.
    let pages = crate::presentations::pages(&doc).map_err(|e| format!("{e:#}"))?;
    let mut item = crate::presentations::service_item(&doc, &pages);
    if !title.is_empty() {
        item.title = title;
    }
    item.notes = header["notes"].as_str().unwrap_or("").to_string();
    item.auto_play = auto_play_from_header(header);
    Ok(item)
}

/// Copy one zip member (a plain file name, or `thumbnails/...`) into OpenWorship's own folder
/// for service files, named as in the zip (content hashes). Returns where it is.
fn extract_member_to<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, dir: &Path) -> Option<PathBuf> {
    let name = name.trim();
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    // Only plain file names: never let a zip entry write outside our folder ("C:x" would be
    // a path on drive C: on Windows).
    if base.is_empty() || base.contains("..") || base.contains(':') || base.contains('\0') {
        return None;
    }
    let member = if zip.index_for_name(name).is_some() { name } else { base };
    let mut f = zip.by_name(member).ok()?;
    let dest = dir.join(base);
    if !dest.exists() {
        std::fs::create_dir_all(dir).ok()?;
        let tmp = dir.join(format!("{base}.{}.part", std::process::id()));
        let mut out = std::fs::File::create(&tmp).ok()?;
        // At most the size the zip declares (checked against the limits when it was opened).
        let declared = f.size();
        if crate::zip_limits::copy_entry(&mut f, declared, &mut out).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
        drop(out);
        // Windows Defender may still be reading a video that was just written.
        if crate::atomic::rename_retrying(&tmp, &dest).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
    }
    Some(dest)
}

/// An OpenLP image item from a service file. Pictures that aren't in the zip (or on this
/// computer, for a lite service) are left out; `None` when none is left.
pub fn import_image_item<R: Read + Seek>(
    header: &Value,
    data: &[Value],
    zip: Option<&mut zip::ZipArchive<R>>,
    allow_local_paths: bool,
) -> Option<ServiceItem> {
    import_image_item_to(header, data, zip, &crate::pictures::service_files_dir(), allow_local_paths)
}

fn import_image_item_to<R: Read + Seek>(
    header: &Value,
    data: &[Value],
    mut zip: Option<&mut zip::ZipArchive<R>>,
    dir: &Path,
    allow_local_paths: bool,
) -> Option<ServiceItem> {
    let mut pictures = Vec::new();
    for d in data {
        // OpenLP 3: {"title", "image", "file_hash"[, "path"]}; OpenLP 2: just the file name.
        let (title, file_hash, path) = match d {
            Value::String(s) => (s.clone(), None, None),
            _ => (
                d["title"].as_str().unwrap_or("").to_string(),
                d["file_hash"].as_str().filter(|h| !h.is_empty()).map(String::from),
                d["path"].as_str().map(String::from),
            ),
        };
        let ext = suffix(Path::new(&title));
        let mut found = None;
        if let Some(z) = zip.as_deref_mut() {
            let member = match &file_hash {
                Some(h) => format!("{h}{ext}"),
                None => title.rsplit(['/', '\\']).next().unwrap_or(&title).to_string(),
            };
            found = extract_member_to(z, &member, dir);
        }
        if found.is_none() && allow_local_paths {
            // Lite service: the original file, if it is on this computer.
            found = path
                .map(PathBuf::from)
                .map(|p| if p.is_dir() { p.join(&title) } else { p })
                .filter(|p| p.is_file());
        }
        match found {
            Some(p) => pictures.push((p, title)),
            None => tracing::warn!("Picture {title} is missing from the service file"),
        }
    }
    if pictures.is_empty() {
        return None;
    }
    let title = header["title"].as_str().filter(|t| !t.is_empty()).unwrap_or("Images");
    let mut item = crate::pictures::picture_item(ServiceItemKind::Image, title, pictures, None);
    item.theme_name = header["theme"].as_str().filter(|t| !t.is_empty()).map(String::from);
    item.notes = header["notes"].as_str().unwrap_or("").to_string();
    item.auto_play = auto_play_from_header(header);
    Some(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PlayChoices;
    use std::io::Write;

    #[test]
    fn image_items_round_trip_through_a_service_file() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("Слайд 1.JPG");
        let b = dir.path().join("logo.png");
        image::RgbImage::from_pixel(1200, 900, image::Rgb([9, 9, 9])).save_with_format(&a, image::ImageFormat::Jpeg).unwrap();
        image::RgbaImage::from_pixel(300, 300, image::Rgba([9, 9, 9, 100])).save(&b).unwrap();
        let mut item = crate::pictures::picture_item(
            ServiceItemKind::Image,
            "Announcements",
            vec![(a.clone(), "Слайд 1.JPG".into()), (b.clone(), "logo.png".into())],
            None,
        );
        item.auto_play = AutoPlay { mode: AutoPlayMode::Loop, interval_secs: 6 };
        let mut files = Vec::new();
        let v = export_image_item(&item, &mut files).unwrap();
        let ha = crate::db::media::sha256_file(&a).unwrap();
        // OpenLP's layout: picture as <hash><ext as written>, thumbnail as thumbnails/<hash><ext lower>.
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&format!("{ha}.JPG").as_str()));
        assert!(names.contains(&format!("thumbnails/{ha}.jpg").as_str()));
        assert_eq!(v["header"]["type"], 2);
        assert_eq!(v["header"]["theme"], -1);
        assert_eq!(v["header"]["auto_play_slides_loop"], true);
        assert_eq!(v["data"][0]["image"]["parts"], json!(["images", "thumbnails", format!("{ha}.jpg")]));
        assert_eq!(v["data"][0]["title"], "Слайд 1.JPG");
        // The thumbnail is 88 pixels high, as OpenLP's create_thumb makes it.
        let thumb = files.iter().find_map(|(n, e)| match e {
            ZipEntry::Bytes(b) if n.ends_with(".jpg") => Some(b.clone()),
            _ => None,
        });
        assert_eq!(image::load_from_memory(&thumb.unwrap()).unwrap().height(), 88);

        // Zip it as osz::export does and read it back.
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, entry) in &files {
                zip.start_file(name.as_str(), opts).unwrap();
                match entry {
                    ZipEntry::File(p) => zip.write_all(&std::fs::read(p).unwrap()).unwrap(),
                    ZipEntry::Bytes(b) => zip.write_all(b).unwrap(),
                }
            }
            zip.finish().unwrap();
        }
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(buf.into_inner())).unwrap();
        let out = dir.path().join("extracted");
        let back = import_image_item_to(&v["header"], v["data"].as_array().unwrap(), Some(&mut archive), &out, true).unwrap();
        assert_eq!(back.kind, ServiceItemKind::Image);
        assert_eq!(back.title, "Announcements");
        assert_eq!(back.slides.len(), 2);
        assert_eq!(back.slides[0].text, "Слайд 1.JPG");
        assert_eq!(back.auto_play, item.auto_play);
        let p0 = PathBuf::from(back.slides[0].image.as_ref().unwrap());
        assert_eq!(p0, out.join(format!("{ha}.JPG")));
        assert_eq!(std::fs::read(&p0).unwrap(), std::fs::read(&a).unwrap());

        // A lite service (.oszl) has no zip: the original paths are used if they exist locally.
        let lite = json!([{ "title": "logo.png", "file_hash": "x", "path": b.to_string_lossy(), "image": null }]);
        let back = import_image_item_to::<std::io::Cursor<Vec<u8>>>(&v["header"], lite.as_array().unwrap(), None, &out, true).unwrap();
        assert_eq!(back.slides[0].image.as_deref(), Some(b.to_string_lossy().as_ref()));
        // A remote client cannot resolve lite-service local paths on disk.
        let remote = import_image_item_to::<std::io::Cursor<Vec<u8>>>(&v["header"], lite.as_array().unwrap(), None, &out, false);
        assert!(remote.is_none());
    }

    #[test]
    fn service_file_members_unpack_only_to_their_size() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("extracted");
        // A picture entry that claims 1 KB and unpacks to 1 MB.
        let mut z = crate::zip_limits::tests::zeros_zip("abc.png", 1024 * 1024);
        crate::zip_limits::tests::fake_size(&mut z, 1024);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        assert_eq!(extract_member_to(&mut archive, "abc.png", &out), None);
        assert!(!out.join("abc.png").exists());
        assert_eq!(std::fs::read_dir(&out).map(|d| d.count()).unwrap_or(0), 0, "no partial file left");
        // Names that would leave the folder.
        let z = crate::zip_limits::tests::zeros_zip("C:x.png", 10);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        assert_eq!(extract_member_to(&mut archive, "C:x.png", &out), None);
        // An honest entry still comes out.
        let z = crate::zip_limits::tests::zeros_zip("ok.png", 10);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        assert_eq!(extract_member_to(&mut archive, "ok.png", &out), Some(out.join("ok.png")));
    }

    #[test]
    fn presentations_are_written_as_openlp_presentation_items() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("Проповед.pdf");
        std::fs::write(&doc, b"%PDF-1.4 test").unwrap();
        let pages: Vec<PathBuf> = (1..=2)
            .map(|i| {
                let p = dir.path().join(format!("page-{i:03}.jpg"));
                image::RgbImage::from_pixel(1920, 1080, image::Rgb([1, 2, 3])).save(&p).unwrap();
                p
            })
            .collect();
        let item = crate::presentations::service_item(&doc, &pages);
        assert_eq!(item.kind, ServiceItemKind::Presentation);
        let mut files = Vec::new();
        let v = export_presentation_item(&item, &mut files).unwrap();
        let hash = crate::db::media::sha256_file(&doc).unwrap();
        let h = &v["header"];
        assert_eq!(h["type"], 3);
        assert_eq!(h["name"], "presentations");
        assert_eq!(h["processor"], "Pdf");
        assert_eq!(h["title"], "Проповед.pdf");
        assert_eq!(h["sha256_file_hash"], hash.as_str());
        assert_eq!(h["stored_filename"], format!("{hash}.pdf"));
        assert_eq!(v["data"].as_array().unwrap().len(), 2);
        assert_eq!(v["data"][1]["image"]["parts"], json!(["presentations", "thumbnails", hash, "slide2.png"]));
        assert_eq!(v["data"][0]["path"], dir.path().to_string_lossy().as_ref());
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, [format!("{hash}.pdf"), format!("{hash}/slide1.png"), format!("{hash}/slide2.png")]);
        let thumb = match &files[1].1 {
            ZipEntry::Bytes(b) => image::load_from_memory(b).unwrap(),
            _ => panic!("thumbnail should be made in memory"),
        };
        assert_eq!((thumb.width(), thumb.height()), (640, 360));
        assert_eq!(processor_for(Path::new("a.PPTX")), "Powerpoint");
        assert_eq!(processor_for(Path::new("a.odp")), "Impress");
    }

    fn zip_of(files: &[(String, ZipEntry)]) -> zip::ZipArchive<std::io::Cursor<Vec<u8>>> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, entry) in files {
            zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
            match entry {
                ZipEntry::File(p) => zip.write_all(&std::fs::read(p).unwrap()).unwrap(),
                ZipEntry::Bytes(b) => zip.write_all(b).unwrap(),
            }
        }
        zip::ZipArchive::new(zip.finish().unwrap()).unwrap()
    }

    #[test]
    fn media_items_travel_inside_the_service_file() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("Поздрав за Коледа.MP4");
        std::fs::write(&video, b"not really a video").unwrap();
        let mut item = media_item(&video, "Поздрав за Коледа.MP4");
        item.notes = "след проповедта".into();
        item.play = PlayChoices { audio_only: true, repeat: true };
        let mut files = Vec::new();
        let v = export_media_item(&item, &mut files).unwrap();
        let hash = crate::db::media::sha256_file(&video).unwrap();
        let stored = format!("{hash}.MP4");
        let h = &v["header"];
        assert_eq!((h["name"].as_str(), h["type"].as_i64(), h["theme"].as_i64()), (Some("media"), Some(3), Some(-1)));
        assert_eq!(h["stored_filename"], stored.as_str());
        assert_eq!(v["data"][0]["title"], "Поздрав за Коледа.MP4");
        assert_eq!(v["data"][0]["image"], "clapperboard");
        assert_eq!(files.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), [stored.as_str()]);

        let data = v["data"].as_array().unwrap();
        let out = dir.path().join("extracted");
        // On this computer the file is still where it was: no second copy.
        let same = import_media_item(h, data, Some(&mut zip_of(&files)), &out, true).unwrap();
        assert_eq!(same.media_path.as_deref(), video.to_str());
        assert!(!out.exists());
        // Another file of the same size there now: the one from the zip is used.
        std::fs::write(&video, b"NOT really a video").unwrap();
        files[0].1 = ZipEntry::Bytes(b"not really a video".to_vec());
        let changed = import_media_item(h, data, Some(&mut zip_of(&files)), &out, true).unwrap();
        assert_eq!(changed.media_path.as_deref(), out.join(&stored).to_str());
        // Opened from another device or on another computer: out of the zip, with its own title.
        let back = import_media_item(h, data, Some(&mut zip_of(&files)), &out, false).unwrap();
        assert_eq!(back.kind, ServiceItemKind::Media);
        assert_eq!((back.title.as_str(), back.notes.as_str()), ("Поздрав за Коледа.MP4", "след проповедта"));
        assert_eq!(back.play, item.play);
        // Without the choices the file is as OpenLP writes it; what isn't ours to read is left.
        item.play = PlayChoices::default();
        let plain = export_media_item(&item, &mut Vec::new()).unwrap();
        assert_eq!(plain["header"][PLAY_KEY], Value::Null);
        for odd in [Value::Null, json!("x"), json!({ "audio_only": 3 })] {
            let mut h = h.clone();
            h[PLAY_KEY] = odd;
            assert!(import_media_item(&h, data, Some(&mut zip_of(&files)), &out, false).unwrap().play.is_default());
        }
        assert_eq!((back.slides.len(), back.slides[0].tag.as_str(), &back.slides[0].image), (1, "▶", &None));
        assert_eq!(std::fs::read(back.media_path.as_deref().unwrap()).unwrap(), b"not really a video");
        // Saved again from there, the file keeps its own name and not the hash.
        let mut files2 = Vec::new();
        let v2 = export_media_item(&back, &mut files2).unwrap();
        assert_eq!(v2["data"][0]["title"], "Поздрав за Коледа.MP4");
        assert_eq!(files2[0].0, stored);

        // Renamed in OpenLP: its `stored_filename` then has no extension, the zip member has.
        let mut renamed = h.clone();
        renamed["title"] = json!("Видео поздрав");
        renamed["stored_filename"] = json!(hash);
        let back = import_media_item(&renamed, data, Some(&mut zip_of(&files)), &out, false).unwrap();
        assert_eq!(back.title, "Видео поздрав");
        assert_eq!(back.media_path.as_deref(), out.join(&stored).to_str());
        assert_eq!(export_media_item(&back, &mut Vec::new()).unwrap()["data"][0]["title"], "Видео поздрав.MP4");
    }

    #[test]
    fn media_items_that_cannot_be_brought_over_say_why() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("extracted");
        let video = dir.path().join("a.mp4");
        std::fs::write(&video, b"x").unwrap();
        let v = export_media_item(&media_item(&video, "a.mp4"), &mut Vec::new()).unwrap();
        let (h, data) = (&v["header"], v["data"].as_array().unwrap().clone());
        type Zip = zip::ZipArchive<std::io::Cursor<Vec<u8>>>;
        // A lite service: the original file, but never for another device.
        let lite = import_media_item::<std::io::Cursor<Vec<u8>>>(h, &data, None, &out, true).unwrap();
        assert_eq!(lite.media_path.as_deref(), video.to_str());
        let none: Option<&mut Zip> = None;
        assert_eq!(import_media_item(h, &data, none, &out, false).unwrap_err(), "media file missing");
        // The zip member is named but broken: the original isn't quietly used in its place.
        let mut bomb = crate::zip_limits::tests::zeros_zip(h["stored_filename"].as_str().unwrap(), 1024 * 1024);
        crate::zip_limits::tests::fake_size(&mut bomb, 1024);
        let mut bomb = zip::ZipArchive::new(std::io::Cursor::new(bomb)).unwrap();
        assert!(import_media_item(h, &data, Some(&mut bomb), &out, true).unwrap_err().contains("unpacked"));
        // Only what the media player is for: no playlists or scripts.
        for name in ["list.m3u8", "run.lua", "noext"] {
            let d = [json!({ "title": name, "image": "clapperboard", "path": "" })];
            let hh = json!({ "title": name, "sha256_file_hash": "ab", "stored_filename": name, "capabilities": [16, 17, 4] });
            let mut z = zip_of(&[(name.to_string(), ZipEntry::Bytes(vec![1]))]);
            assert_eq!(import_media_item(&hh, &d, Some(&mut z), &out, true).unwrap_err(), "unsupported media type");
        }
        let stream = [json!({ "title": "Камера", "image": "clapperboard", "path": "devicestream:Камера&&x&&y" })];
        assert!(import_media_item(&json!({ "title": "Камера" }), &stream, None::<&mut Zip>, &out, true).unwrap_err().contains("streams"));
        // The file is gone when the service is saved: left out.
        std::fs::remove_file(&video).unwrap();
        assert!(export_media_item(&media_item(&video, "a.mp4"), &mut Vec::new()).is_none());
    }

    #[test]
    fn auto_play_round_trip() {
        let a = AutoPlay { mode: AutoPlayMode::Once, interval_secs: 7 };
        let (once, looped, i) = auto_play_header(&a);
        let h = json!({ "auto_play_slides_once": once, "auto_play_slides_loop": looped, "timed_slide_interval": i });
        assert_eq!(auto_play_from_header(&h), a);
        assert_eq!(auto_play_from_header(&json!({})), AutoPlay::default());
    }
}
