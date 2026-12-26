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

    // A video in the middle, and music in the middle.
    let running = fade(5_000);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(e.volumes(), [40.0, 40.0, 100.0]);
    e.video().await;
    running.await.unwrap();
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
