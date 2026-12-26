//! The page's controls against a stand-in for the browser's side of the protocol, and against a real
//! Chrome without a window (skipped where Playwright's isn't there; OW_TEST_CHROME names another).

use std::net::SocketAddr;

use axum::Router;
use axum::extract::Request;
use axum::http::Uri;
use axum::response::Html;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::WebSocketStream;

use super::*;
use crate::sync::Mutex;

struct Env {
    dir: tempfile::TempDir,
    state: Arc<AppState>,
    /// The requests that reached OpenWorship's own address.
    own: Arc<Mutex<Vec<String>>>,
}

async fn serve(app: Router) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// A server that notes what it is asked for.
fn noting(answer: impl Fn(&Uri) -> Response + Clone + Send + Sync + 'static) -> (Router, Arc<Mutex<Vec<String>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let note = Arc::clone(&seen);
    let app = Router::new().fallback(move |r: Request| {
        note.lock().unwrap().push(r.uri().to_string());
        let answer = answer(r.uri());
        async move { answer }
    });
    (app, seen)
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let (app, own) = noting(|_| Html("OpenWorship").into_response());
    let port = serve(app).await.port();
    let db = Arc::new(crate::db::Database::open(dir.path().join("Data")).unwrap());
    let state = AppState::new(db, crate::mpv::MpvController::new(), port);
    Env { dir, state, own }
}

async fn wait(what: &str, done: impl Fn() -> bool) {
    for _ in 0..1000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("waited for {what}");
}

fn live(page: &WebPage) -> crate::model::ServiceItem {
    let mut item = crate::webpage::item(&Url::parse(&page.url).unwrap(), "", true, page.zoom);
    item.id = "it".into();
    item
}

impl Env {
    fn page(&self, url: &str, zoom: u16) -> WebPage {
        WebPage { url: url.into(), window: true, zoom }
    }

    fn start(&self, page: WebPage) -> Control {
        self.visit(self.dir.path().join("profile"), Visit { page, spot: None, hidden: false })
    }

    fn visit(&self, profile: PathBuf, visit: Visit) -> Control {
        let ask = self.state.web.pretend(&live(&visit.page));
        let state = Arc::clone(&self.state);
        start(profile, visit, Arc::downgrade(&self.state), move |news| {
            if state.web.hear(ask, news) {
                state.broadcast_now();
            }
        })
    }

    fn zoom(&self) -> Option<u16> {
        self.state.web.status()?.controls.map(|c| c.zoom)
    }

    fn act(&self, act: Act) {
        self.state.web.link("it").expect("controls").acts.try_send(Order::Act(act)).ok().unwrap();
    }
}

#[test]
fn only_known_actions_with_sensible_numbers() {
    let read = |v: Value| serde_json::from_value::<ActReq>(v).ok().filter(|r| r.act.is_valid()).map(|r| r.act);
    assert_eq!(read(json!({ "of": "live", "item": "it", "do": "click", "x": 0.25, "y": 1 })), Some(Act::Click { x: 0.25, y: 1.0 }));
    assert_eq!(read(json!({ "of": "live", "item": "it", "do": "zoom_in" })), Some(Act::ZoomIn));
    for bad in [
        json!({ "of": "live", "do": "up" }),
        json!({ "item": "it", "do": "up" }),
        json!({ "of": "both", "item": "it", "do": "up" }),
        json!({ "of": "live", "item": "it" }),
        json!({ "of": "live", "item": "it", "do": "evaluate", "expression": "1" }),
        json!({ "of": "live", "item": "it", "do": "Page.navigate", "url": "http://127.0.0.1/" }),
        json!({ "of": "live", "item": "it", "do": "click", "x": 0.5 }),
        json!({ "of": "live", "item": "it", "do": "click", "x": "0.5", "y": 0.5 }),
        json!({ "of": "live", "item": "it", "do": "click", "x": 1.01, "y": 0.5 }),
        json!({ "of": "live", "item": "it", "do": "click", "x": 0.5, "y": -0.1 }),
        json!({ "of": "live", "item": "it", "do": "wheel", "x": 0.5, "y": 0.5, "dy": 1e9 }),
    ] {
        assert_eq!(read(bad.clone()), None, "{bad}");
    }
}

#[test]
fn where_the_page_may_go() {
    for near in [false, true] {
        for steered in [false, true] {
            for known in [false, true] {
                assert!(!may_go(Place::Own, near, steered, known));
                assert!(may_go(Place::Public, near, steered, known));
                assert_eq!(may_go(Place::Near, near, steered, known), near && (known || !steered));
            }
        }
    }
}

#[tokio::test]
async fn own_addresses_are_known_in_every_spelling() {
    let e = env().await;
    let port = e.state.port;
    for own in ["127.0.0.1", "localhost", "LOCALHOST.", "[::1]", "[::ffff:127.0.0.1]", "2130706433", "0x7f.1", "0.0.0.0", "127.9.9.9"] {
        assert_eq!(place_of(&e.state, &Url::parse(&format!("http://{own}:{port}/control")).unwrap()).await, Place::Own, "{own}");
    }
    let elsewhere = |u: &str| Url::parse(u).unwrap();
    assert_eq!(place_of(&e.state, &elsewhere("http://127.0.0.1:1/")).await, Place::Near);
    assert_eq!(place_of(&e.state, &elsewhere("http://192.168.1.1/")).await, Place::Near);
    assert_eq!(place_of(&e.state, &elsewhere("http://nobody.invalid/")).await, Place::Near, "nobody knows");
    assert_eq!(place_of(&e.state, &elsewhere("https://1.1.1.1/")).await, Place::Public);

    let args = browser_args(&["127.*".into(), "church-pc".into()], 4316, true);
    assert_eq!(args, ["--remote-debugging-port=0", "--host-resolver-rules=MAP 127.*:4316 ~NOTFOUND,MAP church-pc:4316 ~NOTFOUND"]);
    let hosts = crate::webpage::own_hosts(&e.state);
    assert!(hosts.iter().all(|h| !h.is_empty() && !h.contains([',', ' ', '/'])), "{hosts:?}");
    assert!(hosts.contains(&"localhost.".to_string()), "{hosts:?}");
}

#[test]
fn the_zoom_is_set_before_the_browser_starts() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Default/Preferences");
    let read = || serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap();
    prepare(dir.path(), 100);
    assert!(!file.exists(), "nothing to say");
    std::fs::write(dir.path().join(PORT_FILE), "1\n/devtools/browser/old").unwrap();
    prepare(dir.path(), 200);
    assert!(!dir.path().join(PORT_FILE).exists());
    assert!((read()["partition"]["default_zoom_level"]["x"].as_f64().unwrap() - 3.8018).abs() < 0.001);
    std::fs::write(&file, r#"{"partition":{"default_zoom_level":{"x":3.8},"other":1},"browser":{"a":2}}"#).unwrap();
    prepare(dir.path(), 100);
    assert_eq!(read(), json!({ "partition": { "default_zoom_level": { "x": 0.0 }, "other": 1 }, "browser": { "a": 2 } }));
    std::fs::write(&file, "half a fi").unwrap();
    prepare(dir.path(), 125);
    assert!(read()["partition"]["default_zoom_level"]["x"].as_f64().unwrap() > 1.0);

    assert_eq!(read_port_file("49152\n/devtools/browser/ab-c"), Some("ws://127.0.0.1:49152/devtools/browser/ab-c".into()));
    for bad in ["", "49152", "49152\n", "99999\n/devtools/browser/a", "1\n@example.org/devtools/browser/a"] {
        assert_eq!(read_port_file(bad), None, "{bad}");
    }
    assert_eq!([(100, true), (125, true), (200, true), (150, false), (100, false)].map(|(z, up)| next_zoom(z, up)), [125, 150, 200, 125, 100]);
    assert_eq!([(1920.0, 1920.0), (1280.0, 1920.0), (853.0, 1280.0), (960.0, 1920.0), (1536.0, 1922.0)].map(|(p, w)| browser_zoom(p, w)), [100, 150, 150, 200, 125]);
}

// ---------------------------------------------------------------------------------------------
// The stand-in

struct Browser {
    ws: WebSocketStream<TcpStream>,
    /// What was said and nobody has asked about yet.
    heard: Vec<Value>,
}

impl Browser {
    /// Listens where the profile says; the connection comes when somebody reads that.
    async fn new(e: &Env) -> TcpListener {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let profile = e.dir.path().join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join(PORT_FILE), format!("{}\n/devtools/browser/x", l.local_addr().unwrap().port())).unwrap();
        l
    }

    async fn accept(l: TcpListener) -> Self {
        let (tcp, _) = l.accept().await.unwrap();
        Self { ws: tokio_tungstenite::accept_async(tcp).await.unwrap(), heard: Vec::new() }
    }

    async fn say(&mut self, v: Value) {
        self.ws.send(Message::text(v.to_string())).await.unwrap();
    }

    async fn event(&mut self, method: &str, params: Value) {
        self.say(json!({ "method": method, "params": params, "sessionId": "S" })).await;
    }

    async fn answer(&mut self, to: &Value, result: Value) {
        self.say(json!({ "id": to["id"], "result": result, "sessionId": to["sessionId"] })).await;
    }

    /// The next command called `method`.
    async fn asked(&mut self, method: &str) -> Value {
        self.asked_for(method, "").await
    }

    /// The next question to the page that has `what` in it.
    async fn page_asked(&mut self, what: &str) -> Value {
        self.asked_for("Runtime.evaluate", what).await
    }

    async fn asked_for(&mut self, method: &str, what: &str) -> Value {
        let is = |v: &Value| v["method"] == method && v["params"]["expression"].as_str().unwrap_or("").contains(what);
        if let Some(i) = self.heard.iter().position(is) {
            return self.heard.remove(i);
        }
        let until = tokio::time::Instant::now() + Duration::from_secs(12);
        loop {
            let m = tokio::time::timeout_at(until, self.ws.next()).await;
            let Ok(Some(Ok(Message::Text(t)))) = m else { panic!("waited for {method} {what}: {m:?}, heard {:?}", self.heard) };
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            if is(&v) {
                return v;
            }
            self.heard.push(v);
        }
    }

    /// The next address the page is sent to.
    async fn sent_to(&mut self) -> String {
        self.asked("Page.navigate").await["params"]["url"].as_str().unwrap().to_string()
    }

    async fn arrives(&mut self, url: &str) {
        self.event("Page.frameNavigated", json!({ "frame": { "id": "T", "url": url } })).await;
    }

    async fn page_is(&mut self, url: &str) {
        let page = json!({ "sessionId": "S", "targetInfo": { "targetId": "T", "type": "page", "url": url } });
        self.say(json!({ "method": "Target.attachedToTarget", "params": page })).await;
        let guard = self.asked("Fetch.enable").await;
        assert_eq!(guard["params"]["patterns"], json!([{ "urlPattern": "*", "resourceType": "Document" }]));
        self.answer(&guard, json!({})).await;
        let frames = self.asked("Page.getFrameTree").await;
        self.answer(&frames, json!({ "frameTree": { "frame": { "id": "T", "url": url } } })).await;
    }

    async fn request(&mut self, id: &str, url: &str) {
        self.event("Fetch.requestPaused", json!({ "requestId": id, "frameId": "T", "request": { "url": url } })).await;
    }

    async fn film(&mut self, jpeg: &[u8]) {
        self.asked("Page.startScreencast").await;
        let data = base64::engine::general_purpose::STANDARD.encode(jpeg);
        self.event("Page.screencastFrame", json!({ "sessionId": 1, "data": data })).await;
        self.asked("Page.stopScreencast").await;
    }

    async fn size(&mut self, w: u32, h: u32, window: u32) {
        let q = self.page_asked("outerWidth").await;
        self.answer(&q, json!({ "result": { "value": [w, h, window] } })).await;
    }
}

#[tokio::test]
async fn every_request_is_asked_about_and_nothing_else_opens() {
    let e = env().await;
    let l = Browser::new(&e).await;
    let _control = e.start(e.page("http://127.0.0.1:1/", 100));
    let mut b = Browser::accept(l).await;
    assert_eq!(b.asked("Browser.setDownloadBehavior").await["params"]["behavior"], "deny");
    assert_eq!(e.zoom(), None, "not before the guard stands");
    b.page_is("http://127.0.0.1:1/").await;
    wait("the controls", || e.zoom() == Some(100)).await;
    b.size(1280, 720, 1280).await;

    e.act(Act::Click { x: 0.5, y: 0.25 });
    b.size(1280, 720, 1280).await;
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        let p = b.asked("Input.dispatchMouseEvent").await["params"].clone();
        assert_eq!((p["type"].as_str(), p["x"].as_f64(), p["y"].as_f64()), (Some(kind), Some(640.0), Some(180.0)));
    }
    // Steered: only where it has been.
    b.request("same", "http://127.0.0.1:1/two").await;
    assert_eq!(b.asked("Fetch.continueRequest").await["params"]["requestId"], "same");
    let own = format!("http://127.0.0.1:{}/control", e.state.port);
    for bad in [own.as_str(), "http://localhost.:1/", "http://192.168.77.77/", "file:///etc/passwd", "chrome://settings", "data:text/html,x"] {
        b.request(bad, bad).await;
        assert_eq!(b.asked("Fetch.failRequest").await["params"], json!({ "requestId": bad, "errorReason": "Aborted" }));
    }
    b.request("out", "https://1.1.1.1/").await;
    assert_eq!(b.asked("Fetch.continueRequest").await["params"]["requestId"], "out");

    b.event("Fetch.authRequired", json!({ "requestId": "a" })).await;
    assert_eq!(b.asked("Fetch.continueWithAuth").await["params"]["authChallengeResponse"], json!({ "response": "CancelAuth" }));
    for (kind, accept) in [("alert", false), ("confirm", false), ("prompt", false), ("beforeunload", true)] {
        b.event("Page.javascriptDialogOpening", json!({ "type": kind })).await;
        assert_eq!(b.asked("Page.handleJavaScriptDialog").await["params"], json!({ "accept": accept }));
    }
    // A second window: closed, and its address opened here if it was asked for by a click.
    let second = json!({ "sessionId": "S2", "targetInfo": { "targetId": "T2", "type": "page", "url": "" } });
    b.say(json!({ "method": "Target.attachedToTarget", "params": second })).await;
    assert_eq!(b.asked("Target.closeTarget").await["params"]["targetId"], "T2");
    b.event("Page.windowOpen", json!({ "url": "http://127.0.0.1:1/ad", "userGesture": false })).await;
    b.event("Page.windowOpen", json!({ "url": "javascript:alert(1)", "userGesture": true })).await;
    b.event("Page.windowOpen", json!({ "url": "http://127.0.0.1:1/three", "userGesture": true })).await;
    assert_eq!(b.asked("Page.navigate").await["params"]["url"], "http://127.0.0.1:1/three");
    // Back goes one step, and not to an empty page.
    for (at, back) in [(1, true), (0, false)] {
        e.act(Act::Back);
        let q = b.asked("Page.getNavigationHistory").await;
        b.answer(&q, json!({ "currentIndex": at, "entries": [{ "id": 5, "url": "http://127.0.0.1:1/" }, { "id": 6, "url": "http://127.0.0.1:1/two" }] })).await;
        if back {
            assert_eq!(b.asked("Page.navigateToHistoryEntry").await["params"]["entryId"], 5);
        }
    }
    e.act(Act::Home);
    assert_eq!(b.asked("Page.navigate").await["params"]["url"], "http://127.0.0.1:1/");

    // It turns up at our own address all the same: no more controls.
    b.event("Page.frameNavigated", json!({ "frame": { "url": own } })).await;
    wait("the end", || e.zoom().is_none()).await;
    assert!(e.state.web.link("it").is_none());
    assert_eq!(e.state.web.status().unwrap().state, crate::webpage::PageState::Shown, "the page stays");
}

#[tokio::test]
async fn a_public_page_keeps_out_of_the_network() {
    let e = env().await;
    let l = Browser::new(&e).await;
    let _control = e.start(e.page("https://1.1.1.1/", 100));
    let mut b = Browser::accept(l).await;
    b.page_is("https://1.1.1.1/").await;
    wait("the controls", || e.zoom().is_some()).await;
    // Leading itself there, before anybody steered it: as without controls, but without them.
    b.request("self", "http://192.168.77.77/").await;
    assert_eq!(b.asked("Fetch.continueRequest").await["params"]["requestId"], "self");
    e.act(Act::Up);
    b.size(1280, 720, 1280).await;
    b.request("click", "http://192.168.77.77/").await;
    assert_eq!(b.asked("Fetch.failRequest").await["params"]["requestId"], "click");
    b.event("Page.frameNavigated", json!({ "frame": { "url": "http://192.168.77.77/" } })).await;
    wait("the end", || e.zoom().is_none()).await;
}

fn spot(url: &str, y: f64) -> Option<Spot> {
    Some(Spot { url: url.into(), y, wide: 1280.0, tall: 3000.0 })
}

#[tokio::test]
async fn a_page_opens_where_it_was_only_through_the_guard() {
    let e = env().await;
    let own = format!("http://127.0.0.1:{}/control", e.state.port);
    let (public, near) = ("https://1.1.1.1/", "http://127.0.0.1:1/");
    // The item's address decides, not the one that was reached.
    for (item, was, goes) in [
        (public, "https://1.0.0.1/there", true),
        (public, "http://192.168.77.77/", false),
        (public, own.as_str(), false),
        (near, "http://192.168.77.77/there", true),
        (near, "https://1.1.1.1/there", true),
        (near, own.as_str(), false),
    ] {
        let l = Browser::new(&e).await;
        let _control = e.visit(e.dir.path().join("profile"), Visit { page: e.page(item, 100), spot: spot(was, 700.0), hidden: false });
        let mut b = Browser::accept(l).await;
        b.page_is(EMPTY_PAGE).await;
        assert_eq!(b.sent_to().await, was);
        assert_eq!(e.zoom(), None, "not while the page is empty");
        b.request("there", was).await;
        if goes {
            assert_eq!(b.asked("Fetch.continueRequest").await["params"]["requestId"], "there");
            b.arrives(was).await;
        } else {
            assert_eq!(b.asked("Fetch.failRequest").await["params"]["requestId"], "there", "{item} {was}");
            assert_eq!(b.sent_to().await, item, "then the item's own");
            b.request("home", item).await;
            assert_eq!(b.asked("Fetch.continueRequest").await["params"]["requestId"], "home");
            b.arrives(item).await;
        }
        wait("the controls", || e.zoom() == Some(100)).await;
        b.size(1280, 720, 1280).await;
        // As far down as it was, or only a look where that is.
        b.page_asked(if goes { "scrollTo(" } else { "return [e.scrollTop" }).await;
        // From here on as after any click: not on into the network.
        b.request("on", "http://192.168.88.88/").await;
        let answer = if goes || item == public { "Fetch.failRequest" } else { "Fetch.continueRequest" };
        assert_eq!(b.asked(answer).await["params"]["requestId"], "on", "{item} {was}");
    }
}

#[tokio::test]
async fn where_the_page_is_is_known_and_no_way_back_means_the_first_page() {
    let e = env().await;
    let l = Browser::new(&e).await;
    let _control = e.start(e.page("http://127.0.0.1:1/", 100));
    let mut b = Browser::accept(l).await;
    b.page_is("http://127.0.0.1:1/").await;
    wait("the controls", || e.zoom().is_some()).await;
    b.size(1280, 720, 1280).await;
    let mut at = async |b: &mut Browser, y: u32| {
        b.heard.clear();
        let q = b.page_asked("return [e.scrollTop").await;
        b.answer(&q, json!({ "result": { "value": [y, 1280, 3000] } })).await;
        tokio::time::sleep(TICK * 2).await;
        e.state.web.spot()
    };
    assert_eq!(at(&mut b, 0).await, None, "that is where it opens anyway");
    assert_eq!(at(&mut b, 700).await, spot("http://127.0.0.1:1/", 700.0));
    b.arrives("http://127.0.0.1:1/two").await;
    assert_eq!(at(&mut b, 0).await, spot("http://127.0.0.1:1/two", 0.0));
    b.event("Page.navigatedWithinDocument", json!({ "frameId": "T", "url": "http://127.0.0.1:1/two#b" })).await;
    assert_eq!(at(&mut b, 5).await, spot("http://127.0.0.1:1/two#b", 5.0));
    b.event("Page.frameNavigated", json!({ "frame": { "id": "T", "url": "http://127.0.0.1:1/", "urlFragment": "#/give" } })).await;
    assert_eq!(at(&mut b, 700).await, spot("http://127.0.0.1:1/#/give", 700.0), "some sites have their pages there");
    b.arrives("http://127.0.0.1:1/").await;
    assert_eq!(at(&mut b, 0).await, None, "the first page again");
}

#[tokio::test]
async fn pictures_only_for_somebody_and_the_zoom_without_a_reload() {
    let e = env().await;
    let l = Browser::new(&e).await;
    let _control = e.start(e.page("http://127.0.0.1:1/", 150));
    let mut b = Browser::accept(l).await;
    b.page_is("http://127.0.0.1:1/").await;
    wait("the controls", || e.zoom() == Some(150)).await;
    b.size(1280, 720, 1920).await;
    tokio::time::sleep(TICK * 5).await;
    let link = e.state.web.link("it").unwrap();
    let mut picture = link.picture.subscribe();
    let film = b.asked("Page.startScreencast").await;
    assert_eq!((&film["params"]["maxWidth"], &film["params"]["format"]), (&json!(800), &json!("jpeg")));
    b.event("Page.screencastFrame", json!({ "sessionId": 1, "data": "AAEC" })).await;
    b.asked("Page.stopScreencast").await;
    let n = picture.wait_for(|p| p.n > 0).await.unwrap().n;
    assert!(!b.heard.iter().any(|v| v["method"] == "Page.startScreencast"), "one is enough");
    drop(picture);

    // Another as soon as the pointer is over it, and again soon after something was done; not always.
    let mut picture = link.picture.subscribe();
    b.film(&[3]).await;
    e.act(Act::Look);
    let t = Instant::now();
    b.film(&[4]).await;
    assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
    assert_eq!(*picture.wait_for(|p| p.n > n).await.unwrap().jpeg, [4]);
    assert_eq!(e.zoom(), Some(150));

    // The page gives none any more: that is said, and the same picture then counts as new.
    e.act(Act::Look);
    b.asked("Page.startScreencast").await;
    let n = picture.wait_for(|p| p.old).await.unwrap().n;
    b.asked("Page.stopScreencast").await;
    b.film(&[4]).await;
    let n = { let p = picture.wait_for(|p| !p.old).await.unwrap(); assert!(p.n > n); p.n };
    drop(picture);

    // By ours on top of the browser's 150%: 1920x1080 at 200% is 960x540, drawn a third larger.
    e.act(Act::ZoomIn);
    b.size(1280, 720, 1920).await;
    let p = b.asked("Emulation.setDeviceMetricsOverride").await["params"].clone();
    assert_eq!((p["width"].as_u64(), p["height"].as_u64()), (Some(1440), Some(810)), "in the browser's points");
    assert!((p["scale"].as_f64().unwrap() - 4.0 / 3.0).abs() < 1e-9);
    wait("the new zoom", || e.zoom() == Some(200)).await;
    e.act(Act::Click { x: 0.5, y: 0.5 });
    b.size(960, 540, 1920).await;
    let p = b.asked("Input.dispatchMouseEvent").await["params"].clone();
    assert_eq!((p["x"].as_f64(), p["y"].as_f64()), (Some(640.0), Some(360.0)));
    e.act(Act::ZoomOut);
    b.size(960, 540, 1920).await;
    b.asked("Emulation.clearDeviceMetricsOverride").await;
    wait("the old zoom", || e.zoom() == Some(150)).await;
    // The same picture is not a new one.
    link.put(vec![4]);
    assert_eq!(link.picture.borrow().n, n);
}

#[tokio::test]
async fn the_routes_are_about_the_live_item_and_the_next_picture() {
    use axum::extract::connect_info::MockConnectInfo;
    use tower::ServiceExt;
    let e = env().await;
    let ask = e.state.web.pretend(&live(&e.page("http://127.0.0.1:1/", 100)));
    let (link, mut acts) = Link::new();
    assert!(e.state.web.hear(ask, News::Controls(Arc::clone(&link), 100)));
    assert!(!e.state.web.hear(ask - 1, News::Lost), "an earlier page's end says nothing about this one");
    let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
    let act = |body: Value| {
        let r = axum::http::Request::post("/api/web/act").header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
        let app = app.clone();
        async move { app.oneshot(r).await.unwrap().status() }
    };
    assert_eq!(act(json!({ "of": "live", "item": "it", "do": "top" })).await, StatusCode::NO_CONTENT);
    assert!(matches!(acts.try_recv(), Ok(Order::Act(Act::Top))));
    assert_eq!(act(json!({ "of": "live", "item": "before", "do": "top" })).await, StatusCode::CONFLICT);
    assert_eq!(act(json!({ "of": "live", "item": "it", "do": "click", "x": 7, "y": 0 })).await, StatusCode::BAD_REQUEST);
    assert_eq!(act(json!({ "of": "live", "item": "it", "do": "script", "text": "1" })).await, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(acts.try_recv().is_err());
    for _ in 0..16 {
        act(json!({ "of": "live", "item": "it", "do": "down" })).await;
    }
    assert_eq!(act(json!({ "of": "live", "item": "it", "do": "down" })).await, StatusCode::TOO_MANY_REQUESTS, "no long queue of old clicks");

    let picture = |after: u64| tokio::spawn(app.clone().oneshot(axum::http::Request::get(format!("/api/web/picture?of=live&item=it&after={after}")).body(axum::body::Body::empty()).unwrap()));
    let waits = picture(0);
    wait("somebody to look", || link.is_watched()).await;
    link.put(vec![1, 2, 3]);
    let r = waits.await.unwrap().unwrap();
    let h = |name: &str| r.headers()[name].to_str().unwrap().to_string();
    assert_eq!((h("content-type"), h("cache-control"), h("cross-origin-resource-policy")), ("image/jpeg".into(), "no-store".into(), "same-origin".into()));
    let n: u64 = h("x-ow-picture").parse().unwrap();
    assert_eq!(axum::body::to_bytes(r.into_body(), 100).await.unwrap()[..], [1, 2, 3]);
    // A console that shows it asks for the next one at once.
    assert!(link.is_watched());
    // Quitting, or another item: nobody waits on.
    let waits = picture(n);
    wait("somebody to look", || link.is_watched()).await;
    e.state.web.stop();
    drop(link);
    assert_eq!(waits.await.unwrap().unwrap().status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn without_a_connection_the_page_stays_and_ending_it_is_quick() {
    let e = env().await;
    // A browser that can't hold requests back: no controls.
    let l = Browser::new(&e).await;
    let control = e.start(e.page("http://127.0.0.1:1/", 100));
    let mut b = Browser::accept(l).await;
    b.say(json!({ "method": "Target.attachedToTarget", "params": { "sessionId": "S", "targetInfo": { "targetId": "T", "type": "page", "url": "" } } })).await;
    let guard = b.asked("Fetch.enable").await;
    b.say(json!({ "id": guard["id"], "error": { "message": "no" }, "sessionId": "S" })).await;
    while let Some(Ok(_)) = b.ws.next().await {}
    assert_eq!(e.zoom(), None);
    assert_eq!(e.state.web.status().unwrap().state, crate::webpage::PageState::Shown);
    drop(control);

    // One that never answers is let go of at once.
    let l = Browser::new(&e).await;
    let control = e.start(e.page("http://127.0.0.1:1/", 100));
    let mut b = Browser::accept(l).await;
    let t = Instant::now();
    drop(control);
    while let Some(Ok(_)) = b.ws.next().await {}
    assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
}

// ---------------------------------------------------------------------------------------------
// The real one

#[cfg(unix)]
fn chrome() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OW_TEST_CHROME") {
        return Some(p.into());
    }
    let cache = PathBuf::from(std::env::var_os("HOME")?).join(if cfg!(target_os = "macos") { "Library/Caches" } else { ".cache" }).join("ms-playwright");
    let mut found: Vec<PathBuf> = std::fs::read_dir(cache).ok()?.flatten().map(|d| d.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("chromium-"))).collect();
    found.sort();
    let program = if cfg!(target_os = "macos") { "chrome-mac/Chromium.app/Contents/MacOS/Chromium" } else { "chrome-linux/chrome" };
    found.into_iter().rev().map(|d| d.join(program)).find(|p| p.is_file())
}

#[cfg(unix)]
/// Chrome as it is started for the projector, but without a window. Gone when dropped.
struct Running(String);

#[cfg(unix)]
impl Running {
    fn new(e: &Env, chrome: &Path, visit: &Visit) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let program = e.dir.path().join("chrome.sh");
        std::fs::write(&program, format!("#!/bin/sh\nexec '{}' --headless=new --use-mock-keychain \"$@\"\n", chrome.display())).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let name = format!("control-test-{}-{}", visit.hidden, std::process::id());
        prepare(&crate::display_launch::profile_dir(&name), visit.page.zoom);
        let place = crate::display_launch::Place { left: 0, top: 0, width: 1280, height: 720, kiosk: false };
        let args = browser_args(&crate::webpage::own_hosts(&e.state), e.state.port, place.kiosk);
        let first = if visit.starts_empty() { EMPTY_PAGE } else { &visit.page.url };
        crate::display_launch::launch_page(&name, first, place, args, Some(&program)).unwrap();
        Self(name)
    }

    fn profile(&self) -> PathBuf {
        crate::display_launch::profile_dir(&self.0)
    }
}

#[cfg(unix)]
impl Drop for Running {
    fn drop(&mut self) {
        crate::display_launch::close_on(&self.0);
        let _ = std::fs::remove_dir_all(self.profile());
    }
}

#[cfg(unix)]
/// Six rows over the whole width of a page three screens high.
fn site_page(own: u16) -> String {
    let rows = [
        "<a href='/two'>two</a>".to_string(),
        "<a href='/blank' target='_blank'>blank</a>".into(),
        "<a href='#' onclick=\"window.open('/opened'); return false\">open</a>".into(),
        format!("<a href='http://127.0.0.1:{own}/control'>own</a>"),
        "<a href='/redirect'>redirect</a>".into(),
        format!("<a href='#' onclick='document.forms[0].submit(); return false'>form</a><form action='http://localhost:{own}/api/live/next' method=post target=_blank></form>"),
    ];
    let rows: String = rows.iter().enumerate().map(|(i, r)| format!("<div style='position:absolute;top:{}vh;height:16vh;width:100%'>{r}</div>", i * 16)).collect();
    format!(
        "<!doctype html><style>body{{margin:0;height:300vh}}a{{display:block;height:100%;background:#cde}}</style>{rows}<script>
        alert('nobody answers');
        const say = () => fetch('/at?' + location.pathname + ',' + Math.round(scrollY / innerHeight * 100) + ',' + innerWidth);
        addEventListener('scrollend', say); addEventListener('resize', say); addEventListener('pageshow', say);
        fetch('http://127.0.0.1:{own}/from-script').catch(() => {{}});
        </script>"
    )
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_real_browser_scrolls_follows_links_and_never_reaches_us() {
    steer_a_real_browser(false).await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn nor_does_the_one_for_preview() {
    steer_a_real_browser(true).await;
}

#[cfg(unix)]
async fn steer_a_real_browser(hidden: bool) {
    let Some(chrome) = chrome() else {
        eprintln!("skipped: no Chromium of Playwright's");
        return;
    };
    let e = env().await;
    let own = e.state.port;
    let (app, seen) = noting(move |uri| match uri.path() {
        "/redirect" => (StatusCode::FOUND, [(header::LOCATION, format!("http://127.0.0.1:{own}/redirected"))]).into_response(),
        "/at" | "/favicon.ico" => StatusCode::NO_CONTENT.into_response(),
        _ => Html(site_page(own)).into_response(),
    });
    let site = format!("http://{}/", serve(app).await);
    let visit = Visit { page: e.page(&site, 125), spot: None, hidden };
    let browser = Running::new(&e, &chrome, &visit);
    let control = e.visit(browser.profile(), visit.clone());
    wait("the controls", || e.zoom() == Some(125)).await;

    let count = |what: &str| seen.lock().unwrap().iter().filter(|s| *s == what).count();
    let at = |path: &str, y: u32, w: u32| format!("/at?{path},{y},{w}");
    let row = |i: u32| Act::Click { x: 0.5, y: (f64::from(i) * 16.0 + 8.0) / 100.0 };
    wait("the first page", || count(&at("/", 0, 1024)) > 0).await;
    let mut picture = e.state.web.link("it").unwrap().picture.subscribe();
    let t = Instant::now();
    let first = picture.wait_for(|p| p.n > 0).await.unwrap().clone();
    eprintln!("the first picture: {:?}, {} bytes", t.elapsed(), first.jpeg.len());
    assert_eq!(first.jpeg[..3], [0xff, 0xd8, 0xff]);

    e.act(Act::Down);
    wait("the scrolling", || count(&at("/", 85, 1024)) > 0).await;
    let t = Instant::now();
    let after = picture.wait_for(|p| p.n > first.n).await.unwrap().n;
    eprintln!("the next one: {:?}", t.elapsed());
    e.act(Act::Up);
    wait("back up", || count(&at("/", 0, 1024)) > 1).await;
    picture.wait_for(|p| p.n > after).await.unwrap();

    e.act(Act::Down);
    wait("down again", || count(&at("/", 85, 1024)) > 1).await;
    let tops = count(&at("/", 0, 1024));
    e.act(Act::Top);
    wait("the top", || count(&at("/", 0, 1024)) > tops).await;

    // A link, back, and the ways to a second window.
    e.act(row(0));
    wait("the link", || count(&at("/two", 0, 1024)) > 0).await;
    let before = count(&at("/", 0, 1024));
    e.act(Act::Back);
    wait("back", || count(&at("/", 0, 1024)) > before).await;
    for (i, path) in [(1, "/blank"), (2, "/opened")] {
        e.act(row(i));
        wait(path, || count(&at(path, 0, 1024)) > 0).await;
        let before = count(&at("/", 0, 1024));
        e.act(Act::Home);
        wait("home", || count(&at("/", 0, 1024)) > before).await;
    }

    // Ways to our own address: none leaves, and the page stays as it was.
    let (redirects, pages) = (count("/redirect"), count("/"));
    for i in 3..6 {
        e.act(row(i));
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(e.zoom(), Some(125), "row {i}");
    }
    assert_eq!((count("/redirect"), count("/")), (redirects + 1, pages));
    assert_eq!(*e.own.lock().unwrap(), Vec::<String>::new(), "nothing reached us, not even a script");

    // Zoomed without loading anything again; clicks still land.
    let pages = count("/");
    e.act(Act::ZoomIn);
    wait("the zoom", || seen.lock().unwrap().iter().any(|s| s.starts_with("/at?/,") && (s.ends_with(",853") || s.ends_with(",854")))).await;
    assert_eq!(e.zoom(), Some(150));
    assert_eq!(count("/"), pages, "not loaded again");
    e.act(row(0));
    wait("the link when zoomed", || count("/two") > 1).await;

    // Closed, and opened again where it was.
    wait("the other page", || e.state.web.spot().is_some_and(|s| s.url.ends_with("/two"))).await;
    e.act(Act::Down);
    wait("its place", || e.state.web.spot().is_some_and(|s| s.y > 100.0)).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let was = e.state.web.spot().map(|s| Spot { url: format!("{}#/here", s.url), ..s });
    drop(control);
    drop(browser);
    let (homes, before) = (count("/"), count(&at("/two", 85, 853)) + count(&at("/two", 85, 854)));
    let visit = Visit { page: e.page(&site, 150), spot: was.clone(), hidden };
    let browser = Running::new(&e, &chrome, &visit);
    let control = e.visit(browser.profile(), visit);
    wait("the place again", || count(&at("/two", 85, 853)) + count(&at("/two", 85, 854)) > before).await;
    wait("the controls again", || e.zoom() == Some(150)).await;
    assert_eq!(count("/"), homes, "without the first page");
    wait("the whole address", || e.state.web.spot().is_some_and(|s| s.url.ends_with("/two#/here") && s.y > 100.0)).await;
    drop(control);
    drop(browser);
    assert_eq!(*e.own.lock().unwrap(), Vec::<String>::new());
}
