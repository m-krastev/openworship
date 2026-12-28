//! The control API and the OpenLP API from other devices: what they do, and that they keep to
//! the network password (src/auth.rs) and the local-only rules.

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tower::ServiceExt;

use crate::model::{MaskMode, ServiceItem, ServiceItemKind, Slide};
use crate::state::AppState;

pub const LAN: [u8; 4] = [192, 168, 88, 50];
pub const LOCAL: [u8; 4] = [127, 0, 0, 1];
const PASSWORD: &str = "church-wifi-pass";

pub struct Env {
    _dir: tempfile::TempDir,
    pub state: Arc<AppState>,
}

pub fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    let db = Arc::new(crate::db::Database::open(data).unwrap());
    let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
    Env { _dir: dir, state }
}

pub fn item(kind: ServiceItemKind, id: &str, tags: &[&str]) -> ServiceItem {
    let slides = tags
        .iter()
        .enumerate()
        .map(|(i, t)| Slide {
            id: format!("{id}-{i}"),
            tag: t.to_string(),
            openlp_key: None,
            section_type: crate::model::SectionType::Verse,
            text: format!("{{b}}Line {i}{{/b}}\nof {id}"),
            raw_text: String::new(),
            footer: Some("Footer".into()),
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        })
        .collect();
    ServiceItem {
        id: id.into(),
        kind,
        title: format!("Title {id}"),
        subtitle: None,
        slides,
        notes: String::new(),
        theme_name: None,
        source_id: None,
        authors: None,
        copyright: None,
        ccli_number: Some("123".into()),
        media_path: None,
        macro_id: None,
        background_audio: Vec::new(),
        auto_play: Default::default(),
        play: Default::default(),
        web: None,
        own_words: false,
    }
}

/// A service of three songs.
fn with_service(e: &Env) {
    e.state.service_add(item(ServiceItemKind::Song, "a", &["V1", "C1", "V2", "C1"]));
    e.state.service_add(item(ServiceItemKind::Bible, "b", &["1", "2"]));
    e.state.service_add(item(ServiceItemKind::Song, "c", &["V1"]));
}

pub struct Resp {
    pub status: StatusCode,
    pub body: Value,
}

async fn send_to(app: Router, peer: [u8; 4], method: &str, uri: &str, headers: &[(&str, &str)], body: Option<Value>) -> Resp {
    let app = app.layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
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
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    Resp { status, body: serde_json::from_slice(&bytes).unwrap_or(Value::Null) }
}

async fn main_api(e: &Env, peer: [u8; 4], method: &str, uri: &str, headers: &[(&str, &str)], body: Option<Value>) -> Resp {
    send_to(crate::api::router(Arc::clone(&e.state)), peer, method, uri, headers, body).await
}

fn openlp(e: &Env) -> Router {
    let (_tx, rx) = tokio::sync::watch::channel(false);
    // The sender is dropped: wait_for then fails at once, which these HTTP tests don't reach.
    super::openlp_api::router(Arc::clone(&e.state), 4316, rx)
}

async fn olp(e: &Env, peer: [u8; 4], method: &str, uri: &str, headers: &[(&str, &str)], body: Option<Value>) -> Resp {
    send_to(openlp(e), peer, method, uri, headers, body).await
}

#[tokio::test]
async fn control_endpoints_drive_the_live_screen() {
    let e = env();
    with_service(&e);
    let r = main_api(&e, LAN, "POST", "/api/control/next-item", &[], None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["live"]["n"], 1, "from nothing live, the first item");
    assert_eq!(r.body["live"]["title"], "Title a");
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/next", &[], None).await.body["live"]["slide"], 2);
    let r = main_api(&e, LAN, "POST", "/api/control/section/V2", &[], None).await;
    assert_eq!((r.body["live"]["slide"].clone(), r.body["live"]["tag"].clone()), (json!(3), json!("V2")));
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/slide?n=1", &[], None).await.body["live"]["slide"], 1);
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/item/3", &[], None).await.body["live"]["n"], 3);
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/prev-item", &[], None).await.body["live"]["kind"], "bible");
    let r = main_api(&e, LAN, "POST", "/api/control/blank", &[], None).await;
    assert_eq!((r.body["display"].clone(), r.body["blank"].clone()), (json!("blank"), json!(true)));
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/toggle-blank", &[], None).await.body["display"], "show");
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/theme", &[], None).await.body["display"], "theme");
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/show", &[], None).await.body["display"], "show");
    let r = main_api(&e, LAN, "POST", "/api/control", &[], Some(json!({ "action": "alert", "text": "Car 1234" }))).await;
    assert_eq!(r.body["alert"], "Car 1234");
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/clear-alert", &[], None).await.body["alert"], Value::Null);
    let r = main_api(&e, LAN, "POST", "/api/control/alert", &[], Some(json!({ "text": "Паркинг" }))).await;
    assert_eq!(r.body["alert"], "Паркинг");
    let s = main_api(&e, LAN, "GET", "/api/control/state", &[], None).await;
    assert_eq!(s.body["service"].as_array().unwrap().len(), 3);
    assert_eq!(s.body["service"][1]["live"], true);

    assert_eq!(main_api(&e, LAN, "POST", "/api/control/explode", &[], None).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/item", &[], None).await.status, StatusCode::BAD_REQUEST);
    // Nothing changes on a GET (a link or a picture on some web page can't press a button).
    assert_eq!(main_api(&e, LAN, "GET", "/api/control/next", &[], None).await.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn control_endpoints_keep_to_the_network_password() {
    let e = env();
    with_service(&e);
    e.state.auth.set_password(Some(PASSWORD), false).unwrap();
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/next-item", &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(main_api(&e, LAN, "GET", "/api/control/state", &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert!(e.state.snapshot().layers.slide.item.is_none());
    // Keys are made only on this computer.
    assert_eq!(main_api(&e, LAN, "POST", "/api/integrations/key", &[], Some(json!({}))).await.status, StatusCode::UNAUTHORIZED);
    let r = main_api(&e, LOCAL, "POST", "/api/integrations/key", &[], Some(json!({ "label": "Stream Deck" }))).await;
    assert_eq!(r.status, StatusCode::OK);
    let key = r.body["key"].as_str().unwrap().to_string();
    assert!(e.state.auth.devices().iter().any(|d| d.label == "Stream Deck"), "a key is a device, removable in Settings");
    let bearer = format!("Bearer {key}");
    let h = [("authorization", bearer.as_str())];
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/next-item", &h, None).await.status, StatusCode::OK);
    assert_eq!(e.state.snapshot().layers.slide.item.unwrap().id, "a");
    let wrong = [("authorization", "Bearer AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")];
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/next", &wrong, None).await.status, StatusCode::UNAUTHORIZED);
    // Another website's page in a browser here: refused even with the key.
    let xs = [("authorization", bearer.as_str()), ("host", "127.0.0.1:4317"), ("origin", "http://evil.example")];
    assert_eq!(main_api(&e, LOCAL, "POST", "/api/control/next", &xs, None).await.status, StatusCode::FORBIDDEN);
    // Removing the device ends the key.
    for d in e.state.auth.devices() {
        e.state.auth.remove_devices(Some(&d.id)).unwrap();
    }
    assert_eq!(main_api(&e, LAN, "POST", "/api/control/next", &h, None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn integration_settings_are_changed_only_here() {
    let e = env();
    let r = main_api(&e, LAN, "GET", "/api/integrations", &[], None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["config"]["openlp_api"]["enabled"], false);
    let mut cfg = r.body["config"].clone();
    cfg["obs"]["host"] = json!("10.0.0.9");
    let put = json!({ "config": cfg, "obs_password": "x" });
    for (uri, body) in [
        ("/api/integrations", Some(put.clone())),
        ("/api/integrations/obs/test", Some(json!({ "host": "10.0.0.9" }))),
        ("/api/integrations/key", Some(json!({}))),
    ] {
        let method = if uri == "/api/integrations" { "PUT" } else { "POST" };
        assert_eq!(main_api(&e, LAN, method, uri, &[], body).await.status, StatusCode::FORBIDDEN, "{uri}");
    }
    assert_eq!(e.state.integrations.config().obs.host, "127.0.0.1");
    let r = main_api(&e, LOCAL, "PUT", "/api/integrations", &[], Some(put)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["config"]["obs"]["host"], "10.0.0.9");
    assert_eq!(r.body["config"]["obs"]["password_set"], true);
    assert!(r.body["config"]["obs"].get("password").is_none(), "the password never goes to a browser");
    assert_eq!(e.state.integrations.config().obs.password, "x");
    let mut bad = r.body["config"].clone();
    bad["openlp_api"] = json!({ "enabled": true, "port": 80 });
    assert_eq!(main_api(&e, LOCAL, "PUT", "/api/integrations", &[], Some(json!({ "config": bad }))).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn openlp_api_drives_the_live_screen() {
    let e = env();
    with_service(&e);
    let sys = olp(&e, LAN, "GET", "/api/v2/core/system", &[], None).await.body;
    assert_eq!(sys, json!({ "websocket_port": 4316, "login_required": false, "api_version": 2, "api_revision": 7 }));
    let items = olp(&e, LAN, "GET", "/api/v2/service/items", &[], None).await.body;
    assert_eq!(items.as_array().unwrap().len(), 3);
    assert_eq!(items[0]["plugin"], "songs");
    assert_eq!(items[1]["plugin"], "bibles");
    assert_eq!(items[0]["selected"], false);
    // Companion's "Specific service item" sends the id from this list.
    let r = olp(&e, LAN, "POST", "/api/v2/service/show", &[], Some(json!({ "id": items[0]["id"] }))).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(e.state.snapshot().layers.slide.item.unwrap().id, "a");
    assert_eq!(olp(&e, LAN, "GET", "/api/v2/service/items", &[], None).await.body[0]["selected"], true);
    olp(&e, LAN, "POST", "/api/v2/controller/progress", &[], Some(json!({ "action": "next" }))).await;
    assert_eq!(e.state.snapshot().layers.slide.slide_index, 1);
    olp(&e, LAN, "POST", "/api/v2/controller/show", &[], Some(json!({ "id": 3 }))).await;
    assert_eq!(e.state.snapshot().layers.slide.slide_index, 3);
    let live = olp(&e, LAN, "GET", "/api/v2/controller/live-items", &[], None).await.body;
    assert_eq!(live["slides"].as_array().unwrap().len(), 4);
    assert_eq!(live["slides"][3]["selected"], true);
    assert_eq!(live["slides"][1]["tag"], "C1");
    assert_eq!(live["slides"][1]["text"], "Line 1\nof a", "formatting tags removed");
    assert_eq!(live["slides"][1]["html"], "Line 1<br>of a");
    assert_eq!(olp(&e, LAN, "GET", "/api/v2/controller/live-item", &[], None).await.body["slides"].as_array().unwrap().len(), 1);
    olp(&e, LAN, "POST", "/api/v2/service/progress", &[], Some(json!({ "action": "next" }))).await;
    assert_eq!(e.state.snapshot().layers.slide.item.unwrap().id, "b");
    olp(&e, LAN, "POST", "/api/v2/service/progress", &[], Some(json!({ "action": "previous" }))).await;
    assert_eq!(e.state.snapshot().layers.slide.item.unwrap().id, "a");
    olp(&e, LAN, "POST", "/api/v2/service/show/2", &[], None).await;
    assert_eq!(e.state.snapshot().layers.slide.item.unwrap().id, "c", "an index from 0, as OpenLP");
    for (display, mask) in [("blank", MaskMode::Black), ("theme", MaskMode::Theme), ("desktop", MaskMode::Desktop), ("show", MaskMode::Normal)] {
        let r = olp(&e, LAN, "POST", "/api/v2/core/display", &[], Some(json!({ "display": display }))).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
        assert_eq!(e.state.snapshot().layers.mask, mask, "{display}");
    }
    olp(&e, LAN, "POST", "/api/v2/plugins/alerts", &[], Some(json!({ "text": "Hello" }))).await;
    assert_eq!(e.state.snapshot().layers.props.alert_text.as_deref(), Some("Hello"));
    let bad = olp(&e, LAN, "POST", "/api/v2/core/display", &[], Some(json!({ "display": "x" }))).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert_eq!(olp(&e, LAN, "GET", "/api/v2/nothing", &[], None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn openlp_api_logs_in_with_the_network_password() {
    let e = env();
    with_service(&e);
    e.state.auth.set_password(Some(PASSWORD), false).unwrap();
    assert_eq!(olp(&e, LAN, "GET", "/api/v2/core/system", &[], None).await.body["login_required"], true);
    assert_eq!(olp(&e, LOCAL, "GET", "/api/v2/core/system", &[], None).await.body["login_required"], false, "this computer is never asked");
    let next = Some(json!({ "action": "next" }));
    assert_eq!(olp(&e, LAN, "POST", "/api/v2/service/progress", &[], next.clone()).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(olp(&e, LAN, "GET", "/api/v2/service/items", &[], None).await.status, StatusCode::UNAUTHORIZED);
    let wrong = olp(&e, LAN, "POST", "/api/v2/core/login", &[], Some(json!({ "username": "openlp", "password": "nope" }))).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    let ok = olp(&e, LAN, "POST", "/api/v2/core/login", &[], Some(json!({ "username": "openlp", "password": PASSWORD }))).await;
    assert_eq!(ok.status, StatusCode::OK);
    let token = ok.body["token"].as_str().unwrap().to_string();
    // OpenLP's API sends the token as the whole Authorization header.
    let h = [("authorization", token.as_str())];
    assert_eq!(olp(&e, LAN, "POST", "/api/v2/service/progress", &h, next.clone()).await.status, StatusCode::NO_CONTENT);
    assert_eq!(e.state.snapshot().layers.slide.item.unwrap().id, "a");
    // Logging in again (Companion restarted) replaces that device instead of adding another.
    let again = olp(&e, LAN, "POST", "/api/v2/core/login", &[], Some(json!({ "username": "x", "password": PASSWORD }))).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(e.state.auth.devices().len(), 1);
    assert_eq!(olp(&e, LAN, "POST", "/api/v2/service/progress", &h, next.clone()).await.status, StatusCode::UNAUTHORIZED, "the old token is gone");
    // A key from Settings works as the password too, and is its own token.
    let key = main_api(&e, LOCAL, "POST", "/api/integrations/key", &[], Some(json!({}))).await.body["key"].as_str().unwrap().to_string();
    let r = olp(&e, LAN, "POST", "/api/v2/core/login", &[], Some(json!({ "username": "", "password": key }))).await;
    assert_eq!(r.body["token"], key.as_str());
    let h = [("authorization", key.as_str())];
    assert_eq!(olp(&e, LAN, "POST", "/api/v2/service/progress", &h, next).await.status, StatusCode::NO_CONTENT);
    // Other websites and other host names, as on the main port.
    let xs = [("authorization", key.as_str()), ("host", "192.168.88.10:4316"), ("origin", "http://evil.example")];
    assert_eq!(olp(&e, LAN, "POST", "/api/v2/controller/progress", &xs, Some(json!({ "action": "next" }))).await.status, StatusCode::FORBIDDEN);
    let rebinding = [("host", "evil.example:4316")];
    assert_eq!(olp(&e, LAN, "GET", "/api/v2/core/system", &rebinding, None).await.status, StatusCode::FORBIDDEN);
}

/// The state WebSocket, as Companion's OpenLP module reads it.
#[tokio::test]
async fn openlp_state_websocket() {
    let e = env();
    with_service(&e);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let app = super::openlp_api::router(Arc::clone(&e.state), port, stop_rx);
    let server = tokio::spawn(async move {
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
    });
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}")).await.unwrap();
    let mut read = async || -> Value {
        let m = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next()).await.unwrap().unwrap().unwrap();
        serde_json::from_str(m.to_text().unwrap()).unwrap()
    };
    let first = read().await;
    assert_eq!(first["results"]["item"], "");
    assert_eq!(first["results"]["version"], 3);
    assert_eq!(first["results"]["isSecure"], false);
    let service = first["results"]["service"].as_u64().unwrap();
    super::perform(&e.state, &super::Action::Item { n: 1 });
    let s = read().await;
    assert_eq!((s["results"]["item"].clone(), s["results"]["slide"].clone(), s["results"]["counter"].clone()), (json!("a"), json!(0), json!(4)));
    super::perform(&e.state, &super::Action::Blank);
    assert_eq!(read().await["results"]["blank"], true);
    e.state.service_add(item(ServiceItemKind::Custom, "d", &["1"]));
    assert!(read().await["results"]["service"].as_u64().unwrap() > service, "a changed service list counts up");
    // Switching the API off closes the socket.
    stop_tx.send(true).unwrap();
    let end = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next()).await.unwrap();
    assert!(matches!(end, None | Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) | Some(Err(_))));
    server.abort();
}

/// The whole OpenLP API listener, started and stopped from the settings.
#[tokio::test]
async fn openlp_api_listener_starts_and_stops() {
    let e = env();
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut cfg = e.state.integrations.config();
    cfg.openlp_api = super::OpenLpApiConfig { enabled: true, port };
    e.state.integrations.save(cfg.clone(), None).unwrap();
    super::start(&e.state, "127.0.0.1");
    let url = format!("http://127.0.0.1:{port}/api/v2/core/system");
    let mut body = None;
    for _ in 0..50 {
        if let Ok(r) = reqwest::get(&url).await {
            body = r.json::<Value>().await.ok();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(body.unwrap()["websocket_port"], port);
    assert_eq!(e.state.integrations.status().openlp_api_listening, Some(port));
    cfg.openlp_api.enabled = false;
    e.state.integrations.save(cfg, None).unwrap();
    super::apply(&e.state);
    let mut closed = false;
    for _ in 0..100 {
        if reqwest::get(&url).await.is_err() {
            closed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(closed, "switched off: the port is closed");
}
