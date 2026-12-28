//! Service templates: a service kept under a name, to start new ones from (File > Save as
//! Template, New from Template).
//!
//! Each is an ordinary `.osz` in the Data folder (`openworship_service_templates/<name>.osz`), so
//! backups hold them, and OpenLP can open one too. A song's header also says which library song it is and what was
//! changed about it for the service: a new service gets the song as it is in the library today.
//!
//! Only the console on this computer reaches these routes: a template replaces the whole
//! service and its files lie on this computer, neither of which a phone needs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use axum::{
    Json, Router,
    extract::{ConnectInfo, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::Database;
use crate::model::{AppSettings, ServiceItem, Slide};
use crate::state::AppState;

type ApiError = (StatusCode, String);
type Peer = ConnectInfo<std::net::SocketAddr>;

/// Our key in a song's header; OpenLP ignores it.
const SONG_KEY: &str = "openworship_template_song";
const MAX_NAME: usize = 80;

/// One change to the folder at a time.
static FOLDER: crate::sync::Mutex<()> = crate::sync::Mutex::new(());

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/service-templates", get(list_templates).post(save_template))
        .route("/api/service-templates/open", post(open_template))
        .route("/api/service-templates/rename", post(rename_template))
        .route("/api/service-templates/delete", post(delete_template))
}

/// The templates' folder in the Data folder.
pub const DIR_NAME: &str = "openworship_service_templates";

fn folder(state: &AppState) -> PathBuf {
    state.db.data_dir.join(DIR_NAME)
}

// --- The folder ---

/// A name as a file name on Windows, macOS and Linux: no separators, no "..", nothing Windows
/// keeps for itself. None when nothing is left of it.
pub(crate) fn clean_name(raw: &str) -> Option<String> {
    let spaced: String = raw
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c })
        .collect();
    let words = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = words.trim_start_matches(['.', ' ']).chars().take(MAX_NAME).collect();
    let name = cut.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return None;
    }
    // CON, NUL, COM1... name devices on Windows, whatever comes after a dot.
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    Some(if device { format!("_{name}") } else { name.to_string() })
}

/// The templates in the folder by name, in alphabetical order.
fn templates(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osz")) && p.is_file())
        .filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), p)))
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found
}

/// A template's file, looked up in the folder's list: a path is never made from what was asked.
/// Names that differ only in upper and lower case are one file on Windows and macOS.
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    let wanted = name.to_lowercase();
    templates(dir).into_iter().find(|(n, _)| n.to_lowercase() == wanted).map(|(_, p)| p)
}

// --- Writing and reading one ---

/// The verse a song slide shows ("v1"); None for the title slide.
fn verse(slide: &Slide) -> Option<&str> {
    slide.openlp_key.as_deref()
}

fn sung(slides: &[Slide]) -> Vec<&str> {
    slides.iter().filter_map(verse).collect()
}

/// The order the item sings the song's verses in, as an OpenLP verse order ("v1 c1 v2"), when it
/// isn't the library's own (a Planning Center arrangement).
fn own_order(db: &Database, item: &ServiceItem, song: &ServiceItem) -> Option<String> {
    let mine = sung(&item.slides);
    if mine.is_empty() || mine == sung(&song.slides) {
        return None;
    }
    // How many slides each verse has.
    let mut each: Vec<&str> = Vec::new();
    for v in &mine {
        if !each.contains(v) {
            each.push(v);
        }
    }
    let once = db.songs.get_service_item_with_order(song.source_id?, Some(&each.join(" "))).ok().flatten()?;
    let mut order = Vec::new();
    let mut left = mine.as_slice();
    while let Some(v) = left.first() {
        let n = once.slides.iter().filter(|s| verse(s) == Some(*v)).count();
        if n == 0 || left.len() < n || left[..n].iter().any(|t| t != v) {
            return None;
        }
        order.push(*v);
        left = &left[n..];
    }
    Some(order.join(" "))
}

fn library_song(db: &Database, id: i64, settings: &AppSettings) -> Option<ServiceItem> {
    db.songs.get_service_item_with_opts(id, settings.song_add_first_slide, &settings.ccli_number).ok().flatten()
}

/// Which library song this is, and its order and theme where the service had its own.
fn add_song_link(db: &Database, settings: &AppSettings, item: &ServiceItem, header: &mut Value) {
    let Some(song) = item.source_id.and_then(|id| library_song(db, id, settings)) else { return };
    let mut link = json!({ "id": song.source_id });
    // (Words of its own are for one service: neither they nor the order they were put in.)
    if let Some(order) = own_order(db, item, &song).filter(|_| !item.own_words) {
        link["order"] = json!(order);
    }
    if item.theme_name != song.theme_name {
        link["theme"] = json!(item.theme_name);
    }
    header[SONG_KEY] = link;
}

/// The library song for a song in a template, as it is now: the one with its number when that
/// still is this song (the title is the same, or at least half its verses are: numbers mean
/// nothing after the library was replaced), else one with its title and authors.
fn fresh_song(db: &Database, settings: &AppSettings, header: &Value) -> Option<ServiceItem> {
    let link = &header[SONG_KEY];
    let title = header["data"]["title"].as_str().unwrap_or("");
    let same_title = |id: i64| db.songs.service_file_info(id).ok().flatten().is_some_and(|i| i.search_title == title);
    let stored_xml = header["xml_version"].as_str().unwrap_or("");
    let same_words = |song: &ServiceItem| {
        let stored = crate::songimport::openlyrics::parse_service_xml(stored_xml).ok().flatten();
        stored.is_some_and(|s| {
            let same = s.verses.iter().filter(|v| {
                let words = plain(&v.text);
                !words.is_empty()
                    && song.slides.chunk_by(|a, b| verse(a) == verse(b)).any(|now| {
                        // Sung twice in a row: the words come twice too.
                        plain(&now.iter().map(|s| s.raw_text.as_str()).collect::<Vec<_>>().join("\n")).starts_with(&words)
                    })
            });
            // Not just one: many songs have an "Alleluia" in common.
            same.count() * 2 >= s.verses.len().max(1)
        })
    };
    let mut song = link["id"]
        .as_i64()
        .and_then(|id| library_song(db, id, settings).filter(|song| same_title(id) || same_words(song)))
        .or_else(|| {
            let authors = header["data"]["authors"].as_str().unwrap_or("");
            // Of several (two songs by one name) the one with the saved words, else the first.
            let ids = db.songs.find_for_service(title, authors).ok()?;
            let mut songs = ids.into_iter().filter_map(|id| library_song(db, id, settings));
            let first = songs.next()?;
            if same_words(&first) { Some(first) } else { Some(songs.find(|s| same_words(s)).unwrap_or(first)) }
        })?;
    if let Some(order) = link["order"].as_str() {
        let ordered = song.source_id.and_then(|id| {
            db.songs.get_service_item_with_order_opts(id, Some(order), settings.song_add_first_slide, &settings.ccli_number).ok().flatten()
        });
        // Only while the song still has every verse of it.
        if let Some(o) = ordered.filter(|o| order.split(' ').all(|v| sung(&o.slides).contains(&v))) {
            song.slides = o.slides;
        }
    }
    if let Some(theme) = link.get("theme") {
        song.theme_name = theme.as_str().map(String::from);
    }
    Some(song)
}

/// The words alone, to compare verses: no chords, tags, split marks or line breaks.
fn plain(raw: &str) -> String {
    let raw = raw.replace(crate::xml::FORCED_SPLIT, "\n").replace(crate::xml::OPTIONAL_SPLIT, "\n");
    crate::xml::remove_format_tags(&crate::xml::strip_chords(&raw)).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Write the template in one step. Returns the titles of items whose files are gone.
fn write_template(db: &Database, settings: &AppSettings, items: &[ServiceItem], dir: &Path, name: &str) -> Result<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    let path = find(dir, name).unwrap_or_else(|| dir.join(format!("{name}.osz")));
    let part = dir.join(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let written = (|| {
        let out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        let (out, skipped) = crate::osz::export_with(db, items, None, out, &|item, header| add_song_link(db, settings, item, header))?;
        let file = out.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        drop(file);
        crate::atomic::rename_retrying(&part, &path)?;
        crate::atomic::sync_dir(dir);
        Ok(skipped)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

fn read_template(state: &AppState, path: &Path) -> Result<crate::osz::ImportedService> {
    let settings = state.get_settings();
    let metrics = state.bible_box_metrics();
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let fresh = |header: &Value| fresh_song(&state.db, &settings, header);
    crate::osz::import_with(&state.db, file, settings.bible_layout_style, &metrics, false, true, Some(&fresh))
}

// --- Routes ---

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)?
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn gone(name: &str) -> ApiError {
    (StatusCode::NOT_FOUND, format!("There is no template \"{name}\""))
}

fn wanted_name(raw: &str) -> Result<String, ApiError> {
    clean_name(raw).ok_or_else(|| (StatusCode::BAD_REQUEST, "The template needs a name".into()))
}

#[derive(Serialize)]
struct TemplateInfo {
    name: String,
}

async fn list_templates(State(state): State<Arc<AppState>>, ConnectInfo(addr): Peer) -> Result<Json<Vec<TemplateInfo>>, ApiError> {
    crate::api::local_only(&addr)?;
    let list = blocking(move || Ok(templates(&folder(&state)))).await?;
    Ok(Json(list.into_iter().map(|(name, _)| TemplateInfo { name }).collect()))
}

#[derive(Deserialize)]
struct SaveReq {
    name: String,
    /// Put it in place of the template that has this name.
    #[serde(default)]
    replace: bool,
}

/// The service as a template. The service itself stays as unsaved as it was.
async fn save_template(State(state): State<Arc<AppState>>, ConnectInfo(addr): Peer, Json(req): Json<SaveReq>) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let name = wanted_name(&req.name)?;
    let items = state.snapshot().service;
    if items.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "The service is empty".into()));
    }
    blocking(move || {
        let _one = FOLDER.lock().unwrap();
        let dir = folder(&state);
        if !req.replace && find(&dir, &name).is_some() {
            return Err((StatusCode::CONFLICT, format!("There already is a template \"{name}\"")));
        }
        let skipped = write_template(&state.db, &state.get_settings(), &items, &dir, &name).map_err(internal)?;
        Ok(Json(json!({ "name": name, "skipped": skipped })))
    })
    .await
}

#[derive(Deserialize)]
struct NameReq {
    name: String,
}

/// A new service from a template: unsaved, in no file.
async fn open_template(State(state): State<Arc<AppState>>, ConnectInfo(addr): Peer, Json(req): Json<NameReq>) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let st = Arc::clone(&state);
    let made = blocking(move || {
        let path = find(&folder(&st), &req.name).ok_or_else(|| gone(&req.name))?;
        read_template(&st, &path).map_err(internal)
    })
    .await?;
    let count = made.items.len();
    state.service_from_template(made.items);
    Ok(Json(json!({ "imported": count, "skipped": made.skipped })))
}

#[derive(Deserialize)]
struct RenameReq {
    name: String,
    to: String,
}

async fn rename_template(State(state): State<Arc<AppState>>, ConnectInfo(addr): Peer, Json(req): Json<RenameReq>) -> Result<Json<TemplateInfo>, ApiError> {
    crate::api::local_only(&addr)?;
    let to = wanted_name(&req.to)?;
    blocking(move || {
        let _one = FOLDER.lock().unwrap();
        let dir = folder(&state);
        let from = find(&dir, &req.name).ok_or_else(|| gone(&req.name))?;
        if find(&dir, &to).is_some_and(|other| other != from) {
            return Err((StatusCode::CONFLICT, format!("There already is a template \"{to}\"")));
        }
        crate::atomic::rename_retrying(&from, &dir.join(format!("{to}.osz"))).map_err(internal)?;
        Ok(Json(TemplateInfo { name: to }))
    })
    .await
}

async fn delete_template(State(state): State<Arc<AppState>>, ConnectInfo(addr): Peer, Json(req): Json<NameReq>) -> Result<StatusCode, ApiError> {
    crate::api::local_only(&addr)?;
    blocking(move || {
        let _one = FOLDER.lock().unwrap();
        let path = find(&folder(&state), &req.name).ok_or_else(|| gone(&req.name))?;
        std::fs::remove_file(path).map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extras_tests::{Env, env, phone_logged_in, send};
    use crate::model::{AutoPlay, AutoPlayMode, PlayChoices, ServiceItemKind};

    const LOCAL: [u8; 4] = [127, 0, 0, 1];
    const LAN: [u8; 4] = [192, 168, 1, 50];

    fn edit(e: &Env, sql: &str) {
        rusqlite::Connection::open(e.data.join("songs/songs.sqlite")).unwrap().execute_batch(sql).unwrap();
    }

    fn song(e: &Env, id: i64) -> ServiceItem {
        library_song(&e.state.db, id, &e.state.get_settings()).unwrap()
    }

    /// Save `items` as a template and make a service from it, with `between` in the library
    /// in the meantime.
    fn round_trip(e: &Env, items: &[ServiceItem], between: impl FnOnce()) -> Vec<ServiceItem> {
        let dir = tempfile::tempdir().unwrap();
        let settings = e.state.get_settings();
        assert!(write_template(&e.state.db, &settings, items, dir.path(), "t").unwrap().is_empty());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "nothing left over");
        between();
        read_template(&e.state, &find(dir.path(), "T").unwrap()).unwrap().items
    }

    fn texts(item: &ServiceItem) -> Vec<&str> {
        item.slides.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn names_never_lead_out_of_the_folder() {
        for (raw, clean) in [
            ("Неделя  сутрин", "Неделя сутрин"),
            ("../../etc/passwd", "etc passwd"),
            ("..\\..\\x", "x"),
            ("C:\\Windows\\x", "C Windows x"),
            ("/abs", "abs"),
            (".hidden", "hidden"),
            ("a. . ", "a"),
            ("line\nbreak\0", "line break"),
            ("con", "_con"),
            ("LPT1.x", "_LPT1.x"),
            ("Console", "Console"),
        ] {
            assert_eq!(clean_name(raw).as_deref(), Some(clean), "{raw:?}");
        }
        for nothing in ["", "  ", "..", "/", "...///", "\u{0}"] {
            assert_eq!(clean_name(nothing), None, "{nothing:?}");
        }
        assert_eq!(clean_name(&"ж".repeat(500)).unwrap().chars().count(), MAX_NAME);
        // What is asked for is only compared with the names that are there.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("in");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(dir.path().join("out.osz"), "x").unwrap();
        std::fs::write(sub.join("A.osz"), "x").unwrap();
        std::fs::write(sub.join(".half.osz"), "x").unwrap();
        std::fs::write(sub.join("other.txt"), "x").unwrap();
        assert_eq!(find(&sub, "../out"), None);
        assert_eq!(templates(&sub).len(), 1);
        assert!(find(&sub, "a").is_some());
    }

    #[test]
    fn items_come_back_as_they_were() {
        let e = env();
        let mut s = song(&e, 336);
        s.notes = "Тихо".into();
        s.theme_name = Some("Син".into());
        s.auto_play = AutoPlay { mode: AutoPlayMode::Loop, interval_secs: 7 };
        let mut custom = e.state.db.custom.get_service_item(5).unwrap().unwrap();
        custom.notes = "Поздрав".into();
        let film = e._dir.path().join("film.mp4");
        std::fs::write(&film, b"x").unwrap();
        let mut video = custom.clone();
        (video.kind, video.source_id, video.media_path) = (ServiceItemKind::Media, None, Some(film.to_string_lossy().into_owned()));
        video.play = PlayChoices { audio_only: true, repeat: true };
        let back = round_trip(&e, &[s.clone(), custom.clone(), video.clone()], || {});
        assert_eq!(back.len(), 3);
        assert_eq!((back[2].play, &back[2].media_path), (video.play, &video.media_path));
        assert_ne!(back[0].id, s.id, "a new item, not the same one twice");
        for (b, was) in back.iter().zip([&s, &custom]) {
            assert_eq!((&b.title, &b.notes, &b.theme_name, &b.auto_play), (&was.title, &was.notes, &was.theme_name, &was.auto_play));
            assert_eq!((texts(b), b.source_id), (texts(was), was.source_id));
        }
    }

    #[test]
    fn songs_are_taken_as_they_are_in_the_library_now() {
        let e = env();
        // Title, words and theme corrected since: all three are the library's.
        let back = round_trip(&e, &[song(&e, 336)], || {
            edit(&e, "UPDATE songs SET title = 'Поправена', search_title = 'поправена@', theme_name = 'Нова',
                      lyrics = replace(lyrics, 'Припев', 'Припев, поправен') WHERE id = 336");
        });
        assert_eq!((back[0].title.as_str(), back[0].theme_name.as_deref()), ("Поправена", Some("Нова")));
        assert_eq!(texts(&back[0]), ["Първи куплет", "Припев, поправен", "Втори куплет", "Припев, поправен"]);

        // The number belongs to another song now (another library): the song by its title, else
        // as stored, never the other song.
        let e = env();
        let back = round_trip(&e, &[song(&e, 336)], || {
            edit(&e, "UPDATE songs SET title = 'Друга', search_title = 'друга@', lyrics = '<song><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Съвсем друго]]></verse></lyrics></song>' WHERE id = 336");
        });
        assert_eq!((back[0].title.as_str(), back[0].source_id), ("79-mrazen-i-syden", None));
        assert_eq!(texts(&back[0]), ["Първи куплет", "Припев", "Втори куплет", "Припев"]);
    }

    #[test]
    fn of_two_songs_by_one_name_the_one_with_the_saved_words_comes_back() {
        let e = env();
        let back = round_trip(&e, &[song(&e, 336)], || {
            // Another library: the song has another number, and one by its name comes before it.
            edit(&e, "CREATE TEMP TABLE twin AS SELECT * FROM songs WHERE id = 336;
                      UPDATE twin SET id = 5, lyrics = '<song><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Съвсем друго]]></verse></lyrics></song>';
                      UPDATE songs SET id = 400 WHERE id = 336;
                      INSERT INTO songs SELECT * FROM twin;");
        });
        assert_eq!(back[0].source_id, Some(400));
        assert_eq!(texts(&back[0]), ["Първи куплет", "Припев", "Втори куплет", "Припев"]);
    }

    #[test]
    fn a_song_deleted_since_comes_as_stored_and_is_not_added_again() {
        let e = env();
        edit(&e, "UPDATE songs SET copyright = 'Public domain' WHERE id = 336");
        let back = round_trip(&e, &[song(&e, 336)], || edit(&e, "DELETE FROM songs WHERE id = 336"));
        assert_eq!((back[0].kind, back[0].source_id), (ServiceItemKind::Song, None));
        assert_eq!(texts(&back[0]), ["Първи куплет", "Припев", "Втори куплет", "Припев"]);
        assert_eq!(back[0].slides[0].footer.as_deref(), Some("Public domain"));
        assert!(e.state.db.songs.get_service_item(336).unwrap().is_none());
    }

    #[test]
    fn an_arrangement_of_its_own_is_kept_and_a_split_verse_keeps_both_halves() {
        let e = env();
        edit(&e, "UPDATE songs SET lyrics = replace(lyrics, 'Първи куплет', 'Първи' || char(10) || '[--}{--]' || char(10) || 'куплет') WHERE id = 336");
        let arranged = |order| e.state.db.songs.get_service_item_with_order(336, Some(order)).unwrap().unwrap();
        let item = arranged("c1 v1 v1");
        assert_eq!(texts(&item), ["Припев", "Първи", "куплет", "Първи", "куплет"]);
        let fix = || edit(&e, "UPDATE songs SET lyrics = replace(lyrics, 'Припев', 'Рефрен') WHERE id = 336");
        let back = round_trip(&e, &[item, song(&e, 336)], fix);
        assert_eq!(texts(&back[0]), ["Рефрен", "Първи", "куплет", "Първи", "куплет"]);
        assert_eq!(texts(&back[1]), ["Първи", "куплет", "Рефрен", "Втори куплет", "Рефрен"]);
        // A verse of the arrangement is gone from the library: the library's own order.
        let back = round_trip(&e, &[arranged("v2 v1")], || {
            edit(&e, "UPDATE songs SET lyrics = replace(lyrics, 'type=\"v\" label=\"2\"', 'type=\"b\" label=\"1\"'), verse_order = '' WHERE id = 336");
        });
        assert_eq!(texts(&back[0]), ["Първи", "куплет", "Рефрен", "Втори куплет"]);
    }

    #[tokio::test]
    async fn a_new_service_from_a_template_is_unsaved_and_can_be_undone() {
        let e = env();
        let name = format!("Неделя {}", uuid::Uuid::new_v4());
        let post = async |uri: &str, body: Value| send(&e, LOCAL, "POST", uri, None, Some(body)).await;
        assert_eq!(post("/api/service-templates", json!({ "name": name })).await.status, StatusCode::BAD_REQUEST, "nothing in it");
        e.state.service_add(song(&e, 336));
        assert_eq!(post("/api/service-templates", json!({ "name": name })).await.status, StatusCode::OK);
        assert!(e.state.snapshot().service_modified, "a template is not a saved service");
        assert_eq!(post("/api/service-templates", json!({ "name": name.to_uppercase() })).await.status, StatusCode::CONFLICT);
        assert_eq!(post("/api/service-templates", json!({ "name": name, "replace": true })).await.status, StatusCode::OK);

        e.state.service_clear();
        e.state.service_add(song(&e, 12));
        e.state.mark_service_saved();
        assert_eq!(post("/api/service-templates/open", json!({ "name": name })).await.json()["imported"], 1);
        let snap = e.state.snapshot();
        assert_eq!((snap.service[0].source_id, snap.service_modified), (Some(336), true));
        assert!(e.state.recent_services().is_empty(), "its file is nobody's service file");
        let snap = e.state.service_undo(false);
        assert_eq!((snap.service[0].source_id, snap.service_modified), (Some(12), false));

        let new = format!("{name} 2");
        assert_eq!(post("/api/service-templates/rename", json!({ "name": name, "to": "/.." })).await.status, StatusCode::BAD_REQUEST);
        assert_eq!(post("/api/service-templates/rename", json!({ "name": name, "to": new })).await.json()["name"], json!(new));
        assert_eq!(post("/api/service-templates/open", json!({ "name": name })).await.status, StatusCode::NOT_FOUND);
        let names = send(&e, LOCAL, "GET", "/api/service-templates", None, None).await.json();
        assert!(names.as_array().unwrap().contains(&json!({ "name": new })));
        assert_eq!(post("/api/service-templates/delete", json!({ "name": new })).await.status, StatusCode::NO_CONTENT);
        assert_eq!(post("/api/service-templates/delete", json!({ "name": new })).await.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn templates_are_for_the_console_on_this_computer() {
        let e = env();
        e.state.service_add(song(&e, 336));
        let cookie = phone_logged_in(&e).await;
        for (method, uri) in [
            ("GET", "/api/service-templates"),
            ("POST", "/api/service-templates"),
            ("POST", "/api/service-templates/open"),
            ("POST", "/api/service-templates/rename"),
            ("POST", "/api/service-templates/delete"),
        ] {
            let body = (method == "POST").then(|| json!({ "name": "x", "to": "y" }));
            let r = send(&e, LAN, method, uri, Some(&cookie), body).await;
            assert_eq!(r.status, StatusCode::FORBIDDEN, "{method} {uri}");
        }
    }
}
