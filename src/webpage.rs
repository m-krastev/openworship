//! Web pages as service items: looking at the address before it is added, and following the live
//! item so that a page is on the projector only while it is live and not blanked.
//!
//! A page is shown inside the projector page (`/display`, an iframe), or, when its site doesn't let
//! itself be put into other pages, in a browser window over the slides (src/web_window.rs).
//! Before either happens the server looks whether the page answers: the projector goes on showing
//! the background, not a browser's error page, and the console says why.
//!
//! The address is typed by somebody. Only http and https are looked at, each redirect is checked
//! like the address itself, and for another device (a phone, a tablet) only public addresses are:
//! it can't use this computer to look around the church's network. Nothing of the page but its
//! title is read, and it is never given to anybody.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use reqwest::Url;
use reqwest::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderMap, LOCATION, X_FRAME_OPTIONS};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::model::{AppSnapshot, SectionType, ServiceItem, ServiceItemKind, Slide, WebPage};
use crate::state::AppState;
use crate::sync::Mutex;
use crate::web_control::{Link, News, Spot, Visit};
use crate::web_preview::Reached;
use crate::web_window::WebWindow;

type ApiError = (StatusCode, String);

/// The whole look, redirects and all.
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 5;
/// The title stands near the top of a page.
const MAX_BODY: usize = 256 * 1024;
const MAX_TITLE: usize = 150;
const MAX_URL: usize = 2000;
/// A page that was fine a moment ago comes back at once after "Black".
const STILL_GOOD: Duration = Duration::from_secs(60);

/// Why a page can't be shown. The console has the words (`web_why_…`, web/src/lib/i18n_web.js).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Not a web address.
    Address,
    /// OpenWorship's own pages.
    Own,
    /// Not a public address, and another device asked.
    Private,
    /// Not reached: no internet, no such site.
    Offline,
    Slow,
    Certificate,
    /// Redirects without end.
    Redirects,
    /// The site answered that there is no such page, or that it has a fault.
    NotFound,
    /// It doesn't let itself be shown inside the slides.
    Refuses,
    /// Its window was closed, or the browser ended.
    Closed,
    /// No browser to open the window with.
    NoBrowser,
}

impl Why {
    /// May the operator say "Show anyway"? Where the page may be fine after all, and only our look
    /// at it failed. Not when it may not be shown, nor where showing it shows nothing.
    fn can_be_passed(self) -> bool {
        matches!(self, Why::Offline | Why::Slow | Why::Certificate | Why::Redirects | Why::NotFound)
    }
}

/// Who wants to see the page: another device may only have public addresses looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    ThisComputer,
    AnotherDevice,
}

impl Who {
    fn of(peer: &SocketAddr) -> Self {
        if crate::api::local_only(peer).is_ok() { Who::ThisComputer } else { Who::AnotherDevice }
    }
}

/// A web address as typed: "https://" may be left out. Nothing but http and https, and no name and
/// password in it ("javascript:…@example.org" would be one, with "https://" before it).
pub fn address(text: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_URL {
        return None;
    }
    let url = if has_scheme(text) { Url::parse(text) } else { Url::parse(&format!("https://{text}")) }.ok()?;
    let plain = url.username().is_empty() && url.password().is_none();
    (matches!(url.scheme(), "http" | "https") && plain && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// The address of an item from outside: a request, a service file, the last session. What gets in
/// is what was checked, not a text that a browser may read in another way. (One that isn't a web
/// address doesn't spoil the rest of the service: it is empty, and never shown.)
pub fn read_address<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(address(&String::deserialize(d)?).map(String::from).unwrap_or_default())
}

pub fn no_zoom() -> u16 {
    100
}

pub fn is_no_zoom(zoom: &u16) -> bool {
    *zoom == no_zoom()
}

/// A zoom from outside: one of those there are, or none.
pub fn read_zoom<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let zoom = Value::deserialize(d)?.as_u64();
    Ok(crate::web_control::ZOOMS.into_iter().find(|z| Some(u64::from(*z)) == zoom).unwrap_or(no_zoom()))
}

/// "http://…" was typed, not just "example.com" (which may well have a "://" further on).
fn has_scheme(text: &str) -> bool {
    text.split_once("://").is_some_and(|(s, _)| s.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)))
}

/// An address on the internet, not on this computer or in its network.
fn is_public(ip: IpAddr) -> bool {
    let v4 = |ip: Ipv4Addr| {
        let [a, b, c, _] = ip.octets();
        !(ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_multicast()
            || ip.is_documentation()
            || a == 0
            || a >= 240
            || (a == 100 && (64..128).contains(&b))
            || (a, b, c) == (192, 0, 0)
            || (a == 198 && (b == 18 || b == 19)))
    };
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => {
            let s = ip.segments();
            let last = Ipv4Addr::from(((s[6] as u32) << 16) | s[7] as u32);
            // Addresses that carry an IPv4 one.
            if s[..6] == [0, 0, 0, 0, 0, 0xffff] || s[..6] == [0; 6] || s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return v4(last);
            }
            if s[0] == 0x2002 {
                return v4(Ipv4Addr::from(((s[1] as u32) << 16) | s[2] as u32));
            }
            // Global addresses (2000::/3) only, and not those of our own network, which are public in name.
            s[0] & 0xe000 == 0x2000 && (s[0], s[1]) != (0x2001, 0xdb8) && !our_networks().contains(&prefix(ip))
        }
    }
}

fn prefix(ip: Ipv6Addr) -> [u16; 4] {
    let s = ip.segments();
    [s[0], s[1], s[2], s[3]]
}

fn own_ips() -> Vec<IpAddr> {
    local_ip_address::list_afinet_netifas().map(|l| l.into_iter().map(|(_, ip)| ip).collect()).unwrap_or_default()
}

fn our_networks() -> Vec<[u16; 4]> {
    own_ips().into_iter().filter_map(|ip| if let IpAddr::V6(ip) = ip { Some(prefix(ip)) } else { None }).collect()
}

/// The host when it is a number, not a name.
fn literal(url: &Url) -> Option<IpAddr> {
    url.host_str()?.trim_matches(['[', ']']).parse().ok()
}

/// Is this OpenWorship itself? The projector page inside the projector page, or a console that
/// anything could press buttons in.
fn is_own(url: &Url, state: &AppState) -> bool {
    if url.port_or_known_default() != Some(state.port) {
        return false;
    }
    match literal(url) {
        Some(ip) => is_this_computer(ip),
        None => url.host_str().is_some_and(|h| state.auth.host_allowed(h)),
    }
}

fn is_this_computer(ip: IpAddr) -> bool {
    // ("::ffff:192.168.1.5" is 192.168.1.5.)
    let ip = ip.to_canonical();
    ip.is_loopback() || ip.is_unspecified() || own_ips().contains(&ip)
}

/// Where an address leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// To OpenWorship itself.
    Own,
    Public,
    /// To this computer or the church's network, or nobody knows where.
    Near,
}

pub async fn place_of(state: &AppState, url: &Url) -> Place {
    if is_own(url, state) {
        return Place::Own;
    }
    let ips: Vec<IpAddr> = match literal(url) {
        Some(ip) => vec![ip],
        None => {
            let name = url.host_str().unwrap_or("");
            let found = tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((name, 0))).await;
            found.ok().and_then(Result::ok).map(|a| a.map(|a| a.ip()).collect()).unwrap_or_default()
        }
    };
    if url.port_or_known_default() == Some(state.port) && ips.iter().any(|ip| is_this_computer(*ip)) {
        return Place::Own;
    }
    if !ips.is_empty() && ips.into_iter().all(is_public) { Place::Public } else { Place::Near }
}

/// How OpenWorship can be written in an address, for the browser's list of names it doesn't find.
/// (`*` stands for anything.)
pub fn own_hosts(state: &AppState) -> Vec<String> {
    let mut hosts: Vec<String> = ["127.*", "0.0.0.0", "[::]", "[::1]", "[::ffff:7f*]", "localhost", "*.localhost"].map(String::from).into();
    for ip in own_ips().into_iter().filter(|ip| !ip.is_loopback()) {
        let mapped = match ip {
            IpAddr::V4(v4) => Some(IpAddr::V6(v4.to_ipv6_mapped())),
            IpAddr::V6(_) => None,
        };
        // As the browser writes them.
        let written = |ip| Url::parse(&format!("http://{}", SocketAddr::new(ip, 1))).ok()?.host_str().map(String::from);
        hosts.extend([Some(ip), mapped].into_iter().flatten().filter_map(written));
    }
    // (Nothing that would end the rule.)
    let names = state.auth.own_names().iter().filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)));
    hosts.extend(names.cloned());
    let dotted: Vec<String> = hosts.iter().filter(|h| h.ends_with(|c: char| c.is_ascii_alphabetic())).map(|h| format!("{h}.")).collect();
    hosts.extend(dotted);
    hosts
}

fn check_hop(url: &Url, who: Who, own: &(dyn Fn(&Url) -> bool + Sync)) -> Result<(), Why> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Why::Address);
    }
    if own(url) {
        return Err(Why::Own);
    }
    if who == Who::AnotherDevice && literal(url).is_some_and(|ip| !is_public(ip)) {
        return Err(Why::Private);
    }
    Ok(())
}

/// Finds names for another device: only their public addresses, so a name that points into the
/// church's network leads nowhere. (Asked for each connection, so a name can't change its mind
/// between the check and the request.)
struct PublicOnly;

#[derive(Debug)]
struct NotPublic;

impl std::fmt::Display for NotPublic {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("not a public address")
    }
}

impl std::error::Error for NotPublic {}

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let found = !all.is_empty();
            let public: Vec<SocketAddr> = all.into_iter().filter(|a| is_public(a.ip())).collect();
            if public.is_empty() && found {
                return Err(NotPublic.into());
            }
            Ok(Box::new(public.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

impl From<reqwest::Error> for Why {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            return Why::Slow;
        }
        let mut cause: Option<&dyn std::error::Error> = Some(&e);
        while let Some(c) = cause {
            if c.is::<NotPublic>() {
                return Why::Private;
            }
            if c.to_string().contains("certificate") {
                return Why::Certificate;
            }
            cause = c.source();
        }
        Why::Offline
    }
}

/// What the server saw of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    status: u16,
    /// It may be shown inside the projector page.
    embeds: bool,
    title: Option<String>,
}

impl Seen {
    /// "No such page", or a fault of the site. (Not 403 and the like: some sites answer that to
    /// programs and open in a browser all the same.)
    fn missing(&self) -> bool {
        self.status >= 400 && !matches!(self.status, 401 | 403 | 405 | 406 | 429 | 503)
    }
}

/// Fetch the page's headers, and its title if asked for.
async fn look(start: &Url, who: Who, with_title: bool, own: &(dyn Fn(&Url) -> bool + Sync)) -> Result<Seen, Why> {
    let mut client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; OpenWorship)")
        .connect_timeout(Duration::from_secs(6))
        .timeout(TIMEOUT)
        // Followed below, one by one.
        .redirect(reqwest::redirect::Policy::none());
    if who == Who::AnotherDevice {
        // A proxy would find the names for us, and may see the network we must not show.
        client = client.dns_resolver(Arc::new(PublicOnly)).no_proxy();
    }
    let client = client.build().map_err(|_| Why::Offline)?;
    let follow = async {
        let mut url = start.clone();
        for _ in 0..=MAX_REDIRECTS {
            check_hop(&url, who, own)?;
            let resp = client.get(url.clone()).header(reqwest::header::ACCEPT, "text/html,*/*;q=0.8").send().await?;
            let to = resp.status().is_redirection().then(|| resp.headers().get(LOCATION)?.to_str().ok()).flatten();
            if let Some(to) = to {
                url = url.join(to).map_err(|_| Why::Address)?;
                continue;
            }
            let (status, embeds) = (resp.status().as_u16(), embeds(resp.headers()));
            let title = if with_title && is_html(resp.headers()) { read_title(resp).await } else { None };
            return Ok(Seen { status, embeds, title });
        }
        Err(Why::Redirects)
    };
    tokio::time::timeout(TIMEOUT, follow).await.unwrap_or(Err(Why::Slow))
}

fn content_type(h: &HeaderMap) -> Option<String> {
    Some(h.get(CONTENT_TYPE)?.to_str().ok()?.trim().to_ascii_lowercase())
}

fn is_html(h: &HeaderMap) -> bool {
    content_type(h).is_none_or(|t| t.contains("html"))
}

/// May a page of ours show this one in an iframe? As browsers decide it: `frame-ancestors`, and
/// only without one the older X-Frame-Options.
fn embeds(h: &HeaderMap) -> bool {
    // The browser's PDF viewer doesn't start in a sandboxed frame.
    if content_type(h).is_some_and(|t| t.starts_with("application/pdf")) {
        return false;
    }
    let texts = |name| h.get_all(name).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).map(|v| v.trim().to_ascii_lowercase());
    let ancestors: Vec<String> = texts(CONTENT_SECURITY_POLICY)
        .filter_map(|policy| policy.split(';').find_map(|d| d.trim().strip_prefix("frame-ancestors").map(str::to_string)))
        .collect();
    if !ancestors.is_empty() {
        // Our page is http://127.0.0.1: only a rule for everybody lets it in.
        return ancestors.iter().all(|list| list.split_whitespace().any(|s| s == "*" || s == "http:"));
    }
    !texts(X_FRAME_OPTIONS).any(|v| v == "deny" || v == "sameorigin")
}

async fn read_title(mut resp: reqwest::Response) -> Option<String> {
    let codepage = content_type(resp.headers()).as_deref().and_then(charset);
    let mut body = Vec::new();
    // What there is of the page is enough: its title is no reason to fail.
    while let Ok(Some(chunk)) = resp.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BODY || find(&body, b"</title").is_some() {
            break;
        }
    }
    title_of(&body, codepage)
}

fn find(text: &[u8], what: &[u8]) -> Option<usize> {
    text.windows(what.len()).position(|w| w.eq_ignore_ascii_case(what))
}

/// "windows-1251" of `text/html; charset=windows-1251` or of a <meta>.
fn charset(text: &str) -> Option<String> {
    let text = text.to_ascii_lowercase();
    let name = text.split_once("charset=")?.1.trim_start_matches(['"', '\'']);
    let end = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').unwrap_or(name.len());
    Some(name[..end].to_string()).filter(|n| !n.is_empty())
}

fn title_of(body: &[u8], codepage: Option<String>) -> Option<String> {
    let end = find(body, b"</title")?;
    let codepage = codepage.or_else(|| charset(&String::from_utf8_lossy(&body[..end])));
    // (Up to the end tag, so a page cut off in the middle of a letter is still UTF-8.)
    let head = crate::songimport::text::decode_text(&body[..end], codepage.as_deref().unwrap_or("windows-1252"));
    let page = scraper::Html::parse_document(&head);
    let title = page.select(&scraper::Selector::parse("title").ok()?).next()?.text().collect::<String>();
    Some(tidy(&title)).filter(|t| !t.is_empty())
}

/// One line, not too long, nothing that isn't a letter or sign.
fn tidy(title: &str) -> String {
    let line = title.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().filter(|c| !c.is_control()).take(MAX_TITLE).collect()
}

/// A web page as a service item. Its slide's words are for the lists, the phones and the stage.
pub fn item(url: &Url, title: &str, window: bool, zoom: u16) -> ServiceItem {
    let id = uuid::Uuid::new_v4().to_string();
    let title = Some(tidy(title)).filter(|t| !t.is_empty()).unwrap_or_else(|| url.host_str().unwrap_or("").to_string());
    let text = format!("{title}\n{url}");
    ServiceItem {
        slides: vec![Slide {
            id: format!("{id}-0"),
            tag: "WWW".into(),
            openlp_key: None,
            // (Not lyrics: an address keeps its small letters.)
            section_type: SectionType::Custom,
            text: text.clone(),
            raw_text: text,
            footer: None,
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        }],
        id,
        kind: ServiceItemKind::Web,
        title,
        subtitle: Some(url.to_string()),
        notes: String::new(),
        theme_name: None,
        source_id: None,
        authors: None,
        copyright: None,
        ccli_number: None,
        media_path: None,
        macro_id: None,
        own_words: false,
        background_audio: Vec::new(),
        auto_play: Default::default(),
        play: Default::default(),
        web: Some(WebPage { url: url.to_string(), window, zoom }),
    }
}

// ---------------------------------------------------------------------------------------------
// Service files (.osz)

/// Where a saved service keeps the page: OpenLP reads the header keys it knows and shows the text.
const OSZ_HEADER_KEY: &str = "openworship_web";

pub fn write_header(item: &ServiceItem, header: &mut serde_json::Map<String, Value>) {
    header.insert(OSZ_HEADER_KEY.into(), json!(item.web));
}

/// The web page a service item is, if it is one.
pub fn from_header(header: &Value, title: &str) -> Option<ServiceItem> {
    let page: WebPage = serde_json::from_value(header.get(OSZ_HEADER_KEY)?.clone()).ok()?;
    Some(item(&address(&page.url)?, title, page.window, page.zoom))
}

// ---------------------------------------------------------------------------------------------
// The live page

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageState {
    Checking,
    /// On the projector.
    Shown,
    /// Not on the projector; `PageStatus::why`.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageStatus {
    /// The live item it is about.
    pub item_id: String,
    pub state: PageState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// It is in its own window, and can be scrolled and clicked (src/web_control.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controls: Option<Controls>,
    /// It is in its own window, but can't be: its browser didn't answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unreachable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controls {
    /// In percent.
    pub zoom: u16,
}

/// The page that is to be on the projector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub item_id: String,
    pub page: WebPage,
}

impl Wanted {
    pub fn of(item: &ServiceItem) -> Option<Self> {
        Some(Self { item_id: item.id.clone(), page: item.web.clone()? })
    }
}

#[derive(Default)]
struct Now {
    /// Goes up with every change, so an answer that comes late is known to be about something else.
    ask: u64,
    wanted: Option<Wanted>,
    status: Option<PageStatus>,
    /// The live item's page was fine at that time (`None`: the operator said to show it anyway).
    good: Option<(WebPage, Option<Instant>)>,
    /// Dropped with the next change: the look at a page that nobody wants any more ends at once.
    looking: Option<oneshot::Sender<()>>,
    link: Option<Arc<Link>>,
    /// The live item, also while something is over it. What follows is about this one.
    live: Option<Wanted>,
    /// Zoomed while live, and where the page was.
    zoom: Option<u16>,
    spot: Option<Spot>,
    #[cfg(test)]
    pretended: bool,
}

/// Follows the live item (`AppState::commit` calls [`LivePage::follow`] with every change).
pub struct LivePage {
    me: Weak<AppState>,
    now: Mutex<Now>,
    window: WebWindow,
}

impl LivePage {
    pub fn close_leftover(&self) {
        self.window.close_leftover();
    }

    pub fn new(me: Weak<AppState>) -> Self {
        let state = me.clone();
        let gone = move |ask, why| {
            if let Some(state) = state.upgrade()
                && state.web.settle(ask, Err(why))
            {
                state.broadcast_now();
            }
        };
        let state = me.clone();
        let hear = move |ask, news| {
            if let Some(state) = state.upgrade()
                && state.web.hear(ask, news)
            {
                state.broadcast_now();
            }
        };
        Self { window: WebWindow::new(me.clone(), gone, hear), me, now: Mutex::new(Now::default()) }
    }

    pub fn status(&self) -> Option<PageStatus> {
        self.now.lock().unwrap().status.clone()
    }

    /// Quitting: no page stays on the projector.
    pub fn stop(&self) {
        // (No console waits for its next picture.)
        self.now.lock().unwrap().link = None;
        self.window.stop();
    }

    /// `live`: the live item. `visible`: nothing is over it (Black, Theme, Desktop, the logo).
    /// `reached`: where its page is in Preview.
    pub fn follow(&self, live: Option<&ServiceItem>, visible: bool, reached: Option<Reached>) {
        let live = live.and_then(Wanted::of);
        let now = &mut *self.now.lock().unwrap();
        #[cfg(test)]
        if now.pretended {
            return;
        }
        if now.good.as_ref().map(|(p, _)| p) != live.as_ref().map(|l| &l.page) {
            now.good = None;
        }
        if now.live != live {
            (now.zoom, now.spot) = reached.map_or((None, None), |r| (Some(r.zoom), r.spot));
            now.live = live.clone();
        }
        let wanted = live.filter(|_| visible);
        if wanted != now.wanted {
            now.wanted = wanted;
            self.begin(now);
        }
    }

    /// `item` was sent live, and its page was brought to `spot` in Preview. If it is live already,
    /// it goes there too.
    pub fn go(&self, item: &ServiceItem, spot: Option<Spot>) {
        let now = &mut *self.now.lock().unwrap();
        let sent = Wanted::of(item);
        if now.live != sent || !sent.is_some_and(|s| s.page.window) || Spot::same(spot.as_ref(), now.spot.as_ref()) {
            return;
        }
        match &now.link {
            Some(link) => link.go(spot),
            None => {
                now.spot = spot;
                self.begin(now);
            }
        }
    }

    /// What is wanted has changed, or is to be tried again.
    fn begin(&self, now: &mut Now) {
        now.ask += 1;
        self.window.want(None);
        now.status = None;
        now.looking = None;
        now.link = None;
        let Some(wanted) = now.wanted.clone() else { return };
        if now.good.as_ref().is_some_and(|(_, at)| at.is_none_or(|t| t.elapsed() < STILL_GOOD)) {
            self.show(now, &wanted);
            return;
        }
        now.status = Some(PageStatus { item_id: wanted.item_id, state: PageState::Checking, why: None, controls: None, unreachable: false });
        let (me, ask, page) = (self.me.clone(), now.ask, wanted.page);
        let (looking, unwanted) = oneshot::channel();
        now.looking = Some(looking);
        // A thread of its own: changes also come from threads without the async runtime (the menu
        // of the icon next to the clock).
        let check = move || {
            let Some(state) = me.upgrade() else { return };
            let Some(found) = check_live(&state, &page, unwanted) else { return };
            if state.web.settle(ask, found) {
                state.broadcast_now();
            }
        };
        if let Err(e) = std::thread::Builder::new().name("web page".into()).spawn(check) {
            tracing::warn!("Could not look at the web page: {e}");
        }
    }

    fn show(&self, now: &mut Now, wanted: &Wanted) {
        now.status = Some(PageStatus { item_id: wanted.item_id.clone(), state: PageState::Shown, why: None, controls: None, unreachable: false });
        if wanted.page.window {
            let zoom = now.zoom.unwrap_or(wanted.page.zoom);
            let page = WebPage { zoom, ..wanted.page.clone() };
            self.window.want(Some((now.ask, Visit { page, spot: now.spot.clone(), hidden: false })));
        }
    }

    /// The answer to `ask`. False when something else is live by now.
    fn settle(&self, ask: u64, found: Result<(), Why>) -> bool {
        let now = &mut *self.now.lock().unwrap();
        let Some(wanted) = now.wanted.clone().filter(|_| now.ask == ask) else { return false };
        match found {
            Ok(()) => {
                now.good = Some((wanted.page.clone(), Some(Instant::now())));
                self.show(now, &wanted);
            }
            Err(why) => {
                tracing::info!("The web page is not on the projector: {why:?}");
                (now.good, now.link) = (None, None);
                now.status = Some(PageStatus { item_id: wanted.item_id, state: PageState::Failed, why: Some(why), controls: None, unreachable: false });
            }
        }
        true
    }

    /// About the page of `ask`. False when the consoles needn't know.
    pub fn hear(&self, ask: u64, news: News) -> bool {
        let now = &mut *self.now.lock().unwrap();
        let Some(status) = now.status.as_mut().filter(|s| now.ask == ask && s.state == PageState::Shown) else { return false };
        let before = status.clone();
        match news {
            News::Controls(link, zoom) => {
                status.controls = Some(Controls { zoom });
                (now.link, now.zoom) = (Some(link), Some(zoom));
            }
            News::At(spot) => {
                now.spot = spot;
                return false;
            }
            // The projector is dark: it waits for a way back to the spot.
            News::Lost if now.spot.is_some() && before.controls.is_none() => {
                now.spot = None;
                self.begin(now);
                return true;
            }
            News::Lost => (status.controls, status.unreachable, now.link) = (None, true, None),
        }
        *status != before
    }

    /// The live page, if it can be controlled and is the item `id`.
    pub fn link(&self, id: &str) -> Option<Arc<Link>> {
        let now = self.now.lock().unwrap();
        now.link.clone().filter(|_| now.wanted.as_ref().is_some_and(|w| w.item_id == id))
    }

    #[cfg(test)]
    pub fn spot(&self) -> Option<Spot> {
        self.now.lock().unwrap().spot.clone()
    }

    /// As if `item` were live and in its window, whatever is. The number of that request.
    #[cfg(test)]
    pub fn pretend(&self, item: &ServiceItem) -> u64 {
        let now = &mut *self.now.lock().unwrap();
        now.ask += 1;
        now.pretended = true;
        now.live = Wanted::of(item);
        now.wanted = now.live.clone();
        now.status = Some(PageStatus { item_id: item.id.clone(), state: PageState::Shown, why: None, controls: None, unreachable: false });
        now.ask
    }

    /// From the console: look again, or show it although the look failed (`anyway`).
    fn again(&self, anyway: bool) {
        let now = &mut *self.now.lock().unwrap();
        let anyway = anyway && now.status.as_ref().and_then(|s| s.why).is_some_and(Why::can_be_passed);
        if let Some(wanted) = &now.wanted {
            now.good = anyway.then(|| (wanted.page.clone(), None));
            self.begin(now);
        }
    }
}

/// `None`: `unwanted` came first.
fn check_live(state: &AppState, page: &WebPage, unwanted: oneshot::Receiver<()>) -> Option<Result<(), Why>> {
    let Some(url) = address(&page.url) else { return Some(Err(Why::Address)) };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return Some(Err(Why::Offline)) };
    let own = |u: &Url| is_own(u, state);
    let seen = rt.block_on(async {
        tokio::select! {
            seen = look(&url, Who::ThisComputer, false, &own) => Some(seen),
            _ = unwanted => None,
        }
    })?;
    Some(seen.and_then(|seen| may_be_shown(&seen, page)))
}

fn may_be_shown(seen: &Seen, page: &WebPage) -> Result<(), Why> {
    if seen.missing() {
        return Err(Why::NotFound);
    }
    if !page.window && !seen.embeds {
        return Err(Why::Refuses);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// What a console may put into the service

/// Refuse a web page item without a proper address, or, from another device, one that isn't
/// on the internet (or already in the service, Preview or Live).
pub async fn check_item(state: &AppState, peer: &SocketAddr, item: &ServiceItem) -> Result<(), ApiError> {
    let page = match (item.kind, &item.web) {
        (ServiceItemKind::Web, Some(page)) => page,
        (ServiceItemKind::Web, None) => return Err(refused(Why::Address)),
        (_, Some(_)) => return Err((StatusCode::BAD_REQUEST, "Only a web page item has an address".into())),
        (_, None) => return Ok(()),
    };
    check_page(state, Who::of(peer), &page.url).await.map(drop).map_err(refused)
}

async fn check_page(state: &AppState, who: Who, url: &str) -> Result<Url, Why> {
    let url = address(url).ok_or(Why::Address)?;
    check_hop(&url, who, &|u| is_own(u, state)).or_else(|why| if why == Why::Private && in_use(state, &url) { Ok(()) } else { Err(why) })?;
    if who == Who::AnotherDevice && literal(&url).is_none() && !in_use(state, &url) {
        let port = url.port_or_known_default().unwrap_or(443);
        let found = tokio::time::timeout(TIMEOUT, tokio::net::lookup_host((url.host_str().unwrap_or(""), port))).await;
        let found: BTreeSet<IpAddr> = found.map_err(|_| Why::Slow)?.map_err(|_| Why::Offline)?.map(|a| a.ip()).collect();
        if !found.into_iter().all(is_public) {
            return Err(Why::Private);
        }
    }
    Ok(url)
}

fn in_use(state: &AppState, url: &Url) -> bool {
    let snap = state.snapshot();
    let mut items = snap.service.iter().chain(&snap.preview.item).chain(&snap.layers.slide.item);
    items.any(|i| i.web.as_ref().is_some_and(|w| w.url == url.as_str()))
}

fn refused(why: Why) -> ApiError {
    let status = if why == Why::Private { StatusCode::FORBIDDEN } else { StatusCode::BAD_REQUEST };
    // The code, which the console puts into words.
    (status, serde_json::to_value(why).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default())
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/web/check", post(check))
        .route("/api/web/item", post(make_item))
        .route("/api/web/change", post(change_item))
        .route("/api/web/live", post(live_again))
        .route("/api/web/act", post(crate::web_control::act))
        .route("/api/web/picture", get(crate::web_control::picture))
}

#[derive(Deserialize)]
struct CheckReq {
    url: String,
}

/// Look at an address before it is added: does it answer, may it be shown inside the slides, what
/// is it called.
async fn check(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(req): Json<CheckReq>) -> Json<Value> {
    let who = Who::of(&peer);
    let own = |u: &Url| is_own(u, &state);
    let Some(mut url) = address(&req.url) else {
        return Json(json!({ "url": req.url, "why": Why::Address }));
    };
    let mut seen = look(&url, who, true, &own).await;
    // "https://" was our guess: an old site, or a device in the church, may only know http.
    if !has_scheme(req.url.trim()) && matches!(seen, Err(Why::Offline | Why::Certificate | Why::Slow)) && url.set_scheme("http").is_ok() {
        let plain = look(&url, who, true, &own).await;
        if plain.is_ok() {
            seen = plain;
        } else {
            let _ = url.set_scheme("https");
        }
    }
    Json(match seen {
        Ok(s) => json!({
            "url": url.as_str(),
            "title": s.title.clone().unwrap_or_else(|| url.host_str().unwrap_or("").into()),
            "embeds": s.embeds,
            "status": s.status,
            "why": s.missing().then_some(Why::NotFound),
        }),
        Err(why) => json!({ "url": url.as_str(), "why": why }),
    })
}

#[derive(Deserialize)]
struct PageReq {
    /// The item to change (for `/api/web/change`).
    #[serde(default)]
    id: String,
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    window: bool,
    #[serde(default = "no_zoom", deserialize_with = "read_zoom")]
    zoom: u16,
}

async fn make_item(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(req): Json<PageReq>) -> Result<Json<ServiceItem>, ApiError> {
    let url = check_page(&state, Who::of(&peer), &req.url).await.map_err(refused)?;
    Ok(Json(item(&url, &req.title, req.window, req.zoom)))
}

/// Another address, title or way to show it for the item `id`, wherever it is.
async fn change_item(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(req): Json<PageReq>) -> Result<Json<AppSnapshot>, ApiError> {
    let url = check_page(&state, Who::of(&peer), &req.url).await.map_err(refused)?;
    Ok(Json(state.change_web_item(&req.id, item(&url, &req.title, req.window, req.zoom))))
}

#[derive(Deserialize)]
struct AgainReq {
    #[serde(default)]
    anyway: bool,
}

async fn live_again(State(state): State<Arc<AppState>>, Json(req): Json<AgainReq>) -> Json<AppSnapshot> {
    state.web.again(req.anyway);
    Json(state.broadcast_now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        for (typed, read) in [
            ("example.org", "https://example.org/"),
            (" http://example.org/a ", "http://example.org/a"),
            ("example.org:8080/x?u=http://y.z", "https://example.org:8080/x?u=http://y.z"),
        ] {
            assert_eq!(address(typed).unwrap().as_str(), read);
        }
        assert!(address("църква.бг").unwrap().as_str().starts_with("https://xn--"));
        for bad in [
            "", "ftp://a.b", "file:///x", "data:text/html,x", "javascript:alert(1)", "https://", "javascript:alert(1)//@example.org",
            "data:text/html,<script>1</script>@example.org", "user@example.org", "https://user:word@example.org/", "blob:https://example.org/x",
        ] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn what_gets_in_is_the_address_that_was_checked() {
        let read = |url: &str| serde_json::from_value::<WebPage>(json!({ "url": url })).unwrap().url;
        assert_eq!(read("example.org/../control"), "https://example.org/control");
        assert_eq!(read("HTTP://Example.org\\a\tb"), "http://example.org/ab");
        assert_eq!(read("javascript:alert(1)//@example.org"), "");
        let kept = address("example.org/а b?в=г").unwrap().to_string();
        assert_eq!(read(&kept), kept);
    }

    #[test]
    fn public_addresses() {
        for ip in ["1.1.1.1", "93.184.215.14", "2606:4700::1111", "::ffff:8.8.8.8", "64:ff9b::808:808"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.88.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "198.18.0.1", "192.0.0.1",
            "224.0.0.1", "255.255.255.255", "::", "::1", "::ffff:192.168.1.1", "::127.0.0.1", "64:ff9b::a00:1", "2002:a00:1::", "fe80::1",
            "fd00::1", "fec0::1", "ff02::1", "2001:db8::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn who_may_show_a_page_inside_another() {
        let says = |headers: &[(&'static str, &str)]| {
            let mut h = HeaderMap::new();
            for (k, v) in headers {
                h.append(*k, v.parse().unwrap());
            }
            embeds(&h)
        };
        const CSP: &str = "content-security-policy";
        const XFO: &str = "x-frame-options";
        assert!(says(&[]));
        assert!(!says(&[(XFO, "SAMEORIGIN")]));
        assert!(!says(&[(XFO, "allowall"), (XFO, "Deny")]));
        assert!(says(&[(XFO, "ALLOW-FROM https://example.org")]), "browsers ignore it");
        assert!(says(&[(CSP, "default-src 'self'; script-src *")]));
        for refuses in ["frame-ancestors 'none'", "default-src *; frame-ancestors 'self' https://*.example.org", "frame-ancestors"] {
            assert!(!says(&[(CSP, refuses)]), "{refuses}");
        }
        assert!(says(&[(CSP, "Frame-Ancestors *"), (XFO, "DENY")]), "the newer rule wins");
        assert!(!says(&[(CSP, "frame-ancestors *"), (CSP, "frame-ancestors 'self'")]));
        assert!(!says(&[("content-security-policy", "frame-ancestors https:")]), "our page is http");
        assert!(says(&[("content-security-policy-report-only", "frame-ancestors 'none'")]));
        assert!(!says(&[("content-type", "Application/PDF")]));
        let mut h = HeaderMap::new();
        h.insert(CONTENT_TYPE, "Text/HTML; charset=utf-8".parse().unwrap());
        assert!(is_html(&h));
    }

    #[test]
    fn titles() {
        let t = |b: &[u8], cp: Option<&str>| title_of(b, cp.map(str::to_string));
        assert_eq!(t("<title>\n  Коледа &quot;2026&quot;\n</title>".as_bytes(), None).unwrap(), "Коледа \"2026\"");
        assert_eq!(t(b"<title>\xD1\xEB\xE0\xE2\xE0</title>", Some("windows-1251")).unwrap(), "Слава");
        assert_eq!(t(b"<title></title>", None), None);
        assert_eq!(t(b"<p>no title", None), None);
        assert_eq!(t(format!("<title>{}</title>", "я".repeat(900)).as_bytes(), None).unwrap().chars().count(), MAX_TITLE);
        assert_eq!(charset("text/html; Charset=\"windows-1251\"").as_deref(), Some("windows-1251"));
        assert_eq!(charset("text/html"), None);
    }

    #[test]
    fn a_look_that_nobody_wants_any_more_ends_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(crate::db::Database::open(dir.path().join("Data")).unwrap());
        let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
        // Takes the call and says nothing.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let page = WebPage { url: format!("http://{}/", silent.local_addr().unwrap()), window: false, zoom: 100 };
        let (wanted, unwanted) = oneshot::channel();
        let started = Instant::now();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(wanted);
        });
        assert_eq!(check_live(&state, &page, unwanted), None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_page_comes_back_where_it_was_while_its_item_is_live() {
        let page = item(&address("https://example.org/").unwrap(), "", true, 125);
        let web = LivePage::new(Weak::new());
        let ask = || web.now.lock().unwrap().ask;
        let there = Some(Spot { url: "https://example.org/there".into(), y: 700.0, wide: 1280.0, tall: 3000.0 });
        let opens = || web.window.wanted().map(|v| v.spot);
        web.follow(Some(&page), true, None);
        assert!(web.settle(ask(), Ok(())));
        assert_eq!(opens(), Some(None), "the first time at its own address");
        assert!(!web.hear(ask(), News::At(there.clone())), "nothing the consoles need to know");
        web.follow(Some(&page), false, None);
        assert_eq!(opens(), None);
        web.follow(Some(&page), true, None);
        assert_eq!(opens(), Some(there.clone()));
        assert!(!web.hear(ask() - 1, News::At(None)), "from the window before");
        // It can't be opened there: the item's own address, at once.
        assert!(web.hear(ask(), News::Lost));
        assert_eq!(opens(), Some(None));
        let unreachable = || web.status().unwrap().unreachable;
        assert!(!unreachable(), "it is still tried");
        assert!(web.hear(ask(), News::Lost));
        assert!(unreachable());
        assert_eq!(opens(), Some(None), "it stays open");
        web.hear(ask(), News::At(there.clone()));
        // Another item, or another address for this one.
        let other = item(&address("https://example.org/").unwrap(), "", true, 125);
        web.follow(Some(&other), true, None);
        assert_eq!(web.spot(), None);
        web.settle(ask(), Ok(()));
        web.hear(ask(), News::At(there));
        web.follow(None, true, None);
        web.follow(Some(&other), true, None);
        assert_eq!(web.spot(), None, "nor when it goes live anew");
        web.stop();
    }
}
