//! What a phone in the hall gets from /lyrics, and above all what it doesn't.

use super::*;
use crate::extras_tests::{Env, env, phone_logged_in, send, serve_as};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{Error, Message as Ws};

const LAN: [u8; 4] = [192, 168, 88, 50];
const LOCAL: [u8; 4] = [127, 0, 0, 1];
type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn open(port: u16) -> Result<Socket, u16> {
    match tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}{FEED}")).await {
        Ok((ws, _)) => Ok(ws),
        Err(Error::Http(r)) => Err(r.status().as_u16()),
        Err(e) => panic!("{e}"),
    }
}

/// The next message, or None when the server closes. Panics if nothing comes.
async fn next(ws: &mut Socket) -> Option<Value> {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("a message") {
            Some(Ok(Ws::Text(t))) => return Some(serde_json::from_str(&t).unwrap()),
            Some(Ok(Ws::Ping(_) | Ws::Pong(_))) => continue,
            _ => return None,
        }
    }
}

async fn quiet(ws: &mut Socket) -> bool {
    tokio::time::timeout(Duration::from_millis(150), ws.next()).await.is_err()
}

async fn turn(e: &Env, on: bool) {
    let r = send(e, LOCAL, "PUT", "/api/auth/lyrics", None, Some(json!({ "on": on }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(r.json()["lyrics"], on);
}

/// An item with every field filled in: `SECRET-…` where it isn't for the hall.
fn item(kind: &str, slides: &[&str]) -> crate::model::ServiceItem {
    let slides: Vec<Value> = slides
        .iter()
        .map(|text| {
            json!({ "id": "SECRET-id", "tag": "SECRET-tag", "openlp_key": "SECRET-key", "section_type": "verse", "text": text,
                    "raw_text": format!("[G]{text} SECRET-raw"), "footer": "© Автор\nCCLI 123", "verse_ref": "SECRET-ref", "bible_meta": null })
        })
        .collect();
    serde_json::from_value(json!({
        "id": "SECRET-item", "kind": kind, "title": "SECRET-title", "subtitle": "SECRET-subtitle", "slides": slides,
        "notes": "SECRET-notes", "theme_name": "SECRET-theme", "source_id": 7, "authors": "SECRET-authors",
        "copyright": "SECRET-copyright", "ccli_number": "SECRET-ccli", "media_path": "/SECRET-path/a.mp4", "macro_id": "SECRET-macro",
        "background_audio": ["/SECRET-path/b.mp3"]
    }))
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn off_by_default_and_switched_only_on_this_computer() {
    let e = env();
    for password in [false, true] {
        let cookie = if password { Some(phone_logged_in(&e).await) } else { None };
        for peer in [LOCAL, LAN] {
            let r = send(&e, peer, "GET", "/lyrics", None, None).await;
            assert_eq!((r.status, r.body.len()), (StatusCode::NOT_FOUND, 0), "password: {password}");
            assert_eq!(open(serve_as(&e, peer).await).await.err(), Some(404));
        }
        let r = send(&e, LAN, "PUT", "/api/auth/lyrics", cookie.as_deref(), Some(json!({ "on": true }))).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "password: {password}");
    }
    turn(&e, true).await;
    let port = serve_as(&e, LAN).await;
    // Open without a login, though there is a password...
    let r = send(&e, LAN, "GET", "/lyrics", None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    let page = String::from_utf8(r.body).unwrap();
    assert!(page.contains("<html lang=\"en\">") && page.len() < 16 * 1024, "one small page: {} bytes", page.len());
    let mut phone = open(port).await.unwrap();
    assert_eq!(next(&mut phone).await.unwrap(), json!({ "slides": [], "at": 0, "footer": "" }));
    // ...and nothing else is.
    for (method, uri) in [("GET", "/api/state"), ("GET", "/api/info"), ("POST", "/api/live/next"), ("GET", "/control"), ("POST", "/lyrics"), ("GET", "/lyrics/x"), ("GET", "/api/qr.svg?page=lyrics")] {
        let status = send(&e, LAN, method, uri, None, None).await.status;
        assert!(matches!(status, StatusCode::UNAUTHORIZED | StatusCode::SEE_OTHER), "{method} {uri}: {status}");
    }
    // Off again: the phones are let go at once.
    turn(&e, false).await;
    assert_eq!(next(&mut phone).await, None);
    assert_eq!(open(port).await.err(), Some(404));
    assert_eq!(send(&e, LAN, "GET", "/lyrics", None, None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn phones_get_the_words_on_the_screen_and_nothing_else() {
    let e = env();
    turn(&e, true).await;
    let mut phone = open(serve_as(&e, LAN).await).await.unwrap();
    next(&mut phone).await.unwrap();

    // Everything the team writes for itself, everywhere it can be written.
    let song = item("song", &["{y}Първи{/y} куплет", "Припев"]);
    let mut settings = send(&e, LOCAL, "GET", "/api/settings", None, None).await.json();
    settings["stage_speaker_notes"] = json!(true);
    assert_eq!(send(&e, LOCAL, "PUT", "/api/settings", None, Some(settings)).await.status, StatusCode::OK);
    let mut stage = json!(e.state.snapshot().stage);
    stage["message"] = json!("SECRET-stage");
    for (method, uri, body) in [
        ("POST", "/api/preview", json!({ "item": item("song", &["SECRET-preview"]), "slide_index": 0 })),
        ("POST", "/api/service/add", json!(item("custom", &["SECRET-service"]))),
        ("PUT", "/api/slide-notes", json!({ "where": "preview", "slide_index": 0, "note": "SECRET-team" })),
        ("POST", "/api/alert", json!({ "text": "SECRET-alert" })),
        ("PUT", "/api/stage", stage),
    ] {
        let r = send(&e, LOCAL, method, uri, None, Some(body)).await;
        assert!(r.status.is_success(), "{method} {uri}: {} {}", r.status, String::from_utf8_lossy(&r.body));
    }
    assert!(quiet(&mut phone).await, "none of it is on the screen as words: nothing is sent");

    e.state.go_live(song, 0, None);
    let first = next(&mut phone).await.unwrap();
    assert_eq!(first, json!({ "slides": ["Първи куплет", "Припев"], "at": 0, "footer": "© Автор\nCCLI 123" }));
    let r = send(&e, LOCAL, "PUT", "/api/slide-notes", None, Some(json!({ "where": "live", "slide_index": 0, "note": "SECRET-team" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
    assert!(serde_json::to_string(&e.state.snapshot()).unwrap().matches("SECRET").count() > 30, "the console has all of it");
    assert!(quiet(&mut phone).await);

    // The other slides of a Bible passage or a custom item aren't told in advance.
    for kind in ["bible", "custom"] {
        e.state.go_live(item(kind, &["Стих", "SECRET-next"]), 0, None);
        assert_eq!(next(&mut phone).await.unwrap(), json!({ "slides": ["Стих"], "at": 0, "footer": "© Автор\nCCLI 123" }));
        e.state.go_live(item("song", &["а"]), 0, None);
        next(&mut phone).await.unwrap();
    }
    // Pictures, pages and videos have no words, whatever is written in them.
    for kind in ["media", "image", "presentation"] {
        e.state.go_live(item(kind, &["SECRET-file.mp4"]), 0, None);
        assert_eq!(next(&mut phone).await.unwrap()["slides"], json!([]), "{kind}");
        e.state.go_live(item("song", &["а"]), 0, None);
        assert_eq!(next(&mut phone).await.unwrap()["slides"], json!(["а"]));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_while_the_words_are_not_on_the_screen() {
    let e = env();
    turn(&e, true).await;
    let mut phone = open(serve_as(&e, LAN).await).await.unwrap();
    next(&mut phone).await.unwrap();
    e.state.go_live(item("song", &["Първи", "Втори"]), 1, None);
    assert_eq!(next(&mut phone).await.unwrap()["at"], 1);
    for mask in [MaskMode::Black, MaskMode::Theme, MaskMode::Desktop, MaskMode::ClearText] {
        e.state.set_mask(mask);
        assert_eq!(next(&mut phone).await.unwrap(), json!({ "slides": [], "at": 0, "footer": "" }), "{mask:?}");
        // A phone that comes now, too.
        let mut late = open(serve_as(&e, LAN).await).await.unwrap();
        assert_eq!(next(&mut late).await.unwrap()["slides"], json!([]));
        e.state.set_mask(MaskMode::Normal);
        assert_eq!(next(&mut phone).await.unwrap()["at"], 1);
    }
}

#[test]
fn nothing_while_the_logo_covers_the_screen() {
    let mut layers = LayersState::default();
    layers.slide.item = Some(item("song", &["Първи"]));
    layers.props.logo_visible = true;
    let mut settings = AppSettings::default();
    // Without a picture the logo is a word in a corner, above the text.
    assert_eq!(Words::on_screen(&layers, &settings).slides, ["Първи"]);
    settings.logo_image = Some("logo.png".into());
    assert_eq!(Words::on_screen(&layers, &settings), Words::default());
    layers.props.logo_visible = false;
    assert_eq!(Words::on_screen(&layers, &settings).slides, ["Първи"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_full_hall_leaves_no_place_and_a_phone_that_goes_frees_one() {
    let e = env();
    turn(&e, true).await;
    let port = serve_as(&e, LAN).await;
    let others = Arc::clone(&e.state.lyrics.places).try_acquire_many_owned(MAX_PHONES as u32 - 1).unwrap();
    let phone = open(port).await.unwrap();
    assert_eq!(open(port).await.err(), Some(503));
    drop(phone);
    let mut tries = 0;
    while open(port).await.is_err() {
        tries += 1;
        assert!(tries < 100, "its place is free again");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(others);
}

#[test]
fn a_second_bible_version_is_shown_too() {
    let mut bible = item("bible", &["{su}16{/su} Защото"]);
    bible.slides[0].second_text = Some("{su}16{/su} For God".into());
    let mut layers = LayersState::default();
    layers.slide.item = Some(bible);
    assert_eq!(Words::on_screen(&layers, &AppSettings::default()).slides, ["16 Защото\n\n16 For God"]);
}
