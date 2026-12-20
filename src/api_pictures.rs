//! HTTP routes for the Images library (OpenLP's Images plugin), right-sized pictures, and the
//! per-item "Auto play slides" setting.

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

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/images", get(images_tree))
        .route("/api/images/pick", post(images_pick))
        .route("/api/images/add", post(images_add))
        .route("/api/images/item", post(images_item))
        .route("/api/images/move", post(images_move))
        .route("/api/images/delete", post(images_delete))
        .route("/api/images/folders", post(images_add_folder))
        .route("/api/images/folders/{id}", put(images_rename_folder).delete(images_delete_folder))
        .route("/api/images/{id}/thumb", get(image_thumb))
        .route("/api/pictures/file", get(picture_file))
        .route("/api/service/{index}/auto-play", put(service_auto_play))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)?.map_err(internal)
}

async fn images_tree(State(state): State<Arc<AppState>>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let tree = blocking(move || st.db.images.tree()).await?;
    Ok(Json(json!(tree)))
}

#[derive(Deserialize)]
struct PickReq {
    #[serde(default)]
    folder_id: Option<i64>,
}

/// OpenLP's "Add new image(s)": the system file dialog on the computer running OpenWorship.
async fn images_pick(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<PickReq>,
) -> Result<Json<Value>, ApiError> {
    if !addr.ip().is_loopback() {
        return Err((StatusCode::FORBIDDEN, "Files can only be picked on the computer running OpenWorship".into()));
    }
    let bg = state.get_settings().language == "bg";
    let (title, label) = if bg { ("Избор на изображения", "Изображения") } else { ("Select Image(s)", "Images") };
    let paths = crate::file_picker::pick_files_labeled(title, label, crate::pictures::IMAGE_EXTENSIONS)
        .await
        .map_err(internal)?;
    add_images(&state, paths, req.folder_id).await
}

#[derive(Deserialize)]
struct AddReq {
    paths: Vec<String>,
    #[serde(default)]
    folder_id: Option<i64>,
}

async fn images_add(State(state): State<Arc<AppState>>, Json(req): Json<AddReq>) -> Result<Json<Value>, ApiError> {
    add_images(&state, req.paths, req.folder_id).await
}

async fn add_images(state: &Arc<AppState>, paths: Vec<String>, folder_id: Option<i64>) -> Result<Json<Value>, ApiError> {
    let chosen = paths.len();
    let pictures: Vec<String> =
        paths.into_iter().filter(|p| crate::pictures::is_picture(std::path::Path::new(p))).collect();
    let st = Arc::clone(state);
    // Hashing big photos takes a moment: keep it off the async workers.
    let ids = blocking(move || st.db.images.add_files(&pictures, folder_id)).await?;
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

async fn images_move(State(state): State<Arc<AppState>>, Json(req): Json<MoveReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || st.db.images.move_items(&req.ids, req.folder_id)).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct IdsReq {
    ids: Vec<i64>,
}

async fn images_delete(State(state): State<Arc<AppState>>, Json(req): Json<IdsReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || st.db.images.delete_items(&req.ids)).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct FolderReq {
    name: String,
    #[serde(default)]
    parent_id: Option<i64>,
}

async fn images_add_folder(State(state): State<Arc<AppState>>, Json(req): Json<FolderReq>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    let id = blocking(move || st.db.images.add_folder(&req.name, req.parent_id)).await?;
    Ok(Json(json!({ "id": id })))
}

async fn images_rename_folder(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<FolderReq>,
) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || st.db.images.rename_folder(id, &req.name)).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn images_delete_folder(State(state): State<Arc<AppState>>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    let st = Arc::clone(&state);
    blocking(move || st.db.images.delete_folder(id)).await?;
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
    Vec::new()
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
