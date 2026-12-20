//! HTTP routes for the Images and Presentations libraries (OpenLP's Images and Presentations
//! plugins), right-sized pictures, and the per-item "Auto play slides" setting. The two
//! libraries share one schema and one set of handlers (`K` = IMAGES or PRESENTATIONS).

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

use crate::model::{AppSnapshot, AutoPlay, ServiceItemKind};
use crate::state::AppState;

type ApiError = (StatusCode, String);

fn internal(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

const IMAGES: u8 = 0;
const PRESENTATIONS: u8 = 1;

fn library<const K: u8>(state: &AppState) -> &crate::db::library::FolderLibrary {
    if K == IMAGES { &state.db.images } else { &state.db.presentations }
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
        .route("/api/presentations/pdfium/download", post(pdfium_download))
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
        .route("/api/pictures/file", get(picture_file))
        .route("/api/service/{index}/auto-play", put(service_auto_play))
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

#[derive(Deserialize)]
struct PickReq {
    #[serde(default)]
    folder_id: Option<i64>,
}

/// OpenLP's "Add new image(s)" / "Add new presentation": the system file dialog on the
/// computer running OpenWorship.
async fn lib_pick<const K: u8>(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<PickReq>,
) -> Result<Json<Value>, ApiError> {
    if !addr.ip().is_loopback() {
        return Err((StatusCode::FORBIDDEN, "Files can only be picked on the computer running OpenWorship".into()));
    }
    let bg = state.get_settings().language == "bg";
    let (title, label, exts) = match (K == IMAGES, bg) {
        (true, true) => ("Избор на изображения", "Изображения", crate::pictures::IMAGE_EXTENSIONS),
        (true, false) => ("Select Image(s)", "Images", crate::pictures::IMAGE_EXTENSIONS),
        (false, true) => ("Избор на презентации", "Презентации", crate::presentations::EXTENSIONS),
        (false, false) => ("Select Presentation(s)", "Presentations", crate::presentations::EXTENSIONS),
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

async fn lib_add<const K: u8>(State(state): State<Arc<AppState>>, Json(req): Json<AddReq>) -> Result<Json<Value>, ApiError> {
    add_files::<K>(&state, req.paths, req.folder_id).await
}

async fn add_files<const K: u8>(state: &Arc<AppState>, paths: Vec<String>, folder_id: Option<i64>) -> Result<Json<Value>, ApiError> {
    let chosen = paths.len();
    let accepted: Vec<String> = paths
        .into_iter()
        .filter(|p| {
            let p = std::path::Path::new(p);
            if K == IMAGES { crate::pictures::is_picture(p) } else { crate::presentations::is_presentation(p) }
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
    .unwrap_or_else(|| if settings.language == "bg" { "Изображения" } else { "Images" }.to_string());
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

fn may_serve(state: &AppState, path: &str) -> bool {
    let p = std::path::Path::new(path);
    if !crate::pictures::is_picture(p) || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return false;
    }
    let ours = [
        crate::pictures::service_files_dir(),
        crate::pictures::cache_dir(),
        state.db.data_dir.join("presentations").join("thumbnails"),
        state.db.data_dir.join("images").join("thumbnails"),
    ];
    ours.iter().any(|d| p.starts_with(d))
        || extra_roots().iter().any(|d| p.starts_with(d))
        || state.uses_picture(path)
        || state.db.images.contains_path(p)
}

/// Folders other modules make pictures in (presentation pages).
fn extra_roots() -> Vec<PathBuf> {
    vec![crate::presentations::cache_root()]
}

/// PDF support (PDFium) and the office programs that can convert PowerPoint/Impress files.
async fn presentations_status() -> Json<Value> {
    let caps = tokio::task::spawn_blocking(crate::presentations::capabilities).await.ok();
    Json(json!(caps))
}

async fn pdfium_download() -> Result<Json<Value>, ApiError> {
    let status = crate::pdf::download().await.map_err(internal)?;
    Ok(Json(json!(status)))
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
    Path(index): Path<usize>,
    Json(auto_play): Json<AutoPlay>,
) -> Json<AppSnapshot> {
    Json(state.service_set_auto_play(index, auto_play))
}
