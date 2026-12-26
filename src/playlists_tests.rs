//! The playlist routes, from this computer and from a phone. What mpv does with a list is tested
//! with a real one in web/e2e/playlists.spec.js.

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tower::ServiceExt;

use crate::state::AppState;

const LAN: [u8; 4] = [192, 168, 88, 50];

async fn call(state: &Arc<AppState>, method: &str, uri: &str, body: Value) -> (StatusCode, String) {
    let app = crate::api::router(Arc::clone(state)).layer(MockConnectInfo(SocketAddr::from((LAN, 50000))));
    let req = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    let resp = app.oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

fn names(json: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(json).unwrap();
    v[0]["tracks"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn a_playlist_takes_only_audio_from_the_library_and_tells_no_paths() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
    let files: Vec<String> = ["one.mp3", "two.ogg", "film.mp4"]
        .iter()
        .map(|n| {
            let p = dir.path().join(n);
            std::fs::write(&p, n).unwrap();
            p.to_string_lossy().into_owned()
        })
        .collect();
    db.media.add_files(&files, None).unwrap();
    let ids: Vec<i64> = db.media.list().unwrap().iter().map(|m| m.id).collect();
    let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
    assert_eq!(state.snapshot().playlists_version, 0);
    assert!(!serde_json::to_string(&state.snapshot()).unwrap().contains("playlist"), "nothing in the snapshot while there is none");

    assert_eq!(call(&state, "POST", "/api/playlists", json!({ "name": " " })).await.0, StatusCode::BAD_REQUEST);
    let (_, made) = call(&state, "POST", "/api/playlists", json!({ "name": "Преди службата" })).await;
    let id = serde_json::from_str::<Value>(&made).unwrap()["id"].as_str().unwrap().to_string();
    let mut all = ids.clone();
    all.push(999);
    let (status, body) = call(&state, "POST", &format!("/api/playlists/{id}/tracks"), json!({ "media": all })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&body), ["one.mp3", "two.ogg"], "no video, nothing unknown");
    assert!(!body.contains(&*dir.path().to_string_lossy()), "no paths: {body}");
    assert_eq!(state.snapshot().playlists_version, 2);
    // A path is not a track.
    let (status, _) = call(&state, "POST", &format!("/api/playlists/{id}/tracks"), json!({ "media": [files[0]] })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // A file that is gone is shown as such; with none left, Play says so instead of doing nothing.
    std::fs::remove_file(&files[0]).unwrap();
    std::fs::remove_file(&files[1]).unwrap();
    let (_, body) = call(&state, "GET", "/api/playlists", json!(null)).await;
    assert!(body.contains(r#""exists":false"#), "{body}");
    let (status, _) = call(&state, "POST", &format!("/api/playlists/{id}/play"), json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!state.mpv.status().playing);

    let (_, body) = call(&state, "DELETE", &format!("/api/playlists/{id}"), json!(null)).await;
    assert_eq!(body, "[]");
    assert_eq!(call(&state, "POST", &format!("/api/playlists/{id}/play"), json!({})).await.0, StatusCode::NOT_FOUND);
}
