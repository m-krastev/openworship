//! Requests from another device on the church network (the server listens on all addresses so
//! phones can use /remote, and has no login): they must not read or write files on this computer
//! by path, change credentials or this computer's audio output, or make the server start programs.

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use tower::ServiceExt;

const LAN: [u8; 4] = [192, 168, 88, 50];
const LOCAL: [u8; 4] = [127, 0, 0, 1];

struct Env {
    _dir: tempfile::TempDir,
    data: std::path::PathBuf,
    secret: std::path::PathBuf,
    state: Arc<crate::state::AppState>,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "TOP-SECRET").unwrap();
    let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
    let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
    Env { _dir: dir, data, secret, state }
}

async fn call(env: &Env, peer: [u8; 4], method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Vec<u8>) {
    let app = crate::api::router(Arc::clone(&env.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, bytes.to_vec())
}

fn picture_item(path: &Path) -> Value {
    json!({
        "id": "x", "kind": "image", "title": "x", "subtitle": null,
        "slides": [{ "id": "s", "tag": "1", "openlp_key": null, "section_type": "other", "text": "", "raw_text": "",
                     "footer": null, "verse_ref": null, "bible_meta": null, "image": path }],
        "notes": "", "theme_name": null, "source_id": null, "authors": null, "copyright": null,
        "ccli_number": null, "media_path": null, "macro_id": null
    })
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[tokio::test]
async fn song_import_preview_is_local_only() {
    let e = env();
    let body = json!({ "format": "generic", "paths": [e.secret] });
    let (status, _) = call(&e, LAN, "POST", "/api/songs/import/preview", Some(body.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&e, LOCAL, "POST", "/api/songs/import/preview", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "the console on this computer still previews by path");
}

#[tokio::test]
async fn adding_library_files_by_path_is_local_only() {
    let e = env();
    let pic = e.data.join("x.png");
    image::RgbImage::new(2, 2).save(&pic).unwrap();
    for uri in ["/api/images/add", "/api/presentations/add", "/api/media/add"] {
        let (status, _) = call(&e, LAN, "POST", uri, Some(json!({ "paths": [pic] }))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let (status, body) = call(&e, LOCAL, "POST", "/api/images/add", Some(json!({ "paths": [pic] }))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(contains(&body, b"\"added\":1"));
}

/// The media library from a phone: its folders are the library's business, like the Images
/// library's; a video's small picture is asked for by id, and only a video has one.
#[tokio::test]
async fn media_folders_and_thumbnails_from_the_network() {
    let e = env();
    let film = e.data.join("intro.mp4");
    std::fs::write(&film, "not really a film").unwrap();
    assert_eq!(call(&e, LOCAL, "POST", "/api/media/add", Some(json!({ "paths": [film, e.secret] }))).await.0, StatusCode::OK);
    assert_eq!(call(&e, LAN, "POST", "/api/media/pick", Some(json!({}))).await.0, StatusCode::FORBIDDEN);
    let (status, body) = call(&e, LAN, "POST", "/api/media/folders", Some(json!({ "name": "Коледа" }))).await;
    assert_eq!(status, StatusCode::OK);
    let folder = serde_json::from_slice::<Value>(&body).unwrap()["id"].as_i64().unwrap();
    let tree: Value = serde_json::from_slice(&call(&e, LAN, "GET", "/api/media", None).await.1).unwrap();
    let item = tree["items"].as_array().unwrap().iter().find(|i| i["name"] == "intro.mp4").unwrap();
    assert_eq!((&item["kind"], item["thumb"].is_string()), (&json!("video"), true));
    let id = item["id"].as_i64().unwrap();
    let to = json!({ "ids": [id], "folder_id": folder });
    assert_eq!(call(&e, LAN, "POST", "/api/media/move", Some(to)).await.0, StatusCode::OK);
    let list: Value = serde_json::from_slice(&call(&e, LAN, "GET", "/api/media/library", None).await.1).unwrap();
    assert!(list.as_array().unwrap().iter().any(|i| i["name"] == "intro.mp4" && i["folder"] == "Коледа"), "{list}");

    // While a video plays none is made; nothing but a picture ever comes back, and no path.
    e.state.mpv.pretend_playing(true, false);
    for i in tree["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).chain([99]) {
        let (status, body) = call(&e, LAN, "GET", &format!("/api/media/{i}/thumb"), None).await;
        assert!(matches!(status, StatusCode::SERVICE_UNAVAILABLE | StatusCode::NOT_FOUND), "{status}");
        assert!(body.is_empty());
    }
    with_password(&e);
    assert_eq!(call(&e, LAN, "GET", &format!("/api/media/{id}/thumb"), None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn credentials_and_the_audio_output_are_local_only() {
    let e = env();
    // Answered before anything is started or saved.
    for (method, uri, body) in [
        ("GET", "/api/mpv/audio-devices", None),
        ("POST", "/api/mpv/audio-device", Some(json!({ "name": "wasapi/{0.0.0.00000000}.{usb}" }))),
        ("POST", "/api/pco/config", Some(json!({ "app_id": "a", "secret": "b", "base_url": "http://127.0.0.1:9" }))),
        ("DELETE", "/api/pco/config", None),
        ("POST", "/api/updates/check", Some(json!({ "by_hand": true }))),
        ("POST", "/api/updates/dismiss", Some(json!({ "version": "9.9.9" }))),
        ("GET", "/api/youtube/program", None),
        ("POST", "/api/youtube/program", None),
        ("POST", "/api/youtube/settings", Some(json!({ "options": "--proxy http://10.0.0.7:8080" }))),
        ("GET", "/api/mpv/options", None),
        ("POST", "/api/mpv/options", Some(json!({ "options": "--deinterlace" }))),
    ] {
        let (status, _) = call(&e, LAN, method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(!e.data.join("openworship_pco.json").exists());
    assert_eq!(e.state.get_settings().audio_device, "auto");
}

/// A web page can be added from a tablet, but the address is not a way to look at this computer or
/// the church's network (more in webpage_tests.rs).
#[tokio::test]
async fn web_pages_from_the_network_are_on_the_internet() {
    let e = env();
    for host in ["127.0.0.1:9", "192.168.88.1", "[fe80::1]"] {
        let url = format!("http://{host}/");
        let (status, body) = call(&e, LAN, "POST", "/api/web/check", Some(json!({ "url": url }))).await;
        assert_eq!((status, serde_json::from_slice::<Value>(&body).unwrap()["why"].clone()), (StatusCode::OK, json!("private")), "{host}");
        for uri in ["/api/web/item", "/api/web/change"] {
            assert_eq!(call(&e, LAN, "POST", uri, Some(json!({ "url": url }))).await.0, StatusCode::FORBIDDEN, "{uri} {host}");
        }
        let lite = json!([{ "serviceitem": { "header": { "name": "custom", "type": 1, "title": "x", "openworship_web": { "url": url } }, "data": [] } }]);
        let (_, body) = call(&e, LAN, "POST", "/api/service/import-osz", Some(lite)).await;
        assert!(contains(&body, b"\"imported\":0"), "{}", String::from_utf8_lossy(&body));
    }
    assert!(e.state.snapshot().service.is_empty());
}

#[tokio::test]
async fn a_web_page_is_seen_and_steered_only_from_a_console() {
    let e = env();
    let page = crate::webpage::item(&"http://192.0.2.1/".parse().unwrap(), "x", true, 100);
    e.state.set_preview(page.clone(), 0);
    let requests = |of: &str| {
        let (picture, act) = (format!("/api/web/picture?of={of}&item={}&after=0", page.id), json!({ "of": of, "item": page.id, "do": "down" }));
        [("GET", picture.clone(), None), ("HEAD", picture.clone(), None), ("GET", picture.replace("picture?", "picture/?"), None), ("POST", "/api/web/act".into(), Some(act))]
    };
    let [(_, picture, _), .., (_, _, act)] = requests("live");
    // Without a password the network is open; nothing is live, so nothing to see or do there.
    assert_eq!(send(&e, LAN, "GET", &picture, &[], None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(send(&e, LAN, "POST", "/api/web/act", &[], act.clone()).await.status, StatusCode::CONFLICT);
    assert_eq!(send(&e, LAN, "GET", "/api/web/picture?after=0", &[], None).await.status, StatusCode::BAD_REQUEST, "which page is always said");
    // Not from another website's page.
    let foreign = [("origin", "http://evil.example"), ("host", "127.0.0.1:4316")];
    assert_eq!(send(&e, LOCAL, "POST", "/api/web/act", &foreign, act.clone()).await.status, StatusCode::FORBIDDEN);

    with_password(&e);
    assert!(e.state.auth.allow_viewers());
    e.state.switch_lyrics(true);
    for (method, uri, body) in requests("live").into_iter().chain(requests("preview")) {
        let status = send(&e, LAN, method, &uri, &[], body).await.status;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}: a screen without a login gets nothing");
    }
    assert_eq!(e.state.web_preview.wanted(), None, "nor does it start a browser");
    let cookie = log_in(&e, LAN).await;
    let logged_in = [("cookie", cookie.as_str())];
    assert_eq!(send(&e, LAN, "GET", &picture, &logged_in, None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(send(&e, LAN, "POST", "/api/web/act", &logged_in, act).await.status, StatusCode::CONFLICT);
    assert_eq!(e.state.web_preview.wanted(), None);
    let [(_, picture, _), ..] = requests("preview");
    assert_eq!(send(&e, LAN, "GET", &picture, &logged_in, None).await.status, StatusCode::NO_CONTENT, "not there yet");
    assert!(e.state.web_preview.wanted().is_some());
}

/// Downloading a video fills this computer's disk and starts a program on it: from the network only
/// a device that has logged in may, and getting that program is for this computer alone.
#[tokio::test]
async fn youtube_downloads_are_for_this_computer_and_logged_in_devices() {
    let e = env();
    let link = json!({ "link": "https://youtu.be/dQw4w9WgXcQ" });
    let refused = |r: Resp| (r.status, String::from_utf8(r.body).unwrap());
    let forbidden = (StatusCode::FORBIDDEN, "not_allowed".to_string());
    // Past the guard: there is no yt-dlp in the tests.
    let no_program = (StatusCode::CONFLICT, "no_program".to_string());
    assert_eq!(refused(send(&e, LAN, "POST", "/api/youtube", &[], Some(link.clone())).await), forbidden);
    assert_eq!(refused(send(&e, LAN, "POST", "/api/youtube/cancel", &[], None).await), forbidden);
    assert_eq!(send(&e, LAN, "GET", "/api/youtube", &[], None).await.json()["allowed"], false);
    assert_eq!(refused(send(&e, LOCAL, "POST", "/api/youtube", &[], Some(link.clone())).await), no_program);

    with_password(&e);
    for (method, uri) in [("GET", "/api/youtube"), ("POST", "/api/youtube"), ("POST", "/api/youtube/cancel"), ("GET", "/api/youtube/program"), ("POST", "/api/youtube/program"), ("POST", "/api/youtube/settings")] {
        assert_eq!(send(&e, LAN, method, uri, &[], Some(link.clone())).await.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    let cookie = log_in(&e, LAN).await;
    let c = [("cookie", cookie.as_str())];
    assert_eq!(send(&e, LAN, "GET", "/api/youtube", &c, None).await.json()["allowed"], true);
    assert_eq!(refused(send(&e, LAN, "POST", "/api/youtube", &c, Some(link.clone())).await), no_program);
    assert_eq!(send(&e, LAN, "POST", "/api/youtube/cancel", &c, None).await.status, StatusCode::NO_CONTENT);
    for method in ["GET", "POST"] {
        assert_eq!(send(&e, LAN, method, "/api/youtube/program", &c, None).await.status, StatusCode::FORBIDDEN);
    }
    // yt-dlp's options are this computer's alone, and a form on another website can't set them either.
    let options = Some(json!({ "options": "-4" }));
    assert_eq!(send(&e, LAN, "POST", "/api/youtube/settings", &c, options.clone()).await.status, StatusCode::FORBIDDEN);
    let evil = [("host", "127.0.0.1:4317"), ("origin", "https://evil.example")];
    assert_eq!(send(&e, LOCAL, "POST", "/api/youtube/settings", &evil, options).await.status, StatusCode::FORBIDDEN);
    // Another website's page can't start one in the operator's browser.
    let r = send(&e, LOCAL, "POST", "/api/youtube", &[("host", "127.0.0.1:4317"), ("origin", "https://evil.example")], Some(link)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

/// The audio output is chosen on the computer running OpenWorship (its own sound cards); a
/// settings object saved from anywhere (a phone, or the Settings dialog's OK) leaves it alone.
#[tokio::test]
async fn only_this_computer_chooses_its_audio_output() {
    let e = env();
    let usb = "wasapi/{0.0.0.00000000}.{usb}";
    let (status, body) =
        call(&e, LOCAL, "POST", "/api/mpv/audio-device", Some(json!({ "name": usb, "description": "Speakers (USB Audio CODEC)" }))).await;
    assert_eq!(status, StatusCode::OK);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["selected"], json!(usb));
    assert_eq!(v["selected_description"], json!("Speakers (USB Audio CODEC)"));
    assert_eq!(e.state.mpv.status().audio_device, usb);
    let bad = json!({ "name": "wasapi/\nx" });
    assert_eq!(call(&e, LOCAL, "POST", "/api/mpv/audio-device", Some(bad)).await.0, StatusCode::BAD_REQUEST);

    let mut settings: Value = serde_json::from_slice(&call(&e, LAN, "GET", "/api/settings", None).await.1).unwrap();
    settings["audio_device"] = json!("wasapi/elsewhere");
    settings["audio_device_description"] = json!("Elsewhere");
    for peer in [LAN, LOCAL] {
        assert_eq!(call(&e, peer, "PUT", "/api/settings", Some(settings.clone())).await.0, StatusCode::OK);
        let saved = e.state.get_settings();
        assert_eq!(saved.audio_device, usb);
        assert_eq!(saved.audio_device_description, "Speakers (USB Audio CODEC)");
    }

    // Back to the system default (empty means the same).
    let (status, _) = call(&e, LOCAL, "POST", "/api/mpv/audio-device", Some(json!({ "name": "" }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(e.state.get_settings().audio_device, "auto");
    assert_eq!(e.state.get_settings().audio_device_description, "");
}

/// Linking a Planning Center song to a library song is like editing the song library, which
/// phones and other computers on the network may do too: allowed, but only with real ids, only
/// to songs that exist, and it writes nothing but openworship_pco_links.json.
#[tokio::test]
async fn pco_links_from_the_network() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    rusqlite::Connection::open(data.join("songs/songs.sqlite"))
        .unwrap()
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
             CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL);
             INSERT INTO songs (id, title, lyrics, search_title, search_lyrics, \"temporary\")
                 VALUES (336, '79-mrazen-i-syden', '<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[МРАЗЕН И СЪДЕН]]></verse></lyrics></song>', '79 mrazen i syden@', 'мразен и съден', 0);",
        )
        .unwrap();
    let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
    let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
    let e = Env { _dir: dir, data, secret: Default::default(), state };

    let (status, body) = call(&e, LAN, "PUT", "/api/pco/links/7118074", Some(json!({ "song_id": 336, "pco_title": "79.MРАЗЕН И СЪДЕН" }))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(contains(&body, "79-mrazen-i-syden".as_bytes()));
    // Not an id (would be a path inside Planning Center's API): refused.
    let (status, _) = call(&e, LAN, "PUT", "/api/pco/links/..%2F1", Some(json!({ "song_id": 336 }))).await;
    assert_ne!(status, StatusCode::OK);
    let (status, _) = call(&e, LAN, "POST", "/api/pco/links", Some(json!({ "links": [{ "pco_song_id": "a/b", "song_id": 336 }] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A library song that doesn't exist: refused, nothing saved.
    let (status, _) = call(&e, LAN, "PUT", "/api/pco/links/1", Some(json!({ "song_id": 9999 }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, body) = call(&e, LAN, "GET", "/api/pco/links", None).await;
    let list: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["link"]["broken"], json!(false));
    let saved = std::fs::read_to_string(e.data.join("openworship_pco_links.json")).unwrap();
    assert!(saved.contains("\"7118074\"") && saved.contains("\"song_id\": 336"));
    let (status, body) = call(&e, LAN, "DELETE", "/api/pco/links/7118074", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(contains(&body, b"\"removed\":true"));
}

#[tokio::test]
async fn only_this_computer_chooses_where_obs_text_files_go() {
    let e = env();
    let base = e.secret.parent().unwrap();
    let (chosen, elsewhere) = (base.join("chosen"), base.join("elsewhere"));
    let set = |dir: &Path| json!({ "action": "set", "folder": dir });
    let (status, _) = call(&e, LAN, "POST", "/api/obs/text/folder", Some(set(&elsewhere))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&e, LAN, "POST", "/api/obs/text/folder", Some(json!({ "action": "pick" }))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "no dialog for other devices either");
    // The console on this computer chooses the folder (before anything is switched on, so this
    // test never writes into the real app-data folder).
    let (status, body) = call(&e, LOCAL, "POST", "/api/obs/text/folder", Some(set(&chosen))).await;
    assert_eq!(status, StatusCode::OK);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["folder"], json!(chosen.display().to_string()));
    let (status, _) = call(&e, LOCAL, "POST", "/api/obs/text/folder", Some(json!({ "action": "set", "folder": "relative/dir" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Saving the settings from a phone (with the folder changed in them) switches the files on,
    // but leaves the folder alone; so does the console here (only the folder route changes it).
    let mut settings: Value = serde_json::from_slice(&call(&e, LAN, "GET", "/api/settings", None).await.1).unwrap();
    settings["obs_text_files"] = json!(true);
    settings["obs_text_folder"] = json!(elsewhere);
    for peer in [LAN, LOCAL] {
        assert_eq!(call(&e, peer, "PUT", "/api/settings", Some(settings.clone())).await.0, StatusCode::OK);
        let saved = e.state.get_settings();
        assert!(saved.obs_text_files);
        assert_eq!(saved.obs_text_folder.as_deref(), Some(chosen.to_str().unwrap()));
    }
    // Nor by sending only that field.
    assert_eq!(call(&e, LAN, "PATCH", "/api/settings", Some(json!({ "obs_text_folder": elsewhere }))).await.0, StatusCode::OK);
    assert_eq!(e.state.get_settings().obs_text_folder.as_deref(), Some(chosen.to_str().unwrap()));
    e.state.obs_text.blank_and_flush();
    assert!(chosen.join("current.txt").exists());
    assert!(!elsewhere.exists());
}

#[tokio::test]
async fn saving_one_setting_leaves_the_others_alone() {
    let e = env();
    let was = e.state.get_settings();
    assert_eq!(call(&e, LAN, "PATCH", "/api/settings", Some(json!({ "all_caps": !was.all_caps }))).await.0, StatusCode::OK);
    assert_eq!(call(&e, LOCAL, "PATCH", "/api/settings", Some(json!({ "ccli_number": "4321" }))).await.0, StatusCode::OK);
    let mut want = serde_json::to_value(&was).unwrap();
    want["all_caps"] = json!(!was.all_caps);
    want["ccli_number"] = json!("4321");
    assert_eq!(serde_json::to_value(e.state.get_settings()).unwrap(), want);
    // Something that isn't a setting's value changes nothing.
    assert_eq!(call(&e, LAN, "PATCH", "/api/settings", Some(json!({ "all_caps": "maybe", "ccli_number": "1" }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(serde_json::to_value(e.state.get_settings()).unwrap(), want);
}

/// Earlier versions had a switch for a projector program of its own ("native_projector"). It is
/// gone, but it is still in the settings people saved, and an old console may still send it.
#[tokio::test]
async fn settings_with_the_old_projector_switch_still_work() {
    let e = env();
    let was = e.state.get_settings();
    // Every kind of value, changed from its default.
    let mut want = serde_json::to_value(&was).unwrap();
    for (key, value) in [
        ("all_caps", json!(!was.all_caps)),
        ("open_on_start", json!(!was.open_on_start)),
        ("low_power", json!(true)),
        ("transition", json!("fade_out_in")),
        ("transition_direction", json!("up")),
        ("transition_ms", json!(750)),
        ("ccli_number", json!("4321")),
        ("default_loop_interval_secs", json!(17)),
        ("shortcuts", json!({ "blank": ["B", ""] })),
        ("display_screen", json!({ "index": 1, "label": "Epson", "device": "PROJ", "left": 1280, "top": 0, "width": 1024, "height": 768, "view": "stage" })),
    ] {
        assert!(want.get(key).is_some_and(|v| *v != value), "{key}: not a setting, or its default");
        want[key] = value;
    }
    let mut old = want.clone();
    old["native_projector"] = json!(true);
    std::fs::write(e.data.join("openworship_settings.json"), old.to_string()).unwrap();
    let db = Arc::new(crate::db::Database::open(e.data.clone()).unwrap());
    let e = Env { state: crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0), ..e };
    let settings = || serde_json::to_value(e.state.get_settings()).unwrap();
    assert_eq!(settings(), want);

    assert_eq!(call(&e, LOCAL, "PATCH", "/api/settings", Some(json!({ "native_projector": true }))).await.0, StatusCode::OK);
    assert_eq!(settings(), want);
    want["ccli_number"] = json!("99");
    assert_eq!(call(&e, LOCAL, "PATCH", "/api/settings", Some(json!({ "native_projector": false, "ccli_number": "99" }))).await.0, StatusCode::OK);
    assert_eq!(settings(), want);
    assert_eq!(call(&e, LOCAL, "PUT", "/api/settings", Some(old)).await.0, StatusCode::OK);
    want["ccli_number"] = json!("4321");
    assert_eq!(settings(), want);
}

#[tokio::test]
async fn pco_ids_must_be_ids() {
    let e = env();
    let (status, _) = call(&e, LAN, "GET", "/api/pco/browse/service-types/../plans", None).await;
    assert_ne!(status, StatusCode::OK);
    // Refused before Planning Center is asked (here it isn't even connected).
    let (_, body) = call(&e, LAN, "GET", "/api/pco/browse/service-types/%2E%2E/plans", None).await;
    assert!(contains(&body, b"Invalid Planning Center id"));
    let (_, body) = call(&e, LAN, "GET", "/api/pco/service-types/%2E%2E/plans", None).await;
    assert!(contains(&body, b"Invalid Planning Center id"));
    let (_, body) = call(&e, LAN, "GET", "/api/pco/browse/service-types/123/plans", None).await;
    assert!(!contains(&body, b"Invalid Planning Center id"));
}

#[tokio::test]
async fn items_from_other_devices_cannot_name_any_file() {
    let e = env();
    let pic = e.secret.with_extension("png");
    std::fs::copy(&e.secret, &pic).unwrap();
    // The exploit: put the file on a slide, then download it in the saved service or as a picture.
    for uri in ["/api/service/add", "/api/preview", "/api/live"] {
        let body = if uri == "/api/service/add" { picture_item(&e.secret) } else { json!({ "item": picture_item(&pic) }) };
        let (status, _) = call(&e, LAN, "POST", uri, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let (_, osz) = call(&e, LAN, "GET", "/api/service/export.osz", None).await;
    assert!(!contains(&osz, b"TOP-SECRET"));
    let uri = format!("/api/pictures/file?path={}", urlencoding::encode(&pic.to_string_lossy()));
    let (status, _) = call(&e, LAN, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&e, LAN, "POST", "/api/mpv/play", Some(json!({ "path": e.secret }))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A library picture is fine from the phone, and so is the same item once it's in the service.
    let lib = e.data.join("images").join("slide.png");
    image::RgbImage::new(2, 2).save(&lib).unwrap();
    let (status, _) = call(&e, LOCAL, "POST", "/api/images/add", Some(json!({ "paths": [lib] }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&e, LAN, "POST", "/api/service/add", Some(picture_item(&lib))).await;
    assert_eq!(status, StatusCode::OK);
    // The computer running OpenWorship may name any file (a typed path).
    let (status, _) = call(&e, LOCAL, "POST", "/api/preview", Some(json!({ "item": picture_item(&pic) }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&e, LAN, "POST", "/api/live", Some(json!({ "item": picture_item(&pic) }))).await;
    assert_eq!(status, StatusCode::OK, "already in Preview");
}

#[cfg(unix)]
#[tokio::test]
async fn picture_links_do_not_lead_out() {
    let e = env();
    let thumbs = e.data.join("images").join("thumbnails");
    std::fs::create_dir_all(&thumbs).unwrap();
    let link = thumbs.join("evil.png");
    std::os::unix::fs::symlink(&e.secret, &link).unwrap();
    let uri = format!("/api/pictures/file?path={}", urlencoding::encode(&link.to_string_lossy()));
    let (status, body) = call(&e, LAN, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!contains(&body, b"TOP-SECRET"));
    // A real thumbnail there is still served.
    image::RgbImage::new(2, 2).save(thumbs.join("ok.png")).unwrap();
    let uri = format!("/api/pictures/file?path={}", urlencoding::encode(&thumbs.join("ok.png").to_string_lossy()));
    assert_eq!(call(&e, LAN, "GET", &uri, None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn osz_from_another_device_cannot_point_at_local_files() {
    let e = env();
    // A "lite" service: the picture is not in the zip, only its original folder and name.
    let pic = e.secret.with_extension("png");
    image::RgbImage::new(2, 2).save(&pic).unwrap();
    let osj = json!([
        { "openlp_core": { "openlp-servicefile-version": 3 } },
        { "serviceitem": { "header": { "name": "images", "plugin": "images", "title": "Lite" },
          "data": [{ "title": pic.file_name().unwrap().to_string_lossy(), "path": pic.parent().unwrap() }] } }
    ]);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file("service_data.osj", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut z, osj.to_string().as_bytes()).unwrap();
    let bytes = z.finish().unwrap().into_inner();
    let app = |peer: [u8; 4]| crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((peer, 1))));
    let req = || Request::post("/api/service/import-osz").body(Body::from(bytes.clone())).unwrap();
    let resp = app(LAN).oneshot(req()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let v: Value = serde_json::from_slice(&axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(v["imported"], 0, "{v}");
    assert!(e.state.snapshot().service.is_empty());
    // From this computer, a lite service still finds its files.
    let resp = app(LOCAL).oneshot(req()).await.unwrap();
    let v: Value = serde_json::from_slice(&axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(v["imported"], 1, "{v}");
}

/// The notes of a presentation in the service, by its page pictures' folder; the usage of the printed item only.
#[tokio::test]
async fn printing_slides() {
    const HERE: [u8; 4] = [127, 0, 0, 1];
    let e = env();
    let dir = e.data.join("pages").join("a".repeat(64));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.json"), r#"["Първо","",""]"#).unwrap();
    let slide = |n: usize| json!({ "id": format!("p{n}"), "tag": n.to_string(), "section_type": "other", "text": "", "raw_text": "", "image": dir.join(format!("page-{n:03}.jpg")) });
    let item = |id: &str, kind: &str, slides: Value| json!({ "id": id, "kind": kind, "title": id, "subtitle": "", "notes": "", "slides": slides });
    let words = json!([{ "id": "v1", "tag": "V1", "section_type": "verse", "text": "а", "raw_text": "а" }]);
    for i in [item("deck", "presentation", json!([slide(1), slide(2), slide(3)])), item("one", "song", words.clone()), item("two", "song", words)] {
        let (status, body) = call(&e, HERE, "POST", "/api/service/add", Some(i)).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    }
    let (_, body) = call(&e, HERE, "GET", "/api/print/speaker-notes", None).await;
    let ids: Vec<String> = e.state.snapshot().service.iter().map(|i| i.id.clone()).collect();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({ &ids[0]: ["Първо", "", ""] }));
    // Without a network password, not to everybody in the building; nor what is plugged in here.
    for path in ["/api/print/speaker-notes", "/api/integrations/midi/ports"] {
        assert_eq!(call(&e, LAN, "GET", path, None).await.0, StatusCode::FORBIDDEN, "{path}");
    }
    for (what, songs) in [(Some(json!({ "item": ids[1] })), "1"), (Some(json!({ "item": null })), "2"), (None, "2")] {
        let (_, body) = call(&e, HERE, "POST", "/api/print/usage", what).await;
        assert_eq!(String::from_utf8_lossy(&body), songs);
    }
}

#[tokio::test]
async fn media_lengths_only_for_media_in_the_service() {
    let e = env();
    let (status, body) =
        call(&e, LAN, "POST", "/api/print/media-lengths", Some(json!({ "paths": [e.secret, "/etc/hosts"] }))).await;
    assert_eq!(status, StatusCode::OK);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert!(v.as_object().unwrap().values().all(Value::is_null), "{v}");
    assert!(crate::print::probed_paths().is_empty(), "nothing was probed");
}

#[tokio::test]
async fn service_file_zip_bombs_are_refused() {
    let e = env();
    let mut z = crate::zip_limits::tests::zeros_zip("big.mp3", 1024 * 1024);
    crate::zip_limits::tests::fake_size(&mut z, 0xC000_0000); // says 3 GB
    let mut zip = zip::ZipWriter::new_append(std::io::Cursor::new(z)).unwrap();
    zip.start_file("service_data.osj", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut zip, b"[]").unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((LAN, 1))));
    let resp = app.oneshot(Request::post("/api/service/import-osz").body(Body::from(bytes)).unwrap()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    assert!(contains(&body, b"too big when unpacked"), "{}", String::from_utf8_lossy(&body));

    // The index itself is read into memory: it may claim at most 64 MB.
    let mut z = crate::zip_limits::tests::zeros_zip("service_data.osj", 1024 * 1024);
    crate::zip_limits::tests::fake_size(&mut z, 100 * 1024 * 1024);
    let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((LAN, 1))));
    let resp = app.oneshot(Request::post("/api/service/import-osz").body(Body::from(z)).unwrap()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

/// What the phone view (/remote) sends, against a copy of real OpenLP data, from another
/// device: songs (with linked audio), media library entries, Bible passages and library
/// pictures still go into the service and Preview.
/// OW_TEST_DATA=/copy/of/openlp/Data cargo test lan_guard_tests::phone_flows -- --ignored
#[tokio::test]
#[ignore]
async fn phone_flows_with_real_data() {
    let data = std::path::PathBuf::from(std::env::var("OW_TEST_DATA").expect("OW_TEST_DATA"));
    let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
    let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
    let e = Env { _dir: tempfile::tempdir().unwrap(), data, secret: Default::default(), state };
    let before = e.state.snapshot().service.len();

    // A song with audio linked in OpenLP (songs/audio/<id>/...).
    let id: i64 = rusqlite::Connection::open(e.data.join("songs/songs.sqlite"))
        .unwrap()
        .query_row("SELECT song_id FROM media_files WHERE type = 'audio' AND song_id IS NOT NULL LIMIT 1", [], |r| r.get(0))
        .unwrap();
    let (status, body) = call(&e, LAN, "GET", &format!("/api/songs/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let song: Value = serde_json::from_slice(&body).unwrap();
    assert!(!song["background_audio"].as_array().unwrap().is_empty(), "song {id} has audio");
    assert_eq!(call(&e, LAN, "POST", "/api/service/add", Some(song.clone())).await.0, StatusCode::OK);
    assert_eq!(call(&e, LAN, "POST", "/api/preview", Some(json!({ "item": song }))).await.0, StatusCode::OK);
    // The same song with someone else's file as its audio is refused.
    let mut forged = song.clone();
    forged["background_audio"] = json!([e.data.join("openworship_settings.json")]);
    assert_eq!(call(&e, LAN, "POST", "/api/service/add", Some(forged)).await.0, StatusCode::FORBIDDEN);

    // A media library entry, as Remote.svelte's mediaItem() builds it.
    let (_, body) = call(&e, LAN, "GET", "/api/media/library", None).await;
    let lib: Value = serde_json::from_slice(&body).unwrap();
    let path = lib[0]["path"].as_str().unwrap().to_string();
    let mut media = picture_item(Path::new(""));
    media["kind"] = json!("media");
    media["slides"][0]["image"] = Value::Null;
    media["media_path"] = json!(path);
    assert_eq!(call(&e, LAN, "POST", "/api/service/add", Some(media)).await.0, StatusCode::OK);

    // A Bible passage.
    let (_, body) = call(&e, LAN, "GET", "/api/bibles", None).await;
    let bibles: Value = serde_json::from_slice(&body).unwrap();
    let bible = bibles[0]["id"].as_str().unwrap().to_string();
    let (status, body) = call(&e, LAN, "GET", &format!("/api/bibles/{}/lookup?ref=John%203%3A16", urlencoding::encode(&bible)), None).await;
    if status == StatusCode::OK {
        let item: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(call(&e, LAN, "POST", "/api/preview", Some(json!({ "item": item }))).await.0, StatusCode::OK);
    }
    let (_, snap) = call(&e, LAN, "GET", "/api/state", None).await;
    let snap: Value = serde_json::from_slice(&snap).unwrap();
    assert_eq!(snap["service"].as_array().unwrap().len(), before + 2);
}

// ---------------------------------------------------------------------------------------------
// Network password (src/auth.rs, src/auth_api.rs): no password → open as before; with one,
// devices log in once and keep a cookie; this computer is never asked; other websites' pages
// and foreign host names are refused.

const PASSWORD: &str = "amazing-grace";

struct Resp {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    /// The device token in Set-Cookie, as a Cookie header value.
    fn cookie(&self) -> String {
        let set = self.headers.get("set-cookie").expect("set-cookie").to_str().unwrap();
        set.split(';').next().unwrap().to_string()
    }
}

async fn send(env: &Env, peer: [u8; 4], method: &str, uri: &str, headers: &[(&str, &str)], body: Option<Value>) -> Resp {
    let app = crate::api::router(Arc::clone(&env.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
    let mut req = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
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

fn with_password(e: &Env) {
    e.state.auth.set_password(Some(PASSWORD), false).unwrap();
}

async fn log_in(e: &Env, peer: [u8; 4]) -> String {
    let r = send(e, peer, "POST", "/api/auth/login", &[("user-agent", "Mozilla/5.0 (iPhone) Safari/604.1")], Some(json!({ "password": PASSWORD }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    let set = r.headers.get("set-cookie").unwrap().to_str().unwrap();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict") && set.contains("Max-Age="), "{set}");
    r.cookie()
}

const WS: [(&str, &str); 4] = [
    ("connection", "upgrade"),
    ("upgrade", "websocket"),
    ("sec-websocket-version", "13"),
    ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
];

#[tokio::test]
async fn no_password_the_network_is_open_as_before() {
    let e = env();
    assert!(!e.state.auth.password_set());
    assert_eq!(send(&e, LAN, "GET", "/api/state", &[], None).await.status, StatusCode::OK);
    assert_eq!(send(&e, LAN, "POST", "/api/live/next", &[], None).await.status, StatusCode::OK);
    assert_eq!(send(&e, LAN, "GET", "/remote", &[], None).await.status, StatusCode::OK);
    assert_ne!(send(&e, LAN, "GET", "/ws?role=control", &WS, None).await.status, StatusCode::UNAUTHORIZED);
    let st = send(&e, LAN, "GET", "/api/auth/status", &[], None).await.json();
    assert_eq!(st["access"], "open");
    assert_eq!(st["password_set"], false);
}

#[tokio::test]
async fn with_a_password_devices_must_log_in() {
    let e = env();
    with_password(&e);
    // Control routes from another device: refused (pages go to the login page).
    for (method, uri) in [("GET", "/api/state"), ("POST", "/api/live/next"), ("GET", "/api/songs"), ("PUT", "/api/settings"), ("PATCH", "/api/settings"), ("GET", "/api/qr.svg")] {
        let r = send(&e, LAN, method, uri, &[], None).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_eq!(r.json()["error"], "login_required");
    }
    for page in ["/", "/control", "/remote?tab=service"] {
        let r = send(&e, LAN, "GET", page, &[], None).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "{page}");
        let to = r.headers.get("location").unwrap().to_str().unwrap();
        assert_eq!(to, format!("/login?next={}", urlencoding::encode(page)));
    }
    // The WebSocket without a cookie (as a console or phone page).
    assert_eq!(send(&e, LAN, "GET", "/ws?role=control", &WS, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&e, LAN, "GET", "/ws?role=remote", &WS, None).await.status, StatusCode::UNAUTHORIZED);
    // The login page and its files open.
    assert_eq!(send(&e, LAN, "GET", "/login?next=%2Fremote", &[], None).await.status, StatusCode::OK);
    assert_eq!(send(&e, LAN, "GET", "/api/auth/status", &[], None).await.json()["access"], "none");

    // This computer is never asked.
    assert_eq!(send(&e, LOCAL, "GET", "/api/state", &[], None).await.status, StatusCode::OK);
    assert_eq!(send(&e, LOCAL, "POST", "/api/live/next", &[], None).await.status, StatusCode::OK);
    assert_eq!(send(&e, LOCAL, "GET", "/control", &[], None).await.status, StatusCode::OK);
    assert_ne!(send(&e, LOCAL, "GET", "/ws?role=control", &WS, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&e, LOCAL, "GET", "/api/auth/status", &[], None).await.json()["access"], "local");

    // Wrong password: no cookie. Right password: a cookie that opens everything.
    let r = send(&e, LAN, "POST", "/api/auth/login", &[], Some(json!({ "password": "wrong" }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(r.headers.get("set-cookie").is_none());
    let cookie = log_in(&e, LAN).await;
    let c = [("cookie", cookie.as_str())];
    assert_eq!(send(&e, LAN, "GET", "/api/state", &c, None).await.status, StatusCode::OK);
    assert_eq!(send(&e, LAN, "POST", "/api/live/next", &c, None).await.status, StatusCode::OK);
    let page = send(&e, LAN, "GET", "/remote", &c, None).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.cookie(), cookie, "pages renew the cookie (browsers keep one at most 400 days)");
    assert!(send(&e, LAN, "GET", "/api/state", &c, None).await.headers.get("set-cookie").is_none(), "API calls don't");
    let ws_with_cookie: Vec<_> = WS.iter().copied().chain(c).collect();
    assert_ne!(send(&e, LAN, "GET", "/ws?role=remote", &ws_with_cookie, None).await.status, StatusCode::UNAUTHORIZED);
    let st = send(&e, LAN, "GET", "/api/auth/status", &c, None).await.json();
    assert_eq!(st["access"], "device");
    assert_eq!(st["device"]["label"], "iPhone · Safari");
    // A made-up token is not a device.
    let fake = [("cookie", "ow_device=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")];
    assert_eq!(send(&e, LAN, "GET", "/api/state", &fake, None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn only_this_computer_manages_network_access() {
    let e = env();
    // Not even before a password is set (an open network must not let a phone lock it).
    let r = send(&e, LAN, "POST", "/api/auth/password", &[], Some(json!({ "password": "taken-over" }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(!e.state.auth.password_set());
    let r = send(&e, LOCAL, "POST", "/api/auth/password", &[], Some(json!({ "password": "short" }))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "too short");
    let r = send(&e, LOCAL, "POST", "/api/auth/password", &[], Some(json!({ "password": PASSWORD }))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["password_set"], true);

    let cookie = log_in(&e, LAN).await;
    let c = [("cookie", cookie.as_str())];
    // A logged-in device still can't see or change the device list or the password.
    for (method, uri, body) in [
        ("GET", "/api/auth/settings", None),
        ("POST", "/api/auth/password", Some(json!({ "password": null }))),
        ("PUT", "/api/auth/viewers", Some(json!({ "allow": false }))),
        ("DELETE", "/api/auth/devices", None),
    ] {
        assert_eq!(send(&e, LAN, method, uri, &c, body).await.status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let list = send(&e, LOCAL, "GET", "/api/auth/settings", &[], None).await.json();
    let devices = list["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0]["last_ip"], "192.168.88.50");
    assert!(devices[0].get("token_sha256").is_none(), "token hashes stay on the server");
    let id = devices[0]["id"].as_str().unwrap().to_string();

    // Rename.
    let r = send(&e, LOCAL, "PUT", &format!("/api/auth/devices/{id}"), &[], Some(json!({ "label": "Pastor's phone" }))).await;
    assert_eq!(r.json()["devices"][0]["label"], "Pastor's phone");

    // Changing the password keeps devices logged in…
    send(&e, LOCAL, "POST", "/api/auth/password", &[], Some(json!({ "password": "new-password-2" }))).await;
    assert_eq!(send(&e, LAN, "GET", "/api/state", &c, None).await.status, StatusCode::OK);
    // …unless "log out all devices" is ticked.
    send(&e, LOCAL, "POST", "/api/auth/password", &[], Some(json!({ "password": PASSWORD, "logout_all": true }))).await;
    assert_eq!(send(&e, LAN, "GET", "/api/state", &c, None).await.status, StatusCode::UNAUTHORIZED);

    // Removing one device ends its cookie at once.
    let cookie = log_in(&e, LAN).await;
    let c = [("cookie", cookie.as_str())];
    let other = log_in(&e, [192, 168, 88, 51]).await;
    let list = send(&e, LOCAL, "GET", "/api/auth/settings", &[], None).await.json();
    let first = list["devices"][0]["id"].as_str().unwrap().to_string();
    let r = send(&e, LOCAL, "DELETE", &format!("/api/auth/devices/{first}"), &[], None).await;
    assert_eq!(r.json()["devices"].as_array().unwrap().len(), 1);
    assert_eq!(send(&e, LAN, "GET", "/api/state", &c, None).await.status, StatusCode::UNAUTHORIZED, "revoked");
    let o = [("cookie", other.as_str())];
    assert_eq!(send(&e, [192, 168, 88, 51], "GET", "/api/state", &o, None).await.status, StatusCode::OK);
    // Remove all.
    send(&e, LOCAL, "DELETE", "/api/auth/devices", &[], None).await;
    assert_eq!(send(&e, [192, 168, 88, 51], "GET", "/api/state", &o, None).await.status, StatusCode::UNAUTHORIZED);

    // Removing the password opens the network again.
    send(&e, LOCAL, "POST", "/api/auth/password", &[], Some(json!({ "password": null }))).await;
    assert_eq!(send(&e, LAN, "GET", "/api/state", &[], None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_device_can_log_itself_out() {
    let e = env();
    with_password(&e);
    let cookie = log_in(&e, LAN).await;
    let c = [("cookie", cookie.as_str())];
    let r = send(&e, LAN, "POST", "/api/auth/logout", &c, None).await;
    assert!(r.headers.get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(send(&e, LAN, "GET", "/api/state", &c, None).await.status, StatusCode::UNAUTHORIZED);
    assert!(e.state.auth.devices().is_empty());
}

#[tokio::test]
async fn qr_pairing_codes_work_once_and_expire() {
    let e = env();
    let local: SocketAddr = (LOCAL, 1).into();
    let lan: SocketAddr = (LAN, 1).into();
    // No password: the plain address.
    assert_eq!(crate::auth_api::remote_url(&e.state, &local, "http://x:1", true), "http://x:1/remote");
    with_password(&e);
    // Only this computer's console gets a code.
    assert_eq!(crate::auth_api::remote_url(&e.state, &lan, "http://x:1", true), "http://x:1/remote");
    let url = crate::auth_api::remote_url(&e.state, &local, "http://x:1", true);
    let code = url.split("pair=").nth(1).unwrap().split('&').next().unwrap().to_string();
    assert!(url.ends_with("&next=%2Fremote"), "{url}");
    assert!(code.len() >= 20, "a long random code: {code}");
    // The QR picture itself, from either side.
    assert_eq!(send(&e, LOCAL, "GET", "/api/qr.svg", &[], None).await.status, StatusCode::OK);

    let r = send(&e, LAN, "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::OK);
    let cookie = r.cookie();
    assert_eq!(send(&e, LAN, "GET", "/api/state", &[("cookie", cookie.as_str())], None).await.status, StatusCode::OK);
    // Used once: a second phone with the same picture is not let in.
    let r = send(&e, [192, 168, 88, 52], "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.json()["error"], "bad_code");

    // Expired codes don't work.
    let url = crate::auth_api::remote_url(&e.state, &local, "http://x:1", true);
    let code = url.split("pair=").nth(1).unwrap().split('&').next().unwrap().to_string();
    e.state.auth.expire_pair_codes();
    let r = send(&e, [192, 168, 88, 53], "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // Setting a new password drops codes not yet used.
    let url = crate::auth_api::remote_url(&e.state, &local, "http://x:1", true);
    let code = url.split("pair=").nth(1).unwrap().split('&').next().unwrap().to_string();
    e.state.auth.set_password(Some("another-one"), false).unwrap();
    let r = send(&e, [192, 168, 88, 54], "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_attempts_are_limited_per_address() {
    let e = env();
    with_password(&e);
    let mut last = Value::Null;
    for _ in 0..5 {
        let r = send(&e, LAN, "POST", "/api/auth/login", &[], Some(json!({ "password": "guess" }))).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
        last = r.json();
    }
    assert!(last["retry_after"].as_u64().unwrap() >= 1, "the 5th wrong try starts a wait: {last}");
    // While waiting, even the right password is not checked.
    let r = send(&e, LAN, "POST", "/api/auth/login", &[], Some(json!({ "password": PASSWORD }))).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(r.headers.get("retry-after").is_some());
    // Bad pairing codes count too.
    let r = send(&e, LAN, "POST", "/api/auth/pair", &[], Some(json!({ "code": "AAAA" }))).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    // Another device is not held up.
    assert_eq!(log_in(&e, [192, 168, 88, 60]).await.is_empty(), false);
    // The waits double.
    let a = e.state.auth.login_failed([10, 0, 0, 1].into());
    for _ in 0..4 {
        e.state.auth.login_failed([10, 0, 0, 1].into());
    }
    assert_eq!(a, None);
    assert_eq!(e.state.auth.login_failed([10, 0, 0, 1].into()), Some(2));
    assert_eq!(e.state.auth.login_failed([10, 0, 0, 1].into()), Some(4));
}

#[tokio::test]
async fn read_only_screens_open_without_login_when_allowed() {
    let e = env();
    with_password(&e);
    assert!(e.state.auth.allow_viewers(), "on by default");
    for page in ["/display", "/stage", "/obs?box=1", "/chords"] {
        assert_eq!(send(&e, LAN, "GET", page, &[], None).await.status, StatusCode::OK, "{page}");
    }
    for role in ["display", "stage", "obs", "chords"] {
        let r = send(&e, LAN, "GET", &format!("/ws?role={role}"), &WS, None).await;
        assert_ne!(r.status, StatusCode::UNAUTHORIZED, "{role}");
    }
    assert_ne!(send(&e, LAN, "GET", "/api/themes/Blue/bg?v=1", &[], None).await.status, StatusCode::UNAUTHORIZED);
    // …but they can't change anything, or read the library.
    for (method, uri) in [("POST", "/api/live/next"), ("POST", "/api/layers/mask"), ("GET", "/api/songs"), ("GET", "/api/state"), ("POST", "/display")] {
        assert_eq!(send(&e, LAN, method, uri, &[], None).await.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    // Switched off on this computer: the screens need a login too.
    send(&e, LOCAL, "PUT", "/api/auth/viewers", &[], Some(json!({ "allow": false }))).await;
    assert_eq!(send(&e, LAN, "GET", "/display", &[], None).await.status, StatusCode::SEE_OTHER);
    assert_eq!(send(&e, LAN, "GET", "/ws?role=display", &WS, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&e, LOCAL, "GET", "/display", &[], None).await.status, StatusCode::OK, "the projector window on this computer");
}

#[tokio::test]
async fn only_the_lyrics_page_and_its_feed_need_no_login() {
    let e = env();
    with_password(&e);
    // Off: there is nothing, however the address is typed.
    for uri in ["/lyrics", "/lyrics/", "/lyrics/live"] {
        assert_eq!(send(&e, LAN, "GET", uri, &[], None).await.status, StatusCode::NOT_FOUND, "{uri}");
    }
    e.state.switch_lyrics(true);
    let page = send(&e, LAN, "GET", "/lyrics", &[], None).await;
    let typed = send(&e, LAN, "GET", "/lyrics/", &[], None).await;
    assert_eq!((page.status, typed.status), (StatusCode::OK, StatusCode::OK));
    assert!(page.body == typed.body && String::from_utf8_lossy(&typed.body).contains("/lyrics/live"), "the page, not the console");
    // Everything around them asks for the password.
    for uri in ["/lyrics//", "/lyrics/live/", "/lyrics/x", "/lyrics/control", "//lyrics", "/lyric", "/Lyrics", "/lyrics%2F", "/"] {
        assert_eq!(send(&e, LAN, "GET", uri, &[], None).await.status, StatusCode::SEE_OTHER, "{uri}");
    }
    for uri in ["/lyrics", "/lyrics/", "/lyrics/live"] {
        assert_eq!(send(&e, LAN, "POST", uri, &[], None).await.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn other_websites_and_foreign_host_names_are_refused() {
    let e = env();
    let same = [("host", "127.0.0.1:4317"), ("origin", "http://127.0.0.1:4317")];
    assert_eq!(send(&e, LOCAL, "POST", "/api/live/next", &same, None).await.status, StatusCode::OK);
    // No Origin (curl, OBS): fine.
    assert_eq!(send(&e, LOCAL, "POST", "/api/live/next", &[("host", "127.0.0.1:4317")], None).await.status, StatusCode::OK);
    // A page from another website, open in a browser on this computer.
    for origin in ["https://evil.example.com", "http://localhost:5173", "null", "http://127.0.0.1:4318"] {
        let h = [("host", "127.0.0.1:4317"), ("origin", origin)];
        let r = send(&e, LOCAL, "POST", "/api/quit", &h, None).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{origin}");
        assert_eq!(r.json()["error"], "cross_site");
        let ws: Vec<_> = WS.iter().copied().chain(h).collect();
        assert_eq!(send(&e, LOCAL, "GET", "/ws?role=control", &ws, None).await.status, StatusCode::FORBIDDEN, "ws {origin}");
    }
    // Reading with a GET from another page is the browser's business (no CORS headers): allowed.
    let h = [("host", "127.0.0.1:4317"), ("origin", "https://evil.example.com")];
    assert_eq!(send(&e, LOCAL, "GET", "/api/info", &h, None).await.status, StatusCode::OK);
    // DNS rebinding: a name that isn't this computer's, even for reads.
    let h = [("host", "evil.example.com:4317")];
    assert_eq!(send(&e, LOCAL, "GET", "/api/state", &h, None).await.status, StatusCode::FORBIDDEN);
    let h = [("host", "evil.example.com:4317"), ("origin", "http://evil.example.com:4317")];
    assert_eq!(send(&e, LOCAL, "POST", "/api/quit", &h, None).await.status, StatusCode::FORBIDDEN);
    // The phone, by this computer's LAN address.
    let h = [("host", "192.168.88.10:4317"), ("origin", "http://192.168.88.10:4317")];
    assert_eq!(send(&e, LAN, "POST", "/api/live/next", &h, None).await.status, StatusCode::OK);
    // A file upload from the console (streamed to disk) passes the guard.
    let h = [("host", "127.0.0.1:4317"), ("origin", "http://127.0.0.1:4317")];
    let r = send(&e, LOCAL, "POST", "/api/songs/import/upload?name=x.txt", &h, None).await;
    assert_ne!(r.status, StatusCode::FORBIDDEN);
}

/// Backups: only the computer running OpenWorship chooses the folder, changes how many are
/// kept, backs up, lists or restores (a phone pointing backups elsewhere, or making old ones be
/// pruned, or restoring over the library, must not be possible). Every console sees the status.
#[tokio::test]
async fn only_this_computer_manages_backups() {
    let e = env();
    let base = e.secret.parent().unwrap();
    let (chosen, elsewhere) = (base.join("Backups"), base.join("elsewhere"));
    for (method, uri, body) in [
        ("POST", "/api/backup/folder", Some(json!({ "action": "set", "folder": elsewhere }))),
        ("POST", "/api/backup/folder", Some(json!({ "action": "pick" }))),
        ("POST", "/api/backup/folder", Some(json!({ "action": "default" }))),
        ("POST", "/api/backup/settings", Some(json!({ "keep": 1 }))),
        ("POST", "/api/backup/settings", Some(json!({ "auto": false }))),
        ("POST", "/api/backup/open-folder", None),
        ("POST", "/api/backup/now", None),
        ("GET", "/api/backups", None),
        ("POST", "/api/backups/restore", Some(json!({ "name": "OpenWorship backup 2026-12-21 0930.zip", "groups": ["songs"] }))),
    ] {
        let (status, _) = call(&e, LAN, method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(!elsewhere.exists());
    let (status, _) = call(&e, LAN, "GET", "/api/backup/status", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&e, LAN, "GET", "/api/backup/notice", None).await;
    assert_eq!(status, StatusCode::OK);

    // The console on this computer chooses the folder and the number kept.
    let (status, body) = call(&e, LOCAL, "POST", "/api/backup/folder", Some(json!({ "action": "set", "folder": chosen }))).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["folder"], json!(chosen.display().to_string()));
    assert_eq!(v["is_default"], json!(false));
    assert!(std::fs::read_dir(&chosen).unwrap().next().is_none(), "the write test leaves nothing behind");
    let (status, _) = call(&e, LOCAL, "POST", "/api/backup/folder", Some(json!({ "action": "set", "folder": "relative/dir" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&e, LOCAL, "POST", "/api/backup/settings", Some(json!({ "keep": 0 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&e, LOCAL, "POST", "/api/backup/settings", Some(json!({ "keep": 12 }))).await;
    assert_eq!(status, StatusCode::OK);

    // Saving all settings from a phone (with other backup settings in them) changes none.
    let mut settings: Value = serde_json::from_slice(&call(&e, LAN, "GET", "/api/settings", None).await.1).unwrap();
    settings["backup"] = json!({ "auto": false, "folder": elsewhere, "keep": 1, "keep_monthly": false, "theme_files": false });
    assert_eq!(call(&e, LAN, "PUT", "/api/settings", Some(settings)).await.0, StatusCode::OK);
    let b = e.state.get_settings().backup;
    assert_eq!((b.auto, b.keep, b.folder.as_deref()), (true, 12, Some(chosen.to_str().unwrap())));
    assert_eq!(e.state.backup.settings(), b);

    // Restoring only takes backup names from the chosen folder.
    let (status, _) = call(&e, LOCAL, "POST", "/api/backups/restore", Some(json!({ "name": "../Data/x.zip", "groups": ["songs"] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn many_guesses_at_once_are_limited_too() {
    let e = env();
    with_password(&e);
    // Twelve wrong passwords sent at the same moment: they queue for the one password check,
    // and those whose turn comes after the 5th failure are refused without being checked.
    let tries = (0..12).map(|_| send(&e, LAN, "POST", "/api/auth/login", &[], Some(json!({ "password": "guess" }))));
    let statuses: Vec<StatusCode> = futures_util::future::join_all(tries).await.into_iter().map(|r| r.status).collect();
    let checked = statuses.iter().filter(|s| **s == StatusCode::UNAUTHORIZED).count();
    let refused = statuses.iter().filter(|s| **s == StatusCode::TOO_MANY_REQUESTS).count();
    assert_eq!(checked, 5, "{statuses:?}");
    assert_eq!(refused, 7, "{statuses:?}");
}

#[tokio::test]
async fn other_websites_cannot_use_up_the_pairing_codes() {
    let e = env();
    with_password(&e);
    let local: SocketAddr = (LOCAL, 1).into();
    let url = crate::auth_api::remote_url(&e.state, &local, "http://x:1", true);
    let code = url.split("pair=").nth(1).unwrap().split('&').next().unwrap().to_string();
    // Another website's page in this computer's browser loads the QR picture many times
    // (<img> tags): it gets a picture, but no new codes push the console's one out.
    for site in ["cross-site", "same-site"] {
        for _ in 0..10 {
            let r = send(&e, LOCAL, "GET", "/api/qr.svg", &[("sec-fetch-site", site)], None).await;
            assert_eq!(r.status, StatusCode::OK);
        }
    }
    let r = send(&e, LAN, "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::OK, "the console's code still works");
    // The console's own page still makes a new code each time (here: so many that the
    // oldest goes).
    let url = crate::auth_api::remote_url(&e.state, &local, "http://x:1", true);
    let code = url.split("pair=").nth(1).unwrap().split('&').next().unwrap().to_string();
    for _ in 0..8 {
        send(&e, LOCAL, "GET", "/api/qr.svg", &[("sec-fetch-site", "same-origin")], None).await;
    }
    let r = send(&e, [192, 168, 88, 61], "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_host_header_that_is_not_text_is_refused() {
    let e = env();
    let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((LOCAL, 50000))));
    let mut req = Request::builder().method("GET").uri("/api/state").body(Body::empty()).unwrap();
    req.headers_mut().insert("host", axum::http::HeaderValue::from_bytes(b"evil\xff.example.com").unwrap());
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

/// mpv's extra options are this computer's alone; what the consoles hear is only that mpv didn't
/// start with them.
#[tokio::test]
async fn mpvs_options_are_not_told_to_anyone() {
    let e = env();
    e.state.mpv.use_options("--sub-font=Тайна", vec!["--sub-font=Тайна".into()]).unwrap();
    let (status, body) = call(&e, LOCAL, "GET", "/api/mpv/options", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({ "options": "--sub-font=Тайна" }));
    for uri in ["/api/state", "/api/settings", "/api/info"] {
        let (status, body) = call(&e, LAN, "GET", uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(!contains(&body, "Тайна".as_bytes()), "{uri}");
    }
    let (status, body) = call(&e, LOCAL, "POST", "/api/mpv/options", Some(json!({ "options": "--deinterlace --script=x.lua" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let said: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((&said["code"], &said["option"]), (&json!("not_here"), &json!("--script")));
    assert!(said["these"].as_array().unwrap().contains(&json!("--af")));
    assert_eq!(e.state.mpv.options(), "--sub-font=Тайна", "the ones from before stay");
}

/// The volume without a word of whose, as before there were two.
#[tokio::test]
async fn the_volume_of_music_or_of_videos() {
    let e = env();
    let volumes = |body: Vec<u8>| {
        let m = serde_json::from_slice::<Value>(&body).unwrap()["mpv"].take();
        ["volume", "music_volume", "video_volume"].map(|k| m[k].as_f64().unwrap())
    };
    let (_, body) = call(&e, LAN, "POST", "/api/mpv/volume", Some(json!({ "volume": 70 }))).await;
    assert_eq!(volumes(body), [70.0, 100.0, 70.0]);
    let (_, body) = call(&e, LAN, "POST", "/api/mpv/volume", Some(json!({ "volume": 25, "kind": "music" }))).await;
    assert_eq!(volumes(body), [70.0, 25.0, 70.0]);
    e.state.mpv.ask_to_play(true);
    let (_, body) = call(&e, LAN, "POST", "/api/mpv/volume", Some(json!({ "volume": 30 }))).await;
    assert_eq!(volumes(body), [30.0, 30.0, 70.0]);
    let (status, _) = call(&e, LAN, "PATCH", "/api/settings", Some(json!({ "fade_out_secs": 60, "video_decoding": "software" }))).await;
    assert_eq!(status, StatusCode::OK);
    let set = e.state.get_settings();
    assert_eq!((set.fade_out_secs, set.video_decoding), (10, crate::model::VideoDecoding::Software));
}
