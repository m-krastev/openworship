//! HTTP routes for backups (src/backup): status for every console, and everything that
//! writes, deletes, restores or names a folder only for the computer running OpenWorship (like
//! the OBS text folder in src/obs_api.rs): no phone on the network can point backups at
//! another folder, make old backups be pruned, or restore over the library.

use axum::{
    Json, Router,
    extract::{ConnectInfo, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;

use crate::backup::{self, BackupService, BackupSettings, Outcome, archive::Part, restore::Group};
use crate::state::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/backup/status", get(status))
        .route("/api/backup/notice", get(notice))
        .route("/api/backup/settings", post(set_settings))
        .route("/api/backup/folder", post(set_folder))
        .route("/api/backup/open-folder", post(open_folder))
        .route("/api/backup/now", post(back_up_now))
        .route("/api/backups", get(list_backups))
        .route("/api/backups/restore", post(restore))
}

type ApiError = (StatusCode, String);

fn internal(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn status_json(state: &AppState) -> Value {
    let svc = &state.backup;
    let settings = svc.settings();
    let (folder, is_default) = backup::folder_for(&settings);
    let listed = BackupService::list(&folder);
    let (newest, count, total, list_error) = match &listed {
        Ok(l) => (
            l.last().map(|b| json!({ "name": b.name.file_name(), "at": b.name.at.format("%Y-%m-%dT%H:%M").to_string(), "size": b.size })),
            l.len(),
            l.iter().map(|b| b.size).sum::<u64>(),
            None,
        ),
        Err(_) if !folder.exists() && is_default => (None, 0, 0, None),
        Err(e) => (None, 0, 0, Some(format!("{e:#}"))),
    };
    let today = chrono::Local::now().date_naive();
    let has_today = listed.as_ref().is_ok_and(|l| l.iter().any(|b| b.name.date() == today));
    let next_due = if !settings.auto {
        "off"
    } else if svc.done_today() || has_today {
        "tomorrow"
    } else if svc.retry_after().is_some() {
        "retry"
    } else {
        "soon"
    };
    // Sizes of what a backup holds, in the Data folder now.
    let sizes: BTreeMap<Part, u64> = backup::archive::collect(svc.data_dir(), true)
        .into_iter()
        .map(|(p, s)| (p, s.iter().map(|f| f.size).sum()))
        .collect();
    json!({
        "auto": settings.auto,
        "keep": settings.keep,
        "keep_monthly": settings.keep_monthly,
        "theme_files": settings.theme_files,
        "folder": folder.display().to_string(),
        "default_folder": backup::default_folder().display().to_string(),
        "is_default": is_default,
        "folder_exists": folder.is_dir(),
        "running": svc.is_running(),
        "last_result": svc.last_result(),
        "newest": newest,
        "count": count,
        "total_size": total,
        "next_due": next_due,
        "retry_at": svc.retry_after().map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)),
        "error": list_error,
        "data_sizes": sizes,
    })
}

async fn status(State(state): State<Arc<AppState>>) -> Json<Value> {
    let st = Arc::clone(&state);
    Json(tokio::task::spawn_blocking(move || status_json(&st)).await.unwrap_or(Value::Null))
}

/// A failed automatic backup, for the console's notice (memory only: cheap to ask often).
async fn notice(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({ "failed": state.backup.notice() }))
}

#[derive(Deserialize)]
struct SettingsReq {
    auto: Option<bool>,
    keep: Option<u32>,
    keep_monthly: Option<bool>,
    theme_files: Option<bool>,
}

async fn set_settings(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<SettingsReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let mut s = state.backup.settings();
    if let Some(v) = req.auto {
        s.auto = v;
    }
    if let Some(v) = req.keep {
        if !(1..=backup::MAX_KEEP).contains(&v) {
            return Err((StatusCode::BAD_REQUEST, format!("Keep between 1 and {} backups", backup::MAX_KEEP)));
        }
        s.keep = v;
    }
    if let Some(v) = req.keep_monthly {
        s.keep_monthly = v;
    }
    if let Some(v) = req.theme_files {
        s.theme_files = v;
    }
    save(&state, s);
    Ok(Json(status_json(&state)))
}

fn save(state: &AppState, s: BackupSettings) {
    state.backup.set_settings(s.clone());
    state.set_backup_settings(s);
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

/// Can backups be written there? (A test file with a temporary name, removed at once.)
fn check_writable(dir: &std::path::Path) -> std::io::Result<()> {
    let probe = dir.join(format!("~$OpenWorship write test {}.tmp", std::process::id()));
    std::fs::write(&probe, b"test")?;
    std::fs::remove_file(&probe)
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
            let title = if state.get_settings().language == "bg" { "Папка за резервните копия" } else { "Folder for the backups" };
            let picked = crate::file_picker::pick_paths(title, "", &[], true).await.map_err(internal)?;
            match picked.into_iter().next() {
                Some(f) => Some(f),
                None => return Ok(Json(status_json(&state))), // cancelled
            }
        }
    };
    let folder = folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
    if let Some(f) = &folder {
        let path = std::path::Path::new(f);
        if !path.is_absolute() {
            return Err((StatusCode::BAD_REQUEST, "The folder must be a full path".into()));
        }
        std::fs::create_dir_all(path).map_err(|e| (StatusCode::BAD_REQUEST, format!("{}: {e}", path.display())))?;
        check_writable(path).map_err(|e| (StatusCode::BAD_REQUEST, format!("{} can't be written to: {e}", path.display())))?;
    }
    let mut s = state.backup.settings();
    s.folder = folder;
    save(&state, s);
    Ok(Json(status_json(&state)))
}

/// Show the backup folder in Explorer / Finder.
async fn open_folder(State(state): State<Arc<AppState>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Result<StatusCode, ApiError> {
    crate::api::local_only(&addr)?;
    let (folder, is_default) = backup::folder_for(&state.backup.settings());
    if is_default {
        let _ = std::fs::create_dir_all(&folder);
    }
    if !folder.is_dir() {
        return Err((StatusCode::NOT_FOUND, format!("{} is not there", folder.display())));
    }
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn back_up_now(State(state): State<Arc<AppState>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let svc = Arc::clone(&state.backup);
    let result = backup::run_in_background(move || svc.run("manual", true)).await;
    match result {
        Ok(Outcome::Written { name, size, seconds, pruned }) => {
            Ok(Json(json!({ "name": name, "size": size, "seconds": seconds, "pruned": pruned, "status": status_json(&state) })))
        }
        Ok(_) => Ok(Json(json!({ "status": status_json(&state) }))),
        Err(e) => Err(internal(format!("{e:#}"))),
    }
}

async fn list_backups(State(state): State<Arc<AppState>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    let svc = Arc::clone(&state.backup);
    let out = tokio::task::spawn_blocking(move || {
        let (folder, _) = backup::folder_for(&svc.settings());
        let listed = BackupService::list(&folder).map_err(|e| format!("{e:#}"))?;
        let mut items = Vec::new();
        for b in listed.iter().rev() {
            let name = b.name.file_name();
            let mut item = json!({ "name": name, "at": b.name.at.format("%Y-%m-%dT%H:%M").to_string(), "size": b.size });
            match backup::restore::open(&folder.join(&name)) {
                Ok((_, m)) => {
                    item["reason"] = json!(m.reason);
                    item["created"] = json!(m.created);
                    item["parts"] = json!(m.parts);
                }
                Err(e) => item["error"] = json!(format!("{e:#}")),
            }
            items.push(item);
        }
        Ok::<Value, String>(json!({
            "folder": folder.display().to_string(),
            "backups": items,
            "openlp_running": backup::restore::openlp_running(),
        }))
    })
    .await
    .map_err(internal)?
    .map_err(|e| (StatusCode::NOT_FOUND, e))?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct RestoreReq {
    name: String,
    groups: Vec<Group>,
}

async fn restore(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<RestoreReq>,
) -> Result<Json<Value>, ApiError> {
    crate::api::local_only(&addr)?;
    if req.groups.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Choose what to restore".into()));
    }
    let svc = Arc::clone(&state.backup);
    let (name, groups) = (req.name.clone(), req.groups.clone());
    let result = backup::run_in_background(move || svc.restore(&name, &groups))
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    // Make OpenWorship use what is on disk now.
    let mut notes: Vec<&str> = Vec::new();
    if result.changed.contains(&Part::Songs) {
        if let Err(e) = state.db.songs.rebuild_index() {
            tracing::warn!("Song index after restore: {e:#}");
        }
        state.pco.links.reload();
        state.db.favourites.reload();
        state.db.slide_notes.reload();
    }
    // Slide items go with the songs, the overlay library with the settings.
    if result.changed.iter().any(|p| matches!(p, Part::Songs | Part::Settings)) {
        state.overlays.reload();
        state.outputs.reload();
        state.db.playlists.reload();
    }
    if result.changed.iter().any(|p| matches!(p, Part::Themes | Part::ThemeFiles)) {
        let _ = state.db.themes.reload();
    }
    // Bible files that weren't there are picked up at the next start (BibleStore lists them
    // once); restored versions of Bibles it has are read from disk as they are.
    if result.added.iter().any(|f| f.starts_with("bibles/")) {
        notes.push("bibles_restart");
    }
    let mut settings_restored = false;
    if let Some(s) = result.settings.clone() {
        // Machine-local choices (backup settings, OBS folder) stay as they are.
        state.update_settings(s);
        settings_restored = true;
    }
    if !settings_restored {
        // Every console, phone and screen shows the restored favourites, team notes and slide
        // items now (restoring the settings sent a new snapshot already).
        state.broadcast_now();
    }
    tracing::info!("Restored {:?} from {} (safety backup {})", result.changed, req.name, result.safety_backup);
    Ok(Json(json!({
        "safety_backup": result.safety_backup,
        "changed": result.changed,
        "settings_restored": settings_restored,
        "errors": result.errors,
        "warnings": result.warnings,
        "notes": notes,
    })))
}
