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
        let app = crate::api::router(Arc::clone(&self.state)).layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
        let req = Request::builder().method(method).uri(uri).header("content-type", "application/json").body(Body::from(body.to_string()));
        let resp = app.oneshot(req.unwrap()).await.unwrap();
        let status = resp.status();
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn ask(&self, id: &str) -> (StatusCode, String) {
        self.call("POST", "/api/youtube", json!({ "link": format!("https://youtu.be/{id}?si=x") })).await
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
        let (status, said) = self.ask(id).await;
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
