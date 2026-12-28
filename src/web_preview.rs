//! The web page in Preview: the page itself, in a browser without a window, so that the operator can
//! see it, scroll it and click in it before anybody else does. Going live it opens where it was
//! brought here.
//!
//! The browser has a profile of its own and runs only while a console looks at the page. Everything
//! else is as for the live page: [`WebWindow`] starts and ends it, src/web_control.rs talks to it.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use crate::model::ServiceItem;
use crate::state::AppState;
use crate::sync::Mutex;
use crate::web_control::{Link, News, Spot, Visit};
use crate::web_window::WebWindow;
use crate::webpage::{Controls, PageState, PageStatus, Wanted};

/// Nobody has looked for so long: the browser is ended. (A console asks at least every 20 s.)
const IDLE: Duration = Duration::from_secs(60);

/// Where the page in Preview was brought.
#[derive(Debug, Clone, PartialEq)]
pub struct Reached {
    pub spot: Option<Spot>,
    pub zoom: u16,
    /// Since it was last sent live.
    pub moved: bool,
}

#[derive(Default)]
struct Now {
    /// Goes up with every browser, so what comes late is known to be about another one.
    ask: u64,
    wanted: Option<Wanted>,
    /// The item's zoom when it came to Preview.
    came_with: u16,
    /// The item's zoom now. It follows a zoom in the browser a moment later.
    item_zoom: u16,
    /// The browser is there, or on its way.
    open: bool,
    /// It didn't start or didn't last: not tried again for this item.
    failed: bool,
    link: Option<Arc<Link>>,
    spot: Option<Spot>,
    moved: bool,
    looked: Option<Instant>,
}

pub struct PreviewPage {
    me: Weak<AppState>,
    now: Mutex<Now>,
    window: WebWindow,
    idle: Duration,
}

impl PreviewPage {
    pub fn new(me: Weak<AppState>) -> Self {
        let state = me.clone();
        let gone = move |ask, _| {
            if let Some(state) = state.upgrade()
                && state.web_preview.lost(ask)
            {
                state.broadcast_now();
            }
        };
        let state = me.clone();
        let hear = move |ask, news| {
            if let Some(state) = state.upgrade() {
                state.web_preview.hear(ask, news, &state);
            }
        };
        let idle = if cfg!(test) { Duration::from_millis(300) } else { IDLE };
        Self { window: WebWindow::hidden(me.clone(), gone, hear), me, now: Mutex::new(Now::default()), idle }
    }

    /// Failed: the title and address are shown instead.
    pub fn status(&self) -> Option<PageStatus> {
        let now = self.now.lock().unwrap();
        let wanted = now.wanted.as_ref()?;
        let state = match &now.link {
            _ if now.failed => PageState::Failed,
            Some(_) => PageState::Shown,
            None => PageState::Checking,
        };
        let controls = now.link.as_ref().map(|_| Controls { zoom: wanted.page.zoom });
        Some(PageStatus { item_id: wanted.item_id.clone(), state, why: None, controls, unreachable: false })
    }

    /// `item`: the one in Preview. (`AppState::commit` calls this with every change.)
    pub fn follow(&self, item: Option<&ServiceItem>) {
        let mut wanted = item.and_then(Wanted::of);
        if let Some(w) = &mut wanted {
            // Both kinds are shown in the same way here.
            w.page.window = true;
        }
        let now = &mut *self.now.lock().unwrap();
        let zoom = wanted.as_ref().map_or(100, |w| w.page.zoom);
        // Zoomed in the browser, and the item doesn't know yet: still the same page.
        if zoom == now.item_zoom
            && let (Some(w), Some(old)) = (&mut wanted, &now.wanted)
            && w.item_id == old.item_id
        {
            w.page.zoom = old.page.zoom;
        }
        if now.wanted != wanted {
            self.close(now);
            *now = Now { ask: now.ask, wanted, came_with: zoom, ..Now::default() };
        }
        now.item_zoom = zoom;
    }

    /// A console wants to see the page of the item `id`: only now is its browser started.
    pub fn look(&self, id: &str) -> Option<Arc<Link>> {
        let now = &mut *self.now.lock().unwrap();
        let wanted = now.wanted.as_ref().filter(|w| w.item_id == id && !now.failed)?;
        now.looked = Some(Instant::now());
        if !now.open {
            now.open = true;
            now.ask += 1;
            self.window.want(Some((now.ask, Visit { page: wanted.page.clone(), spot: now.spot.clone(), hidden: true })));
            self.end_when_idle(now.ask);
        }
        now.link.clone()
    }

    /// The page of the item `id`, if it can be controlled.
    pub fn link(&self, id: &str) -> Option<Arc<Link>> {
        let now = self.now.lock().unwrap();
        now.link.clone().filter(|_| now.wanted.as_ref().is_some_and(|w| w.item_id == id))
    }

    fn end_when_idle(&self, ask: u64) {
        let (me, idle) = (self.me.clone(), self.idle);
        let watch = move || {
            loop {
                std::thread::sleep(idle / 12);
                let Some(state) = me.upgrade() else { return };
                match state.web_preview.close_if_idle(ask) {
                    None => return,
                    Some(true) => {
                        state.broadcast_now();
                        return;
                    }
                    Some(false) => {}
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name("web preview".into()).spawn(watch) {
            tracing::warn!("Could not watch the page in Preview: {e}");
        }
    }

    /// Was it closed? `None`: the browser of `ask` is no longer there.
    fn close_if_idle(&self, ask: u64) -> Option<bool> {
        let now = &mut *self.now.lock().unwrap();
        if now.ask != ask {
            return None;
        }
        let idle = now.looked.is_none_or(|t| t.elapsed() > self.idle);
        if idle {
            self.close(now);
        }
        Some(idle)
    }

    /// (Where the page was stays known: it is there again when somebody looks.)
    fn close(&self, now: &mut Now) {
        now.ask += 1;
        (now.open, now.link) = (false, None);
        self.window.want(None);
    }

    /// The browser of `ask` could not be started, or has ended. False when that is no news.
    fn lost(&self, ask: u64) -> bool {
        let now = &mut *self.now.lock().unwrap();
        if now.ask != ask {
            return false;
        }
        self.close(now);
        now.failed = true;
        true
    }

    fn hear(&self, ask: u64, news: News, state: &AppState) {
        if matches!(news, News::Lost) {
            if self.lost(ask) {
                state.broadcast_now();
            }
            return;
        }
        let mut guard = self.now.lock().unwrap();
        let now = &mut *guard;
        let Some(wanted) = now.wanted.as_mut().filter(|_| now.ask == ask) else { return };
        match news {
            News::At(spot) => {
                now.moved |= !Spot::same(spot.as_ref(), now.spot.as_ref());
                now.spot = spot;
            }
            News::Controls(link, zoom) => {
                let zoomed = std::mem::replace(&mut wanted.page.zoom, zoom) != zoom;
                let id = wanted.item_id.clone();
                now.link = Some(link);
                drop(guard);
                if zoomed {
                    state.zoom_preview(&id, zoom);
                } else {
                    state.broadcast_now();
                }
            }
            News::Lost => {}
        }
    }

    /// Where the page of `item` was brought in Preview, if it is the one there.
    pub fn reached(&self, item: &ServiceItem) -> Option<Reached> {
        let now = self.now.lock().unwrap();
        let page = item.web.as_ref()?;
        let wanted = now.wanted.as_ref().filter(|w| w.item_id == item.id && w.page.url == page.url)?;
        // (Unless it was given another one since, in its dialog.)
        let zoom = if page.zoom == now.came_with { wanted.page.zoom } else { page.zoom };
        Some(Reached { spot: now.spot.clone(), zoom, moved: now.moved })
    }

    /// The live page is where this one is.
    pub fn sent(&self) {
        self.now.lock().unwrap().moved = false;
    }

    pub fn close_leftover(&self) {
        self.window.close_leftover();
    }

    /// Quitting.
    pub fn stop(&self) {
        self.now.lock().unwrap().link = None;
        self.window.stop();
    }

    #[cfg(test)]
    pub fn wanted(&self) -> Option<Visit> {
        self.window.wanted()
    }
}

#[cfg(test)]
#[path = "web_preview_tests.rs"]
mod tests;
