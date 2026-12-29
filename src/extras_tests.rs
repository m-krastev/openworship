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

#[tokio::test]
async fn team_notes_follow_the_verse_and_reach_stage_but_need_a_login_to_change() {
    let e = env();
    let before = songs_sqlite_bytes(&e);
    let cookie = phone_logged_in(&e).await;
    let song = send(&e, LOCAL, "GET", "/api/songs/336", None, None).await.json();
    let keys: Vec<&str> = song["slides"].as_array().unwrap().iter().map(|s| s["openlp_key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["v1", "c1", "v2", "c1"]);
    assert_eq!(send(&e, LOCAL, "POST", "/api/preview", None, Some(json!({ "item": song, "slide_index": 0 }))).await.status, StatusCode::OK);
    assert_eq!(send(&e, LOCAL, "POST", "/api/service/add", None, Some(song.clone())).await.status, StatusCode::OK);

    // Not logged in: refused.
    let body = json!({ "where": "preview", "slide_index": 1, "note": "Band repeats\nthe chorus twice" });
    assert_eq!(send(&e, LAN, "PUT", "/api/slide-notes", None, Some(body.clone())).await.status, StatusCode::UNAUTHORIZED);
    // Logged in: saved on the chorus of song 336, cleaned to one line.
    let r = send(&e, LAN, "PUT", "/api/slide-notes", Some(&cookie), Some(body)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(r.json(), json!({ "note": "Band repeats the chorus twice", "scope": "song" }));

    // Every chorus in Preview and in the service shows it; the other verses don't.
    let snap = send(&e, LOCAL, "GET", "/api/state", None, None).await.json();
    let both = json!({ "1": "Band repeats the chorus twice", "3": "Band repeats the chorus twice" });
    assert_eq!(snap["team_notes"]["preview"], both);
    assert_eq!(snap["team_notes"]["service"][0], both);
    // Another song live: its own notes (none).
    let other = send(&e, LOCAL, "GET", "/api/songs/12", None, None).await.json();
    send(&e, LOCAL, "POST", "/api/live", None, Some(json!({ "item": other, "slide_index": 0 }))).await;
    let snap = send(&e, LOCAL, "GET", "/api/state", None, None).await.json();
    assert_eq!(snap["team_notes"]["live"], json!({}));

    let saved: Value = serde_json::from_str(&std::fs::read_to_string(e.data.join("openworship_slide_notes.json")).unwrap()).unwrap();
    assert_eq!(saved["songs"]["336"]["c1"], "Band repeats the chorus twice");
    assert_eq!(songs_sqlite_bytes(&e), before, "OpenLP's database is untouched");

    // A slide that isn't there, a place that doesn't exist.
    let r = send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(json!({ "where": "preview", "slide_index": 9, "note": "x" }))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(json!({ "where": "display", "slide_index": 0, "note": "x" }))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // An empty note removes it.
    let r = send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(json!({ "where": "service", "service_index": 0, "slide_index": 3, "note": "" }))).await;
    assert_eq!(r.status, StatusCode::OK);
    let snap = send(&e, LOCAL, "GET", "/api/state", None, None).await.json();
    assert_eq!(snap["team_notes"]["preview"], json!({}));
}

#[tokio::test]
async fn a_note_goes_to_the_verse_it_was_typed_for() {
    let e = env();
    let s = &e.state;
    s.service_add(s.db.songs.get_service_item(336).unwrap().unwrap());
    s.service_select(0, true);
    let item = s.snapshot().service[0].clone();
    let had: Vec<String> = item.slides.iter().map(|s| s.raw_text.clone()).collect();
    let turned = json!([{ "from": 1, "text": had[1] }, { "from": 0, "text": had[0] }]);
    send(&e, LOCAL, "POST", "/api/words", None, Some(json!({ "id": item.id, "had": had, "slides": turned }))).await;
    s.service_undo(false);
    // The service has V1 first again; Live still has the chorus there.
    let put = |place: &str, text: &str| json!({ "where": place, "item": item.id, "slide_index": 0, "note": place, "text": text });
    for (place, text) in [("service", &had[0]), ("live", &had[1])] {
        assert_eq!(send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(put(place, text))).await.status, StatusCode::OK);
    }
    let notes = s.db.slide_notes.item_notes(&item);
    assert_eq!((notes[&0].as_str(), notes[&1].as_str()), ("service", "live"));
    // Words that are nowhere any more: no other verse gets it.
    assert_eq!(send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(put("service", "няма ги"))).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn custom_slide_and_item_notes() {
    let e = env();
    let custom = send(&e, LOCAL, "GET", "/api/custom/5", None, None).await.json();
    assert_eq!(custom["slides"].as_array().unwrap().len(), 2);
    send(&e, LOCAL, "POST", "/api/preview", None, Some(json!({ "item": custom, "slide_index": 0 }))).await;
    let r = send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(json!({ "where": "preview", "slide_index": 1, "note": "Lights down" }))).await;
    assert_eq!(r.json()["scope"], "custom");
    // The same custom slide fetched again (a new service item id) keeps the note.
    let again = send(&e, LOCAL, "GET", "/api/custom/5", None, None).await.json();
    assert_ne!(again["id"], custom["id"]);
    send(&e, LOCAL, "POST", "/api/service/add", None, Some(again)).await;
    let snap = send(&e, LOCAL, "GET", "/api/state", None, None).await.json();
    assert_eq!(snap["team_notes"]["service"][0], json!({ "1": "Lights down" }));
    // Deleting the custom slide forgets its notes.
    assert_eq!(send(&e, LOCAL, "DELETE", "/api/custom/5", None, None).await.status, StatusCode::NO_CONTENT);
    let saved = std::fs::read_to_string(e.data.join("openworship_slide_notes.json")).unwrap();
    assert!(!saved.contains("Lights down"));
}

/// Notes of items that aren't in the libraries travel in the .osz under a header key OpenLP
/// ignores; everything OpenLP reads is unchanged.
#[test]
fn item_notes_travel_in_the_service_file() {
    use crate::db::slide_notes::{NoteKey, OSZ_HEADER_KEY};
    let e = env();
    let db = &e.state.db;
    let mut song = db.songs.get_service_item(336).unwrap().unwrap();
    song.id = "song-item".into();
    db.slide_notes.set(&NoteKey::Song { song_id: 336, verse: "c1".into() }, "Twice").unwrap();
    // A custom slide that isn't in this library (came with a service): kept by item.
    let mut loose = db.custom.get_service_item(5).unwrap().unwrap();
    loose.id = "loose-item".into();
    loose.source_id = None;
    loose.title = "Не от библиотеката".into();
    db.slide_notes.set(&NoteKey::Item { item_id: "loose-item".into(), slide: 0 }, "Read slowly").unwrap();

    let (cursor, _) = crate::osz::export_to(db, &[song.clone(), loose.clone()], None, std::io::Cursor::new(Vec::new())).unwrap();
    let bytes = cursor.into_inner();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut osj = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("service_data.osj").unwrap(), &mut osj).unwrap();
    let list: Value = serde_json::from_str(&osj).unwrap();
    let h_song = &list[1]["serviceitem"]["header"];
    let h_loose = &list[2]["serviceitem"]["header"];
    assert_eq!(h_song[OSZ_HEADER_KEY], json!({ "1": "Twice", "3": "Twice" }));
    assert_eq!(h_loose[OSZ_HEADER_KEY], json!({ "0": "Read slowly" }));
    // What OpenLP's set_from_service reads is all still there.
    for key in ["title", "name", "type", "theme", "footer", "audit", "notes", "from_plugin", "capabilities"] {
        assert!(h_loose.get(key).is_some(), "{key}");
    }
    assert!(list[2]["serviceitem"]["data"].as_array().unwrap()[0]["raw_slide"].is_string());

    // Opened again in a fresh library: the loose item gets its notes under its new id.
    let dir2 = tempfile::tempdir().unwrap();
    let data2 = make_data(dir2.path());
    let db2 = crate::db::Database::open(data2).unwrap();
    let metrics = e.state.bible_box_metrics();
    let imported = crate::osz::import(&db2, std::io::Cursor::new(bytes), crate::model::BibleLayoutStyle::VersePerSlide, &metrics, false, false).unwrap();
    let loose2 = imported.items.iter().find(|i| i.title == "Не от библиотеката").unwrap();
    assert_ne!(loose2.id, "loose-item");
    assert_eq!(loose2.source_id, None);
    assert_eq!(db2.slide_notes.item_notes(loose2).get(&0).map(String::as_str), Some("Read slowly"));
    // A song that matched this library's song 336 has this library's notes (none here); one
    // that didn't match is kept by item and gets the service file's notes.
    let song2 = imported.items.iter().find(|i| i.kind == crate::model::ServiceItemKind::Song).unwrap();
    let got = db2.slide_notes.item_notes(song2);
    if song2.source_id.is_some() {
        assert!(got.is_empty(), "{got:?}");
    } else {
        assert_eq!(got.len(), 2, "{got:?}");
    }
}

/// A real server for `peer` (as if every connection came from that address), on a free port.
pub(crate) async fn serve_as(e: &Env, peer: [u8; 4]) -> u16 {
    let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app.into_make_service()).await;
    });
    port
}

/// The first snapshot a WebSocket gets, or the HTTP status it was refused with.
async fn ws_first(port: u16, query: &str, cookie: Option<&str>) -> Result<Value, u16> {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut req = format!("ws://127.0.0.1:{port}/ws?{query}").into_client_request().unwrap();
    if let Some(c) = cookie {
        req.headers_mut().insert("cookie", c.parse().unwrap());
    }
    let (mut ws, _) = match tokio_tungstenite::connect_async(req).await {
        Ok(ok) => ok,
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => return Err(r.status().as_u16()),
        Err(e) => panic!("{query}: {e}"),
    };
    loop {
        match ws.next().await.expect("a snapshot").unwrap() {
            tokio_tungstenite::tungstenite::Message::Text(t) => return Ok(serde_json::from_str(&t).unwrap()),
            _ => continue,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_notes_reach_only_the_screens_that_show_them() {
    let e = env();
    let song = send(&e, LOCAL, "GET", "/api/songs/336", None, None).await.json();
    send(&e, LOCAL, "POST", "/api/preview", None, Some(json!({ "item": song, "slide_index": 0 }))).await;
    send(&e, LOCAL, "POST", "/api/service/add", None, Some(song.clone())).await;
    send(&e, LOCAL, "POST", "/api/live", None, Some(json!({ "item": song, "slide_index": 0 }))).await;
    let r = send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(json!({ "where": "live", "slide_index": 1, "note": "Band only" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let cookie = phone_logged_in(&e).await;
    let note = json!({ "1": "Band only", "3": "Band only" });
    let none = json!({ "preview": {}, "live": {}, "service": [] });
    let live_only = json!({ "preview": {}, "live": note, "service": [] });
    let all = json!({ "preview": note, "live": note, "service": [note] });

    let local = serve_as(&e, LOCAL).await;
    let lan = serve_as(&e, LAN).await;
    let notes = |v: Result<Value, u16>| v.map(|s| s["team_notes"].clone());
    // This computer: the console sees every note; the projector and OBS (the congregation
    // sees them) none; the stage and chord screens what is live.
    assert_eq!(notes(ws_first(local, "role=control", None).await), Ok(all.clone()));
    assert_eq!(notes(ws_first(local, "role=display", None).await), Ok(none.clone()));
    assert_eq!(notes(ws_first(local, "role=obs", None).await), Ok(none.clone()));
    assert_eq!(notes(ws_first(local, "role=stage", None).await), Ok(live_only.clone()));
    assert_eq!(notes(ws_first(local, "role=chords", None).await), Ok(live_only.clone()));
    // A logged-in phone: all on the remote, the same rules for the screens.
    assert_eq!(notes(ws_first(lan, "role=remote", Some(&cookie)).await), Ok(all.clone()));
    assert_eq!(notes(ws_first(lan, "role=display", Some(&cookie)).await), Ok(none.clone()));
    // A screen that hasn't logged in (viewing allowed): never more than the live notes,
    // whatever role it names.
    assert_eq!(notes(ws_first(lan, "role=stage", None).await), Ok(live_only.clone()));
    assert_eq!(notes(ws_first(lan, "role=chords", None).await), Ok(live_only.clone()));
    assert_eq!(notes(ws_first(lan, "role=obs", None).await), Ok(none.clone()));
    assert_eq!(notes(ws_first(lan, "role=control", None).await), Err(401));
    match notes(ws_first(lan, "role=stage&role=control", None).await) {
        Ok(n) => assert_eq!(n, live_only, "a second role doesn't unlock the console's notes"),
        Err(status) => assert!(status >= 400),
    }
    // Later snapshots are cut the same way.
    use futures_util::StreamExt;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{lan}/ws?role=stage")).await.unwrap();
    let _first = ws.next().await;
    send(&e, LOCAL, "POST", "/api/preview", None, Some(json!({ "item": song, "slide_index": 1 }))).await;
    let next = loop {
        if let tokio_tungstenite::tungstenite::Message::Text(t) = ws.next().await.unwrap().unwrap() {
            break serde_json::from_str::<Value>(&t).unwrap();
        }
    };
    assert_eq!(next["preview"]["slide_index"], 1);
    assert_eq!(next["team_notes"], live_only);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn speaker_notes_reach_only_the_stage_of_a_known_device() {
    let e = env();
    // A presentation already drawn: its folder of page pictures, with the notes.
    let deck = e._dir.path().join("ab".repeat(32));
    std::fs::create_dir(&deck).unwrap();
    std::fs::write(deck.join("notes.json"), r#"["For the speaker 1",""]"#).unwrap();
    let pages: Vec<_> = (1..=2).map(|n| deck.join(format!("page-00{n}.jpg"))).collect();
    let item = crate::presentations::service_item(std::path::Path::new("/talks/a.pptx"), &pages);
    e.state.go_live(item.clone(), 0, None);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(e.state.snapshot().team_notes.speaker, None, "off by default");

    let mut rx = e.state.subscribe();
    let r = send(&e, LOCAL, "GET", "/api/settings", None, None).await;
    let mut settings = r.json();
    settings["stage_speaker_notes"] = json!(true);
    let r = send(&e, LOCAL, "PUT", "/api/settings", None, Some(settings)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    // They are read in the background, and the screens told.
    let told = async {
        while rx.recv().await.unwrap().team_notes.speaker.is_none() {}
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), told).await.expect("the notes are sent when read");

    let local = serve_as(&e, LOCAL).await;
    let lan = serve_as(&e, LAN).await;
    let speaker = |v: Result<Value, u16>| v.unwrap()["team_notes"]["speaker"].as_str().map(String::from);
    let note = Some("For the speaker 1".to_string());
    assert_eq!(speaker(ws_first(local, "role=stage", None).await), note);
    // Without a password anybody on the network may open /stage.
    for role in ["stage", "control", "remote", "chords"] {
        assert_eq!(speaker(ws_first(lan, &format!("role={role}"), None).await), None, "{role}, no password set");
    }
    let state = send(&e, LAN, "GET", "/api/state", None, None).await.body;
    assert!(!String::from_utf8_lossy(&state).contains("For the speaker"), "nor the API");
    let cookie = phone_logged_in(&e).await;
    assert_eq!(speaker(ws_first(lan, "role=stage", Some(&cookie)).await), note);
    for role in ["display", "obs", "chords", "control", "remote"] {
        for (port, cookie) in [(local, None), (lan, Some(cookie.as_str())), (lan, None)] {
            // (The console isn't there without a login.)
            let Ok(first) = ws_first(port, &format!("role={role}"), cookie).await else { continue };
            assert_eq!(speaker(Ok(first)), None, "{role}");
        }
    }
    let r = ws_first(lan, "role=stage", None).await;
    assert!(!r.unwrap().to_string().contains("For the speaker"), "a screen that hasn't logged in");

    // A page without notes, and another item.
    e.state.go_live(item, 1, None);
    assert_eq!(e.state.snapshot().team_notes.speaker, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restoring_songs_shows_the_restored_favourites_everywhere() {
    let e = env();
    let folder = e._dir.path().join("Backups");
    let r = send(&e, LOCAL, "POST", "/api/backup/folder", None, Some(json!({ "action": "set", "folder": folder }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    send(&e, LOCAL, "PUT", "/api/favourites/12", None, Some(json!({ "favourite": true }))).await;
    let r = send(&e, LOCAL, "POST", "/api/backup/now", None, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let name = send(&e, LOCAL, "GET", "/api/backups", None, None).await.json()["backups"][0]["name"].as_str().unwrap().to_string();
    send(&e, LOCAL, "PUT", "/api/favourites/336", None, Some(json!({ "favourite": true }))).await;
    assert_eq!(e.state.snapshot().favourite_songs, vec![12, 336]);

    let mut rx = e.state.subscribe();
    let r = send(&e, LOCAL, "POST", "/api/backups/restore", None, Some(json!({ "name": name, "groups": ["songs"] }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let mut last = None;
    while let Ok(snap) = rx.try_recv() {
        last = Some(snap);
    }
    assert_eq!(last.expect("a snapshot after the restore").favourite_songs, vec![12]);
}

#[tokio::test]
async fn deleting_a_song_or_custom_slide_forgets_its_entries_in_our_files() {
    let e = env();
    let item = json!([{ "type": "text", "text": "Lights" }]);
    for body in [
        json!({ "song_id": 336, "key": "c1", "items": item }),
        json!({ "song_id": 12, "key": "v1", "items": item }),
        json!({ "custom_id": 5, "index": 1, "items": item }),
    ] {
        let r = send(&e, LOCAL, "PUT", "/api/slide-items", None, Some(body)).await;
        assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    }
    let link = |id| crate::pco_links::StoredLink { song_id: id, pco_title: "x".into(), song_title: "x".into(), linked_at: String::new() };
    e.state.pco.links.set_many(vec![("p336".into(), link(336)), ("p12".into(), link(12))]).unwrap();

    assert_eq!(send(&e, LOCAL, "DELETE", "/api/songs/336", None, None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(send(&e, LOCAL, "DELETE", "/api/custom/5", None, None).await.status, StatusCode::NO_CONTENT);
    let items: Value = serde_json::from_str(&std::fs::read_to_string(e.data.join(crate::overlays::SLIDE_ITEMS_FILE)).unwrap()).unwrap();
    assert!(items["songs"].get("336").is_none(), "{items}");
    assert!(items["songs"].get("12").is_some(), "other songs keep theirs");
    assert!(items["custom"].get("5").is_none(), "{items}");
    let links: Vec<String> = e.state.pco.links.all().into_keys().collect();
    assert_eq!(links, ["p12"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lagged_websocket_resyncs_with_fresh_snapshot() {
    use futures_util::StreamExt;
    let e = env();
    let local = serve_as(&e, LOCAL).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{local}/ws?role=display"))
        .await
        .unwrap();

    // Read initial snapshot so the server is in its main loop.
    let first = match ws.next().await.unwrap().unwrap() {
        tokio_tungstenite::tungstenite::Message::Text(t) => serde_json::from_str::<Value>(&t).unwrap(),
        other => panic!("expected initial snapshot text frame, got {other:?}"),
    };
    let start_ver = first["version"].as_u64().unwrap();

    // Overflow the 64-slot broadcast channel while the client isn't reading, ending on Black.
    for _ in 0..80 {
        e.state.set_mask(crate::model::MaskMode::Normal);
    }
    let final_snap = e.state.set_mask(crate::model::MaskMode::Black);
    let expected_ver = final_snap.version;
    assert!(expected_ver >= start_ver + 81);

    // Drain messages until we receive the latest version — the lagged client must resync
    // without disconnecting and without needing another state mutation.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
    let latest = loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let msg = tokio::time::timeout(remaining, ws.next())
            .await
            .expect("timed out waiting for lagged WS resync")
            .expect("WS must stay open after lag")
            .unwrap();
        if let tokio_tungstenite::tungstenite::Message::Text(t) = msg {
            let v: Value = serde_json::from_str(&t).unwrap();
            if v.get("type").and_then(|x| x.as_str()) == Some("ping") {
                continue;
            }
            if v["version"].as_u64().unwrap_or(0) >= expected_ver {
                break v;
            }
        }
    };
    assert_eq!(latest["version"].as_u64(), Some(expected_ver));
    assert_eq!(latest["layers"]["mask"].as_str(), Some("black"));
}

/// A fresh install speaks the system's language, told by the browser of this computer; after that
/// (or in an install that has its settings) only Settings changes it.
#[tokio::test]
async fn the_first_page_opened_chooses_the_language() {
    async fn page(state: &Arc<crate::state::AppState>, peer: [u8; 4], wants: &str) -> String {
        let app = crate::api::router(Arc::clone(state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
        let req = Request::get("/control").header("host", "127.0.0.1:4317").header("accept-language", wants);
        let resp = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
        String::from_utf8(axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
    }
    let e = env();
    page(&e.state, LAN, "pl-PL").await;
    assert_eq!(e.state.get_settings().language, "en", "a phone doesn't choose");
    let html = page(&e.state, LOCAL, "ro-RO,ro;q=0.9,en;q=0.8").await;
    assert_eq!(e.state.get_settings().language, "ro");
    assert!(html.contains(r#"name="ow-language" content="ro""#), "and that very page is in it already");
    page(&e.state, LOCAL, "de-DE").await;
    assert_eq!(e.state.get_settings().language, "ro");

    let old = tempfile::tempdir().unwrap();
    let data = make_data(old.path());
    std::fs::write(data.join("openworship_settings.json"), r#"{"language":"en"}"#).unwrap();
    let db = Arc::new(crate::db::Database::open(data).unwrap());
    let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
    page(&state, LOCAL, "de-DE").await;
    assert_eq!(state.get_settings().language, "en", "an install that is in use keeps its own");
}
