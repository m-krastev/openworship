//! Web pages against small servers on this computer: the look before a page is added, and the live
//! page from "Live" to "Black". (The browser window itself: src/web_window.rs.)

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::routing::get;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::model::{AppSnapshot, MaskMode, ServiceItem, ServiceItemKind};
use crate::state::AppState;
use crate::webpage::{PageState, Why, address, item};

const LAN: [u8; 4] = [192, 168, 88, 50];
const LOCAL: [u8; 4] = [127, 0, 0, 1];

struct Env {
    _dir: tempfile::TempDir,
    state: Arc<AppState>,
    /// The test's site.
    site: String,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(crate::db::Database::open(dir.path().join("Data")).unwrap());
    let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
    let deny = [(header::X_FRAME_OPTIONS, "DENY"), (header::CONTENT_TYPE, "text/html")];
    let to = |place: &'static str| get(move || async move { (StatusCode::FOUND, [(header::LOCATION, place)]) });
    let site = Router::new()
        .route("/", get(|| async { axum::response::Html("<head><title>Празнична\n програма &amp; гости</title></head>") }))
        .route("/deny", get(move || async move { (deny, "<title>Банка</title>") }))
        .route("/moved", to("/deny"))
        .route("/loop", to("/loop"))
        .route("/file", to("file:///etc/passwd"))
        .route("/slow", get(|| async { tokio::time::sleep(Duration::from_millis(700)).await }))
        .route("/forbidden", get(|| async { StatusCode::FORBIDDEN }))
        .route("/cp1251", get(|| async {
            let body: &[u8] = b"<html><head><meta charset=\"windows-1251\"><TITLE>\xD1\xEB\xE0\xE2\xE0</TITLE>";
            ([(header::CONTENT_TYPE, "text/html")], body)
        }))
        .route("/endless", get(|| async {
            Body::from_stream(futures_util::stream::repeat_with(|| Ok::<_, std::io::Error>(vec![b'x'; 65536])))
        }))
        .route("/agent", get(|h: HeaderMap| async move { axum::response::Html(format!("<title>{}</title>", h[header::USER_AGENT].to_str().unwrap())) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let site_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, site).await.unwrap() });
    Env { _dir: dir, state, site: site_url }
}

async fn call(e: &Env, peer: [u8; 4], uri: &str, body: Value) -> (StatusCode, Value) {
    let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
    let req = Request::builder().method("POST").uri(uri).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned())))
}

async fn check(e: &Env, peer: [u8; 4], url: &str) -> Value {
    let (status, v) = call(e, peer, "/api/web/check", json!({ "url": url })).await;
    assert_eq!(status, StatusCode::OK);
    v
}

fn page(e: &Env, path: &str, window: bool) -> ServiceItem {
    item(&address(&format!("{}{path}", e.site)).unwrap(), "Страница", window)
}

async fn until(e: &Env, what: &str, done: impl Fn(&AppSnapshot) -> bool) -> AppSnapshot {
    for _ in 0..500 {
        let snap = e.state.snapshot();
        if done(&snap) {
            return snap;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("waited for {what}: {:?}", e.state.snapshot().web);
}

fn is(snap: &AppSnapshot, state: PageState, why: Option<Why>) -> bool {
    snap.web.as_ref().is_some_and(|w| w.state == state && w.why == why && Some(&w.item_id) == snap.layers.slide.item.as_ref().map(|i| &i.id))
}

#[tokio::test]
async fn the_check_says_what_the_page_is_called_and_whether_it_embeds() {
    let e = env().await;
    let v = check(&e, LOCAL, &format!(" {}/ ", e.site)).await;
    assert_eq!(v, json!({ "url": format!("{}/", e.site), "title": "Празнична програма & гости", "embeds": true, "status": 200, "why": null }));
    // Without "http://" too, and where a redirect ends is what counts.
    let bare = e.site.strip_prefix("http://").unwrap();
    let v = check(&e, LOCAL, &format!("{bare}/moved")).await;
    assert_eq!((v["url"].as_str(), v["title"].as_str(), v["embeds"].as_bool()), (Some(format!("{}/moved", e.site).as_str()), Some("Банка"), Some(false)));
    assert_eq!(check(&e, LOCAL, &format!("{}/cp1251", e.site)).await["title"], "Слава");
    assert_eq!(check(&e, LOCAL, &format!("{}/nothing", e.site)).await["why"], "not_found");
    let v = check(&e, LOCAL, &format!("{}/forbidden", e.site)).await;
    assert_eq!((&v["status"], &v["why"], &v["title"]), (&json!(403), &Value::Null, &json!("127.0.0.1")));
    assert_eq!(check(&e, LOCAL, &format!("{}/loop", e.site)).await["why"], "redirects");
    assert_eq!(check(&e, LOCAL, &format!("{}/endless", e.site)).await["title"], "127.0.0.1", "a page without end is let go");
    let agent = check(&e, LOCAL, &format!("{}/agent", e.site)).await;
    assert_eq!(agent["title"], "Mozilla/5.0 (compatible; OpenWorship)", "nothing about the church");
    assert_eq!(check(&e, LOCAL, "http://127.0.0.1:1/").await["why"], "offline");
}

#[tokio::test]
async fn only_web_addresses_are_looked_at() {
    let e = env().await;
    for bad in ["", "file:///etc/passwd", "ftp://example.org/", "javascript:alert(1)", "http://", &format!("https://example.org/{}", "a".repeat(3000))] {
        assert_eq!(check(&e, LOCAL, bad).await["why"], "address", "{bad}");
    }
    assert_eq!(check(&e, LOCAL, &format!("{}/file", e.site)).await["why"], "address", "a redirect is checked too");
}

#[tokio::test]
async fn another_device_cannot_look_around_the_network() {
    let e = env().await;
    let port = e.site.rsplit(':').next().unwrap();
    for host in ["127.0.0.1", "localhost", "[::1]", "[::ffff:127.0.0.1]", "2130706433", "0x7f.1", "0.0.0.0"] {
        let v = check(&e, LAN, &format!("http://{host}:{port}/")).await;
        assert_eq!((v["why"].as_str(), v["title"].as_str()), (Some("private"), None), "{host}");
        let (status, _) = call(&e, LAN, "/api/web/item", json!({ "url": format!("http://{host}:{port}/") })).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{host}");
    }
    // Nor by an item, a preview or a change.
    let it = serde_json::to_value(page(&e, "/", false)).unwrap();
    for (peer, status) in [(LAN, StatusCode::FORBIDDEN), (LOCAL, StatusCode::OK)] {
        for (uri, body) in [
            ("/api/service/add", it.clone()),
            ("/api/service/insert", json!({ "index": 0, "item": it })),
            ("/api/preview", json!({ "item": it })),
            ("/api/live", json!({ "item": it })),
            ("/api/web/change", json!({ "id": "x", "url": e.site })),
        ] {
            assert_eq!(call(&e, peer, uri, body).await.0, status, "{uri}");
        }
    }
    // What the computer running OpenWorship put into the service, a phone may send live.
    let v = e.state.snapshot().service[0].clone();
    assert_eq!(call(&e, LAN, "/api/live", json!({ "item": v })).await.0, StatusCode::OK);
}

#[tokio::test]
async fn an_item_needs_a_proper_address() {
    let e = env().await;
    let mut it = page(&e, "/", true);
    it.web.as_mut().unwrap().url = "file:///etc/passwd".into();
    assert_eq!(call(&e, LOCAL, "/api/live", json!({ "item": it })).await.0, StatusCode::BAD_REQUEST);
    it.web = None;
    assert_eq!(call(&e, LOCAL, "/api/live", json!({ "item": it })).await.0, StatusCode::BAD_REQUEST);
    let (status, made) = call(&e, LOCAL, "/api/web/item", json!({ "url": e.site, "title": " ", "window": true })).await;
    assert_eq!((status, &made["title"], &made["web"]["window"]), (StatusCode::OK, &json!("127.0.0.1"), &json!(true)));
}

#[tokio::test]
async fn openworship_does_not_show_itself() {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(crate::db::Database::open(dir.path().join("Data")).unwrap());
    let state = AppState::new(db, crate::mpv::MpvController::new(), 4999);
    let e = Env { _dir: dir, state, site: String::new() };
    for host in ["127.0.0.1", "localhost", "[::1]", "0.0.0.0"] {
        assert_eq!(check(&e, LOCAL, &format!("http://{host}:4999/display")).await["why"], "own", "{host}");
        assert_eq!(call(&e, LOCAL, "/api/web/item", json!({ "url": format!("http://{host}:4999/") })).await.0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn the_live_page_is_there_only_while_it_is_live() {
    let e = env().await;
    e.state.service_add(page(&e, "/", false));
    e.state.go_live(e.state.snapshot().service[0].clone(), 0, Some(0));
    assert!(is(&e.state.snapshot(), PageState::Checking, None), "the background until the page has answered");
    until(&e, "the page", |s| is(s, PageState::Shown, None)).await;
    // Black, Theme, Desktop and Clear Text all take it away; back at once.
    for mask in [MaskMode::Black, MaskMode::Theme, MaskMode::Desktop, MaskMode::ClearText] {
        assert_eq!(e.state.set_mask(mask).web, None, "{mask:?}");
        assert!(is(&e.state.set_mask(MaskMode::Normal), PageState::Shown, None), "{mask:?}");
    }
    assert_eq!(e.state.clear_layer("all").web, None);
    e.state.set_mask(MaskMode::Normal);
    // Undo brings it back like any other slide, and another item ends it.
    until(&e, "undo", |_| is(&e.state.live_undo(), PageState::Shown, None) || is(&e.state.snapshot(), PageState::Shown, None)).await;
    let mut song = page(&e, "/", false);
    (song.kind, song.web) = (ServiceItemKind::Custom, None);
    assert_eq!(e.state.go_live(song, 0, None).web, None);
}

#[tokio::test]
async fn a_page_that_cannot_be_shown_is_said_and_can_be_shown_anyway() {
    let e = env().await;
    for (path, why) in [("/deny", Why::Refuses), ("/nothing", Why::NotFound), ("/loop", Why::Redirects)] {
        e.state.go_live(page(&e, path, false), 0, None);
        until(&e, path, |s| is(s, PageState::Failed, Some(why))).await;
    }
    assert_eq!(call(&e, LOCAL, "/api/web/live", json!({})).await.0, StatusCode::OK);
    until(&e, "the second look", |s| is(s, PageState::Failed, Some(Why::Redirects))).await;
    let (_, v) = call(&e, LAN, "/api/web/live", json!({ "anyway": true })).await;
    assert_eq!(v["web"]["state"], "shown");
    e.state.set_mask(MaskMode::Black);
    assert!(is(&e.state.set_mask(MaskMode::Normal), PageState::Shown, None), "asked once is enough");
}

#[tokio::test]
async fn a_late_answer_is_not_about_the_next_item() {
    let e = env().await;
    e.state.go_live(page(&e, "/slow", false), 0, None);
    let next = page(&e, "/deny", false);
    e.state.go_live(next, 0, None);
    until(&e, "the second page", |s| is(s, PageState::Failed, Some(Why::Refuses))).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert!(is(&e.state.snapshot(), PageState::Failed, Some(Why::Refuses)));
}

#[tokio::test]
async fn a_window_that_ends_is_said() {
    let e = env().await;
    // (In unit tests the browser is a program that ends at once.)
    e.state.go_live(page(&e, "/deny", true), 0, None);
    until(&e, "its end", |s| is(s, PageState::Failed, Some(Why::Closed)) || is(s, PageState::Failed, Some(Why::NoBrowser))).await;
}

#[tokio::test]
async fn an_edited_page_changes_everywhere_and_can_be_undone() {
    let e = env().await;
    e.state.service_add(page(&e, "/deny", false));
    let mut old = e.state.service_set_notes(0, "след химна".into()).service[0].clone();
    old.notes = "след химна".into();
    e.state.set_preview(old.clone(), 0);
    e.state.go_live(old.clone(), 0, Some(0));
    until(&e, "the refusal", |s| is(s, PageState::Failed, Some(Why::Refuses))).await;
    let (status, _) = call(&e, LOCAL, "/api/web/change", json!({ "id": old.id, "url": e.site, "title": "Нова" })).await;
    assert_eq!(status, StatusCode::OK);
    let snap = until(&e, "the new page", |s| is(s, PageState::Shown, None)).await;
    for i in [&snap.service[0], snap.preview.item.as_ref().unwrap(), snap.layers.slide.item.as_ref().unwrap()] {
        assert_eq!((i.id.as_str(), i.title.as_str(), i.notes.as_str()), (old.id.as_str(), "Нова", "след химна"));
        assert_eq!(i.slides[0].text, format!("Нова\n{}/", e.site));
    }
    assert_eq!(snap.active_service_index, Some(0));
    assert_eq!(snap.service_undo.unwrap().what, crate::service_history::StepKind::Edit);
    let snap = e.state.service_undo(false);
    assert_eq!(snap.service[0], old);
    assert_eq!(snap.active_service_index, Some(0));
    assert_eq!(e.state.service_undo(true).service[0].title, "Нова");
}

#[tokio::test]
async fn a_restart_does_not_bring_the_page_back_by_itself() {
    let e = env().await;
    e.state.service_add(page(&e, "/", true));
    e.state.go_live(e.state.snapshot().service[0].clone(), 0, Some(0));
    e.state.flush_persisted();
    let db = Arc::new(crate::db::Database::open(e._dir.path().join("Data")).unwrap());
    let snap = AppState::new(db, crate::mpv::MpvController::new(), 0).snapshot();
    assert!(snap.layers.slide.item.is_none() && snap.web.is_none());
    assert_eq!(snap.service[0].web.as_ref().unwrap().window, true, "it stays in the service");
}

#[tokio::test]
async fn a_saved_service_keeps_the_page_and_openlp_sees_a_text() {
    let e = env().await;
    let mut it = page(&e, "/", true);
    it.notes = "бележка".into();
    let (file, skipped) = crate::osz::export_to(&e.state.db, &[it.clone()], None, std::io::Cursor::new(Vec::new())).unwrap();
    assert!(skipped.is_empty());
    let bytes = file.into_inner();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let osj: Value = serde_json::from_reader(zip.by_name("service_data.osj").unwrap()).unwrap();
    let h = &osj[1]["serviceitem"]["header"];
    assert_eq!((h["name"].as_str(), h["type"].as_i64(), h["title"].as_str()), (Some("custom"), Some(1), Some("Страница")));
    assert!(!h["capabilities"].as_array().unwrap().contains(&json!(8)), "OpenLP doesn't add it to its custom slides");
    assert_eq!(osj[1]["serviceitem"]["data"][0]["raw_slide"], format!("Страница\n{}/", e.site));
    let open = |bytes: Vec<u8>| {
        crate::osz::import(&e.state.db, std::io::Cursor::new(bytes), Default::default(), &e.state.bible_box_metrics(), true, true).unwrap().items.remove(0)
    };
    let back = open(bytes);
    assert_eq!((back.kind, &back.title, &back.web, &back.notes), (ServiceItemKind::Web, &it.title, &it.web, &it.notes));
    // A file made by somebody else can't bring in anything but a web address: then it is a text.
    let mut bad = osj;
    bad[1]["serviceitem"]["header"]["openworship_web"]["url"] = json!("file:///etc/passwd");
    let back = open(serde_json::to_vec(&bad).unwrap());
    assert_eq!((back.kind, back.web), (ServiceItemKind::Custom, None));
}
