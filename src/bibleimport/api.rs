//! HTTP routes for Bible import and standalone Web Bible creation:
//! - `POST /api/bibles/import`  upload an OpenLP `.sqlite`, OSIS/Zefania/OpenSong `.xml`, or `.csv`
//! - `POST /api/bibles/web`     create an OpenLP Web Bible shell (BibleGateway / BibleServer / Crosswalk)

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use super::{BibleFormat, create_web_bible, import_bible_file};
use crate::model::BibleInfo;
use crate::state::AppState;

type ApiError = (StatusCode, String);

/// 128 MB max upload for a Bible file (a full SQLite Bible is typically 4–10 MB).
const MAX_BIBLE_UPLOAD_BYTES: usize = 128 * 1024 * 1024;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/bibles/import",
            post(import_upload).layer(DefaultBodyLimit::max(MAX_BIBLE_UPLOAD_BYTES)),
        )
        .route("/api/bibles/web", post(create_web))
}

#[derive(Deserialize)]
struct ImportQuery {
    #[serde(default)]
    filename: String,
    #[serde(default = "default_format")]
    format: BibleFormat,
    #[serde(default)]
    name: Option<String>,
}

fn default_format() -> BibleFormat {
    BibleFormat::Auto
}

/// `POST /api/bibles/import?filename=...&format=auto&name=...`
/// Streams the uploaded file body to a temp file, validates/converts it to an OpenLP 3 `.sqlite`
/// in `Data/bibles/`, reloads `BibleStore`, and returns the new `BibleInfo`.
async fn import_upload(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ImportQuery>,
    req: Request,
) -> Result<Json<BibleInfo>, ApiError> {
    let dir = std::env::temp_dir().join(format!("openworship-bible-import-{}", uuid::Uuid::new_v4()));
    let tmp_path = dir.join("upload.tmp");
    let saved = match tokio::fs::create_dir_all(&dir).await {
        Ok(()) => crate::streaming::body_to_path(req, &tmp_path).await,
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    };
    if let Err(e) = saved {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return Err(e);
    }

    let st = Arc::clone(&state);
    let filename = if q.filename.trim().is_empty() {
        "bible".to_string()
    } else {
        q.filename
    };
    let custom_name = q.name;
    let format = q.format;

    let res = tokio::task::spawn_blocking(move || {
        let bibles_dir = st.db.bibles.bibles_dir().to_path_buf();
        let imported = import_bible_file(
            &tmp_path,
            &bibles_dir,
            &filename,
            format,
            custom_name.as_deref(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        let info = imported?;
        st.db.bibles.reload()?;
        Ok::<BibleInfo, anyhow::Error>(info)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;

    tracing::info!(
        "Bible import: '{}' ({}, {} books, {} verses)",
        res.name,
        res.file_name,
        res.book_count,
        res.verse_count
    );
    Ok(Json(res))
}

#[derive(Deserialize)]
struct CreateWebReq {
    name: String,
    source: String,
    version_code: String,
}

/// `POST /api/bibles/web`
/// Creates an OpenLP Web Bible `.sqlite` shell, reloads `BibleStore`, and returns `BibleInfo`.
async fn create_web(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateWebReq>,
) -> Result<Json<BibleInfo>, ApiError> {
    let st = Arc::clone(&state);
    let info = tokio::task::spawn_blocking(move || {
        let bibles_dir = st.db.bibles.bibles_dir().to_path_buf();
        let info = create_web_bible(&bibles_dir, &req.name, &req.source, &req.version_code)?;
        st.db.bibles.reload()?;
        Ok::<BibleInfo, anyhow::Error>(info)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;

    tracing::info!(
        "Web Bible added: '{}' ({} via {:?})",
        info.name,
        info.file_name,
        info.download_source
    );
    Ok(Json(info))
}
