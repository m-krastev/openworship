//! HTTP routes for the OBS text files (src/obs_text.rs): where they are, and choosing their
//! folder. Switching them on or off is an ordinary setting (`obs_text_files`); the folder can
//! be changed only from the computer running OpenWorship, so no phone or other device on the
//! network can make OpenWorship write files somewhere else.

use axum::{
    Json, Router,
    extract::{ConnectInfo, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;

use crate::obs_text;
use crate::state::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/obs/text", get(status))
        .route("/api/obs/text/folder", post(set_folder))
}

type ApiError = (StatusCode, String);

fn status_json(state: &AppState) -> Value {
    let settings = state.get_settings();
    let folder = obs_text::folder_for(&settings);
    let default = obs_text::default_folder();
    json!({
        "enabled": settings.obs_text_files,
        "folder": folder.display().to_string(),
        "default_folder": default.display().to_string(),
        "is_default": folder == default,
        "files": ["current.txt", "next.txt", "title.txt", "reference.txt", "footer.txt"],
        "error": state.obs_text.last_error(),
    })
}

async fn status(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(status_json(&state))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum FolderReq {
    /// Show the system folder dialog on this computer.
    Pick,
    /// Back to the default folder.
    Default,
    /// A folder typed or given by a script on this computer (an absolute path).
    Set { folder: String },
}

async fn set_folder(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<FolderReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let folder = match req {
        FolderReq::Default => None,
        FolderReq::Set { folder } => Some(folder),
        FolderReq::Pick => {
            let title = if state.get_settings().language == "bg" {
                "Папка за текстовите файлове за OBS"
            } else {
                "Folder for the OBS text files"
            };
            let picked = crate::file_picker::pick_paths(title, "", &[], true)
                .await
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            match picked.into_iter().next() {
                Some(f) => Some(f),
                None => return Ok(Json(status_json(&state))), // cancelled
            }
        }
    };
    if let Some(f) = &folder {
        let path = std::path::Path::new(f.trim());
        if !path.is_absolute() {
            return Err((StatusCode::BAD_REQUEST, "The folder must be a full path".into()));
        }
        std::fs::create_dir_all(path).map_err(|e| (StatusCode::BAD_REQUEST, format!("{}: {e}", path.display())))?;
    }
    state.set_obs_text_folder(folder.map(|f| f.trim().to_string()));
    Ok(Json(status_json(&state)))
}
