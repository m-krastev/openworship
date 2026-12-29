//! How mpv is started and what it is told, with a stand-in for it (scripts/mpv_mock.py) that
//! writes both down.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::model::VideoDecoding;
use crate::mpv::{MpvController, Queue, QueueTrack};
use crate::mpv_options::parse;

struct Env {
    _dir: tempfile::TempDir,
    log: PathBuf,
    mpv: Arc<MpvController>,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let (log, program) = (dir.path().join("log"), dir.path().join("mpv"));
    let mock = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/mpv_mock.py");
    std::fs::write(&program, format!("#!/bin/sh\nexec python3 '{}' '{}' \"$@\"\n", mock.display(), log.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    Env { log, mpv: MpvController::with_binary(&program), _dir: dir }
}

impl Env {
    /// What mpv was told since the last time: [["started", ...], ["loadfile", ...], ...].
    fn told(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        std::fs::write(&self.log, "").unwrap();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// Only the files, and the volumes that are heard: until the next "stop" what was, and from
    /// "loadfile" on what comes.
    fn heard(&self) -> Vec<String> {
        let words = |v: &Value| match v[0].as_str().unwrap() {
            "loadfile" | "stop" | "playlist-play-index" => Some(v[0].as_str().unwrap().to_string()),
            "set_property" if v[1] == "volume" => Some(format!("{}", v[2].as_f64().unwrap().round())),
            _ => None,
        };
        self.told().iter().filter_map(words).collect()
    }

    fn use_options(&self, text: &str) {
        self.mpv.use_options(text, parse(text, false).unwrap()).unwrap();
    }

    async fn music(&self) {
        self.mpv.play(self.mpv.ask_to_play(true), "/m/a.mp3", false, true, 1).await.unwrap();
    }

    async fn video(&self) {
        self.mpv.play(self.mpv.ask_to_play(false), "/m/a.mp4", false, false, 1).await.unwrap();
    }

    async fn playlist(&self) {
        let tracks = ["a", "b"].map(|n| QueueTrack::new(n.into(), n.into(), format!("/m/{n}.mp3"))).to_vec();
        let queue = Queue { id: "p".into(), name: "Преди".into(), tracks, ..Default::default() };
        self.mpv.play_queue(self.mpv.ask_to_play(true), queue, 1).await.unwrap();
    }

    fn volumes(&self) -> [f64; 3] {
        let st = self.mpv.status();
        [st.volume, st.music_volume, st.video_volume]
    }
}

fn started(told: &[Value]) -> Vec<Value> {
    told.iter().filter(|c| c[0] == "started").cloned().collect()
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never: {what}");
}

#[tokio::test]
async fn music_and_videos_keep_their_own_volumes() {
    let e = env();
    e.mpv.set_volume(Some(true), 25.0).await.unwrap();
    e.playlist().await;
    assert_eq!(e.heard(), ["25", "stop", "loadfile", "loadfile", "playlist-play-index"]);
    assert_eq!(e.volumes(), [25.0, 25.0, 100.0]);
    // The music ends before the volume is the video's, and that comes before the video.
    e.video().await;
    assert_eq!(e.heard(), ["stop", "100", "loadfile"]);
    assert_eq!(e.volumes(), [100.0, 25.0, 100.0]);
    // Without a word of whose, it is what plays; the other's is kept for later.
    e.mpv.set_volume(None, 80.0).await.unwrap();
    e.mpv.set_volume(Some(true), 30.0).await.unwrap();
    assert_eq!(e.volumes(), [80.0, 30.0, 80.0]);
    e.video().await;
    assert_eq!(e.heard(), ["80", "80", "80", "loadfile"], "no gap between two videos");
    e.playlist().await;
    assert_eq!(e.heard(), ["stop", "30", "stop", "loadfile", "loadfile", "playlist-play-index"]);
    // A song's own audio is music too.
    e.mpv.play_tracks(e.mpv.ask_to_play(true), &["/m/song.mp3".into()], false, 1).await.unwrap();
    assert_eq!(e.heard(), ["30", "loadfile"]);
    assert_eq!(e.volumes(), [30.0, 30.0, 80.0]);
}

#[tokio::test]
async fn a_fade_leaves_the_chosen_volume_alone_however_it_ends() {
    let e = env();
    e.mpv.set_volume(Some(true), 40.0).await.unwrap();
    let falling = |heard: &[String]| {
        let v: Vec<f64> = heard.iter().map_while(|w| w.parse().ok()).collect();
        assert!(v.len() > 2 && v.is_sorted_by(|a, b| a >= b) && v[0] <= 40.0, "{heard:?}");
        v.len()
    };
    let fade = |ms| {
        let mpv = Arc::clone(&e.mpv);
        tokio::spawn(async move { mpv.fade_out(ms).await.unwrap() })
    };
    // To its end.
    e.music().await;
    e.told();
    assert!(!fade(300).await.unwrap().playing);
    let heard = e.heard();
    assert_eq!(heard[falling(&heard) - 1..], ["0", "stop"]);
    assert_eq!(e.volumes(), [40.0, 40.0, 100.0]);
    e.music().await;
    assert_eq!(e.heard(), ["40", "loadfile"]);

    // A video in the middle, and music in the middle. Every console hears of the fade at its start.
    let told = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (list, me) = (Arc::clone(&told), Arc::downgrade(&e.mpv));
    e.mpv.on_change(move || list.lock().unwrap().push(me.upgrade().unwrap().status().fading));
    let running = fade(5_000);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(e.volumes(), [40.0, 40.0, 100.0]);
    assert_eq!(told.lock().unwrap().first(), Some(&true));
    e.video().await;
    assert!(!e.mpv.status().fading, "the video isn't faded");
    running.await.unwrap();
    assert_eq!(told.lock().unwrap().last(), Some(&false));
    let heard = e.heard();
    assert_eq!(heard[falling(&heard)..], ["stop", "100", "loadfile"]);
    e.music().await;
    e.told();
    let running = fade(5_000);
    tokio::time::sleep(Duration::from_millis(400)).await;
    e.music().await;
    running.await.unwrap();
    let heard = e.heard();
    assert_eq!(heard[falling(&heard)..], ["stop", "40", "loadfile"], "not louder for a moment first");
    assert!(e.mpv.status().playing);
    assert_eq!(e.volumes(), [40.0, 40.0, 100.0]);

    // mpv ends in the middle.
    let running = fade(5_000);
    tokio::time::sleep(Duration::from_millis(300)).await;
    e.mpv.kill().await;
    running.await.unwrap();
    assert_eq!(e.volumes(), [40.0, 40.0, 100.0]);
    e.told();
    e.music().await;
    assert_eq!(e.heard(), ["40", "loadfile"]);

    // OpenWorship ends in the middle.
    let running = fade(5_000);
    tokio::time::sleep(Duration::from_millis(300)).await;
    e.mpv.shutdown().await;
    running.await.unwrap();
    assert_eq!(e.volumes(), [40.0, 40.0, 100.0]);
}

#[tokio::test]
async fn a_fade_in_chooses_the_volume_of_what_was_asked_for() {
    let e = env();
    e.mpv.set_volume(Some(true), 25.0).await.unwrap();
    e.music().await;
    e.told();
    // A macro: a video goes live, and its sound comes in slowly. The fade may well be first.
    let request = e.mpv.ask_to_play(false);
    let (_, played) = tokio::join!(e.mpv.fade_in(450, 90.0), e.mpv.play(request, "/m/a.mp4", false, false, 1));
    assert!(played.unwrap().playing);
    assert_eq!(e.volumes(), [90.0, 25.0, 90.0]);
    let heard = e.heard();
    let load = heard.iter().position(|w| w == "loadfile").unwrap();
    let first: f64 = heard[load - 1].parse().unwrap();
    assert!(first < 90.0 && heard.last().unwrap() == "90", "{heard:?}");
    // Music in the middle of it: heard at its own, and the video's stays what was chosen.
    let mpv = Arc::clone(&e.mpv);
    let running = tokio::spawn(async move { mpv.fade_in(5_000, 60.0).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    e.music().await;
    running.await.unwrap().unwrap();
    assert_eq!(e.volumes(), [25.0, 25.0, 60.0]);
    assert_eq!(e.heard().split_off(5).last().unwrap(), "loadfile");
}

#[tokio::test]
async fn other_options_count_from_the_next_file_on() {
    let e = env();
    if crate::mpv::hwdec_from_env().is_some() {
        return;
    }
    e.use_options("--sub-font-size 50");
    e.music().await;
    assert_eq!(started(&e.told()), [json!(["started", "--sub-font-size=50", "--hwdec=auto-safe"])]);
    // While it plays, or is paused, nothing happens yet.
    e.mpv.toggle_pause().await.unwrap();
    e.use_options("--sub-font-size 60");
    e.mpv.prefer_decoding(VideoDecoding::Software);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let told = e.told();
    assert!(!told.contains(&json!(["quit"])), "{told:?}");
    assert!(e.mpv.status().playing);
    let news = Arc::new(AtomicU64::new(0));
    let n = Arc::clone(&news);
    e.mpv.on_change(move || _ = n.fetch_add(1, Ordering::SeqCst));
    e.video().await;
    let told = e.told();
    assert_eq!(started(&told), [json!(["started", "--sub-font-size=60", "--hwdec=no"])]);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let st = e.mpv.status();
    assert!(st.playing && !st.audio_only && !st.options_failed, "the end of the old one is no news");

    // One that only waits is ended by itself.
    e.mpv.stop(e.mpv.ask_for()).await.unwrap();
    e.told();
    e.mpv.prefer_decoding(VideoDecoding::Auto);
    let mut told = Vec::new();
    until("the idle one ended", || { told.extend(e.told()); told.contains(&json!(["quit"])) }).await;
    e.video().await;
    assert_eq!(started(&e.told()), [json!(["started", "--sub-font-size=60", "--hwdec=auto-safe"])]);
    // The same again changes nothing.
    e.mpv.stop(e.mpv.ask_for()).await.unwrap();
    e.mpv.prefer_decoding(VideoDecoding::Auto);
    e.use_options("--sub-font-size=60");
    e.video().await;
    assert_eq!(started(&e.told()), Vec::<Value>::new());
}

#[tokio::test]
async fn mpv_starts_whatever_the_options_are() {
    for bad in ["ends", "mute"] {
        let e = env();
        e.use_options(&format!("--sub-font {bad}"));
        e.video().await;
        let starts = started(&e.told());
        assert_eq!(starts.len(), 2, "{starts:?}");
        assert_eq!((starts[0].as_array().unwrap().len(), starts[1].as_array().unwrap().len()), (3, 2));
        let st = e.mpv.status();
        assert!(st.playing && st.options_failed && st.error.is_none());
        // They are still there to be put right, and not tried again before.
        assert_eq!(e.mpv.options(), format!("--sub-font {bad}"));
        e.mpv.kill().await;
        e.video().await;
        assert_eq!(started(&e.told()).len(), 1);
        e.use_options("--sub-font=Arial");
        assert!(!e.mpv.status().options_failed);
        e.music().await;
        assert_eq!(started(&e.told())[0][1], "--sub-font=Arial");
    }
    // It ends only when it gets a file: the next press works.
    let e = env();
    e.use_options("--sub-font=crashes");
    let _ = e.mpv.play(e.mpv.ask_to_play(false), "/m/a.mp4", false, false, 1).await;
    until("told", || e.mpv.status().options_failed).await;
    assert!(!e.mpv.status().playing);
    e.video().await;
    assert!(e.mpv.status().playing);
}

#[tokio::test]
async fn a_file_that_does_not_play_is_named_until_something_else_is_started() {
    let e = env();
    let said = || e.mpv.status().not_played.into_iter().map(|n| (n.path, n.missing)).collect::<Vec<_>>();
    let there = e._dir.path().join("broken.mp4").to_string_lossy().into_owned();
    std::fs::write(&there, "no video").unwrap();
    for (path, missing) in [(there.as_str(), false), ("/m/broken and gone.mp4", true)] {
        e.mpv.play(e.mpv.ask_to_play(false), path, false, false, 1).await.unwrap();
        until("said", || !said().is_empty() && !e.mpv.status().playing).await;
        assert_eq!(said(), [(path.to_string(), missing)]);
    }
    // A song's first track that can't be played: the second one is heard.
    e.mpv.play_tracks(e.mpv.ask_to_play(true), &[there.clone(), "/m/2.mp3".into()], false, 1).await.unwrap();
    until("the second", || e.mpv.status().playing).await;
    e.video().await;
    assert_eq!(said(), []);
    // A song goes live after one that failed: that was long ago.
    e.mpv.play(e.mpv.ask_to_play(false), &there, false, false, 1).await.unwrap();
    until("said again", || !said().is_empty()).await;
    e.mpv.stop(e.mpv.ask_for()).await.unwrap();
    assert_eq!(said(), []);
}

// --- "Audio only" and "Loop" of an item, on every way to Live ---

use crate::model::{PlayChoices, ServiceItem, SlideWrapMode};
use crate::state::AppState;

fn app(e: &Env) -> Arc<AppState> {
    let data = e._dir.path().join("Data");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    AppState::new(Arc::new(crate::db::Database::open(data).unwrap()), Arc::clone(&e.mpv), 0)
}

fn item(id: &str, kind: &str, more: Value) -> ServiceItem {
    let mut v = json!({
        "id": id, "kind": kind, "title": id, "slides": [{ "id": "s", "tag": "1", "openlp_key": null, "section_type": "other",
        "text": "", "raw_text": "", "footer": null, "verse_ref": null, "bible_meta": null }]
    });
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    serde_json::from_value(v).unwrap()
}

const HEARD: PlayChoices = PlayChoices { audio_only: true, repeat: true };

fn heard_video() -> ServiceItem {
    item("film", "media", json!({ "media_path": "/m/film.mp4", "play": { "audio_only": true, "loop": true } }))
}

/// What mpv had been told of the picture and the loop when it got its last file.
async fn went_on(e: &Env) -> (String, String) {
    until("a file", || std::fs::read_to_string(&e.log).unwrap_or_default().contains("loadfile")).await;
    let (mut vid, mut repeat, mut at_file) = Default::default();
    for c in e.told() {
        match (c[0].as_str().unwrap(), c[1].as_str()) {
            ("set_property", Some("vid")) => vid = c[2].as_str().unwrap().to_string(),
            ("set_property", Some("loop-file")) => repeat = c[2].as_str().unwrap().to_string(),
            ("loadfile", _) => at_file = (vid.clone(), repeat.clone()),
            _ => {}
        }
    }
    at_file
}

async fn stopped(e: &Env) {
    e.mpv.stop(e.mpv.ask_for()).await.unwrap();
    e.told();
}

/// A request from this computer.
async fn ask(app: axum::Router, method: &str, uri: &str, body: Value) {
    use tower::ServiceExt;
    let here = std::net::SocketAddr::from(([127, 0, 0, 1], 5000));
    let req = axum::http::Request::builder().method(method).uri(uri).header("content-type", "application/json");
    let app = app.layer(axum::extract::connect_info::MockConnectInfo(here));
    let status = app.oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap()).await.unwrap().status();
    assert!(status.is_success(), "{uri}: {status}");
}

#[tokio::test]
async fn an_audio_only_video_never_shows_its_picture() {
    use crate::integrations::{Action, perform};
    let e = env();
    let state = app(&e);
    for i in [item("a", "custom", json!({})), heard_video(), item("b", "custom", json!({}))] {
        state.service_add(i);
    }
    let mut settings = state.get_settings();
    settings.slide_wrap_mode = SlideWrapMode::NextItem;
    state.update_settings(settings);
    let api = |method, uri, body| ask(crate::api::router(Arc::clone(&state)), method, uri, body);

    for way in ["service", "live", "preview", "next", "previous", "macro", "macro's preview", "openlp", "again"] {
        match way {
            "service" => api("POST", "/api/service/1/select", json!({ "live": true })).await,
            "live" => api("POST", "/api/live", json!({ "item": heard_video() })).await,
            "preview" => {
                api("POST", "/api/preview", json!({ "item": heard_video() })).await;
                api("POST", "/api/live/from-preview", json!(null)).await;
            }
            "next" => {
                state.service_select(0, true);
                state.live_next();
            }
            "previous" => {
                state.service_select(2, true);
                state.live_prev();
            }
            "macro" => drop(perform(&state, &Action::Item { n: 2 })),
            "macro's preview" => {
                state.service_select(1, false);
                perform(&state, &Action::GoLive);
            }
            "openlp" => {
                let (_stop, stopped) = tokio::sync::watch::channel(false);
                ask(crate::integrations::openlp_api::router(Arc::clone(&state), 0, stopped), "POST", "/api/v2/service/show/film", json!({})).await;
            }
            _ => api("POST", "/api/live/background-audio", json!(null)).await,
        }
        assert_eq!(went_on(&e).await, ("no".to_string(), "inf".to_string()), "{way}");
        assert!(state.mpv.status().audio_only && state.mpv.status().loop_file, "{way}");
        assert_eq!(state.snapshot().layers.slide.item.unwrap().play, HEARD, "{way}");
        stopped(&e).await;
    }
    // Without them it is a video as before, whatever played last.
    api("POST", "/api/live", json!({ "item": item("v", "media", json!({ "media_path": "/m/film.mp4" })) })).await;
    assert_eq!(went_on(&e).await, ("auto".to_string(), "no".to_string()));
}

#[tokio::test]
async fn the_choices_change_later_also_while_it_plays() {
    let e = env();
    let state = app(&e);
    state.service_add(item("film", "media", json!({ "media_path": "/m/film.mp4" })));
    state.service_add(item("a", "custom", json!({})));
    let choose = |i: usize, play: Value| {
        let app = crate::api::router(Arc::clone(&state));
        async move { ask(app, "PUT", &format!("/api/service/{i}/play"), play).await }
    };
    let vids = |told: Vec<Value>| told.into_iter().filter(|c| c[1] == "vid" || c[1] == "loop-file").map(|c| c[2].clone()).collect::<Vec<_>>();
    let choices = || {
        let s = state.snapshot();
        [&s.service[0], s.preview.item.as_ref().unwrap(), s.layers.slide.item.as_ref().unwrap()].map(|i| i.play)
    };

    // On the projector, and in Preview too: the picture goes at once, everywhere it says so.
    state.service_select(0, false);
    state.service_select(0, true);
    assert_eq!(went_on(&e).await.0, "auto");
    until("playing", || state.mpv.status().playing).await;
    e.told();
    choose(0, json!({ "audio_only": true, "loop": true })).await;
    until("sound only", || state.mpv.status().audio_only && state.mpv.status().loop_file).await;
    until("told", || std::fs::read_to_string(&e.log).unwrap().contains("loop-file")).await;
    assert_eq!(vids(e.told()), ["no", "inf"]);
    assert_eq!(choices(), [HEARD; 3]);

    // Undo takes them back, redo brings them again, in the copies too.
    assert_eq!(state.snapshot().service_undo.unwrap().what, crate::service_history::StepKind::Play);
    state.service_undo(false);
    assert_eq!(choices(), [PlayChoices::default(); 3]);
    until("a video again", || !state.mpv.status().audio_only).await;
    state.service_undo(true);
    assert_eq!(choices(), [HEARD; 3]);
    until("sound only again", || state.mpv.status().audio_only).await;

    // Something else plays: it is left alone. Only videos and audio have the choices.
    stopped(&e).await;
    e.video().await;
    e.told();
    choose(0, json!({ "audio_only": false, "loop": true })).await;
    choose(1, json!({ "audio_only": true })).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(e.told(), Vec::<Value>::new());
    assert!(!state.mpv.status().loop_file);
    assert!(state.snapshot().service[1].play.is_default());

    // Loop in the player bar is for this time: Live says so, the service keeps its own.
    stopped(&e).await;
    ask(crate::api::router(Arc::clone(&state)), "POST", "/api/mpv/loop", json!({ "loop_file": false })).await;
    assert_eq!(choices().map(|p| p.repeat), [true, true, false]);
    state.service_set_notes(1, "x".into());
    state.service_undo(false);
    assert_eq!(choices().map(|p| p.repeat), [true, true, false], "undoing something else leaves that alone");
}

// --- Undo of what went live, and the way back to the service (src/live_steps.rs) ---

use crate::model::{LoopState, MaskMode};

/// Three service items; `more` for the middle one.
fn service(e: &Env, kind: &str, more: Value) -> Arc<AppState> {
    let state = app(e);
    for i in [item("a", "custom", json!({})), item("b", kind, more), item("c", "custom", json!({}))] {
        state.service_add(i);
    }
    state
}

fn live(state: &AppState) -> (String, Option<usize>) {
    let s = state.snapshot();
    (s.layers.slide.item.map(|i| i.id).unwrap_or_default(), s.active_service_index)
}

fn at(id: &str, row: usize) -> (String, Option<usize>) {
    (id.to_string(), Some(row))
}

/// Go to a moment in what plays, once mpv has begun it (its news of that sets the time to 0).
async fn seek(state: &AppState, position: f64) {
    until("playing", || state.mpv.status().playing).await;
    for _ in 0..50 {
        state.mpv.seek_to(position).await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        if state.mpv.status().position >= position {
            return;
        }
    }
    panic!("never at {position}");
}

#[tokio::test]
async fn undo_goes_back_to_the_items_place_in_the_service() {
    let e = env();
    let state = service(&e, "custom", json!({}));
    let mut settings = state.get_settings();
    settings.auto_preview_next = true;
    settings.slide_wrap_mode = SlideWrapMode::NextItem;
    state.update_settings(settings);
    let preview = || state.snapshot().preview.item.map(|i| i.id);

    state.service_select(0, true);
    state.service_select(1, true);
    state.live_undo();
    assert_eq!((live(&state), preview()), (at("a", 0), Some("b".into())));
    state.live_next();
    assert_eq!(live(&state), at("b", 1), "the next item is not passed over");

    // Its row moved or went meanwhile.
    state.service_move(1, 0);
    state.live_undo();
    assert_eq!(live(&state), at("a", 1));
    state.service_select(2, true);
    state.service_remove(1);
    state.live_undo();
    assert_eq!(live(&state), ("a".to_string(), None));

    // Back to nothing on the projector: the first click was a mistake too.
    while state.snapshot().can_undo {
        state.live_undo();
    }
    assert_eq!(live(&state), (String::new(), None));
}

/// A session file changed by hand, or left by another version.
#[tokio::test]
async fn a_restored_service_has_no_two_same_ids_and_no_place_outside_it() {
    let e = env();
    let state = service(&e, "custom", json!({}));
    let mut settings = state.snapshot().settings;
    (settings.auto_open_last_service, settings.slide_wrap_mode) = (true, SlideWrapMode::NextItem);
    state.update_settings(settings);
    state.service_select(1, true);
    state.flush_persisted();
    let data = e._dir.path().join("Data");
    let file = data.join("openworship_state.json");
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    saved["service"][2]["id"] = json!("a");
    let mut places = Vec::new();
    for at in [1, 7] {
        saved["active_service_index"] = json!(at);
        std::fs::write(&file, saved.to_string()).unwrap();
        let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
        let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
        let s = state.snapshot();
        assert_eq!((s.service.len(), &*s.service[0].id, &*s.service[1].id), (3, "a", "b"));
        assert_ne!(s.service[2].id, "a");
        places.push(s.active_service_index);
        state.live_prev();
        state.live_next();
        state.flush_persisted();
    }
    assert_eq!(places, [Some(1), None]);
}

#[tokio::test]
async fn undo_stops_a_video_started_by_mistake_and_brings_back_one_that_was_stopped() {
    let e = env();
    let state = service(&e, "media", json!({ "media_path": "/m/film.mp4", "play": { "audio_only": false, "loop": true } }));
    let playing = || state.mpv.status().playing;

    state.service_select(0, true);
    state.service_select(1, true);
    until("the video", playing).await;
    state.live_undo();
    until("stopped", || !playing()).await;
    assert_eq!(live(&state), at("a", 0));

    // The other way round: the video goes on from where it was, as it was.
    for paused in [false, true] {
        state.service_select(1, true);
        until("the video", playing).await;
        seek(&state, 73.0).await;
        if paused {
            state.mpv.toggle_pause().await.unwrap();
        }
        e.told();
        state.service_select(2, true);
        until("stopped", || !playing()).await;
        state.live_undo();
        until("there again", || playing() && state.mpv.status().position >= 73.0).await;
        let st = state.mpv.status();
        assert!(st.position < 75.0 && st.paused == paused && st.loop_file && !st.audio_only, "{st:?}");
        let told: Vec<_> = e.told().into_iter().filter(|c| c[0] == "loadfile" || c[0] == "seek" || c[1] == "pause").collect();
        assert_eq!((&told[0], &told[1][1]), (&json!(["set_property", "pause", true]), &json!("/m/film.mp4")), "held until it is there");
        assert!(told[2][0] == "seek" && told[2][1].as_f64().unwrap() >= 73.0 && told[3] == json!(["set_property", "pause", paused]), "{told:?}");
        state.service_select(0, true);
        until("stopped", || !playing()).await;
    }

    // A slide back in the same item leaves its video alone, and so does one that had ended.
    state.service_select(1, true);
    until("the video", playing).await;
    stopped(&e).await;
    state.service_select(2, true);
    state.live_undo();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!playing(), "it had ended");
}

#[tokio::test]
async fn a_songs_own_audio_goes_on_with_the_track_that_was_heard() {
    let e = env();
    let state = service(&e, "song", json!({ "background_audio": ["/m/1.mp3", "/m/2.mp3", "/m/3.mp3"] }));
    state.service_select(1, true);
    until("the song", || state.mpv.status().playing).await;
    until("all tracks", || std::fs::read_to_string(&e.log).unwrap().contains("/m/3.mp3")).await;
    seek(&state, 20.0).await;
    state.service_select(2, true);
    until("stopped", || !state.mpv.status().playing).await;
    e.told();
    state.live_undo();
    until("again", || state.mpv.status().position >= 20.0).await;
    let files: Vec<_> = e.told().into_iter().filter(|c| c[0] == "loadfile").map(|c| c[1].clone()).collect();
    assert_eq!(files, ["/m/1.mp3", "/m/2.mp3", "/m/3.mp3"]);

    // Music started by hand plays on whatever goes live, and whatever is undone.
    e.playlist().await;
    state.media_started_by_hand();
    state.service_select(0, true);
    state.live_undo();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(state.mpv.status().playlist.is_some() || state.mpv.status().playing);
}

#[tokio::test]
async fn going_on_does_not_wait_for_a_track_that_cannot_be_played() {
    let e = env();
    let tracks = ["/m/broken.mp3".to_string(), "/m/2.mp3".into()];
    let place = |path: &str| crate::mpv::Place { path: path.into(), position: 50.0, paused: false };
    let begun = std::time::Instant::now();
    e.mpv.play_tracks_from(e.mpv.ask_to_play(true), &tracks, &place("/m/broken.mp3"), 1).await.unwrap();
    assert!(begun.elapsed() < Duration::from_secs(5));
    let last = |told: &[Value]| told.iter().rfind(|c| c[1] == "pause").cloned();
    let told = e.told();
    assert_eq!(last(&told), Some(json!(["set_property", "pause", false])), "the next one is heard");
    assert!(told.iter().all(|c| c[0] != "seek"), "from its beginning");
    // None of them can be played.
    let begun = std::time::Instant::now();
    let broken = ["/m/broken.mp3".to_string(), "/m/broken2.mp3".into()];
    e.mpv.play_tracks_from(e.mpv.ask_to_play(true), &broken, &place("/m/broken.mp3"), 1).await.unwrap();
    assert!(begun.elapsed() < Duration::from_secs(5), "{:?}", begun.elapsed());
    e.told();
    // The track was taken out of the song meanwhile: the first one, also from its beginning.
    e.mpv.play_tracks_from(e.mpv.ask_to_play(true), &tracks[1..], &place("/m/gone.mp3"), 1).await.unwrap();
    let told = e.told();
    assert_eq!(last(&told), Some(json!(["set_property", "pause", false])));
    assert!(told.iter().all(|c| c[0] != "seek"));
}

#[tokio::test]
async fn undo_does_not_take_music_started_by_hand_for_the_songs_own() {
    let e = env();
    let state = service(&e, "song", json!({ "background_audio": ["/m/1.mp3"] }));
    state.service_select(1, true);
    until("the song", || state.mpv.status().playing).await;
    stopped(&e).await;
    e.playlist().await;
    state.media_started_by_hand();
    state.service_select(2, true);
    state.live_undo();
    assert_eq!(live(&state), at("b", 1));
    // The next item without audio of its own: the playlist plays on.
    state.service_select(2, true);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(state.mpv.status().playing && state.mpv.status().playlist.is_some());
}

#[tokio::test]
async fn the_transition_knows_which_way_it_goes() {
    let e = env();
    let state = app(&e);
    let slide = |n: u8| serde_json::to_value(&item("x", "custom", json!({})).slides[0]).map(|mut s| (s["id"] = json!(n.to_string()), s).1).unwrap();
    let three = |id: &str| item(id, "custom", json!({ "slides": [slide(1), slide(2), slide(3)] }));
    ["a", "b", "c"].map(|id| state.service_add(three(id)));
    let back = || state.snapshot().layers.slide.back;
    let mut settings = state.get_settings();
    settings.slide_wrap_mode = SlideWrapMode::Wrap;
    state.update_settings(settings);
    let last = 2;
    state.service_select(1, true);
    assert!(!back());
    state.service_select(0, true);
    assert!(back(), "an earlier item");
    state.live_next();
    assert!(!back());
    state.live_prev();
    assert!(back());
    state.live_prev();
    assert_eq!((state.snapshot().layers.slide.slide_index, back()), (last, true), "from the first one back to the last");
    state.live_next();
    assert_eq!((state.snapshot().layers.slide.slide_index, back()), (0, false), "and on to the first");
    state.live_select_slide(last);
    assert!(!back());
    state.live_undo();
    assert!(back());
    // Something from the library, whatever slide was on.
    state.live_select_slide(last);
    state.go_live(three("x"), 0);
    assert!(!back());

    // An item of the service without a word of its row (a slide double-clicked in Preview).
    let snap = state.go_live(state.snapshot().service[2].clone(), 0);
    assert_eq!(snap.active_service_index, Some(2));
    // One slide has nowhere to go: no step for Undo.
    let one = item("one", "custom", json!({}));
    let steps = |s: &AppState| std::iter::from_fn(|| s.snapshot().can_undo.then(|| s.live_undo())).count();
    steps(&state);
    state.go_live(one, 0);
    state.live_next();
    state.live_prev();
    assert_eq!(steps(&state), 1);
}

#[tokio::test]
async fn undo_brings_back_black_and_clear_all_but_not_over_the_operators_own_choice() {
    let e = env();
    let state = service(&e, "custom", json!({}));
    let mask = || state.snapshot().layers.mask;
    let mut settings = state.get_settings();
    settings.unblank_on_live = true;
    state.update_settings(settings);

    // "Clear All" as it was, the logo too.
    state.service_select(0, true);
    let mut props = state.snapshot().layers.props;
    props.logo_visible = true;
    state.update_props(props);
    state.clear_layer("all");
    assert_eq!((live(&state).0.as_str(), mask()), ("", MaskMode::Black));
    state.live_undo();
    assert_eq!((live(&state), mask(), state.snapshot().layers.props.logo_visible), (at("a", 0), MaskMode::Normal, true));

    // Something sent live uncovered the screen by mistake: it is covered again.
    state.set_mask(MaskMode::Black);
    state.service_select(1, true);
    assert_eq!(mask(), MaskMode::Normal);
    state.live_undo();
    assert_eq!(mask(), MaskMode::Black);

    // Black pressed after the slide: Undo changes the slide behind it and uncovers nothing.
    state.set_mask(MaskMode::Normal);
    state.service_select(1, true);
    state.set_mask(MaskMode::Black);
    state.live_undo();
    assert_eq!((live(&state), mask()), (at("a", 0), MaskMode::Black));
}

#[tokio::test]
async fn undo_stops_slides_that_change_by_themselves_and_starts_them_again() {
    let e = env();
    let state = service(&e, "custom", json!({ "auto_play": { "mode": "loop", "interval_secs": 3 } }));
    let auto = || {
        let LoopState { enabled, interval_secs, .. } = state.snapshot().auto_loop;
        (enabled, interval_secs)
    };
    state.service_select(0, true);
    state.service_select(1, true);
    assert_eq!(auto(), (true, 3));
    state.live_undo();
    assert!(!auto().0);
    state.service_select(1, true);
    state.service_select(2, true);
    assert!(!auto().0);
    state.live_undo();
    assert_eq!(auto(), (true, 3));
}

#[tokio::test]
async fn the_way_back_after_an_interruption() {
    let e = env();
    let state = service(&e, "media", json!({ "media_path": "/m/film.mp4" }));
    let back = || state.snapshot().return_to.map(|r| r.title);
    let call = || ask(crate::api::router(Arc::clone(&state)), "POST", "/api/live/return", json!(null));
    let passage = |id: &str| state.go_live(item(id, "bible", json!({})), 0);

    // Going through the service is no interruption.
    state.service_select(0, true);
    state.service_select(1, true);
    assert_eq!(back(), None);
    until("the video", || state.mpv.status().playing).await;
    seek(&state, 40.0).await;

    // Two passages from the Bible, and slides in them: still back to where the service was left.
    passage("p1");
    state.live_next();
    passage("p2");
    assert_eq!((back(), live(&state)), (Some("b".into()), at("p2", 1)));
    until("stopped", || !state.mpv.status().playing).await;
    call().await;
    assert_eq!((back(), live(&state)), (None, at("b", 1)));
    until("on from there", || state.mpv.status().position >= 40.0).await;

    // Undo takes the way back back.
    state.live_undo();
    assert_eq!((back(), live(&state)), (Some("b".into()), at("p2", 1)));
    state.live_undo();
    state.live_undo();
    assert_eq!((back(), live(&state).0.as_str()), (None, "b"));

    // The service went on, or the item isn't in it any more: nothing to go back to.
    passage("p1");
    state.service_select(2, true);
    assert_eq!(back(), None);
    passage("p1");
    state.service_remove(2);
    assert_eq!(back(), None);
    call().await;
    assert_eq!(live(&state).0, "p1");
}
