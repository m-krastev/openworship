//! Small pictures of the videos in the media library, for the Media tab's list.
//!
//! Made by the mpv that is already there: a short run of its own that writes one frame, a tenth
//! into the film, without a window or sound (about 0.2 s of one processor core here for a 1080p
//! film). The church laptop has two cores, so only one is made at a time, at low priority, only
//! when a list asks for it, and never while a video plays: one that starts meanwhile stops it.
//! Kept in the user's cache folder under a name for the film as it is now (path, size, time).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use crate::mpv::MpvController;
use crate::sync::Mutex;

/// Fits this box: the list draws it 48 pixels wide, on a sharp screen 96.
const BOX: (u32, u32) = (160, 90);
/// The first start of mpv on an old laptop, with a virus scanner looking at it, takes seconds.
const LIMIT: Duration = Duration::from_secs(20);

static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Each list asks for one at a time, so more than this many aren't lists: they are sent away.
static WAITING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(16);

/// What went wrong with a film, added up until OpenWorship is started again. With `GIVE_UP` or
/// more it isn't tried any more: an old laptop must not start mpv for it again and again.
static TROUBLE: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);
const GIVE_UP: u32 = 4;
/// mpv ran to its end and there is no picture in the film (damaged, only sound).
const NO_PICTURE: u32 = GIVE_UP;
/// mpv took too long (its first start, a slow USB stick): one more try.
const TOO_LONG: u32 = 2;
/// A file could not be opened or written (a virus scanner or a copying program holds it).
const BUSY: u32 = 1;

#[derive(Debug, PartialEq)]
pub enum Thumb {
    Ready(PathBuf),
    /// There is none, and asking again won't help.
    Without,
    /// A video is playing, or it didn't work this time: ask again in a while.
    Later,
}

/// (Not "videos": on Windows that is the folder of the videos from YouTube, src/youtube.)
pub fn cache_dir() -> PathBuf {
    crate::pictures::cache_dir().with_file_name("video-pictures")
}

/// The picture of `film`, named `key` in `dir`: the one made before, or a new one.
pub async fn get(mpv: &MpvController, film: &Path, key: &str, dir: &Path) -> Thumb {
    get_within(LIMIT, mpv, film, key, dir).await
}

async fn get_within(limit: Duration, mpv: &MpvController, film: &Path, key: &str, dir: &Path) -> Thumb {
    let done = dir.join(format!("{key}.jpg"));
    let known = || {
        if done.is_file() {
            return Some(Thumb::Ready(done.clone()));
        }
        if TROUBLE.lock().unwrap().as_ref().and_then(|t| t.get(key)).is_some_and(|n| *n >= GIVE_UP) {
            return Some(Thumb::Without);
        }
        mpv.is_playing_video().then_some(Thumb::Later)
    };
    if let Some(t) = known() {
        return t;
    }
    let Some(binary) = mpv.binary() else { return Thumb::Without };
    let Ok(_place) = WAITING.try_acquire() else { return Thumb::Later };
    let _turn = ONE_AT_A_TIME.lock().await;
    // Another list may have asked for it meanwhile, or a video started.
    if let Some(t) = known() {
        return t;
    }
    let out = dir.join(format!("{key}-{}.tmp", std::process::id()));
    let thumb = match make(limit, mpv, binary, film, &out, &done).await {
        Ok(true) => Thumb::Ready(done.clone()),
        Ok(false) => Thumb::Later,
        Err((trouble, e)) => {
            tracing::debug!("No picture of {}: {e}", film.display());
            let mut all = TROUBLE.lock().unwrap();
            let sum = all.get_or_insert_default().entry(key.to_string()).or_default();
            *sum += trouble;
            if *sum >= GIVE_UP { Thumb::Without } else { Thumb::Later }
        }
    };
    let _ = std::fs::remove_dir_all(&out);
    thumb
}

/// False: stopped because a video started to play.
async fn make(limit: Duration, mpv: &MpvController, binary: &Path, film: &Path, out: &Path, done: &Path) -> Result<bool, (u32, String)> {
    let busy = |e: std::io::Error| (BUSY, e.to_string());
    std::fs::create_dir_all(out).map_err(busy)?;
    // mpv doesn't say why it has no picture. A film that can't be read now is not a damaged one;
    // kept open, nobody can lock it before mpv is done.
    let _readable = std::fs::File::open(film).map_err(busy)?;
    let mut child = command(binary, film, out).kill_on_drop(true).spawn().map_err(busy)?;
    let a_video_plays = async {
        while !mpv.is_playing_video() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let stopped = tokio::select! {
        status = child.wait() => {
            status.map_err(busy)?;
            None
        }
        _ = a_video_plays => Some(Ok(false)),
        _ = tokio::time::sleep(limit) => Some(Err((TOO_LONG, "mpv took too long".into()))),
    };
    if let Some(why) = stopped {
        let _ = child.kill().await;
        return why;
    }
    let (made, done) = (out.join("00000001.jpg"), done.to_path_buf());
    if !made.is_file() {
        return Err((NO_PICTURE, "mpv found none in it".into()));
    }
    // A virus scanner may be looking at the new file: that takes a moment, off the async threads.
    match tokio::task::spawn_blocking(move || crate::atomic::rename_retrying(&made, &done)).await {
        Ok(renamed) => renamed.map(|()| true).map_err(busy),
        Err(e) => Err((BUSY, e.to_string())),
    }
}

fn command(binary: &Path, film: &Path, out: &Path) -> Command {
    let (w, h) = BOX;
    #[cfg(unix)]
    let mut cmd = {
        let mut c = Command::new("nice");
        c.args(["-n", "15"]).arg(binary);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new(binary);
        c.creation_flags(0x0800_0000 | 0x4000); // CREATE_NO_WINDOW, BELOW_NORMAL_PRIORITY_CLASS
        c
    };
    cmd.args(["--no-config", "--no-terminal", "--vo=image", "--vo-image-format=jpg", "--vo-image-jpeg-quality=80"])
        .arg(format!("--vo-image-outdir={}", out.display()))
        // From the nearest key frame: anything else has to decode up to ten seconds of film.
        .args(["--frames=1", "--start=10%", "--hr-seek=no", "--hwdec=no", "--vd-lavc-threads=1", "--cache=no"])
        .args(["--no-audio", "--ao=null", "--sub=no", "--osd-level=0", "--load-scripts=no", "--ytdl=no", "--autoload-files=no"])
        .arg(format!("--vf=lavfi=[scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2]"))
        // A full path never looks like an option.
        .arg(std::path::absolute(film).unwrap_or_else(|_| film.to_path_buf()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;

    /// A stand-in mpv that notes each run and writes a "frame" where the real one would.
    fn stand_in(dir: &Path, script: &str) -> Arc<MpvController> {
        let bin = dir.join("mpv");
        let text = format!(
            "#!/bin/sh\necho run >> '{0}/runs'\nfor a; do case \"$a\" in --vo-image-outdir=*) out=${{a#*=}};; esac; done\n{script}\n",
            dir.display()
        );
        std::fs::write(&bin, text).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        MpvController::with_binary(&bin)
    }

    const PICTURE: &str = "echo jpg > \"$out/00000001.jpg\"";

    fn film(dir: &Path) -> PathBuf {
        let film = dir.join("a.mp4");
        std::fs::write(&film, "film").unwrap();
        film
    }

    fn runs(dir: &Path) -> usize {
        std::fs::read_to_string(dir.join("runs")).unwrap_or_default().lines().count()
    }

    #[tokio::test]
    async fn a_picture_is_made_once() {
        let dir = tempfile::tempdir().unwrap();
        let mpv = stand_in(dir.path(), PICTURE);
        let (film, cache) = (film(dir.path()), dir.path().join("cache"));
        let done = Thumb::Ready(cache.join("once.jpg"));
        // Two lists at the same time.
        let (a, b) = tokio::join!(get(&mpv, &film, "once", &cache), get(&mpv, &film, "once", &cache));
        assert_eq!((&a, &b), (&done, &done));
        assert_eq!(get(&mpv, &film, "once", &cache).await, done);
        assert_eq!(runs(dir.path()), 1);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 1, "nothing else is left behind");
        // On Windows the cache and the app-data folder are one.
        assert_ne!(cache_dir().file_name(), crate::pictures::service_dir("videos").file_name());
    }

    #[tokio::test]
    async fn a_film_without_a_picture_is_tried_once() {
        let dir = tempfile::tempdir().unwrap();
        let mpv = stand_in(dir.path(), "exit 2");
        let film = film(dir.path());
        for _ in 0..3 {
            assert_eq!(get(&mpv, &film, "without", &dir.path().join("cache")).await, Thumb::Without);
        }
        assert_eq!(runs(dir.path()), 1);
    }

    #[tokio::test]
    async fn a_film_that_is_held_gets_another_chance() {
        let dir = tempfile::tempdir().unwrap();
        let (film, cache) = (film(dir.path()), dir.path().join("cache"));
        // It can't be read for a moment: mpv isn't even started.
        let mpv = stand_in(dir.path(), PICTURE);
        let aside = dir.path().join("aside");
        std::fs::rename(&film, &aside).unwrap();
        assert_eq!(get(&mpv, &film, "held", &cache).await, Thumb::Later);
        assert_eq!(runs(dir.path()), 0);
        std::fs::rename(&aside, &film).unwrap();
        assert_eq!(get(&mpv, &film, "held", &cache).await, Thumb::Ready(cache.join("held.jpg")));
        // The new picture can't be put in its place (a folder is in the way): tried again, not for ever.
        std::fs::create_dir_all(cache.join("blocked.jpg/x")).unwrap();
        for _ in 1..GIVE_UP {
            assert_eq!(get(&mpv, &film, "blocked", &cache).await, Thumb::Later);
        }
        assert_eq!(get(&mpv, &film, "blocked", &cache).await, Thumb::Without);
        let before = runs(dir.path());
        assert_eq!(get(&mpv, &film, "blocked", &cache).await, Thumb::Without);
        assert_eq!(runs(dir.path()), before);
    }

    #[tokio::test]
    async fn a_film_mpv_hangs_on_is_tried_twice() {
        let dir = tempfile::tempdir().unwrap();
        let mpv = stand_in(dir.path(), "exec sleep 600");
        let film = film(dir.path());
        let cache = dir.path().join("cache");
        for expected in [Thumb::Later, Thumb::Without, Thumb::Without] {
            assert_eq!(get_within(Duration::from_secs(1), &mpv, &film, "hangs", &cache).await, expected);
        }
        assert_eq!(runs(dir.path()), 2);
    }

    #[tokio::test]
    async fn a_playing_video_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let mpv = stand_in(dir.path(), "sleep 30");
        let (film, cache) = (film(dir.path()), dir.path().join("cache"));
        // It starts while a picture is being made: that is stopped at once...
        let play = async {
            while runs(dir.path()) == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            mpv.pretend_playing(true, false);
            std::time::Instant::now()
        };
        let (thumb, t) = tokio::join!(get(&mpv, &film, "later", &cache), play);
        assert_eq!(thumb, Thumb::Later);
        assert!(t.elapsed() < Duration::from_secs(5));
        // ...and none is begun while it plays. Music doesn't matter.
        assert_eq!(get(&mpv, &film, "later", &cache).await, Thumb::Later);
        assert_eq!(runs(dir.path()), 1);
        mpv.pretend_playing(true, true);
        std::fs::write(dir.path().join("mpv"), "#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(get(&mpv, &film, "later", &cache).await, Thumb::Without);
    }
}
