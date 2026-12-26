//! Small pictures of the videos in the media library, for the Media tab's list.
//!
//! Made by the mpv that is already there: a short run of its own that writes one frame, a tenth
//! into the film, without a window or sound (about 0.2 s of one processor core here for a 1080p
//! film). The church laptop has two cores, so only one is made at a time, at low priority, only
//! when a list asks for it, and never while a video plays: one that starts meanwhile stops it.
//! Kept in the user's cache folder under a name for the film as it is now (path, size, time).

use std::collections::HashSet;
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
/// Films mpv gives no picture of (damaged, only sound), until OpenWorship is started again.
static NO_PICTURE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

#[derive(Debug, PartialEq)]
pub enum Thumb {
    Ready(PathBuf),
    /// There is none, and asking again won't help.
    Without,
    /// A video is playing: ask again after it.
    Later,
}

/// (Not "videos": on Windows that is the folder of the videos from YouTube, src/youtube.)
pub fn cache_dir() -> PathBuf {
    crate::pictures::cache_dir().with_file_name("video-pictures")
}

/// The picture of `film`, named `key` in `dir`: the one made before, or a new one.
pub async fn get(mpv: &MpvController, film: &Path, key: &str, dir: &Path) -> Thumb {
    let done = dir.join(format!("{key}.jpg"));
    let known = || {
        if done.is_file() {
            return Some(Thumb::Ready(done.clone()));
        }
        NO_PICTURE.lock().unwrap().as_ref().is_some_and(|n| n.contains(key)).then_some(Thumb::Without)
    };
    if let Some(t) = known() {
        return t;
    }
    let Some(binary) = mpv.binary() else { return Thumb::Without };
    let _turn = ONE_AT_A_TIME.lock().await;
    // Another list may have asked for it meanwhile.
    if let Some(t) = known() {
        return t;
    }
    if mpv.is_playing_video() {
        return Thumb::Later;
    }
    let out = dir.join(format!("{key}-{}.tmp", std::process::id()));
    let made = make(mpv, binary, film, &out).await;
    let thumb = match made {
        Ok(true) if std::fs::rename(out.join("00000001.jpg"), &done).is_ok() => Thumb::Ready(done.clone()),
        Ok(false) => Thumb::Later,
        other => {
            if let Err(e) = other {
                tracing::debug!("No picture of {}: {e:#}", film.display());
            }
            NO_PICTURE.lock().unwrap().get_or_insert_default().insert(key.to_string());
            Thumb::Without
        }
    };
    let _ = std::fs::remove_dir_all(&out);
    thumb
}

/// False: stopped because a video started to play.
async fn make(mpv: &MpvController, binary: &Path, film: &Path, out: &Path) -> anyhow::Result<bool> {
    std::fs::create_dir_all(out)?;
    let mut child = command(binary, film, out).kill_on_drop(true).spawn()?;
    let a_video_plays = async {
        while !mpv.is_playing_video() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let ended = tokio::select! {
        status = child.wait() => {
            status?;
            return Ok(true);
        }
        _ = a_video_plays => Ok(false),
        _ = tokio::time::sleep(LIMIT) => Err(anyhow::anyhow!("mpv took too long")),
    };
    let _ = child.kill().await;
    ended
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

    fn runs(dir: &Path) -> usize {
        std::fs::read_to_string(dir.join("runs")).unwrap_or_default().lines().count()
    }

    #[tokio::test]
    async fn a_picture_is_made_once() {
        let dir = tempfile::tempdir().unwrap();
        let mpv = stand_in(dir.path(), "echo jpg > \"$out/00000001.jpg\"");
        let (film, cache) = (dir.path().join("a.mp4"), dir.path().join("cache"));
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
        for _ in 0..2 {
            assert_eq!(get(&mpv, &dir.path().join("a.mp4"), "without", &dir.path().join("cache")).await, Thumb::Without);
        }
        assert_eq!(runs(dir.path()), 1);
    }

    #[tokio::test]
    async fn a_playing_video_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let mpv = stand_in(dir.path(), "sleep 30");
        let (film, cache) = (dir.path().join("a.mp4"), dir.path().join("cache"));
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
