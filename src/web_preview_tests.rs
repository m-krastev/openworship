use tokio::sync::mpsc;

use super::*;
use crate::web_control::{Act, Order};
use crate::webpage::{address, item};

struct Env {
    _dir: tempfile::TempDir,
    state: Arc<AppState>,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(crate::db::Database::open(dir.path().join("Data")).unwrap());
    Env { state: AppState::new(db, crate::mpv::MpvController::new(), 4316), _dir: dir }
}

fn page(window: bool) -> ServiceItem {
    item(&address("http://192.0.2.1/give").unwrap(), "Give", window, 100)
}

fn there(y: f64) -> Option<Spot> {
    Some(Spot { url: "http://192.0.2.1/there".into(), y, wide: 1280.0, tall: 3000.0 })
}

impl Env {
    fn preview(&self) -> &PreviewPage {
        &self.state.web_preview
    }

    fn ask(&self) -> u64 {
        self.preview().now.lock().unwrap().ask
    }

    /// Somebody looks, and the browser answers.
    fn opens(&self, item: &ServiceItem) -> (Arc<Link>, mpsc::Receiver<Order>) {
        self.preview().look(&item.id);
        let (link, acts) = Link::new();
        self.preview().hear(self.ask(), News::Controls(Arc::clone(&link), item.web.as_ref().unwrap().zoom), &self.state);
        (link, acts)
    }

    fn is_at(&self, spot: Option<Spot>) {
        self.preview().hear(self.ask(), News::At(spot), &self.state);
    }

    fn state_of_it(&self) -> Option<PageState> {
        self.state.snapshot().web_preview.map(|s| s.state)
    }
}

#[test]
fn a_browser_only_while_somebody_looks_at_a_web_page_in_preview() {
    let e = env();
    let p = e.preview();
    let (one, other) = (page(false), page(true));
    assert!(p.look(&one.id).is_none());
    e.state.set_preview(one.clone(), 0);
    assert_eq!(p.wanted(), None, "nobody looks");
    assert!(p.look(&other.id).is_none());
    assert_eq!(p.wanted(), None, "at another item");
    p.look(&one.id);
    let visit = p.wanted().unwrap();
    assert!(visit.hidden && visit.starts_empty(), "it has no window, and asks before it goes anywhere");
    assert_eq!(e.state_of_it(), Some(PageState::Checking));

    // The slide, or another change: the same browser. Another item: none, until that is looked at.
    let ask = e.ask();
    e.state.set_preview_slide(0);
    p.look(&one.id);
    assert_eq!(e.ask(), ask);
    e.state.set_preview(other.clone(), 0);
    assert_eq!(p.wanted(), None);
    p.look(&other.id);
    let mut text = page(true);
    (text.kind, text.web) = (crate::model::ServiceItemKind::Custom, None);
    e.state.set_preview(text, 0);
    assert_eq!((p.wanted(), e.state_of_it()), (None, None));
}

#[test]
fn it_ends_when_nobody_looks_any_more_and_comes_back_where_it_was() {
    let e = env();
    let p = e.preview();
    let one = page(true);
    e.state.set_preview(one.clone(), 0);
    drop(e.opens(&one));
    e.is_at(there(700.0));
    for _ in 0..4 {
        std::thread::sleep(p.idle / 2);
        assert!(p.look(&one.id).is_some(), "somebody looks");
    }
    let until = Instant::now() + p.idle * 6;
    while p.wanted().is_some() {
        assert!(Instant::now() < until, "nobody looks");
        std::thread::sleep(p.idle / 20);
    }
    assert!(p.link(&one.id).is_none());
    p.look(&one.id);
    assert_eq!(p.wanted().unwrap().spot, there(700.0));
    e.state.web_preview.stop();
    assert_eq!(p.wanted(), None, "quitting");
}

#[test]
fn a_browser_that_does_not_start_is_not_tried_again_for_this_item() {
    let e = env();
    let p = e.preview();
    let one = page(true);
    e.state.set_preview(one.clone(), 0);
    p.look(&one.id);
    let ask = e.ask();
    assert!(!p.lost(ask - 1), "an earlier one");
    p.hear(ask, News::Lost, &e.state);
    assert_eq!((p.wanted(), e.state_of_it()), (None, Some(PageState::Failed)));
    assert!(p.look(&one.id).is_none());
    assert_eq!(p.wanted(), None);
    e.state.set_preview(page(true), 0);
    assert_eq!(e.state_of_it(), Some(PageState::Checking));
}

#[test]
fn going_live_it_opens_where_it_was_brought_in_preview() {
    let e = env();
    let one = page(true);
    e.state.set_preview(one.clone(), 0);
    let _browser = e.opens(&one);
    e.is_at(there(700.0));
    assert_eq!(e.state.web.spot(), None, "nothing of it before that");
    e.state.preview_to_live();
    assert_eq!(e.state.web.spot(), there(700.0));
    assert!(e.preview().wanted().is_some(), "it may be in both");
    // Another item doesn't get it, nor this one with another address.
    e.state.go_live(page(true), 0, None);
    assert_eq!(e.state.web.spot(), None);
    let mut changed = one.clone();
    changed.web.as_mut().unwrap().url = "http://192.0.2.1/else".into();
    e.state.go_live(changed, 0, None);
    assert_eq!(e.state.web.spot(), None);
    // From the service, too.
    e.state.go_live(one, 0, None);
    assert_eq!(e.state.web.spot(), there(700.0));
}

#[test]
fn a_page_that_is_live_follows_preview_only_when_sent_again() {
    let e = env();
    let one = page(true);
    e.state.set_preview(one.clone(), 0);
    e.state.preview_to_live();
    let _browser = e.opens(&one);
    let ask = e.state.web.pretend(&one);
    let (link, mut acts) = Link::new();
    e.state.web.hear(ask, News::Controls(link, 100));
    e.is_at(there(700.0));
    assert!(acts.try_recv().is_err(), "scrolling in Preview changes nothing on the projector");
    e.state.preview_to_live();
    assert!(matches!(acts.try_recv(), Ok(Order::Go(s)) if s == there(700.0)));
    // Steered there since: pressing Live once more doesn't take it back.
    e.state.web.hear(ask, News::At(there(1500.0)));
    e.state.preview_to_live();
    assert!(acts.try_recv().is_err());
    e.is_at(None);
    e.state.preview_to_live();
    assert!(matches!(acts.try_recv(), Ok(Order::Go(None))), "back at the first page");
}

#[test]
fn a_zoom_in_preview_goes_with_the_item_and_keeps_the_browser() {
    let e = env();
    let one = page(false);
    e.state.set_preview(one.clone(), 0);
    let (link, mut acts) = e.opens(&one);
    let ask = e.ask();
    e.preview().hear(ask, News::Controls(link, 150), &e.state);
    assert_eq!(e.ask(), ask);
    let snap = e.state.preview_to_live();
    assert_eq!(snap.web_preview.unwrap().controls, Some(Controls { zoom: 150 }));
    let live = snap.layers.slide.item.unwrap().web.unwrap();
    assert_eq!((live.zoom, live.window, live.url.as_str()), (150, false, "http://192.0.2.1/give"));
    assert!(acts.try_recv().is_err());

    // Zoomed again; something else changes before the item knows of it.
    e.preview().now.lock().unwrap().wanted.as_mut().unwrap().page.zoom = 200;
    let ask = e.ask();
    e.state.set_mask(crate::model::MaskMode::Black);
    assert_eq!((e.ask(), e.preview().status().unwrap().controls), (ask, Some(Controls { zoom: 200 })));
    e.preview().now.lock().unwrap().wanted.as_mut().unwrap().page.zoom = 150;

    // From the service, too; but what is chosen in the dialog counts.
    let zoom = |item: &ServiceItem| e.preview().reached(item).unwrap().zoom;
    let mut one = one;
    assert_eq!(zoom(&one), 150);
    one.web.as_mut().unwrap().zoom = 200;
    assert_eq!(zoom(&one), 200);

    // Another page doesn't take the zoom of the one before.
    let other = page(false);
    e.state.set_preview(page(false), 0);
    e.preview().now.lock().unwrap().wanted.as_mut().unwrap().page.zoom = 150;
    e.state.set_preview(other.clone(), 0);
    assert_eq!(zoom(&other), 100);
}

#[tokio::test]
async fn a_click_reaches_only_the_page_that_is_named() {
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    let e = env();
    let one = page(true);
    e.state.set_preview(one.clone(), 0);
    let ask = e.state.web.pretend(&one);
    let (live, mut on_live) = Link::new();
    e.state.web.hear(ask, News::Controls(live, 100));
    let app = crate::api::router(Arc::clone(&e.state)).layer(axum::extract::connect_info::MockConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 50000))));
    let act = |of: &str, id: &str| {
        let body = serde_json::json!({ "of": of, "item": id, "do": "click", "x": 0.5, "y": 0.5 }).to_string();
        let r = Request::post("/api/web/act").header("content-type", "application/json").body(axum::body::Body::from(body)).unwrap();
        let app = app.clone();
        async move { app.oneshot(r).await.unwrap().status() }
    };
    let clicked = |acts: &mut mpsc::Receiver<Order>| matches!(acts.try_recv(), Ok(Order::Act(Act::Click { .. })));
    // The same item, live: with no page in Preview the click is for nobody.
    assert_eq!(act("preview", &one.id).await, StatusCode::CONFLICT);
    assert!(!clicked(&mut on_live));
    let (_link, mut on_preview) = e.opens(&one);
    assert_eq!(act("preview", &one.id).await, StatusCode::NO_CONTENT);
    assert!(clicked(&mut on_preview) && !clicked(&mut on_live));
    assert_eq!(act("live", &one.id).await, StatusCode::NO_CONTENT);
    assert!(clicked(&mut on_live) && !clicked(&mut on_preview));
    assert_eq!(act("preview", "another").await, StatusCode::CONFLICT);
    assert!(!clicked(&mut on_live) && !clicked(&mut on_preview));
}
