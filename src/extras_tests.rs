//! Song favourites and team notes on slides through the HTTP API: stored in OpenWorship's own
//! sidecar files, changed only by devices that may change things, and never in songs.sqlite.

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tower::ServiceExt;

const LAN: [u8; 4] = [192, 168, 88, 51];
const LOCAL: [u8; 4] = [127, 0, 0, 1];
const PASSWORD: &str = "amazing-grace";

pub(crate) struct Env {
    pub _dir: tempfile::TempDir,
    pub data: std::path::PathBuf,
    pub state: Arc<crate::state::AppState>,
}

const SONG_XML: &str = r#"<song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[Първи куплет]]></verse><verse type="c" label="1"><![CDATA[Припев]]></verse><verse type="v" label="2"><![CDATA[Втори куплет]]></verse></lyrics></song>"#;

pub(crate) fn make_data(dir: &std::path::Path) -> std::path::PathBuf {
    let data = dir.join("Data");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    let songs = rusqlite::Connection::open(data.join("songs/songs.sqlite")).unwrap();
    songs
        .execute_batch(
            "CREATE TABLE authors (id INTEGER PRIMARY KEY, first_name TEXT, last_name TEXT, display_name TEXT NOT NULL);
             CREATE TABLE song_books (id INTEGER PRIMARY KEY, name TEXT NOT NULL, publisher TEXT);
             CREATE TABLE songs (id INTEGER PRIMARY KEY, title TEXT NOT NULL, alternate_title TEXT, lyrics TEXT NOT NULL, verse_order TEXT,
                 copyright TEXT, comments TEXT, ccli_number TEXT, theme_name TEXT, search_title TEXT NOT NULL, search_lyrics TEXT NOT NULL,
                 create_date DATETIME, last_modified DATETIME, \"temporary\" BOOLEAN);
             CREATE TABLE topics (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE media_files (id INTEGER PRIMARY KEY, song_id INTEGER, file_path TEXT NOT NULL, type TEXT NOT NULL, weight INTEGER, file_hash TEXT);
             CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, author_type TEXT DEFAULT '' NOT NULL);
             CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL, entry TEXT NOT NULL);
             CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL);",
        )
        .unwrap();
    for (id, title, order) in [(336, "79-mrazen-i-syden", "v1 c1 v2 c1"), (12, "amazing-grace", "")] {
        songs
            .execute(
                "INSERT INTO songs (id, title, lyrics, verse_order, search_title, search_lyrics, \"temporary\") VALUES (?1, ?2, ?3, ?4, ?2, 'x', 0)",
                rusqlite::params![id, title, SONG_XML, order],
            )
            .unwrap();
    }
    drop(songs);
    rusqlite::Connection::open(data.join("custom/custom.sqlite"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE custom_slide (id INTEGER PRIMARY KEY, title TEXT NOT NULL, text TEXT NOT NULL, credits TEXT, theme_name TEXT);
             INSERT INTO custom_slide (id, title, text, credits) VALUES (5, 'Обяви',
               '<?xml version=\"1.0\" encoding=\"UTF-8\"?><song version=\"1.0\"><lyrics><verse label=\"1\" type=\"custom\"><![CDATA[Добре дошли]]></verse><verse label=\"2\" type=\"custom\"><![CDATA[Молитва]]></verse></lyrics></song>', '');",
        )
        .unwrap();
    data
}

pub(crate) fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let data = make_data(dir.path());
    let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
    let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
    Env { _dir: dir, data, state }
}

pub(crate) struct Resp {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

pub(crate) async fn send(env: &Env, peer: [u8; 4], method: &str, uri: &str, cookie: Option<&str>, body: Option<Value>) -> Resp {
    let app = crate::api::router(Arc::clone(&env.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(c) = cookie {
        req = req.header("cookie", c);
    }
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec();
    Resp { status, headers, body }
}

/// Set a password and log a phone in; returns its Cookie header value.
pub(crate) async fn phone_logged_in(e: &Env) -> String {
    e.state.auth.set_password(Some(PASSWORD), false).unwrap();
    let r = send(e, LAN, "POST", "/api/auth/login", None, Some(json!({ "password": PASSWORD }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let set = r.headers.get("set-cookie").unwrap().to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

fn songs_sqlite_bytes(e: &Env) -> Vec<u8> {
    std::fs::read(e.data.join("songs/songs.sqlite")).unwrap()
}

#[tokio::test]
async fn favourites_need_a_logged_in_device_and_stay_out_of_songs_sqlite() {
    let e = env();
    let before = songs_sqlite_bytes(&e);
    let cookie = phone_logged_in(&e).await;

    // A phone that hasn't logged in: refused, nothing written.
    let r = send(&e, LAN, "PUT", "/api/favourites/336", None, Some(json!({ "favourite": true }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(!e.data.join("openworship_favourites.json").exists());

    // The logged-in phone stars a song; every snapshot carries the list.
    let r = send(&e, LAN, "PUT", "/api/favourites/336", Some(&cookie), Some(json!({ "favourite": true }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(r.json()["song_ids"], json!([336]));
    let snap = send(&e, LAN, "GET", "/api/state", Some(&cookie), None).await.json();
    assert_eq!(snap["favourite_songs"], json!([336]));

    // This computer needs no login. A song that isn't in the library can't be starred.
    let r = send(&e, LOCAL, "PUT", "/api/favourites/12", None, Some(json!({ "favourite": true }))).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = send(&e, LOCAL, "PUT", "/api/favourites/999", None, Some(json!({ "favourite": true }))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = send(&e, LOCAL, "GET", "/api/favourites", None, None).await;
    assert_eq!(r.json()["song_ids"], json!([12, 336]));

    let saved: Value = serde_json::from_str(&std::fs::read_to_string(e.data.join("openworship_favourites.json")).unwrap()).unwrap();
    assert!(saved["songs"]["336"].is_object() && saved["songs"]["12"].is_object());
    assert_eq!(songs_sqlite_bytes(&e), before, "OpenLP's database is untouched");

    // Unstar; deleting a song drops its star.
    let r = send(&e, LOCAL, "PUT", "/api/favourites/12", None, Some(json!({ "favourite": false }))).await;
    assert_eq!(r.json()["song_ids"], json!([336]));
    let r = send(&e, LOCAL, "DELETE", "/api/songs/336", None, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(e.state.db.favourites.ids().is_empty());
}

#[test]
fn favourites_of_songs_deleted_elsewhere_are_pruned_at_start() {
    let dir = tempfile::tempdir().unwrap();
    let data = make_data(dir.path());
    // Song 77 was deleted in OpenLP while OpenWorship was closed.
    std::fs::write(
        data.join("openworship_favourites.json"),
        r#"{"version": 1, "songs": {"12": {"added": "2026-12-01 10:00:00"}, "77": {"added": "2026-12-01 10:00:00"}}}"#,
    )
    .unwrap();
    let db = crate::db::Database::open(data.clone()).unwrap();
    assert_eq!(db.favourites.ids(), vec![12]);
    let saved = std::fs::read_to_string(data.join("openworship_favourites.json")).unwrap();
    assert!(!saved.contains("\"77\""));
}
