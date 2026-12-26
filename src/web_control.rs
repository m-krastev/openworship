//! Scrolling, clicking and zooming a live web page in its own window (src/web_window.rs), and a
//! small picture of it for the console.
//!
//! The window's browser is ours, with a profile of its own, so it listens to us on a port of this
//! computer (Chrome's DevTools protocol; the port is in a file in the profile). When that doesn't
//! work the page is shown all the same, without controls.
//!
//! Whoever clicks in the picture acts as this computer, so where the page goes is asked about
//! before each request of a page or frame leaves ([`may_go`]): never to OpenWorship itself, whose
//! console could then be used by somebody without a login, and into the church's network only when
//! the item itself is there. (The browser can't reach OpenWorship anyway: [`browser_args`]. That
//! holds also before we are connected, and for all that isn't a page.)
//!
//! Closed (Black) and opened again, a page is where it was: [`Spot`]. That address has to pass the
//! same rules, so the browser starts with an empty page and goes there once it asks us first.
//!
//! A picture is taken only while a console asks for one: after something was done, when a page
//! has loaded, and every few seconds otherwise.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;

use crate::model::WebPage;
use crate::state::AppState;
use crate::sync::Mutex;
use crate::webpage::{Place, place_of};

/// How long a slow laptop's browser may take to start.
const CONNECT: Duration = Duration::from_secs(60);
/// The same while the projector is dark for it. Then the item's own address is opened.
const CONNECT_DARK: Duration = Duration::from_secs(20);
const TICK: Duration = Duration::from_millis(100);
/// A new picture although nothing was done: the page may move by itself.
const SELDOM: Duration = Duration::from_secs(10);
/// The same for a while after something was done. ([`Act::Look`]: the pointer is over the picture.)
const OFTEN: Duration = Duration::from_secs(2);
const BUSY: Duration = Duration::from_secs(30);
/// A picture that doesn't come is asked for again.
const LOST: Duration = Duration::from_secs(5);
/// A page that says nothing for so long waits for an answer itself.
const SILENT: Duration = Duration::from_secs(8);
/// How long a console's question for the next picture is kept open.
const WAIT: Duration = Duration::from_secs(20);
/// Big enough for the largest Live picture of the console.
const PICTURE: (u32, u32) = (800, 600);
const MAX_WHEEL: f64 = 5000.0;

/// Where the page is, is looked at this often without a reason: it may move by itself.
const WHERE: Duration = Duration::from_secs(3);
/// A page that was scrolled gets so long to become as tall again.
const RESTORE: Duration = Duration::from_secs(8);

/// The zooms there are, in percent.
pub const ZOOMS: [u16; 4] = [100, 125, 150, 200];

// ---------------------------------------------------------------------------------------------
// Between the server and the page

/// What can be done to the page. `x` and `y` go from 0 to 1 across the picture.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Act {
    Click { x: f64, y: f64 },
    Wheel { x: f64, y: f64, dy: f64 },
    Up,
    Down,
    Top,
    Back,
    Reload,
    /// Nothing but a new picture.
    Look,
    /// The item's own address.
    Home,
    ZoomIn,
    ZoomOut,
}

impl Act {
    fn is_valid(&self) -> bool {
        let on_it = |x: f64, y: f64| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y);
        match *self {
            Act::Click { x, y } => on_it(x, y),
            Act::Wheel { x, y, dy } => on_it(x, y) && dy.abs() <= MAX_WHEEL,
            _ => true,
        }
    }
}

#[derive(Clone, Default)]
struct Picture {
    /// Counts on from page to page, so "after the one I have" is always clear. 0: none yet.
    n: u64,
    jpeg: Arc<Vec<u8>>,
    /// The page gives no new one, so nobody knows whether it still looks like this.
    old: bool,
}

static PICTURES: AtomicU64 = AtomicU64::new(0);

/// What the link takes.
pub enum Order {
    Act(Act),
    /// From us, never from a console: there it is to be (`None`: at the item's own address).
    Go(Option<Spot>),
}

/// A page that can be controlled now.
pub struct Link {
    acts: mpsc::Sender<Order>,
    picture: watch::Sender<Picture>,
    /// When somebody last waited for a picture.
    seen: Mutex<Instant>,
}

impl Link {
    pub fn new() -> (Arc<Self>, mpsc::Receiver<Order>) {
        let (acts, rx) = mpsc::channel(16);
        (Arc::new(Self { acts, picture: watch::Sender::new(Picture::default()), seen: Mutex::new(Instant::now()) }), rx)
    }

    fn put(&self, jpeg: Vec<u8>) {
        self.picture.send_if_modified(|p| {
            // The same picture isn't sent to anybody again.
            let new = p.old || *p.jpeg != jpeg;
            if new {
                *p = Picture { n: PICTURES.fetch_add(1, SeqCst) + 1, jpeg: Arc::new(jpeg), old: false };
            }
            new
        });
    }

    fn act(&self, act: Act) -> bool {
        self.acts.try_send(Order::Act(act)).is_ok()
    }

    pub fn go(&self, spot: Option<Spot>) {
        let _ = self.acts.try_send(Order::Go(spot));
    }

    fn is_old(&self) {
        self.picture.send_if_modified(|p| !std::mem::replace(&mut p.old, true));
    }

    /// Does a console wait for a picture, or was it just given one?
    fn is_watched(&self) -> bool {
        self.picture.receiver_count() > 0 || self.seen.lock().unwrap().elapsed() < Duration::from_secs(3)
    }
}

/// Where somebody went on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub url: String,
    /// How far down. How wide and tall all of it was: with another width it is laid out otherwise.
    pub y: f64,
    pub wide: f64,
    pub tall: f64,
}

impl Spot {
    pub fn same(a: Option<&Spot>, b: Option<&Spot>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => a.url == b.url && (a.y - b.y).abs() < 2.0,
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

/// What a browser is to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    /// The item's page. Its address decides what the rules allow, wherever the page goes.
    pub page: WebPage,
    pub spot: Option<Spot>,
    /// In Preview: it has no window (src/web_preview.rs).
    pub hidden: bool,
}

impl Visit {
    /// It starts with an empty page, and goes on when we are connected.
    pub fn starts_empty(&self) -> bool {
        self.hidden || self.spot.is_some()
    }

    /// How long its browser may take to start, and then its page to come.
    fn patience(&self) -> Duration {
        if self.starts_empty() && !self.hidden { CONNECT_DARK } else { CONNECT }
    }
}

/// Black, like the projector around it.
pub const EMPTY_PAGE: &str = "data:text/html,<body bgcolor=black>";

/// What is heard about a page.
pub enum News {
    /// It can be controlled now, or has another zoom.
    Controls(Arc<Link>, u16),
    /// `None`: where its address leads by itself.
    At(Option<Spot>),
    /// No controls, or no longer.
    Lost,
}

/// The connection to one page's browser. It ends when this is dropped, whatever it is doing.
pub struct Control(#[allow(dead_code)] oneshot::Sender<()>);

/// Connect to the browser with the profile folder `profile`, which was just started for `visit`.
pub fn start(profile: PathBuf, visit: Visit, state: Weak<AppState>, tell: impl Fn(News) + Send + 'static) -> Control {
    let (control, ended) = oneshot::channel();
    let run = move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        let work = async {
            let ws = find(&profile, visit.patience()).await?;
            follow(&ws, &visit, state.clone(), &tell).await
        };
        rt.block_on(async {
            tokio::select! {
                end = work => {
                    tracing::info!("The web page has no controls: {}", end.err().unwrap_or_default());
                    tell(News::Lost);
                }
                _ = ended => {}
            }
        });
    };
    if let Err(e) = std::thread::Builder::new().name("web control".into()).spawn(run) {
        tracing::warn!("The web page has no controls: {e}");
    }
    Control(control)
}

const PORT_FILE: &str = "DevToolsActivePort";

/// Before the browser starts: no port from last time, and the page's zoom as the browser's own.
/// (So it is there from the first moment, and also when we can't connect.)
pub fn prepare(profile: &Path, zoom: u16) {
    let _ = std::fs::remove_file(profile.join(PORT_FILE));
    let file = profile.join("Default").join("Preferences");
    let mut all: Value = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if !all.is_object() {
        all = json!({});
    }
    if zoom == 100 && all["partition"]["default_zoom_level"].is_null() {
        return;
    }
    if !all["partition"].is_object() {
        all["partition"] = json!({});
    }
    // Chrome counts in steps of 1.2; "x" is the profile's ordinary storage.
    all["partition"]["default_zoom_level"] = json!({ "x": (f64::from(zoom) / 100.0).ln() / 1.2f64.ln() });
    let saved = std::fs::create_dir_all(profile.join("Default")).and_then(|()| std::fs::write(&file, all.to_string()));
    if let Err(e) = saved {
        tracing::warn!("The web page's zoom could not be set: {e}");
    }
}

/// What the page's browser is started with. `own`: names and addresses that lead to OpenWorship
/// on `port`: its browser finds none of them, whatever asks for them.
pub fn browser_args(own: &[String], port: u16, kiosk: bool) -> Vec<String> {
    let rules: Vec<String> = own.iter().map(|h| format!("MAP {h}:{port} ~NOTFOUND")).collect();
    let mut args = vec!["--remote-debugging-port=0".to_string(), format!("--host-resolver-rules={}", rules.join(","))];
    if !kiosk {
        // No yellow bar across the page about the line above. (A kiosk window never has one.)
        args.push("--test-type".into());
    }
    args
}

async fn find(profile: &Path, patience: Duration) -> Result<String, String> {
    let until = Instant::now() + patience;
    while Instant::now() < until {
        if let Some(address) = std::fs::read_to_string(profile.join(PORT_FILE)).ok().and_then(|t| read_port_file(&t)) {
            return Ok(address);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Err("its browser gave no port".into())
}

/// The port, and the path on the line after it.
fn read_port_file(text: &str) -> Option<String> {
    let (port, path) = text.split_once('\n')?;
    let port: u16 = port.trim().parse().ok()?;
    let path = path.trim();
    path.starts_with("/devtools/browser/").then(|| format!("ws://127.0.0.1:{port}{path}"))
}

// ---------------------------------------------------------------------------------------------
// The rules

/// May the page, or a frame in it, go to an address that is `place`? `near`: the item itself is in
/// the church's network. Then its own first steps there are as they were without controls, and
/// from the first click on (`steered`) it stays with the sites it has been on (`known`).
fn may_go(place: Place, near: bool, steered: bool, known: bool) -> bool {
    match place {
        Place::Own => false,
        Place::Public => true,
        Place::Near => near && (known || !steered),
    }
}

/// `http://example.org:8080`; `None` for what isn't on the web (an empty page, a browser's error).
fn origin(url: &str) -> Option<(String, Url)> {
    let url = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    Some((url.origin().ascii_serialization(), url))
}

fn next_zoom(now: u16, bigger: bool) -> u16 {
    let at = ZOOMS.iter().position(|z| *z == now).unwrap_or(0);
    ZOOMS[if bigger { (at + 1).min(ZOOMS.len() - 1) } else { at.saturating_sub(1) }]
}

/// The page, and what scrolls in the middle of it. (Not a very long turn of the wheel: where pages
/// bounce at their end, clicks would miss for a while.)
const TO_TOP: &str = "for (let e = document.elementFromPoint(innerWidth / 2, innerHeight / 2); e; e = e.parentElement) e.scrollTop = 0; scrollTo({ top: 0, behavior: 'instant' })";

/// `e`: what scrolls in the middle of the page, or the page.
const SCROLLS: &str = "(() => { let e = document.elementFromPoint(innerWidth / 2, innerHeight / 2); while (e && !(e.scrollHeight > e.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(e).overflowY))) e = e.parentElement; e ??= document.scrollingElement ?? document.documentElement;";

/// Into every document before its own scripts. Nobody is at the projector to answer what these
/// open: the print dialog and the system's file dialogs. And a second window never flashes up on
/// the projector: after a click its address opens in this one.
const QUIET: &str = r#"
window.print = () => {};
for (const k of ['showOpenFilePicker', 'showSaveFilePicker', 'showDirectoryPicker']) if (k in window) window[k] = undefined;
window.open = (url) => {
  if (url && navigator.userActivation?.isActive) window.top.location.href = new URL(url, document.baseURI).href;
  return null;
};
"#;

/// The same, out of the page's reach. A link or form for a new window opens in this one, and one
/// for another program (mail, telephone) does nothing.
const ONE_WINDOW: &str = r#"
const here = (el, name) => {
  const to = el?.getAttribute(name) ?? document.querySelector('base[target]')?.getAttribute('target');
  if (el && to && !/^_(self|parent|top)$/i.test(to) && !(to in window.frames)) el.setAttribute(name, '_top');
};
addEventListener('click', (e) => {
  const a = e.composedPath().find((n) => /^(a|area)$/i.test(n.tagName ?? '') && n.href);
  if (!a) return;
  if (!/^(https?|javascript|blob|data|about):/i.test(String(a.href.baseVal ?? a.href))) e.preventDefault();
  else here(a, 'target');
}, true);
addEventListener('submit', (e) => {
  if (e.submitter?.hasAttribute('formtarget')) here(e.submitter, 'formtarget');
  here(e.target, 'target');
}, true);
"#;

// ---------------------------------------------------------------------------------------------
// The conversation with the browser

/// What an answer is for.
enum Reply {
    /// From here on we are asked before a page is loaded.
    Guarded,
    /// The frames that were there before that.
    Frames,
    /// The page's size, for this act.
    Size(Act),
    /// Its size, at the start: is it as large as it should be?
    FirstSize,
    History,
    /// How far down the page is.
    Where,
    /// Is it where it was?
    Restored,
}

/// Why it was asked where an address leads.
enum Asked {
    /// A request is held back until then.
    Request { session: String, id: String, main: bool },
    /// It is there: a frame from before we were connected, or one that made no request.
    Frame,
}

struct Page<'a, S> {
    ws: S,
    state: Weak<AppState>,
    home: &'a str,
    /// The item itself is in the church's network.
    near: bool,
    steered: bool,
    /// Nothing was loaded before we were asked.
    strict: bool,
    patience: Duration,
    /// The address on its way after an empty page.
    opening: Option<(String, Instant)>,
    /// Where the page is to be. Taken when it is opened.
    spot: Option<Spot>,
    /// How far down it is to be, and since when that is tried.
    restoring: Option<(Spot, Instant)>,
    /// Its address now, and the one that the item's own led to by itself.
    at: String,
    landed: String,
    next_id: u64,
    replies: HashMap<u64, Reply>,
    /// The page's session and target; empty until it is found.
    session: String,
    target: String,
    /// The sites the page may be on, by what they were then.
    known: HashMap<String, Place>,
    /// Frames nobody has looked at yet: no act until then.
    unsure: usize,
    guarded: bool,
    /// The frames that were there before us are known.
    framed: bool,
    /// When it was found; `None` once it has answered, or been loaded again.
    asked_first: Option<Instant>,
    verdicts: mpsc::UnboundedSender<(Asked, String, Place)>,
    link: Option<Arc<Link>>,
    /// The browser's own zoom, and the one the page is to have.
    started: u16,
    zoom: u16,
    /// Pictures to take.
    due: Vec<Instant>,
    taking: Option<Instant>,
    taken: Option<Instant>,
    /// When something was last done.
    acted: Option<Instant>,
    /// When to look where the page is.
    look_where: Vec<Instant>,
    looked_where: Instant,
}

async fn follow(address: &str, visit: &Visit, state: Weak<AppState>, tell: &impl Fn(News)) -> Result<(), String> {
    // (A slow laptop's browser may still be busy starting.)
    let mut tries = 0;
    let ws = loop {
        tries += 1;
        let why = match tokio::time::timeout(LOST, tokio_tungstenite::connect_async(address)).await {
            Ok(Ok((ws, _))) => break ws,
            Ok(Err(e)) => e.to_string(),
            Err(_) => "its browser doesn't answer".into(),
        };
        if tries == 4 {
            return Err(why);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    let page = &visit.page;
    let home = crate::webpage::address(&page.url).ok_or("not a web address")?;
    let at = place_of(&*state.upgrade().ok_or("quitting")?, &home).await;
    let (verdicts, mut found) = mpsc::unbounded_channel();
    let (link, mut acts) = Link::new();
    let mut p = Page {
        ws,
        state,
        home: &page.url,
        near: at == Place::Near,
        steered: false,
        strict: visit.starts_empty(),
        patience: visit.patience(),
        opening: None,
        spot: visit.spot.clone(),
        restoring: None,
        at: String::new(),
        landed: String::new(),
        next_id: 0,
        replies: HashMap::new(),
        session: String::new(),
        target: String::new(),
        known: HashMap::from([(home.origin().ascii_serialization(), at)]),
        unsure: 0,
        guarded: false,
        framed: false,
        asked_first: None,
        verdicts,
        link: None,
        started: page.zoom,
        zoom: page.zoom,
        due: Vec::new(),
        taking: None,
        taken: None,
        acted: None,
        look_where: Vec::new(),
        looked_where: Instant::now(),
    };
    p.send("Browser.setDownloadBehavior", json!({ "behavior": "deny" }), "").await?;
    p.attach("page", "").await?;
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            m = p.ws.next() => match m {
                Some(Ok(Message::Text(t))) => p.heard(serde_json::from_str(t.as_str()).map_err(|e| e.to_string())?, tell).await?,
                Some(Ok(Message::Close(_))) | None => return Err("its browser has ended".into()),
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.to_string()),
            },
            Some((asked, site, place)) = found.recv() => p.judge(asked, site, place).await?,
            Some(order) = acts.recv() => match order {
                Order::Act(act) => p.act(act).await?,
                Order::Go(spot) => p.go(spot).await?,
            },
            _ = tick.tick() => p.look().await?,
        }
        if p.guarded && p.framed && p.unsure == 0 {
            if p.strict && p.opening.is_none() && p.at.is_empty() {
                p.open_first().await?;
            } else if p.link.is_none() && p.opening.is_none() {
                p.link = Some(Arc::clone(&link));
                tell(News::Controls(Arc::clone(&link), p.zoom));
                p.ask("Runtime.evaluate", size(), Reply::FirstSize).await?;
            }
        }
    }
}

/// How large the page thinks it is, and its window.
fn size() -> Value {
    json!({ "expression": "[innerWidth, innerHeight, outerWidth]", "returnByValue": true })
}

impl<S> Page<'_, S>
where
    S: SinkExt<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    async fn send(&mut self, method: &str, params: Value, session: &str) -> Result<u64, String> {
        self.next_id += 1;
        let mut m = json!({ "id": self.next_id, "method": method, "params": params });
        if !session.is_empty() {
            m["sessionId"] = session.into();
        }
        self.ws.send(Message::text(m.to_string())).await.map_err(|e| e.to_string())?;
        Ok(self.next_id)
    }

    /// To the page itself.
    async fn tell_page(&mut self, method: &str, params: Value) -> Result<(), String> {
        let session = self.session.clone();
        self.send(method, params, &session).await.map(drop)
    }

    async fn ask(&mut self, method: &str, params: Value, reply: Reply) -> Result<(), String> {
        self.tell_page(method, params).await?;
        self.replies.insert(self.next_id, reply);
        Ok(())
    }

    /// Hear of every `kind` ("page", "iframe") that opens, before it does anything.
    async fn attach(&mut self, kind: &str, session: &str) -> Result<(), String> {
        let params = json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true, "filter": [{ "type": kind }] });
        self.send("Target.setAutoAttach", params, session).await.map(drop)
    }

    /// The page, or a frame that has a process of its own.
    async fn set_up(&mut self, session: &str) -> Result<(), String> {
        // (Only what loads a page or a frame waits for us: a site's many pictures and scripts don't.)
        let guard = json!({ "patterns": [{ "urlPattern": "*", "resourceType": "Document" }], "handleAuthRequests": true });
        let guard = self.send("Fetch.enable", guard, session).await?;
        self.send("Page.enable", json!({}), session).await?;
        if session == self.session {
            self.replies.insert(guard, Reply::Guarded);
            self.ask("Page.getFrameTree", json!({}), Reply::Frames).await?;
            self.asked_first = Some(Instant::now());
        }
        self.send("Page.setInterceptFileChooserDialog", json!({ "enabled": true }), session).await?;
        self.send("Page.addScriptToEvaluateOnNewDocument", json!({ "source": QUIET, "runImmediately": true }), session).await?;
        let script = json!({ "source": ONE_WINDOW, "worldName": "openworship", "runImmediately": true });
        self.send("Page.addScriptToEvaluateOnNewDocument", script, session).await?;
        self.attach("iframe", session).await?;
        self.send("Runtime.runIfWaitingForDebugger", json!({}), session).await.map(drop)
    }

    /// Find out where `url` leads, and go on in [`Self::judge`]. (Not here: a name may take a while
    /// to be found, and nothing else is to wait for it.)
    async fn find_out(&mut self, asked: Asked, url: &str) -> Result<(), String> {
        let Some((site, url)) = origin(url) else {
            return match asked {
                Asked::Request { session, id, .. } => self.answer(&session, &id, false).await,
                Asked::Frame => Ok(()),
            };
        };
        if matches!(asked, Asked::Frame) {
            if self.known.contains_key(&site) {
                return Ok(());
            }
            self.unsure += 1;
        }
        let (state, verdicts) = (self.state.clone(), self.verdicts.clone());
        tokio::spawn(async move {
            let place = match state.upgrade() {
                Some(state) => place_of(&state, &url).await,
                None => Place::Own,
            };
            let _ = verdicts.send((asked, site, place));
        });
        Ok(())
    }

    async fn judge(&mut self, asked: Asked, site: String, place: Place) -> Result<(), String> {
        let known = self.known.get(&site) == Some(&place);
        // (The way back to a spot is like the item's own first steps.)
        let go = may_go(place, self.near, self.steered && self.opening.is_none(), known);
        if go {
            self.known.insert(site, place);
        }
        match asked {
            Asked::Request { session, id, main } => {
                // A public page that leads itself into the network is shown as without controls;
                // it only loses them, below.
                let as_before = main && !self.strict && self.opening.is_none() && !self.steered && place == Place::Near;
                self.answer(&session, &id, go || as_before).await?;
                match &self.opening {
                    Some((url, _)) if main && !go && *url != self.home => self.open(self.home.to_string()).await,
                    Some(_) if main && !go && self.link.is_some() => {
                        self.opening = None;
                        Ok(())
                    }
                    Some(_) if main && !go => Err("its address may not be opened".into()),
                    _ => Ok(()),
                }
            }
            Asked::Frame => {
                self.unsure -= 1;
                if go { Ok(()) } else { Err("it is in the church's network, but its address isn't".into()) }
            }
        }
    }

    /// After the empty page: the spot, or the item's own address.
    async fn open_first(&mut self) -> Result<(), String> {
        let url = match &self.spot {
            Some(spot) => spot.url.clone(),
            None => self.home.to_string(),
        };
        self.open(url).await
    }

    async fn go(&mut self, spot: Option<Spot>) -> Result<(), String> {
        let Some(spot) = spot else { return self.act(Act::Home).await };
        self.steered = true;
        self.acted = Some(Instant::now());
        self.after_act();
        if spot.url == self.at {
            self.restoring = Some((spot, Instant::now()));
            return Ok(());
        }
        self.restoring = None;
        self.spot = Some(spot);
        self.open_first().await
    }

    async fn open(&mut self, url: String) -> Result<(), String> {
        self.opening = Some((url.clone(), Instant::now()));
        self.tell_page("Page.navigate", json!({ "url": url })).await
    }

    /// The page itself has another address.
    fn arrived(&mut self, url: &str) {
        self.at = url.to_string();
        if self.landed.is_empty() && !self.steered && self.spot.is_none() {
            self.landed = url.to_string();
        }
        let Some((asked, _)) = self.opening.take() else { return };
        if let Some(spot) = self.spot.take().filter(|s| s.url == asked) {
            self.steered = true;
            self.restoring = Some((spot, Instant::now()));
        }
    }

    async fn answer(&mut self, session: &str, id: &str, go: bool) -> Result<(), String> {
        if go {
            return self.send("Fetch.continueRequest", json!({ "requestId": id }), session).await.map(drop);
        }
        tracing::info!("The web page was not let go to an address in the network");
        // (Aborted: the page that is there stays, and no error is shown.)
        self.send("Fetch.failRequest", json!({ "requestId": id, "errorReason": "Aborted" }), session).await.map(drop)
    }

    async fn heard(&mut self, m: Value, tell: &impl Fn(News)) -> Result<(), String> {
        if let Some(id) = m["id"].as_u64() {
            return match self.replies.remove(&id) {
                Some(reply) => self.replied(reply, &m, tell).await,
                None => Ok(()),
            };
        }
        let (d, session) = (&m["params"], m["sessionId"].as_str().unwrap_or(""));
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        match m["method"].as_str().unwrap_or("") {
            "Target.attachedToTarget" => {
                let (new, target, url) = (text(&d["sessionId"]), text(&d["targetInfo"]["targetId"]), text(&d["targetInfo"]["url"]));
                match d["targetInfo"]["type"].as_str() {
                    Some("page") if self.session.is_empty() => (self.session, self.target) = (new.clone(), target),
                    Some("iframe") => {}
                    Some("page") => return self.send("Target.closeTarget", json!({ "targetId": target }), "").await.map(drop),
                    _ => {
                        self.send("Runtime.runIfWaitingForDebugger", json!({}), &new).await?;
                        return self.send("Target.detachFromTarget", json!({ "sessionId": new }), "").await.map(drop);
                    }
                }
                self.find_out(Asked::Frame, &url).await?;
                self.set_up(&new).await?;
            }
            "Fetch.requestPaused" => {
                let asked = Asked::Request { session: session.into(), id: text(&d["requestId"]), main: d["frameId"] == *self.target };
                self.find_out(asked, &text(&d["request"]["url"])).await?;
            }
            "Fetch.authRequired" => {
                let no = json!({ "requestId": d["requestId"], "authChallengeResponse": { "response": "CancelAuth" } });
                self.send("Fetch.continueWithAuth", no, session).await?;
            }
            "Page.frameNavigated" => {
                if session == self.session && d["frame"]["parentId"].is_null() {
                    self.arrived(&whole(&d["frame"]));
                }
                self.find_out(Asked::Frame, &text(&d["frame"]["url"])).await?;
                self.picture_in(400);
                self.where_in(400);
            }
            "Page.navigatedWithinDocument" if d["frameId"] == *self.target => {
                let url = text(&d["url"]);
                if self.opening.as_ref().is_some_and(|(asked, _)| *asked == url) {
                    self.arrived(&url);
                }
                self.at = url;
                self.where_in(200);
            }
            "Page.loadEventFired" => {
                self.picture_in(200);
                self.picture_in(1500);
            }
            "Page.javascriptDialogOpening" => {
                // "Leave this page?" is the one with an answer: it was asked to.
                let leave = d["type"] == "beforeunload";
                self.send("Page.handleJavaScriptDialog", json!({ "accept": leave }), session).await?;
            }
            // A new window after a click that the scripts above didn't see: its address in this one.
            "Page.windowOpen" if self.steered && d["userGesture"] == true => {
                if let Some((_, url)) = origin(&text(&d["url"])) {
                    self.tell_page("Page.navigate", json!({ "url": url.as_str() })).await?;
                }
            }
            "Page.screencastFrame" => {
                self.tell_page("Page.screencastFrameAck", json!({ "sessionId": d["sessionId"] })).await?;
                if self.taking.take().is_some() {
                    self.tell_page("Page.stopScreencast", json!({})).await?;
                    let jpeg = base64::engine::general_purpose::STANDARD.decode(d["data"].as_str().unwrap_or(""));
                    if let (Some(link), Ok(jpeg)) = (&self.link, jpeg) {
                        link.put(jpeg);
                    }
                }
            }
            "Target.detachedFromTarget" if d["sessionId"] == *self.session => return Err("its window was closed".into()),
            _ => {}
        }
        Ok(())
    }

    async fn replied(&mut self, reply: Reply, m: &Value, tell: &impl Fn(News)) -> Result<(), String> {
        let r = &m["result"];
        match reply {
            Reply::Guarded if m["error"].is_object() => return Err("its browser is too old".into()),
            Reply::Guarded => self.guarded = true,
            Reply::Frames => {
                (self.framed, self.asked_first) = (true, None);
                let mut trees = vec![&r["frameTree"]];
                let url = whole(&r["frameTree"]["frame"]);
                if self.at.is_empty() && origin(&url).is_some() {
                    self.arrived(&url);
                }
                while let Some(t) = trees.pop() {
                    self.find_out(Asked::Frame, t["frame"]["url"].as_str().unwrap_or("")).await?;
                    trees.extend(t["childFrames"].as_array().into_iter().flatten());
                }
            }
            Reply::FirstSize => {
                if let Some((w, h, window)) = read_size(r) {
                    self.started = browser_zoom(w, window);
                    if self.started != self.zoom {
                        self.set_zoom(self.zoom, w * f64::from(self.started) / 100.0, h * f64::from(self.started) / 100.0).await?;
                    }
                }
                self.picture_in(0);
            }
            Reply::Size(act) => {
                let Some((w, h, _)) = read_size(r) else { return Ok(()) };
                // Where the browser takes a click to be: in the page's own points, times the zoom
                // that we put on top of the browser's.
                let ours = f64::from(self.zoom) / f64::from(self.started);
                // (A wheel is different: only the browser's own zoom makes it shorter.)
                let most = h * f64::from(self.started) / 100.0 * 0.85;
                let (w, h) = (w * ours, h * ours);
                match act {
                    Act::Click { x, y } => {
                        for (kind, button, clicks) in [("mouseMoved", "none", 0), ("mousePressed", "left", 1), ("mouseReleased", "left", 1)] {
                            let click = json!({ "type": kind, "x": x * w, "y": y * h, "button": button, "clickCount": clicks });
                            self.tell_page("Input.dispatchMouseEvent", click).await?;
                        }
                    }
                    Act::Wheel { x, y, dy } => self.wheel(x * w, y * h, dy / ours).await?,
                    // (As a wheel in the middle: it finds the part of the page that scrolls.)
                    Act::Down => self.wheel(w / 2.0, h / 2.0, most).await?,
                    Act::Up => self.wheel(w / 2.0, h / 2.0, -most).await?,
                    Act::ZoomIn | Act::ZoomOut => {
                        let zoom = next_zoom(self.zoom, act == Act::ZoomIn);
                        let browser = f64::from(self.started) / 100.0;
                        self.set_zoom(zoom, w * browser, h * browser).await?;
                        if let Some(link) = &self.link {
                            tell(News::Controls(Arc::clone(link), zoom));
                        }
                    }
                    Act::Top | Act::Back | Act::Reload | Act::Home | Act::Look => {}
                }
                self.after_act();
            }
            Reply::Where => {
                let v = &r["result"]["value"];
                if let (Some(y), Some(wide), Some(tall), None) = (v[0].as_f64(), v[1].as_f64(), v[2].as_f64(), &self.restoring) {
                    let moved = y >= 1.0 || ![&self.landed, self.home].contains(&&*self.at);
                    let spot = Spot { url: self.at.clone(), y, wide, tall };
                    tell(News::At(Some(spot).filter(|_| moved && origin(&self.at).is_some())));
                }
            }
            Reply::Restored if r["result"]["value"] == true => {
                self.restoring = None;
                self.after_act();
            }
            Reply::Restored => {}
            Reply::History => {
                let before = r["currentIndex"].as_u64().and_then(|i| r["entries"].get(i.checked_sub(1)? as usize));
                if let Some(e) = before.filter(|e| origin(e["url"].as_str().unwrap_or("")).is_some()) {
                    self.tell_page("Page.navigateToHistoryEntry", json!({ "entryId": e["id"] })).await?;
                    self.after_act();
                }
            }
        }
        Ok(())
    }

    async fn act(&mut self, act: Act) -> Result<(), String> {
        if self.unsure > 0 && act != Act::Look {
            return Ok(());
        }
        if act == Act::Look {
            self.picture_in(0);
            return Ok(());
        }
        self.acted = Some(Instant::now());
        self.steered |= !matches!(act, Act::ZoomIn | Act::ZoomOut);
        self.restoring = None;
        match act {
            Act::Back => self.ask("Page.getNavigationHistory", json!({}), Reply::History).await,
            Act::Top | Act::Reload | Act::Home => {
                let (method, params) = match act {
                    Act::Top => ("Runtime.evaluate", json!({ "expression": TO_TOP })),
                    Act::Home => ("Page.navigate", json!({ "url": self.home })),
                    _ => ("Page.reload", json!({})),
                };
                self.after_act();
                self.tell_page(method, params).await
            }
            _ => self.ask("Runtime.evaluate", size(), Reply::Size(act)).await,
        }
    }

    async fn wheel(&mut self, x: f64, y: f64, dy: f64) -> Result<(), String> {
        self.tell_page("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": dy })).await
    }

    /// `w` and `h`: the window's inside, without any zoom. The page is laid out for a smaller
    /// window and drawn larger, without loading it again.
    async fn set_zoom(&mut self, zoom: u16, w: f64, h: f64) -> Result<(), String> {
        self.zoom = zoom;
        if zoom == self.started {
            return self.tell_page("Emulation.clearDeviceMetricsOverride", json!({})).await;
        }
        let ours = f64::from(zoom) / f64::from(self.started);
        let (w, h) = ((w / ours).round() as u32, (h / ours).round() as u32);
        let as_large = json!({ "width": w, "height": h, "deviceScaleFactor": 0, "mobile": false, "scale": ours, "dontSetVisibleSize": true });
        self.tell_page("Emulation.setDeviceMetricsOverride", as_large).await
    }

    fn picture_in(&mut self, ms: u64) {
        self.due.push(Instant::now() + Duration::from_millis(ms));
    }

    fn where_in(&mut self, ms: u64) {
        self.look_where.push(Instant::now() + Duration::from_millis(ms));
    }

    fn after_act(&mut self) {
        self.picture_in(150);
        self.picture_in(1000);
        self.where_in(150);
        self.where_in(500);
        self.where_in(1000);
    }

    /// Take a picture if it is time and somebody is looking.
    async fn look(&mut self) -> Result<(), String> {
        let now = Instant::now();
        if self.guarded && self.asked_first.is_some_and(|t| now - t > SILENT) {
            // It asked something ("alert") before we could hear it, and stands still until somebody
            // answers. Loading it again takes the question away.
            self.asked_first = None;
            self.tell_page("Page.navigate", json!({ "url": self.home })).await?;
            return self.ask("Page.getFrameTree", json!({}), Reply::Frames).await;
        }
        if self.opening.as_ref().is_some_and(|(_, t)| now - *t > self.patience) {
            if self.link.is_none() {
                return Err("its address doesn't open".into());
            }
            (self.opening, self.spot) = (None, None);
        }
        if self.link.is_none() {
            return Ok(());
        }
        if self.look_where.iter().any(|t| *t <= now) || now - self.looked_where > WHERE {
            self.look_where.retain(|t| *t > now);
            self.looked_where = now;
            match &self.restoring {
                Some((_, since)) if now - *since > RESTORE => self.restoring = None,
                Some((spot, _)) => {
                    let back = format!(
                        "{SCROLLS} const same = innerWidth === {}, y = {} * (same ? 1 : e.scrollHeight / {}); e.scrollTo({{ top: y, behavior: 'instant' }}); return Math.abs(e.scrollTop - y) < 2 && (same || document.readyState === 'complete'); }})()",
                        spot.wide,
                        spot.y,
                        spot.tall.max(1.0)
                    );
                    self.ask("Runtime.evaluate", json!({ "expression": back, "returnByValue": true }), Reply::Restored).await?;
                    self.where_in(300);
                }
                None => {}
            }
            if self.restoring.is_none() {
                let place = format!("{SCROLLS} return [e.scrollTop, innerWidth, e.scrollHeight]; }})()");
                self.ask("Runtime.evaluate", json!({ "expression": place, "returnByValue": true }), Reply::Where).await?;
            }
        }
        let Some(link) = &self.link else { return Ok(()) };
        let often = if self.acted.is_some_and(|t| now - t < BUSY) { OFTEN } else { SELDOM };
        let time = self.due.iter().any(|t| *t <= now) || self.taken.is_none_or(|t| now - t > often);
        if !time && self.taking.is_none() || !link.is_watched() {
            return Ok(());
        }
        match self.taking {
            Some(t) if now - t < LOST => return Ok(()),
            Some(_) => {
                link.is_old();
                // (Seen when the computer's screen went to sleep: the film stood still.)
                self.tell_page("Page.stopScreencast", json!({})).await?;
            }
            None => {}
        }
        self.due.retain(|t| *t > now);
        (self.taking, self.taken) = (Some(now), Some(now));
        // The first frame of a film that is stopped at once: unlike a screenshot it comes out of
        // the browser small already.
        let film = json!({ "format": "jpeg", "quality": 60, "maxWidth": PICTURE.0, "maxHeight": PICTURE.1 });
        self.tell_page("Page.startScreencast", film).await
    }
}

/// A frame's address. What is after the "#" comes by itself, and some sites have their pages there.
fn whole(frame: &Value) -> String {
    format!("{}{}", frame["url"].as_str().unwrap_or(""), frame["urlFragment"].as_str().unwrap_or(""))
}

fn read_size(r: &Value) -> Option<(f64, f64, f64)> {
    let v = &r["result"]["value"];
    let n = |i: usize| v[i].as_f64().filter(|n| *n >= 1.0);
    Some((n(0)?, n(1)?, n(2)?))
}

/// The zoom the browser started with: the page's width in its own points beside the window's.
fn browser_zoom(page: f64, window: f64) -> u16 {
    let percent = window / page * 100.0;
    ZOOMS.into_iter().min_by(|a, b| (f64::from(*a) - percent).abs().total_cmp(&(f64::from(*b) - percent).abs())).unwrap_or(100)
}

// ---------------------------------------------------------------------------------------------
// For the consoles

/// Which of the two pages is meant. It is always said, and always with its item: a click in Preview
/// never reaches the projector, and a late one isn't for the next page.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Of {
    Live,
    Preview,
}

#[derive(Deserialize)]
pub struct ActReq {
    of: Of,
    item: String,
    #[serde(flatten)]
    act: Act,
}

pub async fn act(State(state): State<Arc<AppState>>, Json(req): Json<ActReq>) -> StatusCode {
    if !req.act.is_valid() {
        return StatusCode::BAD_REQUEST;
    }
    let link = match req.of {
        Of::Live => state.web.link(&req.item),
        Of::Preview => state.web_preview.link(&req.item),
    };
    match link {
        None => StatusCode::CONFLICT,
        Some(link) if !link.act(req.act) => StatusCode::TOO_MANY_REQUESTS,
        Some(_) => StatusCode::NO_CONTENT,
    }
}

#[derive(Deserialize)]
pub struct PictureReq {
    of: Of,
    item: String,
    /// The number of the picture that the console has.
    #[serde(default)]
    after: u64,
}

pub const PICTURE_NUMBER: HeaderName = HeaderName::from_static("x-ow-picture");

/// The next picture of the page, as soon as there is one; 503 while the page gives none. While
/// somebody waits here, and only then, pictures are taken (and there is a browser for Preview).
pub async fn picture(State(state): State<Arc<AppState>>, Extension(access): Extension<crate::auth::Access>, Query(req): Query<PictureReq>) -> Response {
    let link = match req.of {
        Of::Live => state.web.link(&req.item),
        Of::Preview => state.web_preview.look(&req.item),
    };
    let Some(link) = link else { return StatusCode::NO_CONTENT.into_response() };
    let mut pictures = link.picture.subscribe();
    *link.seen.lock().unwrap() = Instant::now();
    let link = Arc::downgrade(&link);
    let next = tokio::time::timeout(WAIT, pictures.wait_for(|p| p.n > req.after || p.old)).await;
    let next = next.map(|p| p.map(|p| p.clone()));
    if let Some(link) = link.upgrade() {
        *link.seen.lock().unwrap() = Instant::now();
    }
    let Ok(Ok(next)) = next else { return StatusCode::NO_CONTENT.into_response() };
    if next.old {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    if !state.auth.still_allowed(&access) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg".to_string()),
        (header::CACHE_CONTROL, "no-store".into()),
        // Not into another website's page.
        (HeaderName::from_static("cross-origin-resource-policy"), "same-origin".into()),
        (PICTURE_NUMBER, next.n.to_string()),
    ];
    (headers, next.jpeg.to_vec()).into_response()
}

#[cfg(test)]
#[path = "web_control_tests.rs"]
mod tests;
