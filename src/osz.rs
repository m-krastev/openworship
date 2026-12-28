//! OpenLP service files (`.osz`): a zip holding `service_data.osj`, a JSON list that starts with
//! `{"openlp_core": {...}}` followed by one `{"serviceitem": {"header": {...}, "data": [...]}}`
//! per item. Written to match OpenLP 3's `ServiceItem.get_service_repr` and read the way
//! `ServiceManager.load_file` / `ServiceItem.set_from_service` do, so services move freely
//! between OpenLP and OpenWorship on the same Data folder.

use std::io::{Read, Write};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::db::Database;
use crate::model::{SectionType, ServiceItem, ServiceItemKind, Slide};
use crate::xml::{parse_openlp_xml, remove_format_tags, strip_chords};

// OpenLP's ItemCapabilities values.
const CAN_PREVIEW: i64 = 1;
const CAN_EDIT: i64 = 2;
const CAN_LOOP: i64 = 5;
const ON_LOAD_UPDATE: i64 = 8;
const ADD_IF_NEW_ITEM: i64 = 9;
const CAN_SOFT_BREAK: i64 = 13;
const CAN_WORD_SPLIT: i64 = 14;
const CAN_EDIT_TITLE: i64 = 17;
const HAS_META_DATA: i64 = 22;
/// ServiceItemType.Text
const TEXT_ITEM: i64 = 1;

/// Result of reading an `.osz`.
#[derive(Default)]
pub struct ImportedService {
    pub items: Vec<ServiceItem>,
    /// Human-readable notes about items that couldn't be brought over.
    pub skipped: Vec<String>,
    pub service_theme: Option<String>,
    /// Songs that weren't in the library and were added from the service's OpenLyrics copy.
    pub added_songs: Vec<String>,
}

/// Write the service as an OpenLP 3 `.osz` into `out` (the HTTP route uses a temporary file,
/// so song audio, pictures and videos are never held in memory). Returns the writer and the
/// titles of items that were left out because their files are gone.
pub fn export_to<W: Write + std::io::Seek>(
    db: &Database,
    items: &[ServiceItem],
    service_theme: Option<&str>,
    out: W,
) -> Result<(W, Vec<String>)> {
    export_with(db, items, service_theme, out, &|_, _| {})
}

/// [`export_to`], with something of our own added to each song's header (OpenLP reads the header
/// keys it knows and ignores the rest).
pub fn export_with<W: Write + std::io::Seek>(
    db: &Database,
    items: &[ServiceItem],
    service_theme: Option<&str>,
    out: W,
    song_extra: &dyn Fn(&ServiceItem, &mut Value),
) -> Result<(W, Vec<String>)> {
    let mut service: Vec<Value> = vec![json!({
        "openlp_core": {
            "lite-service": false,
            "service-theme": service_theme,
            "openlp-servicefile-version": 3
        }
    })];
    let mut skipped = Vec::new();
    // Song audio travels inside the zip, as OpenLP 3 does it: each file at the zip root named
    // "<sha256><.ext>", and the song's header lists those names.
    let mut audio_files: Vec<(String, std::path::PathBuf)> = Vec::new();
    // Pictures, presentations and their thumbnails (see osz_pictures).
    let mut picture_files: Vec<(String, crate::osz_pictures::ZipEntry)> = Vec::new();
    for item in items {
        if let Some(mut v) = crate::osz_pictures::export_item(item, &mut picture_files) {
            add_slide_notes(db, item, &mut v);
            service.push(json!({ "serviceitem": v }));
            continue;
        }
        match item_to_openlp(db, item) {
            Some(mut v) => {
                if item.kind == ServiceItemKind::Song && !item.background_audio.is_empty() {
                    let mut names = Vec::new();
                    for path in item.background_audio.iter().map(std::path::PathBuf::from) {
                        let Ok(hash) = crate::db::media::sha256_file(&path) else {
                            tracing::warn!("Song audio not packed (unreadable): {}", path.display());
                            continue;
                        };
                        let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                        let name = format!("{hash}{ext}");
                        if !audio_files.iter().any(|(n, _)| *n == name) {
                            audio_files.push((name.clone(), path));
                        }
                        names.push(Value::String(name));
                    }
                    v["header"]["background_audio"] = Value::Array(names);
                }
                if item.kind == ServiceItemKind::Song {
                    song_extra(item, &mut v["header"]);
                }
                add_slide_notes(db, item, &mut v);
                service.push(json!({ "serviceitem": v }));
            }
            None => skipped.push(item.title.clone()),
        }
    }
    let content = serde_json::to_string(&service)?;
    let mut zip = zip::ZipWriter::new(out);
    {
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("service_data.osj", opts)?;
        zip.write_all(content.as_bytes())?;
        // Audio is already compressed: store it as it is.
        let stored = |p: Option<&std::path::Path>| {
            let size = p.and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
                .large_file(size >= u32::MAX as u64)
        };
        for (name, path) in &audio_files {
            zip.start_file(name.as_str(), stored(Some(path)))?;
            std::io::copy(&mut std::fs::File::open(path)?, &mut zip)?;
        }
        for (name, entry) in &picture_files {
            let file = match entry {
                crate::osz_pictures::ZipEntry::File(path) => Some(path.as_path()),
                crate::osz_pictures::ZipEntry::Bytes(_) => None,
            };
            zip.start_file(name.as_str(), stored(file))?;
            match entry {
                crate::osz_pictures::ZipEntry::File(path) => {
                    std::io::copy(&mut std::fs::File::open(path)?, &mut zip)?;
                }
                crate::osz_pictures::ZipEntry::Bytes(b) => zip.write_all(b)?,
            }
        }
    }
    Ok((zip.finish()?, skipped))
}

/// OpenWorship's team notes for the item's slides ("slide index" -> note), in a header key of
/// its own: OpenLP reads the header keys it knows and ignores this one.
fn add_slide_notes(db: &Database, item: &ServiceItem, v: &mut Value) {
    let notes = db.slide_notes.item_notes(item);
    if notes.is_empty() {
        return;
    }
    if let Some(h) = v.get_mut("header").and_then(|h| h.as_object_mut()) {
        let map: serde_json::Map<String, Value> = notes.into_iter().map(|(i, n)| (i.to_string(), Value::String(n))).collect();
        h.insert(crate::db::slide_notes::OSZ_HEADER_KEY.into(), Value::Object(map));
    }
}

/// The team notes a service item brought (`add_slide_notes`), by slide index.
fn read_slide_notes(h: &Value) -> std::collections::BTreeMap<usize, String> {
    h.get(crate::db::slide_notes::OSZ_HEADER_KEY)
        .and_then(|v| v.as_object())
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.parse::<usize>().ok()?, v.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn header(name: &str, item: &ServiceItem, footer: Vec<String>, capabilities: &[i64]) -> serde_json::Map<String, Value> {
    // Words of its own: OpenLP is not to put the library's in their place.
    let capabilities: Vec<i64> = capabilities.iter().copied().filter(|c| !(item.own_words && *c == ON_LOAD_UPDATE)).collect();
    let v = json!({
        "name": name,
        "plugin": name,
        "theme": item.theme_name,
        "title": item.title,
        "footer": footer,
        "type": TEXT_ITEM,
        "audit": "",
        "notes": item.notes,
        "from_plugin": false,
        "capabilities": capabilities,
        "search": "",
        "data": "",
        "xml_version": null,
        "auto_play_slides_once": crate::osz_pictures::auto_play_header(&item.auto_play).0,
        "auto_play_slides_loop": crate::osz_pictures::auto_play_header(&item.auto_play).1,
        "timed_slide_interval": crate::osz_pictures::auto_play_header(&item.auto_play).2,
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
    match v {
        Value::Object(mut m) => {
            crate::own_words::mark(item, &mut m);
            m
        }
        _ => unreachable!(),
    }
}

/// OpenLP's slide title: the first line of the first 30 characters.
fn slide_title(text: &str) -> String {
    let head: String = text.chars().take(30).collect();
    head.split('\n').next().unwrap_or("").to_string()
}

fn text_data(slides: &[(String, String)]) -> Vec<Value> {
    slides
        .iter()
        .map(|(text, tag)| json!({ "title": slide_title(text), "raw_slide": text, "verseTag": tag }))
        .collect()
}

fn item_to_openlp(db: &Database, item: &ServiceItem) -> Option<Value> {
    match item.kind {
        ServiceItemKind::Song => {
            let info = item.source_id.and_then(|id| db.songs.service_file_info(id).ok().flatten());
            let authors = info
                .as_ref()
                .map(|i| i.author_names.join(", "))
                .or_else(|| item.authors.clone())
                .unwrap_or_default();
            let mut footer = vec![item.title.clone()];
            if !authors.is_empty() {
                footer.push(authors.clone());
            }
            if let Some(c) = item.copyright.as_deref().filter(|c| !c.is_empty()) {
                footer.push(c.to_string());
            }
            let mut h = header(
                "songs",
                item,
                footer,
                &[CAN_EDIT, CAN_PREVIEW, CAN_LOOP, ON_LOAD_UPDATE, ADD_IF_NEW_ITEM, CAN_SOFT_BREAK, HAS_META_DATA],
            );
            h.insert(
                "audit".into(),
                json!([
                    item.title,
                    authors.split(", ").filter(|a| !a.is_empty()).collect::<Vec<_>>(),
                    item.copyright.clone().unwrap_or_default(),
                    item.ccli_number.clone().unwrap_or_default()
                ]),
            );
            let search_title = info
                .as_ref()
                .map(|i| i.search_title.clone())
                .unwrap_or_else(|| crate::xml::openlp_search_title(&item.title, ""));
            h.insert(
                "data".into(),
                json!({
                    "title": search_title,
                    "alternate_title": info.as_ref().map(|i| i.alternate_title.clone()).unwrap_or_default(),
                    "authors": authors,
                    "ccli_number": item.ccli_number.clone().unwrap_or_default(),
                    "copyright": item.copyright.clone().unwrap_or_default()
                }),
            );
            // OpenLyrics copy so an OpenLP without this song can add it on load.
            h.insert("xml_version".into(), Value::String(open_lyrics(item, info.as_ref())));
            let slides: Vec<(String, String)> = item.slides.iter().map(|s| (s.raw_text.clone(), s.tag.clone())).collect();
            Some(json!({ "header": h, "data": text_data(&slides) }))
        }
        ServiceItemKind::Bible => {
            // One entry per version, as OpenLP writes it (a second entry = the "Second" Bible).
            let meta = item.slides.iter().find_map(|s| s.bible_meta.as_ref());
            let mut versions: Vec<String> = Vec::new();
            match meta {
                Some(m) => {
                    versions.push(m.bible_name.clone());
                    if let Some(second) = m.second_bible_id.as_deref() {
                        if let Some(b) = db.bibles.list().into_iter().find(|b| b.id == second) {
                            versions.push(b.name);
                        }
                    }
                }
                None => versions.push(item.subtitle.clone().unwrap_or_default()),
            }
            let mut h = header(
                "bibles",
                item,
                vec![item.title.clone(), versions.join(", ")],
                &[CAN_PREVIEW, CAN_LOOP, CAN_WORD_SPLIT, CAN_EDIT_TITLE],
            );
            let bibles: Vec<Value> = versions
                .iter()
                .map(|v| json!({ "version": v, "copyright": "", "permissions": "" }))
                .collect();
            h.insert("data".into(), json!({ "bibles": bibles }));
            let slides: Vec<(String, String)> = item
                .slides
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let text = match s.second_text.as_deref().filter(|t| !t.is_empty()) {
                        Some(second) => format!("{}\n\n{}", s.text, second),
                        None => s.text.clone(),
                    };
                    (text, (i + 1).to_string())
                })
                .collect();
            Some(json!({ "header": h, "data": text_data(&slides) }))
        }
        ServiceItemKind::Custom => {
            let credits = item.subtitle.clone().unwrap_or_default();
            let footer = vec![format!("{} {}", item.title, credits)];
            let h = header(
                "custom",
                item,
                footer,
                &[CAN_EDIT, CAN_PREVIEW, CAN_LOOP, CAN_SOFT_BREAK, ON_LOAD_UPDATE, CAN_WORD_SPLIT],
            );
            let slides: Vec<(String, String)> = item
                .slides
                .iter()
                .enumerate()
                .map(|(i, s)| (s.raw_text.clone(), (i + 1).to_string()))
                .collect();
            Some(json!({ "header": h, "data": text_data(&slides) }))
        }
        ServiceItemKind::Web => {
            // A text slide with the address for OpenLP. (Not updated on load: OpenLP would add it
            // to its custom slides.)
            let mut h = header("custom", item, vec![item.title.clone()], &[CAN_PREVIEW, CAN_LOOP, CAN_SOFT_BREAK, CAN_WORD_SPLIT]);
            crate::webpage::write_header(item, &mut h);
            let slides: Vec<(String, String)> = item.slides.iter().map(|s| (s.raw_text.clone(), "1".into())).collect();
            Some(json!({ "header": h, "data": text_data(&slides) }))
        }
        ServiceItemKind::Media | ServiceItemKind::Image | ServiceItemKind::Presentation => None,
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Minimal OpenLyrics 0.8 document, as OpenLP's `song_to_xml` writes (chords and formatting tags
/// are dropped; OpenLP only uses this when the song isn't already in its database).
fn open_lyrics(item: &ServiceItem, info: Option<&crate::db::songs::SongServiceInfo>) -> String {
    let mut x = String::from("<?xml version='1.0' encoding='UTF-8'?>\n");
    let modified = info.map(|i| i.last_modified.replace(' ', "T")).unwrap_or_default();
    x.push_str(&format!(
        "<song xmlns=\"http://openlyrics.info/namespace/2009/song\" version=\"0.8\" createdIn=\"OpenWorship\" modifiedIn=\"OpenWorship\" modifiedDate=\"{}\">",
        xml_escape(&modified)
    ));
    x.push_str("<properties><titles>");
    x.push_str(&format!("<title>{}</title>", xml_escape(&item.title)));
    if let Some(alt) = info.map(|i| i.alternate_title.as_str()).filter(|a| !a.is_empty()) {
        x.push_str(&format!("<title>{}</title>", xml_escape(alt)));
    }
    x.push_str("</titles>");
    if let Some(i) = info {
        if !i.comments.is_empty() {
            x.push_str(&format!("<comments><comment>{}</comment></comments>", xml_escape(&i.comments)));
        }
        if !i.copyright.is_empty() {
            x.push_str(&format!("<copyright>{}</copyright>", xml_escape(&i.copyright)));
        }
        if !i.verse_order.is_empty() {
            x.push_str(&format!("<verseOrder>{}</verseOrder>", xml_escape(&i.verse_order.to_lowercase())));
        }
        if !i.ccli_number.is_empty() {
            x.push_str(&format!("<ccliNo>{}</ccliNo>", xml_escape(&i.ccli_number)));
        }
        if !i.authors.is_empty() {
            x.push_str("<authors>");
            for (name, ty) in &i.authors {
                match ty.as_str() {
                    "" => x.push_str(&format!("<author>{}</author>", xml_escape(name))),
                    "words+music" => {
                        x.push_str(&format!("<author type=\"words\">{}</author>", xml_escape(name)));
                        x.push_str(&format!("<author type=\"music\">{}</author>", xml_escape(name)));
                    }
                    t => x.push_str(&format!("<author type=\"{}\">{}</author>", xml_escape(t), xml_escape(name))),
                }
            }
            x.push_str("</authors>");
        }
        if !i.songbooks.is_empty() {
            x.push_str("<songbooks>");
            for (name, entry) in &i.songbooks {
                if entry.is_empty() {
                    x.push_str(&format!("<songbook name=\"{}\"/>", xml_escape(name)));
                } else {
                    x.push_str(&format!("<songbook name=\"{}\" entry=\"{}\"/>", xml_escape(name), xml_escape(entry)));
                }
            }
            x.push_str("</songbooks>");
        }
        if !i.topics.is_empty() {
            x.push_str("<themes>");
            for t in &i.topics {
                x.push_str(&format!("<theme>{}</theme>", xml_escape(t)));
            }
            x.push_str("</themes>");
        }
    }
    x.push_str("</properties><lyrics>");
    let verses = info.map(|i| parse_openlp_xml(&i.lyrics_xml)).unwrap_or_default();
    if verses.is_empty() {
        for (n, s) in item.slides.iter().enumerate() {
            push_verse(&mut x, &format!("v{}", n + 1), &s.raw_text);
        }
    } else {
        let mut seen: Vec<String> = Vec::new();
        for v in &verses {
            let base = format!("{}{}", v.verse_type.chars().next().unwrap_or('v').to_ascii_lowercase(), v.label);
            let dup = seen.iter().filter(|s| **s == base).count();
            seen.push(base.clone());
            let name = format!("{}{}", base, (b'a' + (dup % 26) as u8) as char);
            push_verse(&mut x, &name, &v.raw_text);
        }
    }
    x.push_str("</lyrics></song>");
    x
}

fn push_verse(x: &mut String, name: &str, raw: &str) {
    let text = remove_format_tags(&strip_chords(raw.trim()));
    let lines: Vec<String> = text.lines().map(xml_escape).collect();
    x.push_str(&format!("<verse name=\"{}\"><lines>{}</lines></verse>", xml_escape(name), lines.join("<br/>")));
}

/// Read an OpenLP 2.x/3.x `.osz` (or a bare `.osj` JSON) into OpenWorship service items. The
/// file is read from `reader` (an uploaded file on disk), never loaded whole.
pub fn import<R: Read + std::io::Seek>(
    db: &Database,
    reader: R,
    layout: crate::model::BibleLayoutStyle,
    metrics: &crate::db::bibles::SlideBoxMetrics,
    add_missing_songs: bool,
    allow_local_paths: bool,
) -> Result<ImportedService> {
    import_with(db, reader, layout, metrics, add_missing_songs, allow_local_paths, None)
}

/// [`import`]; with `find_song`, songs are what it finds for their header, title and theme
/// included, and otherwise as they are in the file (never added to the library).
pub fn import_with<R: Read + std::io::Seek>(
    db: &Database,
    mut reader: R,
    layout: crate::model::BibleLayoutStyle,
    metrics: &crate::db::bibles::SlideBoxMetrics,
    add_missing_songs: bool,
    allow_local_paths: bool,
    find_song: Option<&dyn Fn(&Value) -> Option<ServiceItem>>,
) -> Result<ImportedService> {
    let mut magic = [0u8; 2];
    let is_zip = reader.read_exact(&mut magic).is_ok() && &magic == b"PK";
    reader.rewind()?;
    let (mut archive, bare_json) = if is_zip {
        let packed = reader.seek(std::io::SeekFrom::End(0))?;
        reader.rewind()?;
        let mut zip = zip::ZipArchive::new(reader).context("Not a valid .osz (zip) file")?;
        crate::zip_limits::SERVICE_FILE.check(&mut zip)?;
        crate::zip_limits::check_growth(&mut zip, packed)?;
        (Some(zip), None)
    } else {
        // A bare .osj: the same size limit as the service_data.osj inside a zip.
        let mut bytes = Vec::new();
        reader.take(crate::zip_limits::SERVICE_INDEX_MAX + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > crate::zip_limits::SERVICE_INDEX_MAX {
            anyhow::bail!("The service file is too big");
        }
        (None, Some(String::from_utf8(bytes).context("Not a valid service file")?))
    };
    let json_text = if let Some(zip) = archive.as_mut() {
        let mut found = None;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i)?;
            if f.name().ends_with("osj") {
                let declared = f.size();
                let raw = crate::zip_limits::read_entry(&mut f, declared, crate::zip_limits::SERVICE_INDEX_MAX)?;
                found = Some(String::from_utf8(raw).context("service_data.osj is not UTF-8")?);
                break;
            }
            if f.name().ends_with(".osd") {
                anyhow::bail!(
                    "This service file was saved by OpenLP 2 (pickle format). Open it in OpenLP 3 and save it again, then import it here."
                );
            }
        }
        found.context("No service_data.osj found in the .osz file")?
    } else {
        bare_json.unwrap_or_default()
    };
    let list: Vec<Value> = serde_json::from_str(&json_text).context("service_data.osj is not valid JSON")?;

    let mut out = ImportedService { items: Vec::new(), skipped: Vec::new(), service_theme: None, added_songs: Vec::new() };
    for entry in list {
        if let Some(core) = entry.get("openlp_core") {
            out.service_theme = core.get("service-theme").and_then(|v| v.as_str()).map(String::from);
            continue;
        }
        let Some(si) = entry.get("serviceitem") else { continue };
        let h = &si["header"];
        let service_audio: Vec<String> = h["background_audio"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(|n| service_audio_file(archive.as_mut(), n, allow_local_paths))
                    .collect()
            })
            .unwrap_or_default();
        let name = h["name"].as_str().unwrap_or("").to_ascii_lowercase();
        let title = h["title"].as_str().unwrap_or("").to_string();
        let theme = h["theme"].as_str().filter(|t| !t.is_empty()).map(String::from);
        let notes = h["notes"].as_str().unwrap_or("").to_string();
        let is_text = h["type"].as_i64() == Some(TEXT_ITEM) || h["type"].as_str() == Some("1");
        let data = si["data"].as_array().cloned().unwrap_or_default();
        let footer: Vec<String> = h["footer"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default();

        let mut from_library = false;
        let mut item = match name.as_str() {
            "songs" if is_text && find_song.is_some() => match find_song.and_then(|find| find(h)) {
                Some(it) => {
                    from_library = true;
                    it
                }
                None => {
                    let mut it = text_item(ServiceItemKind::Song, &title, &data, footer.get(1).cloned(), SectionType::Verse);
                    stored_song_credits(&mut it, h);
                    it
                }
            },
            "songs" if is_text => {
                let st = h["data"]["title"].as_str().unwrap_or("");
                let authors = h["data"]["authors"].as_str().unwrap_or("");
                let mut local = library_song(db, st, authors, &data);
                if local.is_none() && add_missing_songs {
                    // Not in the library: add it from the OpenLyrics copy, as OpenLP's
                    // SongMediaItem.service_load does (setting "Add missing songs when opening
                    // service", on by default). Off: the service's own text is used.
                    local = match add_song_from_service(db, h["xml_version"].as_str().unwrap_or(""), &title) {
                        Some((it, true)) => {
                            out.added_songs.push(title.clone());
                            Some(it)
                        }
                        Some((it, false)) => Some(it),
                        None => None,
                    };
                }
                match local.map(|it| crate::own_words::from_file(it, h, &data)) {
                    Some(Ok(it)) => it,
                    Some(Err(mut it)) => {
                        // Keep the slide order the service was built with (verse order / arrangement).
                        it.slides = rebuild_song_slides(&it, &data);
                        it
                    }
                    None => text_item(ServiceItemKind::Song, &title, &data, footer.get(1).cloned(), SectionType::Verse),
                }
            }
            "bibles" if is_text => {
                // OpenLP titles Bible items "<reference> <version>". When that version is installed
                // here, rebuild the passage from it so it reflows and verse-steps like a native one.
                let version = h["data"]["bibles"][0]["version"].as_str().unwrap_or("").to_string();
                let second_version = h["data"]["bibles"][1]["version"].as_str().unwrap_or("").to_string();
                let installed = db.bibles.list();
                let find = |name: &str| {
                    installed.iter().find(|b| !name.is_empty() && (b.name == name || b.id == name)).map(|b| b.id.clone())
                };
                let second_id = find(&second_version);
                let local = find(&version).and_then(|bid| {
                    let reference = footer
                        .first()
                        .cloned()
                        .unwrap_or_else(|| title.trim_end_matches(version.as_str()).trim().to_string());
                    let it = db.bibles.lookup_reference_styled(&bid, &reference, layout, metrics).ok().flatten()?;
                    match &second_id {
                        Some(sid) => {
                            let keys = crate::db::bibles::item_verse_keys(&it);
                            db.bibles.passage_from_keys_dual(&bid, Some(sid), &keys, layout, metrics).ok().flatten()
                        }
                        None => Some(it),
                    }
                });
                match local {
                    Some(it) => it,
                    None => {
                        let mut it = text_item(ServiceItemKind::Bible, &title, &data, Some(version), SectionType::Bible);
                        for s in &mut it.slides {
                            s.footer = Some(title.clone());
                        }
                        it
                    }
                }
            }
            "custom" if is_text && let Some(page) = crate::webpage::from_header(h, &title) => page,
            "custom" if is_text => {
                let credits = footer
                    .first()
                    .map(|f| f.get(title.len() + 1..).unwrap_or("").to_string())
                    .unwrap_or_default();
                match db.custom.find_for_service(&title, &credits).ok().flatten()
                    .and_then(|id| db.custom.get_service_item(id).ok().flatten())
                {
                    // A template has the slide as it is now.
                    Some(it) if find_song.is_some() => it,
                    Some(it) => crate::own_words::from_file(it, h, &data).unwrap_or_else(|it| it),
                    None => text_item(ServiceItemKind::Custom, &title, &data, Some(credits).filter(|c| !c.is_empty()), SectionType::Custom),
                }
            }
            "images" | "presentations" | "media" => {
                match crate::osz_pictures::import_item(&name, h, &data, archive.as_mut(), allow_local_paths) {
                    Ok(it) => it,
                    Err(why) => {
                        out.skipped.push(format!("{title} ({why})"));
                        continue;
                    }
                }
            }
            other => {
                out.skipped.push(format!("{title} ({other})"));
                continue;
            }
        };
        // A song that has its own audio here keeps it; otherwise use what the service brought.
        if item.kind == ServiceItemKind::Song && item.background_audio.is_empty() {
            item.background_audio = service_audio;
        }
        item.id = uuid::Uuid::new_v4().to_string();
        if !from_library {
            item.title = if title.is_empty() { item.title } else { title };
            if theme.is_some() {
                item.theme_name = theme;
            }
        }
        item.notes = notes;
        item.auto_play = crate::osz_pictures::auto_play_from_header(h);
        let slide_notes = read_slide_notes(h);
        if !slide_notes.is_empty() {
            if let Err(e) = db.slide_notes.import_item_notes(&item, &slide_notes) {
                tracing::warn!("Team notes of {:?} not kept: {e:#}", item.title);
            }
        }
        out.items.push(item);
    }
    Ok(out)
}

/// Save a service song that isn't in the library to `songs.sqlite` (OpenLP's
/// `OpenLyrics.xml_to_song`) and return it as a service item.
/// The library song for a service song that `find_for_service` didn't match, added from the
/// service's OpenLyrics copy. `true` = newly added; `false` = a song with the same title and
/// lyrics was already there (e.g. added by an earlier opening of this service), so it is used
/// instead of adding the song a second time.
fn add_song_from_service(db: &Database, xml_version: &str, title: &str) -> Option<(ServiceItem, bool)> {
    let song = match crate::songimport::openlyrics::parse_service_xml(xml_version) {
        Ok(Some(s)) => s,
        Ok(None) => return None,
        Err(e) => {
            tracing::warn!("Service song \"{title}\" not added to the library: {e}");
            return None;
        }
    };
    let (_, search_lyrics) = crate::db::songs::song_lyrics_and_search(&song);
    let search_title = crate::db::songs::song_search_title(&song);
    if let Some(id) = db.songs.find_identical(&search_title, &search_lyrics).ok().flatten() {
        return db.songs.get_service_item(id).ok().flatten().map(|it| (it, false));
    }
    match db.songs.import_songs(std::slice::from_ref(&song)) {
        Ok(results) => match results.into_iter().next() {
            Some(Ok(id)) => {
                tracing::info!("Added song \"{}\" (id {id}) to the library from the service file", song.title);
                db.songs.get_service_item(id).ok().flatten().map(|it| (it, true))
            }
            Some(Err(e)) => {
                tracing::warn!("Service song \"{title}\" not added to the library: {e}");
                None
            }
            None => None,
        },
        Err(e) => {
            tracing::warn!("Service song \"{title}\" not added to the library: {e}");
            None
        }
    }
}

/// Where song audio from service files is kept: OpenWorship's own folder (never OpenLP's Data
/// folder), named by content hash like OpenLP does, so a saved service still finds it later.
pub(crate) fn service_audio_dir() -> std::path::PathBuf {
    crate::pictures::service_dir("service-audio")
}

/// One `background_audio` entry as a file on this computer. OpenLP 3 packs the file in the zip as
/// "<sha256><.ext>"; a "lite" service (.oszl) lists the original full path instead; OpenLP 2
/// stored a path whose file name is the zip member.
fn service_audio_file<R: Read + std::io::Seek>(
    zip: Option<&mut zip::ZipArchive<R>>,
    entry: &str,
    allow_local_paths: bool,
) -> Option<String> {
    let entry = entry.trim();
    if entry.is_empty() {
        return None;
    }
    let as_path = std::path::Path::new(entry);
    if let Some(zip) = zip {
        let base = entry.rsplit(['/', '\\']).next().unwrap_or(entry);
        if let Ok(mut f) = zip.by_name(base) {
            // Only plain file names: never let a zip entry write outside our folder ("C:x" would
            // be a drive-relative path on Windows).
            if base.is_empty() || base.contains("..") || base.contains(':') || base.contains('\0') {
                return None;
            }
            let dir = service_audio_dir();
            let dest = dir.join(base);
            if !dest.exists() {
                std::fs::create_dir_all(&dir).ok()?;
                let tmp = dir.join(format!("{base}.{}.part", std::process::id()));
                let mut out = std::fs::File::create(&tmp).ok()?;
                let declared = f.size();
                if crate::zip_limits::copy_entry(&mut f, declared, &mut out).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return None;
                }
                std::fs::rename(&tmp, &dest).ok()?;
            }
            return Some(dest.to_string_lossy().into_owned());
        }
    }
    if !allow_local_paths {
        return None;
    }
    // Lite service: the original file, if it's on this computer.
    as_path.is_absolute().then(|| as_path).filter(|p| p.exists()).map(|p| p.to_string_lossy().into_owned())
}

/// The library's song for a service item: by title and authors, as OpenLP. Of several (two songs
/// by one name, or an edited copy) the one with the words that were saved, else the first.
fn library_song(db: &Database, search_title: &str, authors: &str, data: &[Value]) -> Option<ServiceItem> {
    let ids = db.songs.find_for_service(search_title, authors).ok()?;
    let mut songs = ids.into_iter().filter_map(|id| db.songs.get_service_item(id).ok().flatten());
    let first = songs.next()?;
    let same_words = |song: &ServiceItem| {
        data.iter().filter_map(|d| d["raw_slide"].as_str()).all(|raw| song.slides.iter().any(|s| s.raw_text == raw))
    };
    if same_words(&first) {
        return Some(first);
    }
    Some(songs.find(same_words).unwrap_or(first))
}

/// The credits a song that isn't in the library has in the file, for the slides' footer.
fn stored_song_credits(item: &mut ServiceItem, h: &Value) {
    let text = |key: &str| h["data"][key].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    item.authors = text("authors");
    item.copyright = text("copyright");
    item.ccli_number = text("ccli_number");
    let ccli = item.ccli_number.as_ref().map(|n| format!("CCLI #{n}"));
    let footer: Vec<String> = [item.authors.clone(), item.copyright.clone(), ccli].into_iter().flatten().collect();
    for slide in &mut item.slides {
        slide.footer = (!footer.is_empty()).then(|| footer.join(" · "));
    }
}

/// A local song's slides in the order of the verse tags stored in the service file. A verse on
/// several slides has its tag once per slide there (or once in all, from OpenLP, when it is split
/// only where needed): it comes back whole, never its first slide over and over.
fn rebuild_song_slides(local: &ServiceItem, data: &[Value]) -> Vec<Slide> {
    let entries: Vec<(String, &str)> = data
        .iter()
        .filter_map(|d| Some((d["verseTag"].as_str()?.to_ascii_uppercase(), d["raw_slide"].as_str().unwrap_or(""))))
        .collect();
    if entries.is_empty() {
        return local.slides.clone();
    }
    let mut out: Vec<Slide> = Vec::new();
    for run in entries.chunk_by(|a, b| a.0 == b.0) {
        // The verse once, also when the song sings it twice in a row. A song may have two verses
        // by the same name: then the one with these words.
        let verses: Vec<&[Slide]> = local
            .slides
            .chunk_by(|a, b| a.tag.eq_ignore_ascii_case(&b.tag))
            .filter(|v| v[0].tag.to_ascii_uppercase() == run[0].0)
            .map(|v| &v[..period(v, |a, b| a.raw_text == b.raw_text)])
            .collect();
        let Some(first) = verses.first() else { return local.slides.clone() };
        let unchanged = verses.iter().find_map(|verse| {
            let same: Option<Vec<&Slide>> = run.iter().map(|(_, raw)| verse.iter().find(|s| s.raw_text == *raw)).collect();
            same.filter(|_| verse.iter().all(|v| run.iter().any(|(_, raw)| v.raw_text == *raw)))
        });
        if let Some(slides) = unchanged {
            out.extend(slides.into_iter().cloned());
        } else {
            // Edited since, or saved by OpenLP: the verse as it is now, as often as it was there.
            let times = run.len() / period(run, |a, b| a.1 == b.1);
            out.extend((0..times).flat_map(|_| first.iter().cloned()));
        }
    }
    for (i, s) in out.iter_mut().enumerate() {
        s.id = format!("{}-{}", s.id, i);
    }
    out
}

/// The length of the shortest start that the whole list repeats: 2 for A B A B, 3 for A A B.
fn period<T>(list: &[T], same: impl Fn(&T, &T) -> bool) -> usize {
    (1..list.len())
        .find(|p| list.len() % p == 0 && (*p..list.len()).all(|i| same(&list[i], &list[i - p])))
        .unwrap_or(list.len())
}

fn text_item(kind: ServiceItemKind, title: &str, data: &[Value], subtitle: Option<String>, section: SectionType) -> ServiceItem {
    let slides = data
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let raw = d["raw_slide"].as_str().unwrap_or("").to_string();
            let tag = d["verseTag"].as_str().map(String::from).unwrap_or_else(|| (i + 1).to_string());
            let section_type = if section == SectionType::Verse {
                SectionType::from_openlp_type(&tag.chars().next().unwrap_or('v').to_string())
            } else {
                section
            };
            Slide {
                id: format!("osz-{}-{}", uuid::Uuid::new_v4(), i),
                tag,
                openlp_key: None,
                section_type,
                text: strip_chords(&raw),
                raw_text: raw,
                footer: Some(title.to_string()),
                verse_ref: None,
                bible_meta: None,
                second_text: None,
                image: None,
            }
        })
        .collect();
    ServiceItem {
        id: uuid::Uuid::new_v4().to_string(),
        kind,
        title: title.to_string(),
        subtitle,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn data(slides: &[(&str, &str)]) -> Vec<Value> {
        slides.iter().map(|(tag, raw)| json!({ "verseTag": tag, "raw_slide": raw })).collect()
    }

    /// The song as the library has it, opened from a service file with `saved` in it.
    fn opened(library: &[(&str, &str)], saved: &[(&str, &str)]) -> String {
        let local = text_item(ServiceItemKind::Song, "Песен", &data(library), None, SectionType::Verse);
        let slides = rebuild_song_slides(&local, &data(saved));
        let ids: std::collections::HashSet<&str> = slides.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), slides.len(), "every slide has its own id");
        slides.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_verse_on_several_slides_comes_back_whole() {
        let song = [("V1", "a"), ("V1", "b"), ("C1", "x"), ("C1", "y"), ("V2", "c"), ("C1", "x"), ("C1", "y")];
        assert_eq!(opened(&song, &song), "a b x y c x y");
        // Another order than the library's (an arrangement), and the chorus twice in a row.
        assert_eq!(opened(&song, &[("C1", "x"), ("C1", "y"), ("C1", "x"), ("C1", "y"), ("V1", "a"), ("V1", "b")]), "x y x y a b");
        let twice = [("C1", "x"), ("C1", "y"), ("C1", "x"), ("C1", "y")];
        assert_eq!(opened(&twice, &twice), "x y x y");
        assert_eq!(opened(&twice, &twice[..2]), "x y");
        // The same words on two slides of a verse.
        let same = [("C1", "x"), ("C1", "x"), ("C1", "y"), ("V1", "a")];
        assert_eq!(opened(&same, &same), "x x y a");
        // Two verses by the same name.
        let named = [("V1", "a"), ("V2", "b"), ("V1", "c"), ("V1", "d")];
        assert_eq!(opened(&named, &named), "a b c d");
        // One slide per verse, as always.
        assert_eq!(opened(&[("V1", "a"), ("C1", "x")], &[("V1", "a"), ("C1", "x"), ("C1", "x")]), "a x x");
    }

    #[test]
    fn a_song_edited_since_the_service_was_saved_keeps_its_order_with_the_words_of_now() {
        let song = [("V1", "a"), ("V1", "b"), ("C1", "x")];
        assert_eq!(opened(&song, &[("C1", "old"), ("V1", "old a"), ("V1", "old b"), ("C1", "old")]), "x a b x");
        // Split into two slides since, or saved by OpenLP as one entry.
        assert_eq!(opened(&song, &[("V1", "a b"), ("C1", "x")]), "a b x");
        assert_eq!(opened(&song, &[("V1", "a b"), ("V1", "a b")]), "a b a b");
        // Two slides made into one since.
        assert_eq!(opened(&[("V1", "ab"), ("C1", "x")], &[("V1", "a"), ("V1", "b"), ("C1", "x")]), "ab x");
        assert_eq!(opened(&[("C1", "xx"), ("C1", "xx"), ("C1", "y")], &[("C1", "old"), ("C1", "old"), ("C1", "end")]), "xx xx y");
        // A verse the song no longer has: the song as it is.
        assert_eq!(opened(&song, &[("B1", "z"), ("C1", "x")]), "a b x");
    }

    #[test]
    fn of_two_songs_by_one_name_the_one_with_the_saved_words_opens() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("songs")).unwrap();
        rusqlite::Connection::open(dir.path().join("songs/songs.sqlite"))
            .unwrap()
            .execute_batch(crate::db::songs::store_tests::SCHEMA_V8)
            .unwrap();
        let db = Database::open(dir.path().to_path_buf()).unwrap();
        let mut twin = crate::db::songs::store_tests::song("Песен", &[]);
        twin.verses[0].text = "Други думи".into();
        let songs = [crate::db::songs::store_tests::song("Песен", &[]), twin];
        let ids: Vec<i64> = db.songs.import_songs(&songs).unwrap().into_iter().map(|r| r.unwrap()).collect();
        let opened = |raw: &str| library_song(&db, "песен@", "", &data(&[("V1", raw)])).unwrap().source_id;
        assert_eq!(opened("Песен ред"), Some(ids[0]));
        assert_eq!(opened("Други думи"), Some(ids[1]));
        assert_eq!(opened("редактирани"), Some(ids[0]), "neither: the first, as before");
        assert!(library_song(&db, "няма@", "", &[]).is_none());
    }
}
