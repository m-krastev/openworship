//! Downloading with the stand-in for yt-dlp (scripts/ytdlp_mock.py) and getting the programs from a
//! stand-in for GitHub: neither has the real words of the real ones, only those in their documents.
#![cfg(unix)] // the stand-in is a script

use super::*;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::Request;
use sha2::{Digest, Sha256};
use std::os::unix::fs::PermissionsExt;
use tower::ServiceExt;

thread_local! {
    /// What the next AppState made on this thread gets (YouTube::here).
    static NEXT: std::cell::RefCell<Option<YouTube>> = const { std::cell::RefCell::new(None) };
}

/// For every AppState in the tests: without one prepared here it finds no program, so no test can
/// start a yt-dlp that this computer happens to have.
pub(super) fn next() -> Option<YouTube> {
    let nowhere = Path::new("/nonexistent");
    let none = || YouTube::with(Programs::only(nowhere.into(), nowhere.into(), vec![]), Source::at("http://127.0.0.1:9", ""), nowhere.into());
    NEXT.take().or_else(|| Some(none()))
}

/// Waits while there is a file `name` in the videos' folder, which `of` is in a folder of: a slow
/// computer, for the tests that stop something there.
pub(super) fn hold(of: &Path, name: &str) {
    let gate = of.parent().and_then(Path::parent).unwrap().join(name);
    while gate.exists() {
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Env {
    dir: tempfile::TempDir,
    state: Arc<AppState>,
}

fn script(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A computer with the stand-in as its yt-dlp, and a runtime.
fn env(version: &str) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let at = |p: &str| dir.path().join(p);
    let mock = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/ytdlp_mock.py");
    script(
        &at("bin/yt-dlp"),
        &format!("export YTDLP_MOCK_LOG='{}' YTDLP_MOCK_VERSION={version}\nexec python3 -I '{}' \"$@\"", at("calls").display(), mock.display()),
    );
    script(&at("bin/qjs"), "echo 42");
    let programs = Programs::only(at("home"), at("bin/yt-dlp"), vec![at("bin")]);
    NEXT.set(Some(YouTube::with(programs, Source::at("http://127.0.0.1:9", ""), at("videos"))));
    let db = Arc::new(crate::db::Database::open(at("Data")).unwrap());
    Env { state: AppState::new(db, crate::mpv::MpvController::new(), 0), dir }
}

impl Env {
    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, String) {
        self.call_from([127, 0, 0, 1], method, uri, body).await
    }

    async fn call_from(&self, from: [u8; 4], method: &str, uri: &str, body: Value) -> (StatusCode, String) {
        let app = crate::api::router(Arc::clone(&self.state)).layer(MockConnectInfo(SocketAddr::from((from, 50000))));
        let req = Request::builder().method(method).uri(uri).header("content-type", "application/json").body(Body::from(body.to_string()));
        let resp = app.oneshot(req.unwrap()).await.unwrap();
        let status = resp.status();
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn ask(&self, id: &str) -> (StatusCode, String) {
        self.call("POST", "/api/youtube", json!({ "link": format!("https://youtu.be/{id}?si=x") })).await
    }

    async fn choose(&self, change: Value) {
        let (status, said) = self.call("POST", "/api/youtube/settings", change).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    }

    async fn job(&self) -> Value {
        serde_json::from_str::<Value>(&self.call("GET", "/api/youtube", Value::Null).await.1).unwrap()["job"].take()
    }

    /// Until `phase`, or anything else that is an end.
    async fn until(&self, phase: &str) -> Value {
        for _ in 0..600 {
            let job = self.job().await;
            if [phase, "done", "failed"].contains(&job["phase"].as_str().unwrap_or("none")) {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never {phase}: {}", self.job().await);
    }

    async fn download(&self, id: &str) -> Value {
        self.download_as(id, json!({})).await
    }

    async fn download_as(&self, id: &str, mut what: Value) -> Value {
        what["link"] = json!(format!("https://youtu.be/{id}"));
        let (status, said) = self.call("POST", "/api/youtube", what).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{said}");
        let job = self.until("done").await;
        // The turn is given back just after the last word.
        drop(self.state.youtube.turn.lock().await);
        job
    }

    fn in_videos(&self) -> Vec<String> {
        let list = std::fs::read_dir(self.at("videos")).into_iter().flatten().flatten();
        let mut names: Vec<String> = list.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "beat" && !n.starts_with("hold-")).collect();
        names.sort();
        names
    }

    fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(self.at("calls")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

#[tokio::test]
async fn a_video_becomes_one_of_the_library() {
    let e = env("2026.12.12");
    let job = e.download("good_video1").await;
    let title = "Велик е Бог Хваление „На живо“";
    assert_eq!((&job["phase"], &job["title"], &job["lines"], &job["small"]), (&json!("done"), &json!(title), &json!(1080), &json!(false)), "{job}");
    assert_eq!(job["bytes"], job["total"]);
    let path = e.at("videos/good_video1").join(format!("{title}.mp4"));
    assert_eq!(job["path"], json!(path));
    assert_eq!(e.in_videos(), ["good_video1"], "nothing left lying about");
    let list = e.state.db.media.list().unwrap();
    assert_eq!((list.len(), list[0].path.as_str(), list[0].exists, list[0].kind), (1, path.to_str().unwrap(), true, "video"));

    // Asked for its version, for the list, and for the two files; YouTube is asked once.
    let calls = e.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[1][calls[1].len() - 3..], ["-J", "--", "https://www.youtube.com/watch?v=good_video1"]);
    let has = |c: &[String], pair: [&str; 2]| c.windows(2).any(|w| w == pair);
    assert!(has(&calls[2], ["-f", "137,140"]) && has(&calls[2], ["--load-info-json", "info.json"]));
    assert!(has(&calls[1], ["--js-runtimes", &format!("quickjs:{}", e.at("bin/qjs").display())]));
    for c in &calls[1..] {
        assert!(!c.iter().any(|a| a.contains("cookies") || a == "--exec" || a == "--username"), "{c:?}");
    }

    // Again: it is here already.
    assert_eq!(e.download("good_video1").await["phase"], json!("done"));
    assert_eq!((e.calls().len(), e.state.db.media.list().unwrap().len()), (3, 1));
    // The console puts the message away.
    assert_eq!(e.call("POST", "/api/youtube/cancel", json!({})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(e.job().await, Value::Null);
}

#[tokio::test]
async fn a_small_video_is_said_to_be_small() {
    let e = env("2026.12.12");
    let job = e.download("small_video").await;
    assert_eq!((&job["phase"], &job["lines"], &job["small"]), (&json!("done"), &json!(360), &json!(true)), "{job}");
}

#[tokio::test]
async fn the_size_of_one_part_is_not_given_for_both() {
    let e = env("2026.12.12");
    let job = e.download("halfknownvd").await;
    assert_eq!((&job["phase"], &job["total"]), (&json!("done"), &json!(0)), "{job}");
    assert!(job["bytes"].as_u64().unwrap() > 20_000);
}

#[tokio::test]
async fn the_operators_options_go_with_every_call_but_not_before_ours() {
    let e = env("2026.12.12");
    e.choose(json!({ "options": "--retries 9 -r 2M --cookies-from-browser firefox --verbose" })).await;
    let job = e.download("good_video1").await;
    assert_eq!((&job["phase"], &job["options"]), (&json!("done"), &json!(true)), "{job}");
    let calls = e.calls();
    assert_eq!(calls[0], ["--ignore-config", "--version"]);
    let mine = ["--retries=9", "--limit-rate=2M", "--cookies-from-browser=firefox", "--verbose"];
    for c in &calls[1..] {
        assert_eq!(c[..4], ["--socket-timeout", "30", "--retries", "5"], "what may be changed");
        assert_eq!(c[4..8], mine);
        for ours in ["--ignore-config", "--no-plugin-dirs", "--no-remote-components", "--no-exec", "--no-playlist", "--no-js-runtimes", "--js-runtimes"] {
            assert!(c.iter().position(|a| a == ours).unwrap() > 7, "{ours} {c:?}");
        }
    }
    let at = |a: &str| calls[2].iter().position(|x| x == a).unwrap();
    assert!(["-f", "-o", "--fixup", "--max-filesize", "--load-info-json"].iter().all(|a| at(a) > 7));
    // What --verbose adds has words like "timeout" in it, which are not why it failed.
    assert_eq!(e.download("strange_vid").await["error"], json!("failed"));

    // None again.
    e.choose(json!({ "options": " " })).await;
    let job = e.download("strange_vid").await;
    assert_eq!((&job["error"], &job["options"]), (&json!("failed"), &json!(false)));
    assert!(!e.calls().last().unwrap().iter().any(|a| mine.contains(&a.as_str())));
}

#[tokio::test]
async fn options_that_are_refused_are_named_and_change_nothing() {
    let e = env("2026.12.12");
    e.choose(json!({ "options": "-4" })).await;
    let refused = json!({ "options": "-6 --exec 'rm x'" });
    let (status, said) = e.call("POST", "/api/youtube/settings", refused).await;
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!((status, &said["code"], &said["option"]), (StatusCode::BAD_REQUEST, &json!("not_here"), &json!("--exec")));
    assert!(said["these"].as_array().unwrap().contains(&json!("--limit-rate")));
    assert!(e.call("POST", "/api/youtube/settings", json!({ "lines": 4320 })).await.0.is_client_error());
    let program: Value = serde_json::from_str(&e.call("GET", "/api/youtube/program", Value::Null).await.1).unwrap();
    assert_eq!(program["settings"], json!({ "format": "h264", "lines": 1080, "rate": 0, "cookies": "", "ipv4": false, "proxy": "", "options": "-4" }));

    // yt-dlp itself has the last word: one it doesn't know, and a value it can't read.
    for (options, why) in [("-4 --impersonate chrome", "--impersonate"), ("--limit-rate fast", "invalid rate limit \"fast\" given")] {
        e.choose(json!({ "options": options })).await;
        let job = e.download("good_video1").await;
        assert_eq!((&job["error"], &job["detail"]), (&json!("option"), &json!(why)), "{job}");
        assert_eq!(e.in_videos(), Vec::<String>::new());
    }

    // In the file since another version, or put there by hand: no download without them, as if all were well.
    let file = e.at("home/settings.json");
    std::fs::write(&file, r#"{"lines":720,"options":"--exec x"}"#).unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0, "nobody else's");
    *e.state.youtube.chosen.lock().unwrap() = Chosen::load(&file);
    let before = e.calls().len();
    let job = e.download("good_video1").await;
    assert_eq!((&job["error"], &job["detail"]), (&json!("option"), &json!("--exec")), "{job}");
    assert_eq!(e.calls().len(), before, "not started");
}

#[tokio::test]
async fn what_is_in_the_options_stays_on_this_computer() {
    let e = env("2026.12.12");
    e.choose(json!({ "options": "--proxy socks5://me:word@10.0.0.7:1080" })).await;
    let job = e.download("good_video1").await;
    assert_eq!((&job["error"], &job["options"]), (&json!("offline"), &json!(true)));
    assert!(job["detail"].as_str().unwrap().contains("10.0.0.7"));
    for uri in ["/api/youtube", "/api/state", "/api/settings", "/api/info"] {
        let (status, said) = e.call_from([192, 168, 1, 5], "GET", uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(!said.contains("10.0.0.7"), "{uri}: {said}");
    }
}

#[tokio::test]
async fn no_better_than_the_operator_wants_but_what_is_here_stays() {
    let e = env("2026.12.12");
    e.choose(json!({ "lines": 720 })).await;
    let job = e.download("good_video1").await;
    assert_eq!((&job["phase"], &job["lines"], &job["small"], &job["kept"]), (&json!("done"), &json!(720), &json!(false), &json!(false)), "{job}");
    assert!(e.calls()[2].contains(&"136,140".to_string()));
    let calls = e.calls().len();
    let wanted = json!({ "lines": 1080 });
    let again = e.download_as("good_video1", wanted.clone()).await;
    assert_eq!((&again["path"], &again["kept"]), (&job["path"], &json!(true)));
    assert_eq!(e.calls().len(), calls, "services have this file, and it may be playing");

    // Out of the library, it is downloaded anew in the quality of this one time, into its old place.
    let ids: Vec<i64> = e.state.db.media.list().unwrap().iter().map(|m| m.id).collect();
    e.state.db.media.delete_items(&ids).unwrap();
    let again = e.download_as("good_video1", wanted).await;
    assert_eq!((&again["path"], &again["kept"], &again["lines"]), (&job["path"], &json!(false), &json!(1080)));
    assert!(e.calls().last().unwrap().contains(&"137,140".to_string()));
    // Stopped now, it would leave the file that was there before.
    e.state.db.media.delete_items(&e.state.db.media.list().unwrap().iter().map(|m| m.id).collect::<Vec<_>>()).unwrap();
    std::fs::write(e.at("videos/hold-add"), "").unwrap();
    assert_eq!(e.ask("good_video1").await.0, StatusCode::ACCEPTED);
    e.until("joining").await;
    while e.at("videos/.part-good_video1").exists() || e.job().await["phase"] != "joining" {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    e.call("POST", "/api/youtube/cancel", json!({})).await;
    std::fs::remove_file(e.at("videos/hold-add")).unwrap();
    drop(e.state.youtube.turn.lock().await);
    assert!(Path::new(job["path"].as_str().unwrap()).exists());
    assert!(e.state.db.media.list().unwrap().is_empty());
}

#[tokio::test]
async fn in_the_format_that_was_chosen() {
    let e = env("2026.12.12");
    for (format, ids, ending) in [("vp9", "248,251", ".webm"), ("av1", "399,140", ".mp4"), ("best", "137,140", ".mp4")] {
        e.choose(json!({ "format": format })).await;
        let job = e.download("good_video1").await;
        assert_eq!((&job["phase"], &job["lines"], &job["kept"], &job["small"]), (&json!("done"), &json!(1080), &json!(false), &json!(false)), "{job}");
        assert!(e.calls().last().unwrap().contains(&ids.to_string()), "{format}");
        let path = job["path"].as_str().unwrap();
        assert!(path.ends_with(ending), "{path}");
        assert_eq!(e.in_videos(), ["good_video1"]);
        // Asked for again in whatever format, the one in the library stays.
        e.choose(json!({ "format": "h264" })).await;
        assert_eq!(e.download("good_video1").await["path"], json!(path));
        let list = e.state.db.media.list().unwrap();
        assert_eq!((list.len(), &list[0].kind[..]), (1, "video"));
        e.state.db.media.delete_items(&[list[0].id]).unwrap();
    }
    // Only as AV1: not for an operator who wants H.264, but for one who wants VP9.
    assert_eq!(e.download("av1only_vid").await["error"], json!("no_h264"));
    e.choose(json!({ "format": "vp9", "cookies": "firefox", "rate": 2, "ipv4": true })).await;
    let job = e.download("av1only_vid").await;
    assert_eq!((&job["phase"], &job["options"]), (&json!("done"), &json!(true)), "{job}");
    let call = e.calls().pop().unwrap();
    assert!(["--limit-rate=2M", "--cookies-from-browser=firefox", "--force-ipv4"].iter().all(|a| call.iter().any(|c| c == a)), "{call:?}");
}

#[tokio::test]
async fn the_sound_alone_is_a_file_of_its_own() {
    let e = env("2026.12.12");
    let sound = json!({ "sound": true });
    // Of a video that is only there as AV1, too.
    for id in ["good_video1", "av1only_vid"] {
        let job = e.download_as(id, sound.clone()).await;
        assert_eq!((&job["phase"], &job["small"], &job["bytes"]), (&json!("done"), &json!(false), &job["total"]), "{job}");
        assert!(e.calls().last().unwrap().windows(2).any(|w| w == ["-f", "140"]));
        let path = job["path"].as_str().unwrap();
        assert!(path.ends_with("Велик е Бог Хваление „На живо“.m4a"), "{path}");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/ytdlp_mock/140.m4a");
        assert_eq!(std::fs::read(path).unwrap(), std::fs::read(original).unwrap(), "as YouTube has it");
    }
    // The picture is asked for after it, and the sound again: neither is taken for the other.
    let video = e.download("good_video1").await;
    assert!(video["path"].as_str().unwrap().ends_with(".mp4") && video["kept"] == json!(false), "{video}");
    let again = e.download_as("good_video1", sound).await;
    assert!(again["path"].as_str().unwrap().ends_with(".m4a") && again["kept"] == json!(true), "{again}");
    // Music, for the playlists and a song's audio.
    let mut kinds: Vec<_> = e.state.db.media.list().unwrap().iter().map(|m| m.kind).collect();
    kinds.sort();
    assert_eq!(kinds, ["audio", "audio", "video"]);
    let (status, _) = e.call("POST", "/api/youtube", json!({ "link": "https://youtu.be/good_video1", "lines": 4320 })).await;
    assert!(status.is_client_error());
}

#[tokio::test]
async fn trouble_has_a_reason_and_leaves_nothing_behind() {
    let e = env("2026.12.12");
    for (id, code) in [
        ("private_vid", "private"),
        ("removed_vid", "removed"),
        ("agelimitvid", "age"),
        ("offline_vid", "offline"),
        ("strange_vid", "failed"),
        ("av1only_vid", "no_h264"),
        ("hlsonly_vid", "stream_only"),
        ("live_video_", "live"),
        ("huge_video_", "too_big"),
        ("forbid_vid_", "outdated"),
        ("diskfullvid", "disk_full"),
        ("toolargevid", "too_big"),
        ("refused_vid", "not_joined"),
    ] {
        let job = e.download(id).await;
        assert_eq!((&job["phase"], &job["error"], &job["path"]), (&json!("failed"), &json!(code), &Value::Null), "{id}: {job}");
        assert_eq!(e.in_videos(), Vec::<String>::new(), "{id}");
    }
    assert_eq!(e.download("strange_vid").await["detail"], json!("Something YouTube has never said before"));
    assert!(e.state.db.media.list().unwrap().is_empty());
}

#[tokio::test]
async fn an_ffmpeg_that_is_here_joins_what_we_refuse() {
    let e = env("2026.12.12");
    script(&e.at("bin/ffmpeg"), "for last; do :; done\ncat 137.mp4 140.m4a > \"$last\"\necho \"$@\" > ../../ffmpeg-args");
    let job = e.download("refused_vid").await;
    assert_eq!(job["phase"], json!("done"), "{job}");
    assert!(std::fs::read_to_string(e.at("ffmpeg-args")).unwrap().contains("-i 137.mp4 -i 140.m4a -map 0:v:0 -map 1:a:0 -c copy"));
    // Not asked where our own way works.
    std::fs::remove_file(e.at("ffmpeg-args")).unwrap();
    e.download("good_video1").await;
    assert!(!e.at("ffmpeg-args").exists());
    // One that can't do it either.
    script(&e.at("bin/ffmpeg"), "echo half > video.mp4; echo 'Invalid data found' >&2; exit 1");
    std::fs::remove_dir_all(e.at("videos/refused_vid")).unwrap();
    let job = e.download("refused_vid").await;
    assert_eq!((&job["error"], &job["detail"]), (&json!("not_joined"), &json!("Invalid data found")));
    assert_eq!(e.in_videos(), ["good_video1"]);
}

#[tokio::test]
async fn cancel_stops_everything_it_started() {
    let e = env("2026.12.12");
    std::fs::create_dir_all(e.at("videos/.part-crashed")).unwrap();
    assert_eq!(e.ask("slow_video_").await.0, StatusCode::ACCEPTED);
    let job = e.until("downloading").await;
    assert_eq!(job["phase"], json!("downloading"), "{job}");
    assert_eq!(e.in_videos(), [".part-slow_video_"], "an old one is cleared away");
    // One at a time, programs included.
    assert_eq!(e.ask("good_video1").await, (StatusCode::CONFLICT, "busy".into()));
    assert_eq!(e.call("POST", "/api/youtube/program", json!({})).await, (StatusCode::CONFLICT, "busy".into()));
    while !e.at("videos/beat").exists() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    e.call("POST", "/api/youtube/cancel", json!({})).await;
    drop(e.state.youtube.turn.lock().await);
    assert_eq!((e.job().await, e.in_videos()), (Value::Null, vec![]));
    // The child of the program is gone too.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let beat = std::fs::read(e.at("videos/beat")).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(std::fs::read(e.at("videos/beat")).unwrap(), beat);
    assert_eq!(e.download("good_video1").await["phase"], json!("done"));
}

/// For the consoles it is over at once; the files go, and the next one begins, when the work that has
/// them open has ended.
#[tokio::test]
async fn cancel_while_picture_and_sound_are_joined() {
    let e = env("2026.12.12");
    std::fs::create_dir_all(e.at("videos")).unwrap();
    std::fs::write(e.at("videos/hold-join"), "").unwrap();
    assert_eq!(e.ask("good_video1").await.0, StatusCode::ACCEPTED);
    assert_eq!(e.until("joining").await["phase"], json!("joining"));
    e.call("POST", "/api/youtube/cancel", json!({})).await;
    assert_eq!(e.job().await, Value::Null);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(e.in_videos(), [".part-good_video1"], "still in use");
    assert!(e.state.youtube.turn.try_lock().is_err());
    let next = async {
        assert_eq!(e.ask("small_video").await.0, StatusCode::ACCEPTED);
        assert_eq!(e.in_videos().iter().filter(|n| n.contains("good_video1")).count(), 0, "gone before the next one");
        e.until("done").await
    };
    let release = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        std::fs::remove_file(e.at("videos/hold-join")).unwrap();
    };
    let (job, ()) = tokio::join!(next, release);
    assert_eq!((&job["phase"], e.in_videos()), (&json!("done"), vec!["small_video".to_string()]), "{job}");
}

#[tokio::test]
async fn cancel_while_it_is_added_adds_nothing() {
    let e = env("2026.12.12");
    let stop_there = async |id: &str| {
        std::fs::write(e.at("videos/hold-add"), "").unwrap();
        assert_eq!(e.ask(id).await.0, StatusCode::ACCEPTED);
        while !std::fs::read_dir(e.at("videos").join(id)).is_ok_and(|mut d| d.next().is_some()) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        e.call("POST", "/api/youtube/cancel", json!({})).await;
        assert_eq!(e.job().await, Value::Null);
        std::fs::remove_file(e.at("videos/hold-add")).unwrap();
        drop(e.state.youtube.turn.lock().await);
        assert_eq!(e.job().await, Value::Null);
    };
    std::fs::create_dir_all(e.at("videos")).unwrap();
    stop_there("good_video1").await;
    assert_eq!((e.in_videos(), e.state.db.media.list().unwrap().len()), (vec![], 0));
    // One that was there before stays, with its place in the library.
    assert_eq!(e.download("good_video1").await["phase"], json!("done"));
    stop_there("good_video1").await;
    assert_eq!((e.in_videos(), e.state.db.media.list().unwrap().len()), (vec!["good_video1".to_string()], 1));
}

#[tokio::test]
async fn putting_away_an_old_message_stops_nothing_new() {
    let e = env("2026.12.12");
    let old = e.download("private_vid").await;
    let (_, said) = e.ask("slow_video_").await;
    let new: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(e.until("downloading").await["id"], new["id"]);
    assert_ne!(old["id"], new["id"]);
    e.call("POST", "/api/youtube/cancel", json!({ "id": old["id"] })).await;
    assert_eq!(e.job().await["phase"], json!("downloading"));
    e.call("POST", "/api/youtube/cancel", json!({ "id": new["id"] })).await;
    assert_eq!(e.job().await, Value::Null);
}

#[tokio::test]
async fn what_is_asked_is_checked_first() {
    let e = env("2026.12.12");
    for (link, code) in [("https://vimeo.com/1", "bad_link"), ("--exec=x", "bad_link"), ("https://www.youtube.com/@church", "no_video")] {
        assert_eq!(e.call("POST", "/api/youtube", json!({ "link": link })).await, (StatusCode::BAD_REQUEST, code.into()));
    }
    assert!(e.calls().is_empty());
    std::fs::remove_file(e.at("bin/yt-dlp")).unwrap();
    assert_eq!(e.ask("good_video1").await, (StatusCode::CONFLICT, "no_program".into()));

    let e = env("2026.07.04");
    let job = e.download("good_video1").await;
    assert_eq!((&job["error"], &job["detail"]), (&json!("too_old"), &json!("2026.07.04")));
    assert_eq!(e.calls().len(), 1);
    let about: Value = serde_json::from_str(&e.call("GET", "/api/youtube/program", Value::Null).await.1).unwrap();
    assert_eq!((&about["found"]["version"], &about["found"]["old"], &about["found"]["runtime"]), (&json!("2026.07.04"), &json!(true), &json!(true)));
    assert_eq!(e.calls().len(), 1, "the version of a file that hasn't changed is known");
}

#[test]
fn the_words_of_yt_dlp() {
    for (said, code) in [
        ("ERROR: [youtube] a: Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication.", "bot"),
        ("ERROR: [youtube] a: Video unavailable. The uploader has not made this video available in your country", "region"),
        ("ERROR: [youtube] a: Join this channel to get access to members-only content like this video", "members"),
        ("ERROR: [youtube] a: Premieres in 3 days", "live"),
        ("ERROR: [youtube] a: Requested format is not available. Use --list-formats for a list of available formats", "outdated"),
        ("ERROR: Unable to download webpage: The read operation timed out", "slow"),
        ("ERROR: unable to write data: [WinError 112] There is not enough space on the disk", "disk_full"),
    ] {
        assert_eq!(explain(said), code, "{said}");
    }
    assert_eq!(last_error("WARNING: x\nERROR: [youtube] a-b: One: two\n\n").as_deref(), Some("One: two"));
    assert_eq!(last_error("ERROR: unable to write"), Some("unable to write".into()));
    assert_eq!(last_error("Traceback"), None);
    assert_eq!(progress_line(b"OW 137 1024 NA 2048.5"), Some(("137".into(), 1024, Some(2048))));
    assert_eq!(progress_line(b"OW 137 1024 4096 NA"), Some(("137".into(), 1024, Some(4096))));
    assert_eq!(progress_line(b"OW 137 NA NA NA"), None);
    assert_eq!(progress_line(b"[download] Destination: 137.mp4"), None);
}

#[tokio::test]
async fn all_a_program_prints_is_read_or_it_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("p");
    let mut said = Vec::new();
    // The words on stderr come between the two parts of the last line, which has no end.
    script(&at, "echo one; printf tw; sleep .2; echo x >&2; sleep .2; printf o; sleep .2; echo x >&2; sleep .2");
    process::run(&at, &[], dir.path(), Duration::from_secs(5), |l| Ok(said.push(l.to_vec()))).await.unwrap();
    assert_eq!(said, [b"one", b"two"]);
    script(&at, "exec yes 0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789");
    let endless = process::run(&at, &[], dir.path(), Duration::from_secs(60), |_| Ok(())).await;
    assert_eq!(endless, Err(process::Trouble::Stopped("failed")));
}

// --- Getting the programs ---

/// A stand-in for GitHub: what it has, by path. Says how often each was asked for.
async fn github(files: Vec<(String, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    let app = Router::new().fallback(move |uri: axum::http::Uri| async move {
        log.lock().unwrap().push(uri.path().to_string());
        match files.iter().find(|(p, _)| p == uri.path()) {
            Some((_, b)) if b.starts_with(b"to ") => {
                let to = String::from_utf8_lossy(&b[3..]).into_owned();
                (StatusCode::FOUND, [("location", to)]).into_response()
            }
            Some((_, b)) => b.clone().into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    });
    use axum::response::IntoResponse;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, asked)
}

fn sum(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

#[tokio::test]
async fn programs_are_checked_before_they_are_run_or_kept() {
    if program::megabytes().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let ran = dir.path().join("ran");
    let program = |says: &str| format!("#!/bin/sh\necho x >> '{}'\necho {says}\n", ran.display()).into_bytes();
    let (ytdlp, qjs) = (program("2026.12.12"), program("42"));
    let (asset, js) = program::asset_names().unwrap();
    let release = "/yt-dlp/yt-dlp/releases/download/2026.12.12";
    let files = |ytdlp: &[u8], sums: String, js_file: &[u8]| {
        vec![
            ("/repos/yt-dlp/yt-dlp/releases/latest".to_string(), br#"{"tag_name":"2026.12.12","assets":[]}"#.to_vec()),
            (format!("{release}/SHA2-256SUMS"), sums.into_bytes()),
            (format!("{release}/{asset}"), ytdlp.to_vec()),
            (format!("/quickjs-ng/quickjs/releases/download/v0.19.0/{js}"), js_file.to_vec()),
        ]
    };
    let good = format!("{}  yt-dlp\n{}  {asset}\n", "0".repeat(64), sum(&ytdlp));
    let home = |n: &str| dir.path().join(n);
    let here = |home: PathBuf| Programs::only(home, dir.path().join("none"), vec![]);
    let kept = |home: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(home).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };

    // Not what the checksum says, no checksum, a page instead of an answer, a file from elsewhere.
    let elsewhere = b"to http://127.0.0.1:9/yt-dlp".to_vec();
    for (i, (list, why)) in [
        (files(b"#!/bin/sh\nevil", good.clone(), &qjs), "bad_checksum"),
        (files(&ytdlp, String::new(), &qjs), "bad_answer"),
        (files(&ytdlp, format!("zz  {asset}"), &qjs), "bad_answer"),
        (files(&elsewhere, good.clone(), &qjs), "bad_answer"),
        (vec![("/repos/yt-dlp/yt-dlp/releases/latest".into(), b"<html>Sign in to the Wi-Fi".to_vec())], "bad_answer"),
        (vec![("/repos/yt-dlp/yt-dlp/releases/latest".into(), br#"{"tag_name":"../../x"}"#.to_vec())], "bad_answer"),
    ]
    .into_iter()
    .enumerate()
    {
        let (url, _) = github(list).await;
        let at = home(&format!("bad{i}"));
        assert_eq!(here(at.clone()).get(&Source::at(&url, &sum(&qjs)), &mut |_, _| {}).await, Err(why), "{i}");
        assert!(kept(&at).is_empty() && !ran.exists(), "{i}: nothing kept, nothing run");
    }

    // The runtime isn't the one we know: yt-dlp is there, the runtime isn't.
    let (url, _) = github(files(&ytdlp, good.clone(), b"#!/bin/sh\nevil")).await;
    let at = home("half");
    assert_eq!(here(at.clone()).get(&Source::at(&url, &sum(&qjs)), &mut |_, _| {}).await, Err("bad_checksum"));
    assert_eq!(kept(&at), ["yt-dlp"]);

    // Good; again: only the list is looked at. Then a new one, and one that doesn't run.
    let (url, asked) = github(files(&ytdlp, good.clone(), &qjs)).await;
    let at = home("good");
    let programs = here(at.clone());
    let mut most = 0;
    assert_eq!(programs.get(&Source::at(&url, &sum(&qjs)), &mut |got, _| most = most.max(got)).await, Ok(()));
    assert_eq!((kept(&at), most), (vec!["qjs".to_string(), "yt-dlp".to_string()], ytdlp.len() as u64));
    assert_eq!(programs.version(&programs.ytdlp().unwrap()).await.as_deref(), Some("2026.12.12"));
    assert_eq!(programs.runtimes(), [format!("quickjs:{}", at.join("qjs").display())]);
    assert_eq!(programs.get(&Source::at(&url, &sum(&qjs)), &mut |_, _| {}).await, Ok(()));
    assert_eq!(asked.lock().unwrap().len(), 4 + 2);

    let broken = b"#!/bin/sh\nexit 1\n".to_vec();
    let (url, _) = github(files(&broken, format!("{}  {asset}", sum(&broken)), &qjs)).await;
    assert_eq!(programs.get(&Source::at(&url, &sum(&qjs)), &mut |_, _| {}).await, Err("cannot_run"));
    assert_eq!(std::fs::read(at.join("yt-dlp")).unwrap(), ytdlp, "the one that works stays");
    assert_eq!(kept(&at), ["qjs", "yt-dlp"]);
    assert_eq!(here(home("x")).get(&Source::at("http://127.0.0.1:9", ""), &mut |_, _| {}).await, Err("offline"));
}
