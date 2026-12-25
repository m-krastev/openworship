//! OpenLP's "Replace Background" through the HTTP API: how long it stays, which outputs get it,
//! and that it never names or sends another file of this computer.

use axum::http::StatusCode;
use serde_json::{Value, json};
use std::path::PathBuf;

use crate::extras_tests::{Env, env, phone_logged_in, send};
use crate::outputs::{Output, frame};

const LAN: [u8; 4] = [192, 168, 88, 52];
const LOCAL: [u8; 4] = [127, 0, 0, 1];
const URL: &str = "/api/live/background";

/// Adds a picture to the Images library: its id and file.
async fn picture(e: &Env, name: &str, size: u32) -> (i64, PathBuf) {
    let file = e.data.join(name);
    image::RgbImage::from_pixel(size, size, image::Rgb([20, 90, 40])).save(&file).unwrap();
    let r = send(e, LOCAL, "POST", "/api/images/add", None, Some(json!({ "paths": [file] }))).await;
    (r.json()["ids"][0].as_i64().unwrap(), file)
}

async fn song_live(e: &Env, id: i64, item_id: &str, slide: usize) {
    let mut item = send(e, LOCAL, "GET", &format!("/api/songs/{id}"), None, None).await.json();
    item["id"] = json!(item_id);
    let r = send(e, LOCAL, "POST", "/api/live", None, Some(json!({ "item": item, "slide_index": slide }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
}

async fn replace(e: &Env, image_id: i64) -> String {
    let r = send(e, LOCAL, "POST", URL, None, Some(json!({ "image_id": image_id }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    now(e).expect("replaced")
}

fn theme(e: &Env, name: &str) {
    let d = e.data.join("themes").join(name);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("{name}.json")), json!({ "theme_name": name }).to_string()).unwrap();
    e.state.db.themes.reload().unwrap();
}

/// The replaced background in the snapshot.
fn now(e: &Env) -> Option<String> {
    e.state.snapshot().layers.slide.background.map(|b| b.v)
}

#[tokio::test]
async fn it_stays_with_the_live_item_and_goes_with_it() {
    let e = env();
    let (green, _) = picture(&e, "green.png", 8).await;
    let (other, _) = picture(&e, "other.png", 9).await;

    // Nothing live: there is no text to put it behind.
    let r = send(&e, LOCAL, "POST", URL, None, Some(json!({ "image_id": green }))).await;
    assert_eq!(r.status, StatusCode::CONFLICT);

    song_live(&e, 336, "a", 0).await;
    assert_eq!(now(&e), None);
    let v = replace(&e, green).await;
    for uri in ["/api/live/next", "/api/live/prev", "/api/live/slide/2"] {
        send(&e, LOCAL, "POST", uri, None, None).await;
        assert_eq!(now(&e).as_ref(), Some(&v), "another slide of the same song: {uri}");
    }
    song_live(&e, 336, "a", 1).await;
    assert_eq!(now(&e).as_ref(), Some(&v), "the same item sent live again");
    for mode in ["black", "theme", "desktop", "normal"] {
        send(&e, LOCAL, "POST", "/api/layers/mask", None, Some(json!({ "mode": mode }))).await;
        assert_eq!(now(&e).as_ref(), Some(&v), "{mode}");
    }
    assert_ne!(replace(&e, other).await, v, "another picture has another address");
    replace(&e, green).await;

    // Another item: the theme's background again (OpenLP). Undo brings the song back as it was.
    song_live(&e, 12, "b", 0).await;
    assert_eq!(now(&e), None);
    send(&e, LOCAL, "POST", "/api/live/undo", None, None).await;
    assert_eq!(now(&e).as_ref(), Some(&v));
    // Undo within the song changes the slide only.
    send(&e, LOCAL, "POST", "/api/live/undo", None, None).await;
    assert_eq!(now(&e).as_ref(), Some(&v));

    send(&e, LOCAL, "POST", "/api/layers/clear/all", None, None).await;
    assert_eq!(now(&e), None);
    send(&e, LOCAL, "POST", "/api/live/undo", None, None).await;
    assert_eq!(now(&e).as_ref(), Some(&v));

    let r = send(&e, LOCAL, "DELETE", URL, None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(now(&e), None);
    // Taken off, then a slide back: it doesn't return.
    send(&e, LOCAL, "POST", "/api/live/next", None, None).await;
    send(&e, LOCAL, "POST", "/api/live/undo", None, None).await;
    assert_eq!(now(&e), None);
}

#[tokio::test]
async fn another_theme_for_the_live_item_brings_its_own_background() {
    let e = env();
    theme(&e, "Blue");
    theme(&e, "Red");
    let (green, _) = picture(&e, "green.png", 8).await;
    e.state.set_default_theme(Some("Blue".into()));
    song_live(&e, 336, "a", 0).await;
    let v = replace(&e, green).await;
    send(&e, LOCAL, "PATCH", "/api/settings", None, Some(json!({ "all_caps": true }))).await;
    e.state.set_default_theme(Some("Blue".into()));
    assert_eq!(now(&e).as_ref(), Some(&v), "the same theme");
    e.state.set_default_theme(Some("Red".into()));
    assert_eq!(now(&e), None);

    replace(&e, green).await;
    e.state.apply_theme_to_target("preview", None, Some("Blue".into()));
    assert!(now(&e).is_some());
    e.state.apply_theme_to_target("live", None, Some("Blue".into()));
    assert_eq!(now(&e), None);
}

#[tokio::test]
async fn only_outputs_with_the_live_themes_background_get_it() {
    let e = env();
    theme(&e, "Blue");
    let (green, _) = picture(&e, "green.png", 8).await;
    song_live(&e, 336, "a", 0).await;
    let v = replace(&e, green).await;
    let outputs = [
        (json!({ "id": "hall" }), true),
        (json!({ "id": "gone-theme", "theme": "Nope" }), true),
        (json!({ "id": "own-theme", "theme": "Blue" }), false),
        (json!({ "id": "key", "background": "color" }), false),
        (json!({ "id": "stream", "background": "transparent" }), false),
        (json!({ "id": "third", "mode": "lower_third" }), false),
        (json!({ "id": "lobby", "slides": false }), false),
    ];
    let shown = |id: &str| {
        let f: Value = serde_json::from_str(&frame(&e.state, e.state.snapshot(), Some(id)).unwrap()).unwrap();
        f["layers"]["slide"].get("background").cloned()
    };
    assert_eq!(shown("main"), Some(json!({ "v": v })));
    for (o, gets) in outputs {
        let o: Output = serde_json::from_value(o).unwrap();
        let id = o.id.clone();
        e.state.outputs.put(o).unwrap();
        assert_eq!(shown(&id).is_some(), gets, "{id}");
    }
}

#[tokio::test]
async fn pages_get_the_picture_and_no_path() {
    let e = env();
    let (green, file) = picture(&e, "green.png", 8).await;
    song_live(&e, 336, "a", 0).await;
    let v = replace(&e, green).await;
    let snap = String::from_utf8(send(&e, LOCAL, "GET", "/api/state", None, None).await.body).unwrap();
    assert!(!snap.contains("green.png"), "no file name or path in the snapshot");

    // A screen without a login gets the picture; it can't choose one.
    let phone = phone_logged_in(&e).await;
    let uri = format!("{URL}?v={v}&w=960");
    let r = send(&e, LAN, "GET", &uri, None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, std::fs::read(&file).unwrap());
    let r = send(&e, LAN, "POST", URL, None, Some(json!({ "image_id": green }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&e, LAN, "DELETE", URL, None, None).await.status, StatusCode::UNAUTHORIZED);
    // A phone that logged in can, but only a picture of the library.
    let r = send(&e, LAN, "POST", URL, Some(&phone), Some(json!({ "image_id": green }))).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = send(&e, LAN, "POST", URL, Some(&phone), Some(json!({ "image_id": 999 }))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = send(&e, LAN, "POST", URL, Some(&phone), Some(json!({ "path": "/etc/hosts" }))).await;
    assert!(r.status.is_client_error());

    // Out of the library, the live picture is still served; after a reset nothing is.
    e.state.db.images.delete_items(&[green]).unwrap();
    assert_eq!(send(&e, LAN, "GET", &uri, None, None).await.status, StatusCode::OK);
    e.state.reset_live_background();
    assert_eq!(send(&e, LAN, "GET", &uri, None, None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_restart_keeps_it_with_the_live_item() {
    let e = env();
    let (green, file) = picture(&e, "green.png", 8).await;
    song_live(&e, 336, "a", 0).await;
    let v = replace(&e, green).await;
    e.state.flush_persisted();
    let again = || {
        let db = std::sync::Arc::new(crate::db::Database::open(e.data.clone()).unwrap());
        crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0)
    };
    let st = again();
    assert_eq!(st.snapshot().layers.slide.background.map(|b| b.v).as_ref(), Some(&v));
    assert_eq!(st.live_background_file(&v), Some(file));

    // A state file changed by hand can't make the server send something else.
    let state_file = e.data.join("openworship_state.json");
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&state_file).unwrap()).unwrap();
    saved["layers"]["slide"]["background"]["path"] = json!(state_file);
    std::fs::write(&state_file, saved.to_string()).unwrap();
    let e2 = Env { _dir: tempfile::tempdir().unwrap(), data: e.data.clone(), state: again() };
    assert_eq!(send(&e2, LOCAL, "GET", &format!("{URL}?v={v}"), None, None).await.status, StatusCode::NOT_FOUND);
}
