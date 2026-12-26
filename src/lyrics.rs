//! The public page /lyrics: the words on the screen, for people in the hall on their phones.
//! Switched on in Settings → Network access (`auth.json`, so only on this computer), off by
//! default: then both routes answer 404.
//!
//! No login is needed for it, so it has its own feed and never sees the console's snapshot. The
//! feed is one message, made here from the live slide: the words and the footer the projector
//! shows, and for a song its other slides. Nothing while the text isn't on the screen. The message
//! is made once per change and shared by all phones.

use axum::extract::{ConnectInfo, State};
use axum::extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade, rejection::WebSocketUpgradeRejection};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

use crate::model::{AppSettings, LayersState, MaskMode, ServiceItemKind};
use crate::obs_text::plain_text;
use crate::state::AppState;

pub const PAGE: &str = "/lyrics";
const PAGE_TYPED: &str = "/lyrics/";
pub const FEED: &str = "/lyrics/live";

/// Needs no login (the guard in src/auth_api.rs): these addresses, letter by letter.
pub fn is_public(path: &str) -> bool {
    [PAGE, PAGE_TYPED, FEED].contains(&path)
}

/// Phones at once. More than a full hall, and few enough for the smallest laptop. Not counted by
/// address: behind a router of their own all the phones of a church come from one, and a full
/// page costs nobody anything but the words.
const MAX_PHONES: usize = 300;
const PING_EVERY: Duration = Duration::from_secs(20);
const SEND_LIMIT: Duration = Duration::from_secs(10);

/// All that a phone is ever told.
#[derive(Debug, Default, PartialEq, Serialize)]
struct Words {
    /// The song's slides, or the one slide of anything else.
    slides: Vec<String>,
    /// Which of them is on the screen.
    at: usize,
    footer: String,
}

impl Words {
    fn on_screen(layers: &LayersState, settings: &AppSettings) -> Self {
        let live = &layers.slide;
        // The logo's picture covers the whole screen (its name alone stands in a corner).
        let logo = layers.props.logo_visible && settings.logo_image.is_some();
        let Some(item) = live.item.as_ref().filter(|_| layers.mask == MaskMode::Normal && !logo) else { return Self::default() };
        // Only what is known to be words for the hall: a new kind of item has to be added here.
        if !matches!(item.kind, ServiceItemKind::Song | ServiceItemKind::Bible | ServiceItemKind::Custom) {
            return Self::default();
        }
        let Some(slide) = item.slides.get(live.slide_index).filter(|s| s.image.is_none()) else { return Self::default() };
        let tags = &settings.custom_format_tags;
        let footer = plain_text(slide.footer.as_deref().unwrap_or(""), tags, false);
        if item.kind == ServiceItemKind::Song {
            let slides = item.slides.iter().map(|s| plain_text(&s.text, tags, settings.all_caps)).collect();
            return Self { slides, at: live.slide_index, footer };
        }
        let mut text = plain_text(&slide.text, tags, false);
        if let Some(second) = slide.second_text.as_deref().filter(|t| !t.trim().is_empty()) {
            text = format!("{text}\n\n{}", plain_text(second, tags, false));
        }
        Self { slides: vec![text], at: 0, footer }
    }

    fn message(layers: &LayersState, settings: &AppSettings) -> Utf8Bytes {
        serde_json::to_string(&Self::on_screen(layers, settings)).unwrap_or_default().into()
    }
}

/// What the phones are shown now; `None` while the page is switched off.
pub struct Lyrics {
    now: watch::Sender<Option<Utf8Bytes>>,
    places: Arc<Semaphore>,
}

impl Lyrics {
    pub fn new() -> Self {
        Self { now: watch::Sender::new(None), places: Arc::new(Semaphore::new(MAX_PHONES)) }
    }

    pub fn is_on(&self) -> bool {
        self.now.borrow().is_some()
    }

    pub fn switch(&self, on: bool, layers: &LayersState, settings: &AppSettings) {
        self.now.send_replace(on.then(|| Words::message(layers, settings)));
    }

    /// After every change of the program's state: tells the phones only when the words differ.
    pub fn update(&self, layers: &LayersState, settings: &AppSettings) {
        if !self.is_on() {
            return;
        }
        let new = Words::message(layers, settings);
        self.now.send_if_modified(|now| {
            let differs = now.as_ref().is_some_and(|n| *n != new);
            if differs {
                *now = Some(new);
            }
            differs
        });
    }
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(PAGE, get(page))
        .route(PAGE_TYPED, get(page))
        .route(FEED, get(feed))
        // Only on the computer running OpenWorship:
        .route("/api/auth/lyrics", axum::routing::put(switch))
}

/// The page is one small file with everything in it, not the console's megabyte.
async fn page(State(state): State<Arc<AppState>>) -> Response {
    if !state.lyrics.is_on() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let lang = state.get_settings().language;
    let lang = if lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { lang.as_str() } else { "en" };
    let html = include_str!("../web/lyrics.html").replacen("lang=\"en\"", &format!("lang=\"{lang}\""), 1);
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self' ws: wss:; frame-ancestors 'self'",
            ),
        ],
        html,
    )
        .into_response()
}

async fn feed(State(state): State<Arc<AppState>>, ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>) -> Response {
    let (Ok(ws), true) = (ws, state.lyrics.is_on()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(place) = Arc::clone(&state.lyrics.places).try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let words = state.lyrics.now.subscribe();
    // A phone has nothing to say: small buffers (the usual 128 KB each add up), and no long messages.
    ws.read_buffer_size(1024).write_buffer_size(0).max_message_size(1024).on_upgrade(move |socket| async move {
        follow(socket, words).await;
        drop(place);
    })
}

/// Sends the words to one phone until it goes away, or the page is switched off.
async fn follow(mut socket: WebSocket, mut words: watch::Receiver<Option<Utf8Bytes>>) {
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping.tick().await;
    let mut answered = true;
    words.mark_changed(); // the words of now, first
    loop {
        let messages: Vec<Message> = tokio::select! {
            changed = words.changed() => {
                let now = words.borrow_and_update().clone();
                match (changed, now) {
                    (Ok(()), Some(now)) => vec![Message::Text(now)],
                    _ => break,
                }
            }
            _ = ping.tick() => {
                // A phone that went to sleep or left must not keep its place.
                if !answered {
                    break;
                }
                answered = false;
                // The page can't see the first; the second tells it that the connection lives.
                vec![Message::Ping(Default::default()), Message::Text(Utf8Bytes::from_static("ping"))]
            }
            got = socket.recv() => match got {
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {
                    answered = true;
                    Vec::new()
                }
            },
        };
        for m in messages {
            if !matches!(tokio::time::timeout(SEND_LIMIT, socket.send(m)).await, Ok(Ok(()))) {
                return;
            }
        }
    }
    let _ = tokio::time::timeout(SEND_LIMIT, socket.send(Message::Close(None))).await;
}

#[derive(Deserialize)]
struct SwitchReq {
    on: bool,
}

async fn switch(State(state): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(req): Json<SwitchReq>) -> Response {
    if let Err(e) = crate::api::local_only(&peer) {
        return e.into_response();
    }
    if let Err(e) = state.auth.set_lyrics(req.on) {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": "failed", "message": e }))).into_response();
    }
    state.switch_lyrics(req.on);
    Json(crate::auth_api::settings_json(&state)).into_response()
}

#[cfg(test)]
#[path = "lyrics_tests.rs"]
mod tests;
