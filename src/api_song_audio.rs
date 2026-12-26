//! The song editor's linked audio (src/db/songs/audio.rs). The editor saves it right after the
//! song itself, so a file that can't be copied never costs the song's other changes.
//!
//! Paths of this computer go only to its own console (the file it just picked) and are taken only
//! from it; other devices see names, and can add what is already in the media library.

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use crate::api::local_only;
use crate::db::songs::audio::{AudioEntry, AudioRef};
use crate::state::AppState;
use crate::texts::text;

type ApiError = (StatusCode, String);

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/songs/{id}/audio", get(list).put(save))
        .route("/api/songs/audio/pick", post(pick))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, ApiError> {
    let failed = |e: String| (StatusCode::INTERNAL_SERVER_ERROR, e);
    tokio::task::spawn_blocking(f).await.map_err(|e| failed(e.to_string()))?.map_err(|e| failed(format!("{e:#}")))
}

async fn list(State(state): State<Arc<AppState>>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    let audio = blocking(move || state.db.songs.list_audio(id)).await?;
    Ok(Json(json!({ "audio": audio })))
}

/// One entry of the list, in play order: a file already linked, one from the media library, or
/// one just picked on this computer.
#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Linked(AudioRef),
    Library { media_id: i64 },
    Picked { path: PathBuf },
}

#[derive(Deserialize)]
struct SaveReq {
    items: Vec<Entry>,
    #[serde(default)]
    removed: Vec<AudioRef>,
}

async fn save(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Path(id): Path<i64>,
    Json(req): Json<SaveReq>,
) -> Result<Json<Value>, ApiError> {
    if req.items.iter().any(|e| matches!(e, Entry::Picked { .. })) {
        local_only(&addr)?;
    }
    let st = Arc::clone(&state);
    let (audio, failed) = blocking(move || {
        let library = if req.items.iter().any(|e| matches!(e, Entry::Library { .. })) { st.db.media.list()? } else { Vec::new() };
        let entries: Vec<AudioEntry> = req
            .items
            .into_iter()
            .map(|e| match e {
                Entry::Linked(r) => AudioEntry::Linked(r),
                Entry::Library { media_id } => AudioEntry::Add(library.iter().find(|m| m.id == media_id).map(|m| PathBuf::from(&m.path))),
                Entry::Picked { path } => AudioEntry::Add(Some(path)),
            })
            .collect();
        let failed = st.db.songs.save_audio(id, &entries, &req.removed)?;
        Ok((st.db.songs.list_audio(id)?, failed))
    })
    .await?;
    state.refresh_song_audio(id);
    Ok(Json(json!({ "audio": audio, "failed": failed })))
}

/// "From this computer…": the system file dialog. Nothing is copied before the song is saved.
async fn pick(State(state): State<Arc<AppState>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Result<Json<Value>, ApiError> {
    local_only(&addr).map_err(|(s, _)| (s, "Files can only be picked on the computer running OpenWorship".into()))?;
    let language = state.get_settings().language;
    let (title, label) = (text(&language, "song_audio"), text(&language, "audio"));
    let paths = crate::file_picker::pick_files_labeled(title, label, crate::db::media::AUDIO_EXT)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "paths": paths })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::Request;
    use tower::ServiceExt;

    const LAN: [u8; 4] = [192, 168, 88, 50];
    const LOCAL: [u8; 4] = [127, 0, 0, 1];

    async fn call(state: &Arc<AppState>, peer: [u8; 4], method: &str, uri: &str, body: Option<Value>) -> (StatusCode, String) {
        let app = crate::api::router(Arc::clone(state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
        let req = Request::builder().method(method).uri(uri).header("content-type", "application/json");
        let resp = app.oneshot(req.body(body.map_or(Body::empty(), |b| Body::from(b.to_string()))).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    #[tokio::test]
    async fn other_devices_see_names_and_cannot_name_files_of_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        std::fs::create_dir_all(data.join("songs")).unwrap();
        rusqlite::Connection::open(data.join("songs/songs.sqlite"))
            .unwrap()
            .execute_batch(crate::db::songs::store_tests::SCHEMA_V8)
            .unwrap();
        let file = dir.path().join("Музика.mp3");
        std::fs::write(&file, "abc").unwrap();
        let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
        let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
        let id = state.db.songs.import_songs(&[crate::db::songs::store_tests::song("Песен", &[])]).unwrap().remove(0).unwrap();
        state.service_add(state.db.songs.get_service_item(id).unwrap().unwrap());
        let uri = format!("/api/songs/{id}/audio");

        assert_eq!(call(&state, LAN, "POST", "/api/songs/audio/pick", None).await.0, StatusCode::FORBIDDEN);
        let by_path = json!({ "items": [{ "path": file }] });
        assert_eq!(call(&state, LAN, "PUT", &uri, Some(by_path.clone())).await.0, StatusCode::FORBIDDEN);
        assert!(!data.join("songs/audio").exists());

        // From the media library: by its id, from anywhere.
        state.db.media.add_files(&[file.to_string_lossy().into_owned()], None).unwrap();
        let (status, body) = call(&state, LAN, "PUT", &uri, Some(json!({ "items": [{ "media_id": 1 }, { "media_id": 77 }] }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(!body.contains("songs/audio"), "no path of this computer: {body}");
        assert!(body.contains(r#""failed":[{"index":1,"reason":"missing"}]"#), "{body}");
        // The song's item in the service has it at once.
        let copy = data.join(format!("songs/audio/{id}/Музика.mp3"));
        assert_eq!(state.snapshot().service[0].background_audio, vec![copy.to_string_lossy().into_owned()]);

        let (_, body) = call(&state, LAN, "GET", &uri, None).await;
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!({ "audio": [{ "id": 1, "name": "Музика.mp3", "missing": false }] }));

        let both = json!({ "items": [{ "path": file }, { "id": 1, "name": "Музика.mp3" }] });
        let (status, body) = call(&state, LOCAL, "PUT", &uri, Some(both)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(copy.with_file_name("Музика (2).mp3").exists());
        assert_eq!(state.snapshot().service[0].background_audio.len(), 2);

        // Taken out of the service, its audio removed, and put back with Undo: without that file.
        state.service_remove(0);
        let one = json!({ "items": [{ "id": 1, "name": "Музика.mp3" }], "removed": [{ "id": 2, "name": "Музика (2).mp3" }] });
        assert_eq!(call(&state, LOCAL, "PUT", &uri, Some(one)).await.0, StatusCode::OK);
        assert_eq!(state.service_undo(false).service[0].background_audio, vec![copy.to_string_lossy().into_owned()]);
        assert_eq!(call(&state, LOCAL, "PUT", &uri, Some(json!({ "items": [{ "id": 1, "name": "Музика.mp3" }, { "path": file }] }))).await.0, StatusCode::OK);

        // A saved service carries both (one file, named by its hash, as OpenLP does); opened here
        // again, the song has its own audio.
        let service = state.snapshot().service;
        let (out, skipped) = crate::osz::export_to(&state.db, &service, None, std::io::Cursor::new(Vec::new())).unwrap();
        assert!(skipped.is_empty());
        let names: Vec<String> = zip::ZipArchive::new(out.clone()).unwrap().file_names().map(String::from).collect();
        assert!(names.contains(&"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad.mp3".to_string()), "{names:?}");
        let metrics = state.bible_box_metrics();
        let back = crate::osz::import(&state.db, std::io::Cursor::new(out.into_inner()), state.get_settings().bible_layout_style, &metrics, true, false).unwrap();
        assert_eq!(back.items[0].background_audio, service[0].background_audio);
    }
}
