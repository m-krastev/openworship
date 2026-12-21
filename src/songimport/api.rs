//! HTTP side of the song import wizard (File > Import > Songs):
//! - `POST /api/songs/import/pick`    show the system file/folder dialog (this computer only)
//! - `POST /api/songs/import/preview` read the chosen paths, report songs, duplicates and errors
//! - `POST /api/songs/import/upload`  the same for one file sent by the browser (other devices)
//! - `POST /api/songs/import/commit`  write the songs the operator kept to OpenLP's songs.sqlite

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{ConnectInfo, DefaultBodyLimit, Query, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::dupes::{Candidate, Index};
use super::{FileResult, Format, ImportedSong, expand_sources, read_sources, text};
use crate::db::songs::song_lyrics_and_search;
use crate::state::AppState;

type ApiError = (StatusCode, String);

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/songs/import/pick", post(pick))
        .route("/api/songs/import/preview", post(preview))
        .route("/api/songs/import/upload", post(upload).layer(DefaultBodyLimit::max(256 * 1024 * 1024)))
        // A big EasyWorship library comes back as a few MB of JSON.
        .route("/api/songs/import/commit", post(commit).layer(DefaultBodyLimit::max(256 * 1024 * 1024)))
}

#[derive(Deserialize)]
struct PickReq {
    format: Format,
    #[serde(default)]
    folder: bool,
}

async fn pick(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<PickReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr).map_err(|(s, _)| (s, "Files can only be picked on the computer running OpenWorship".into()))?;
    let bg = state.get_settings().language == "bg";
    let folder = req.folder || req.format.wants_folder();
    let title = match (bg, folder) {
        (true, true) => "Изберете папка за внасяне на песни",
        (true, false) => "Изберете файлове с песни",
        (false, true) => "Select a folder to import songs from",
        (false, false) => "Select song files",
    };
    let label = if bg { "Файлове с песни" } else { "Song files" };
    let paths = crate::file_picker::pick_paths(title, label, req.format.extensions(), folder)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "paths": paths })))
}

#[derive(Deserialize)]
struct PreviewReq {
    format: Format,
    paths: Vec<String>,
    #[serde(default)]
    codepage: Option<String>,
}

#[derive(Serialize)]
struct DuplicateOf {
    /// Library song id; None when it duplicates a song earlier in this import.
    id: Option<i64>,
    title: String,
}

#[derive(Serialize)]
struct SongPreview {
    song: ImportedSong,
    duplicate_of: Option<DuplicateOf>,
    first_line: String,
}

#[derive(Serialize)]
struct FilePreview {
    file: String,
    songs: Vec<SongPreview>,
    errors: Vec<String>,
}

fn codepage_or_default(state: &AppState, cp: Option<String>) -> String {
    match cp.filter(|c| text::is_supported(c)) {
        Some(c) => c,
        // OpenLP suggests CP-1252; a Bulgarian church's old files are far more likely CP-1251.
        None => if state.get_settings().language == "bg" { "cp1251".into() } else { "cp1252".into() },
    }
}

/// Add duplicate information: against the library, then against songs earlier in this batch.
fn annotate(state: &AppState, files: Vec<FileResult>) -> Vec<FilePreview> {
    let mut library = Index::default();
    for k in state.db.songs.import_keys().unwrap_or_default() {
        library.add(Candidate::new(Some(k.id), &k.title, &k.alternate_title, &k.search_lyrics));
    }
    let mut batch = Index::default();
    files
        .into_iter()
        .map(|f| FilePreview {
            file: f.file,
            errors: f.errors,
            songs: f
                .songs
                .into_iter()
                .map(|song| {
                    let (_, search_lyrics) = song_lyrics_and_search(&song);
                    let c = Candidate::new(None, &song.title, song.alternate_title.as_deref().unwrap_or(""), &search_lyrics);
                    let duplicate_of = library
                        .find(&c)
                        .or_else(|| batch.find(&c))
                        .map(|d| DuplicateOf { id: d.id, title: d.title.clone() });
                    let first_line = song
                        .verses
                        .iter()
                        .flat_map(|v| v.text.lines())
                        .map(|l| crate::xml::strip_chords(l).trim().to_string())
                        .find(|l| !l.is_empty())
                        .unwrap_or_default();
                    batch.add(c);
                    SongPreview { song, duplicate_of, first_line }
                })
                .collect(),
        })
        .collect()
}

/// Read files and folders by path: only for the computer running OpenWorship (paths come from
/// its own file dialog; from another device they would read any file here). Other devices
/// send the file itself to `upload`.
async fn preview(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<PreviewReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let codepage = codepage_or_default(&state, req.codepage);
    let st = Arc::clone(&state);
    let cp = codepage.clone();
    let files = tokio::task::spawn_blocking(move || {
        let paths = expand_sources(req.format, &req.paths);
        let files = read_sources(req.format, &paths, &cp);
        annotate(&st, files)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "files": files, "codepage": codepage })))
}

#[derive(Deserialize)]
struct UploadQuery {
    format: Format,
    name: String,
    #[serde(default)]
    codepage: Option<String>,
}

/// One file sent by the browser (a console on another device can't use the system dialog).
async fn upload(
    State(state): State<Arc<AppState>>,
    Query(q): Query<UploadQuery>,
    req: axum::extract::Request,
) -> Result<Json<Value>, ApiError> {
    if q.format.wants_folder() {
        return Err((StatusCode::BAD_REQUEST, "This format needs a folder on the computer running OpenWorship".into()));
    }
    let codepage = codepage_or_default(&state, q.codepage);
    // Keep only the file name: the browser's name must not choose where we write.
    let name = upload_file_name(&q.name);
    // The body goes straight to the temporary file as it arrives, not into memory.
    let dir = std::env::temp_dir().join(format!("openworship-import-{}", uuid::Uuid::new_v4()));
    let path: PathBuf = dir.join(&name);
    let saved = match tokio::fs::create_dir_all(&dir).await {
        Ok(()) => crate::streaming::body_to_path(req, &path).await,
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    };
    if let Err(e) = saved {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return Err(e);
    }
    let st = Arc::clone(&state);
    let cp = codepage.clone();
    let files = tokio::task::spawn_blocking(move || {
        let mut files = read_sources(q.format, std::slice::from_ref(&path), &cp);
        let _ = std::fs::remove_dir_all(&dir);
        for f in &mut files {
            f.file = name.clone();
        }
        annotate(&st, files)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "files": files, "codepage": codepage })))
}

/// The browser's file name, made safe to create in a temporary folder on any system: no folder
/// part, no characters Windows refuses (or control characters such as NUL), and not a Windows
/// device name ("CON.txt" would open the console). The extension stays: it picks the format
/// (CCLI .usr / .txt, Word .docx) and ProPresenter takes the title from the name.
fn upload_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("song");
    let name: String = base.chars().filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    let name = name.trim_end_matches(['.', ' ']).to_string();
    let stem = name.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if name.trim().is_empty() || name.starts_with('.') || device {
        format!("song-{name}")
    } else {
        name
    }
}

#[derive(Deserialize)]
struct CommitReq {
    songs: Vec<ImportedSong>,
}

async fn commit(State(state): State<Arc<AppState>>, Json(mut req): Json<CommitReq>) -> Result<Json<Value>, ApiError> {
    if state.get_settings().ignore_chords_on_import {
        for song in &mut req.songs {
            song.raw_lyrics = None;
            for v in &mut song.verses {
                v.text = crate::xml::strip_chords(&v.text);
            }
        }
    }
    let st = Arc::clone(&state);
    let titles: Vec<String> = req.songs.iter().map(|s| s.title.clone()).collect();
    let results = tokio::task::spawn_blocking(move || st.db.songs.import_songs(&req.songs))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let list: Vec<Value> = titles
        .iter()
        .zip(&results)
        .map(|(t, r)| match r {
            Ok(id) => json!({ "title": t, "id": id }),
            Err(e) => json!({ "title": t, "error": e }),
        })
        .collect();
    let imported = results.iter().filter(|r| r.is_ok()).count();
    tracing::info!("Song import: {imported} of {} songs written to songs.sqlite", results.len());
    Ok(Json(json!({ "results": list, "imported": imported, "song_count": state.db.songs.count() })))
}

#[cfg(test)]
mod tests {
    use super::upload_file_name;

    #[test]
    fn upload_names_are_safe_file_names() {
        assert_eq!(upload_file_name("Песен 12.cho"), "Песен 12.cho");
        assert_eq!(upload_file_name("../../etc/passwd"), "passwd");
        assert_eq!(upload_file_name("C:\\Users\\x\\Song.pro6"), "Song.pro6");
        assert_eq!(upload_file_name("a\0b.usr"), "ab.usr");
        assert_eq!(upload_file_name("con.txt"), "song-con.txt");
        assert_eq!(upload_file_name("COM1.usr"), "song-COM1.usr");
        assert_eq!(upload_file_name("Comfort.txt"), "Comfort.txt");
        assert_eq!(upload_file_name(".."), "song-");
        assert_eq!(upload_file_name("x.txt. "), "x.txt");
    }
}
