//! HTTP routes for the Images, Presentations and media libraries (OpenLP's Images, Presentations
//! and Media plugins), right-sized pictures, and the per-item "Auto play slides" setting. The
//! libraries share one schema and one set of handlers (`K` = IMAGES, PRESENTATIONS or MEDIA).

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

use crate::model::{AppSnapshot, AutoPlay, PlayChoices, ServiceItem, ServiceItemKind};
use crate::state::AppState;
use crate::texts::text;

type ApiError = (StatusCode, String);

fn internal(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

const IMAGES: u8 = 0;
const PRESENTATIONS: u8 = 1;
const MEDIA: u8 = 2;

fn library<const K: u8>(state: &AppState) -> &crate::db::library::FolderLibrary {
    match K {
        IMAGES => &state.db.images,
        PRESENTATIONS => &state.db.presentations,
        _ => &state.db.media,
    }
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/images", get(lib_tree::<IMAGES>))
        .route("/api/images/pick", post(lib_pick::<IMAGES>))
        .route("/api/images/add", post(lib_add::<IMAGES>))
        .route("/api/images/item", post(images_item))
        .route("/api/images/move", post(lib_move::<IMAGES>))
        .route("/api/images/delete", post(lib_delete::<IMAGES>))
        .route("/api/images/folders", post(lib_add_folder::<IMAGES>))
        .route("/api/images/folders/{id}", put(lib_rename_folder::<IMAGES>).delete(lib_delete_folder::<IMAGES>))
        .route("/api/images/{id}/thumb", get(image_thumb))
        .route("/api/presentations", get(lib_tree::<PRESENTATIONS>))
        .route("/api/presentations/status", get(presentations_status))
        .route("/api/presentations/pick", post(lib_pick::<PRESENTATIONS>))
        .route("/api/presentations/add", post(lib_add::<PRESENTATIONS>))
        .route("/api/presentations/item", post(presentations_item))
        .route("/api/presentations/move", post(lib_move::<PRESENTATIONS>))
        .route("/api/presentations/delete", post(lib_delete::<PRESENTATIONS>))
        .route("/api/presentations/folders", post(lib_add_folder::<PRESENTATIONS>))
        .route(
            "/api/presentations/folders/{id}",
            put(lib_rename_folder::<PRESENTATIONS>).delete(lib_delete_folder::<PRESENTATIONS>),
        )
        .route("/api/presentations/{id}/thumb", get(presentation_thumb))
        .route("/api/media", get(media_tree))
        .route("/api/media/library", get(media_list))
        .route("/api/media/pick", post(lib_pick::<MEDIA>))
        .route("/api/media/add", post(lib_add::<MEDIA>))
        .route("/api/media/move", post(lib_move::<MEDIA>))
        .route("/api/media/delete", post(lib_delete::<MEDIA>))
        .route("/api/media/folders", post(lib_add_folder::<MEDIA>))
        .route("/api/media/folders/{id}", put(lib_rename_folder::<MEDIA>).delete(lib_delete_folder::<MEDIA>))
        .route("/api/media/{id}/thumb", get(media_thumb))
        .route("/api/pictures/file", get(picture_file))
        .route("/api/live/background", get(live_background).post(set_live_background).delete(reset_live_background))
        .route("/api/service/{index}/auto-play", put(service_auto_play))
        .route("/api/service/{index}/play", put(service_play))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)?.map_err(internal)
}

async fn lib_tree<const K: u8>(State(state): State<Arc<AppState>>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let tree = blocking(move || library::<K>(&st).tree()).await?;
    if K == IMAGES {
        return Ok(Json(json!(tree)));
    }
    // Presentations: also say whether a thumbnail exists and how many pages were drawn.
    let data_dir = state.db.data_dir.clone();
    let items: Vec<Value> = tree
        .items
        .iter()
        .map(|i| {
            let pages = i.hash.as_deref().and_then(crate::presentations::cached_pages).map(|p| p.len());
            let openlp = i.hash.as_deref().and_then(|h| crate::presentations::openlp_icon(&data_dir, h));
            let mut v = json!(i);
            v["pages"] = json!(pages);
            v["thumb"] = json!(pages.is_some() || openlp.is_some());
            v
        })
        .collect();
    Ok(Json(json!({ "folders": tree.folders, "items": items })))
}

/// The media library's folders and files. `thumb`: a video on this computer has a small picture
/// (`media_thumb`), and what to ask for it with, so a changed file gets a new one.
async fn media_tree(State(state): State<Arc<AppState>>) -> Result<Json<Value>, ApiError> {
    blocking(move || {
        let tree = state.db.media.tree()?;
        let items: Vec<Value> = tree
            .items
            .iter()
            .map(|i| {
                let kind = crate::db::media::kind_of(&i.name);
                let mut v = json!(i);
                v["kind"] = json!(kind);
                v["thumb"] = json!((i.exists && kind == "video").then(|| crate::pictures::version_of(std::path::Path::new(&i.path))));
                v
            })
            .collect();
        Ok(Json(json!({ "folders": tree.folders, "items": items })))
    })
    .await
}

/// The same in one list, for choosing a file: the phone page, playlists, a song's audio.
async fn media_list(State(state): State<Arc<AppState>>) -> Result<Json<Value>, ApiError> {
    blocking(move || Ok(Json(json!(state.db.media.list()?)))).await
}

/// A library video's small picture, by its id. 404: there is none; 503: not now (a video plays, a
/// file is held by another program).
async fn media_thumb(State(state): State<Arc<AppState>>, Path(id): Path<i64>) -> axum::response::Response {
    use crate::video_thumbs::{Thumb, cache_dir, get};
    let st = Arc::clone(&state);
    let film = blocking(move || {
        let item = st.db.media.get(id)?.filter(|i| i.exists && crate::db::media::kind_of(&i.name) == "video");
        Ok(item.map(|i| (crate::pictures::version_of(std::path::Path::new(&i.path)), PathBuf::from(i.path))))
    });
    let Ok(Some((key, path))) = film.await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // A task of its own: a list that is scrolled on drops its request, not the work begun.
    let made = tokio::spawn(async move { get(&state.mpv, &path, &key, &cache_dir()).await });
    match made.await.unwrap_or(Thumb::Without) {
        Thumb::Ready(file) => crate::api::serve_file_asset(Some(file)).await,
        Thumb::Without => StatusCode::NOT_FOUND.into_response(),
        Thumb::Later => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[derive(Deserialize)]
struct PickReq {
    #[serde(default)]
    folder_id: Option<i64>,
}

/// OpenLP's "Add new image(s)" / "Add new presentation" / "Load new media": the system file dialog on the
/// computer running OpenWorship.
async fn lib_pick<const K: u8>(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<PickReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr).map_err(|(s, _)| (s, "Files can only be picked on the computer running OpenWorship".into()))?;
    let t = |key| text(&state.get_settings().language, key);
    let (title, label, exts) = match K {
        IMAGES => (t("pick_images"), t("images"), crate::pictures::IMAGE_EXTENSIONS),
        PRESENTATIONS => (t("pick_presentations"), t("presentations"), crate::presentations::EXTENSIONS),
        _ => (t("add_media"), t("media_files"), crate::file_picker::MEDIA_EXTENSIONS),
    };
    let paths = crate::file_picker::pick_files_labeled(title, label, exts).await.map_err(internal)?;
    add_files::<K>(&state, paths, req.folder_id).await
}

#[derive(Deserialize)]
struct AddReq {
    paths: Vec<String>,
    #[serde(default)]
    folder_id: Option<i64>,
}

/// Add files by path. Only from this computer: a path from another device would put any file
/// on this computer into the library, and from there on a slide or in a saved service file.
async fn lib_add<const K: u8>(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<AddReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    add_files::<K>(&state, req.paths, req.folder_id).await
}

async fn add_files<const K: u8>(state: &Arc<AppState>, paths: Vec<String>, folder_id: Option<i64>) -> Result<Json<Value>, ApiError> {
    let chosen = paths.len();
    let accepted: Vec<String> = paths
        .into_iter()
        .filter(|p| {
            let p = std::path::Path::new(p);
            match K {
                IMAGES => crate::pictures::is_picture(p),
                PRESENTATIONS => crate::presentations::is_presentation(p),
                // mpv plays more endings than the dialog offers.
                _ => true,
            }
        })
        .collect();
    let st = Arc::clone(state);
    // Hashing big files takes a moment: keep it off the async workers.
    let ids = blocking(move || library::<K>(&st).add_files(&accepted, folder_id)).await?;
    if K == PRESENTATIONS {
        // Like OpenLP, draw a new presentation when it is added, so its thumbnail shows and it
        // is ready to go live. One document at a time, in the background.
        let st = Arc::clone(state);
        let new_ids = ids.clone();
        tokio::task::spawn_blocking(move || {
            for id in new_ids {
                if let Ok(Some(item)) = st.db.presentations.get(id) {
                    if let Err(e) = crate::presentations::pages(std::path::Path::new(&item.path)) {
                        tracing::warn!("Could not prepare {}: {e:#}", item.path);
                    }
                }
            }
        });
    }
    Ok(Json(json!({ "chosen": chosen, "added": ids.len(), "ids": ids })))
}

#[derive(Deserialize)]
struct ItemReq {
    #[serde(default)]
    ids: Vec<i64>,
    #[serde(default)]
    folder_ids: Vec<i64>,
}

/// Build one service item from the selected pictures and/or folders, one slide per picture,
/// as OpenLP's `ImageMediaItem.generate_slide_data`: a folder brings the pictures directly in
/// it; the title is the picture's or folder's name, or "Images" for a mixed selection. Missing
/// files are left out and listed in `missing`.
async fn images_item(State(state): State<Arc<AppState>>, Json(req): Json<ItemReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let tree = blocking(move || st.db.images.tree()).await?;
    let mut chosen = Vec::new();
    for fid in &req.folder_ids {
        chosen.extend(tree.items.iter().filter(|i| i.folder_id == Some(*fid)));
    }
    for id in &req.ids {
        if let Some(i) = tree.items.iter().find(|i| i.id == *id) {
            if !chosen.iter().any(|c| c.id == i.id) {
                chosen.push(i);
            }
        }
    }
    if chosen.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Nothing to show: the folder is empty".into()));
    }
    let settings = state.get_settings();
    let title = match (req.folder_ids.as_slice(), req.ids.as_slice()) {
        ([fid], []) => tree.folders.iter().find(|f| f.id == *fid).map(|f| f.name.clone()),
        ([], [_]) => Some(chosen[0].name.clone()),
        _ => None,
    }
    .unwrap_or_else(|| text(&settings.language, "images").to_string());
    let missing: Vec<String> = chosen.iter().filter(|i| !i.exists).map(|i| i.path.clone()).collect();
    let pictures: Vec<(PathBuf, String)> =
        chosen.iter().filter(|i| i.exists).map(|i| (PathBuf::from(&i.path), i.name.clone())).collect();
    if pictures.is_empty() {
        return Err((StatusCode::NOT_FOUND, format!("These pictures no longer exist: {}", missing.join(", "))));
    }
    let mut item = crate::pictures::picture_item(ServiceItemKind::Image, &title, pictures, None);
    item.theme_name = settings.image_theme.clone().filter(|t| !t.is_empty());
    Ok(Json(json!({ "item": item, "missing": missing })))
}

#[derive(Deserialize)]
struct MoveReq {
    ids: Vec<i64>,
    folder_id: Option<i64>,
}

async fn lib_move<const K: u8>(State(state): State<Arc<AppState>>, Json(req): Json<MoveReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || library::<K>(&st).move_items(&req.ids, req.folder_id)).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct IdsReq {
    ids: Vec<i64>,
}

async fn lib_delete<const K: u8>(State(state): State<Arc<AppState>>, Json(req): Json<IdsReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || library::<K>(&st).delete_items(&req.ids)).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct FolderReq {
    name: String,
    #[serde(default)]
    parent_id: Option<i64>,
}

async fn lib_add_folder<const K: u8>(State(state): State<Arc<AppState>>, Json(req): Json<FolderReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let id = blocking(move || library::<K>(&st).add_folder(&req.name, req.parent_id)).await?;
    Ok(Json(json!({ "id": id })))
}

async fn lib_rename_folder<const K: u8>(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<FolderReq>,
) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || library::<K>(&st).rename_folder(id, &req.name)).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn lib_delete_folder<const K: u8>(State(state): State<Arc<AppState>>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || library::<K>(&st).delete_folder(id)).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct WidthQuery {
    w: Option<u32>,
    path: Option<String>,
}

/// A library picture's thumbnail (or any width), by its id in images.sqlite.
async fn image_thumb(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Query(q): Query<WidthQuery>,
) -> axum::response::Response {
    let st = Arc::clone(&state);
    let Ok(Some(item)) = tokio::task::spawn_blocking(move || st.db.images.get(id)).await.unwrap_or_else(|e| Err(anyhow::anyhow!(e)))
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    serve_sized(PathBuf::from(item.path), q.w.unwrap_or(160)).await
}

/// A picture shown on a slide, at the width the page draws it (`w`, device pixels). Only
/// pictures OpenWorship itself shows can be fetched: ones in the Images library, on a slide
/// in the service / Preview / Live, or made by OpenWorship (presentation pages, service files).
async fn picture_file(State(state): State<Arc<AppState>>, Query(q): Query<WidthQuery>) -> axum::response::Response {
    let Some(path) = q.path.filter(|p| !p.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let st = Arc::clone(&state);
    let p = path.clone();
    let allowed = tokio::task::spawn_blocking(move || may_serve(&st, &p)).await.unwrap_or(false);
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    serve_sized(PathBuf::from(path), q.w.unwrap_or(1920)).await
}

#[derive(Deserialize)]
struct LiveBackgroundReq {
    /// A picture of the Images library.
    image_id: i64,
}

/// OpenLP's "Replace Background": a library picture behind the live text. By its library id, so
/// no page names a file of this computer.
async fn set_live_background(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LiveBackgroundReq>,
) -> Result<Json<AppSnapshot>, ApiError> {
    let st = Arc::clone(&state);
    let item = blocking(move || st.db.images.get(req.image_id)).await?;
    let path = item.map(|i| PathBuf::from(i.path)).filter(|p| real_picture(p).is_some());
    let path = path.ok_or((StatusCode::NOT_FOUND, "This picture no longer exists".to_string()))?;
    let snap = state.set_live_background(&path);
    snap.map(Json).ok_or((StatusCode::CONFLICT, "No song or Bible passage is live".into()))
}

async fn reset_live_background(State(state): State<Arc<AppState>>) -> Json<AppSnapshot> {
    Json(state.reset_live_background())
}

#[derive(Deserialize)]
struct LiveBackgroundQuery {
    v: String,
    w: Option<u32>,
}

/// The picture behind the live text now (`v` from the snapshot), sized like a theme's background.
async fn live_background(State(state): State<Arc<AppState>>, Query(q): Query<LiveBackgroundQuery>) -> axum::response::Response {
    let Some(path) = state.live_background_file(&q.v) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = tokio::task::spawn_blocking(move || {
        real_picture(&path)?;
        Some(match q.w {
            Some(w) => crate::bgcache::sized(&path, w),
            None => path,
        })
    });
    crate::api::serve_file_asset(file.await.ok().flatten()).await
}

/// The file behind `p` when it is a picture, with links followed: a "x.png" link to another file
/// would otherwise be sent as it is (it can't be decoded, so it isn't resized).
fn real_picture(p: &std::path::Path) -> Option<PathBuf> {
    if !crate::pictures::is_picture(p) || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return None;
    }
    std::fs::canonicalize(p).ok().filter(|real| real.is_file() && crate::pictures::is_picture(real))
}

fn may_serve(state: &AppState, path: &str) -> bool {
    let p = std::path::Path::new(path);
    let Some(real) = real_picture(p) else { return false };
    in_our_folders(state, &real)
        || state.uses_picture(path)
        || state.overlays.uses_picture(path)
        || state.db.images.contains_path(p)
}

/// Folders OpenWorship makes or copies files into itself (service files, scaled pictures,
/// presentation pages, OpenLP's thumbnails). `real` must already be canonical; the folders are
/// compared canonical too, so a link inside them can't lead out.
fn in_our_folders(state: &AppState, real: &std::path::Path) -> bool {
    let ours = [
        crate::pictures::service_files_dir(),
        crate::osz::service_audio_dir(),
        crate::pictures::cache_dir(),
        crate::presentations::cache_root(),
        state.db.data_dir.join("presentations").join("thumbnails"),
        state.db.data_dir.join("images").join("thumbnails"),
    ];
    ours.iter().filter_map(|d| std::fs::canonicalize(d).ok()).any(|d| real.starts_with(d))
}

/// The files a service item names: slide pictures, the media file or presentation document,
/// and the song's audio.
fn item_files(item: &ServiceItem) -> impl Iterator<Item = &str> {
    item.slides
        .iter()
        .filter_map(|s| s.image.as_deref())
        .chain(item.media_path.as_deref())
        .chain(item.background_audio.iter().map(String::as_str))
        .filter(|p| !p.trim().is_empty())
}

pub(crate) fn names_files(item: &ServiceItem) -> bool {
    item_files(item).next().is_some()
}

/// Every file named anywhere in the service, Preview and Live.
fn files_in_use(state: &AppState) -> std::collections::HashSet<String> {
    let snap = state.snapshot();
    snap.service
        .iter()
        .chain(snap.preview.item.as_ref())
        .chain(snap.layers.slide.item.as_ref())
        .flat_map(|i| item_files(i).map(str::to_string))
        .collect()
}

/// A file a console on another device may name: one in a library (images, presentations,
/// media), one OpenWorship made itself (service files, presentation pages), one already in the
/// service / Preview / Live, or, for a song, its own linked audio. Anything else could be any
/// file on this computer, which would then be shown, played or packed into a saved service.
fn known_file(state: &AppState, path: &str, in_use: &mut Option<std::collections::HashSet<String>>, song_audio: &[String]) -> bool {
    let p = std::path::Path::new(path);
    if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return false;
    }
    if song_audio.iter().any(|a| a == path) {
        return true;
    }
    if in_use.get_or_insert_with(|| files_in_use(state)).contains(path) {
        return true;
    }
    if std::fs::canonicalize(p).is_ok_and(|real| in_our_folders(state, &real)) {
        return true;
    }
    state.db.images.contains_path(p)
        || state.db.presentations.contains_path(p)
        || state.db.media.contains_path(p)
}

/// Refuse a service item from another device that names a file OpenWorship doesn't know
/// (see `known_file`). Blocking (library lookups).
pub(crate) fn check_item_files(state: &AppState, item: &ServiceItem) -> Result<(), ApiError> {
    if !names_files(item) {
        return Ok(());
    }
    let song_audio = match (item.kind == ServiceItemKind::Song && !item.background_audio.is_empty(), item.source_id) {
        (true, Some(id)) => state.db.songs.get_service_item(id).ok().flatten().map(|s| s.background_audio).unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut in_use = None;
    match item_files(item).find(|f| !known_file(state, f, &mut in_use, &song_audio)) {
        None => Ok(()),
        Some(f) => Err((StatusCode::FORBIDDEN, format!("{f} is not in OpenWorship's libraries or service"))),
    }
}

/// The same for one file (mpv's "play" from the media library).
pub(crate) fn check_client_file(state: &AppState, path: &str) -> Result<(), ApiError> {
    if known_file(state, path, &mut None, &[]) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, format!("{path} is not in OpenWorship's libraries or service")))
    }
}

/// PDF support and the office programs that can convert PowerPoint/Impress files.
async fn presentations_status() -> Json<Value> {
    let caps = tokio::task::spawn_blocking(crate::presentations::capabilities).await.ok();
    Json(json!(caps))
}

/// A presentation as a service item: its pages drawn once (first use can take a while; a
/// PowerPoint file is converted first) and then shown as picture slides.
async fn presentations_item(State(state): State<Arc<AppState>>, Json(req): Json<ItemReq>) -> Result<Json<Value>, ApiError> {
    let Some(&id) = req.ids.first() else {
        return Err((StatusCode::BAD_REQUEST, "Choose a presentation".into()));
    };
    let st = Arc::clone(&state);
    let doc = blocking(move || st.db.presentations.get(id))
        .await?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "No such presentation".to_string()))?;
    if !doc.exists {
        return Err((StatusCode::NOT_FOUND, format!("The presentation {} no longer exists.", doc.path)));
    }
    let path = PathBuf::from(&doc.path);
    let p = path.clone();
    let pages = tokio::task::spawn_blocking(move || crate::presentations::pages(&p))
        .await
        .map_err(internal)?
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))?;
    let item = crate::presentations::service_item(&path, &pages);
    Ok(Json(json!({ "item": item, "missing": [] })))
}

/// A presentation's list thumbnail: its first page when OpenWorship drew it, else OpenLP's own
/// thumbnail (shown even when the file is on another computer).
async fn presentation_thumb(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Query(q): Query<WidthQuery>,
) -> axum::response::Response {
    let st = Arc::clone(&state);
    let found = tokio::task::spawn_blocking(move || {
        let item = st.db.presentations.get(id).ok().flatten()?;
        let hash = item.hash?;
        crate::presentations::cached_pages(&hash)
            .and_then(|p| p.into_iter().next())
            .or_else(|| crate::presentations::openlp_icon(&st.db.data_dir, &hash))
    })
    .await
    .ok()
    .flatten();
    match found {
        Some(p) => serve_sized(p, q.w.unwrap_or(160)).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve_sized(path: PathBuf, w: u32) -> axum::response::Response {
    let sized = tokio::task::spawn_blocking(move || crate::pictures::sized(&path, w).unwrap_or(path)).await.ok();
    crate::api::serve_file_asset(sized).await
}

async fn service_auto_play(
    State(state): State<Arc<AppState>>,
    Path(row): Path<String>,
    Json(auto_play): Json<AutoPlay>,
) -> Result<Json<AppSnapshot>, StatusCode> {
    Ok(Json(state.service_set_auto_play(crate::api::row_in(&row)?, auto_play)))
}

/// "Audio only" and "Loop" of a video or audio in the service.
async fn service_play(State(state): State<Arc<AppState>>, Path(row): Path<String>, Json(play): Json<PlayChoices>) -> Result<Json<AppSnapshot>, StatusCode> {
    Ok(Json(state.service_set_play(crate::api::row_in(&row)?, play)))
}
