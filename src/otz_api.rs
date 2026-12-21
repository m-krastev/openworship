//! HTTP routes for OpenLP theme files (.otz): export a theme, import from the system file
//! dialog (on the computer running OpenWorship) or from an upload (any console).

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, Request, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;

use crate::otz::{self, OnConflict, Outcome};
use crate::state::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/themes/{name}/export.otz", get(export_theme))
        .route("/api/otz/pick", post(pick))
        .route("/api/otz/import", post(import_paths))
        .route(
            "/api/otz/upload",
            // Video backgrounds make big theme files.
            post(upload).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024 * 1024)),
        )
}

type ApiError = (StatusCode, String);

fn local_only(addr: &SocketAddr) -> Result<(), ApiError> {
    if addr.ip().is_loopback() {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "Only on the computer running OpenWorship".into()))
    }
}

/// GET /api/themes/{name}/export.otz: the theme folder zipped as OpenLP 3 does it, written to a
/// temporary file and streamed from there (video backgrounds make big zips).
async fn export_theme(State(state): State<Arc<AppState>>, Path(name): Path<String>) -> axum::response::Response {
    let Some(dir) = state.db.themes.theme_dir(&name) else {
        return (StatusCode::NOT_FOUND, format!("Theme \"{name}\" not found")).into_response();
    };
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| name.clone());
    let zipped = tokio::task::spawn_blocking(move || -> anyhow::Result<std::fs::File> {
        use std::io::{Seek, SeekFrom};
        let mut file = otz::export_theme_dir_to(&dir, crate::streaming::anonymous_temp_file()?)?;
        file.seek(SeekFrom::Start(0))?;
        Ok(file)
    })
    .await;
    match zipped {
        Ok(Ok(file)) => {
            let name = format!("{folder}.otz");
            let ascii: String = name.chars().map(|c| if c.is_ascii_graphic() && c != '"' || c == ' ' { c } else { '_' }).collect();
            crate::streaming::file_response(
                file,
                vec![
                    (header::CONTENT_TYPE, "application/zip".to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{}", urlencoding::encode(&name)),
                    ),
                ],
            )
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// POST /api/otz/pick: the system "open files" dialog with OpenLP's filter, on this computer.
async fn pick(State(state): State<Arc<AppState>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Result<Json<Value>, ApiError> {
    local_only(&addr)?;
    let bg = state.get_settings().language == "bg";
    let (title, label) = if bg {
        ("Изберете файл за импортиране на тема", "Теми на OpenLP (*.otz)")
    } else {
        ("Select Theme Import File", "OpenLP Themes (*.otz)")
    };
    let paths = crate::file_picker::pick_files_labeled(title, label, crate::file_picker::THEME_EXTENSIONS)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "paths": paths })))
}

#[derive(Deserialize)]
struct ImportFile {
    path: String,
    /// ask (default) | replace | skip | rename
    on_conflict: Option<String>,
    new_name: Option<String>,
}

#[derive(Deserialize)]
struct ImportReq {
    files: Vec<ImportFile>,
}

#[derive(Serialize)]
struct FileOutcome {
    /// The file's name, for messages.
    file: String,
    /// Where it was read from (paths import only), to answer a conflict with.
    path: Option<String>,
    #[serde(flatten)]
    outcome: Outcome,
}

/// POST /api/otz/import: import .otz files by path (from the file dialog). Each file is done on
/// its own; one bad file doesn't stop the rest.
async fn import_paths(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<ImportReq>,
) -> Result<Json<Value>, ApiError> {
    local_only(&addr)?;
    let st = Arc::clone(&state);
    let results = tokio::task::spawn_blocking(move || {
        req.files
            .into_iter()
            .map(|f| {
                let file = std::path::Path::new(&f.path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| f.path.clone());
                let outcome = match std::fs::File::open(&f.path) {
                    Ok(fh) => otz::import_otz(
                        &st.db.themes,
                        &st.db.data_dir,
                        std::io::BufReader::new(fh),
                        &OnConflict::parse(f.on_conflict.as_deref(), f.new_name.as_deref()),
                    ),
                    Err(e) => otz::Outcome::from_error(format!("Cannot open the file: {e}")),
                };
                FileOutcome { file, path: Some(f.path), outcome }
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    log_results(&results);
    state.broadcast_now();
    Ok(Json(json!({ "results": results })))
}

#[derive(Deserialize)]
struct UploadParams {
    file: Option<String>,
    on_conflict: Option<String>,
    new_name: Option<String>,
}

/// POST /api/otz/upload?file=..: import one .otz sent as the request body (consoles on other
/// computers, where the server's file dialog can't be used). The body goes to a temporary file
/// as it arrives, not into memory.
async fn upload(State(state): State<Arc<AppState>>, Query(p): Query<UploadParams>, req: Request) -> Result<Json<Value>, ApiError> {
    let body = crate::streaming::body_to_temp_file(req).await?;
    let st = Arc::clone(&state);
    let on_conflict = OnConflict::parse(p.on_conflict.as_deref(), p.new_name.as_deref());
    let outcome = tokio::task::spawn_blocking(move || {
        otz::import_otz(&st.db.themes, &st.db.data_dir, std::io::BufReader::new(body), &on_conflict)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let result = FileOutcome { file: p.file.unwrap_or_else(|| "theme.otz".into()), path: None, outcome };
    log_results(std::slice::from_ref(&result));
    state.broadcast_now();
    Ok(Json(json!(result)))
}

fn log_results(results: &[FileOutcome]) {
    for r in results {
        tracing::info!(
            "Theme import {}: {:?} {}{}",
            r.file,
            r.outcome.status,
            r.outcome.theme.as_deref().unwrap_or(""),
            r.outcome.error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default()
        );
    }
}
