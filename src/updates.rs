//! "A new version is available": what GitHub says the latest release of OpenWorship is.
//!
//! Only the console on this computer asks for it: by itself (POST /api/updates/check, at most one
//! request to GitHub a day, unless Settings > General says no) or with the button in Help > About.
//! OpenWorship never downloads or installs anything: the console shows the version and its notes
//! as plain text and opens our own download page. GitHub is told the program's name and version
//! (User-Agent) and nothing else.
//!
//! The answer is somebody else's: it is limited in size and time, only the fields below are read,
//! and no address in it is used. What was found, when to ask again and the version the operator
//! hid are in `updates.json` in the app's own folder: they belong to this computer.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::AppState;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST_URL: &str = "https://api.github.com/repos/m-krastev/openworship/releases/latest";
/// The whole request, so a slow network ends in "no answer" and not in a console that waits.
const TIMEOUT: Duration = Duration::from_secs(10);
/// A release with its list of files is about 15 kB.
const MAX_ANSWER: usize = 512 * 1024;
const MAX_NOTES: usize = 20_000;
const DAY: i64 = 24 * 60 * 60;
/// After a check that did not reach GitHub (the laptop is not on the Wi-Fi yet).
const OFFLINE_PAUSE: i64 = 60 * 60;
/// The button pressed again (or right after the automatic check) shows the answer it just got.
const FRESH: i64 = 60;

/// One check at a time: a second console waits for the first one's answer.
static CHECKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Major, minor, patch: compared as numbers, so 0.3.10 is newer than 0.3.9. `None` for anything
/// else ("0.4.0-beta.1" is not offered to a church).
fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.').map(|p| {
        let digits = !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| p.parse().ok()).flatten()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Release {
    version: String,
    notes: String,
}

/// What updates.json holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    /// Unix time of the last answer from GitHub.
    answered_at: i64,
    /// Unix time before which the automatic check does not ask.
    next_check: i64,
    latest: Option<Release>,
    /// The version whose notice the operator hid.
    dismissed: String,
}

impl Stored {
    fn read(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, path: &Path) {
        let done = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::atomic::write(path, &serde_json::to_vec_pretty(self).unwrap_or_default()));
        if let Err(e) = done {
            tracing::warn!("{}: {e}", path.display());
        }
    }

    /// Due, or put off further than we ever do (the computer's clock was set back).
    fn due(&self, now: i64) -> bool {
        now >= self.next_check || self.next_check > now + DAY
    }

    fn answer(&self, now: i64) -> Value {
        let newer = self.latest.as_ref().filter(|r| parse_version(&r.version) > parse_version(CURRENT));
        json!({
            "current": CURRENT,
            "latest": newer,
            "dismissed": newer.is_some_and(|r| r.version == self.dismissed),
            "next_check_secs": (self.next_check - now).clamp(0, DAY),
        })
    }
}

/// Why there is no answer; the console has the words.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Failed {
    /// GitHub was not reached.
    Offline,
    /// No answer in time.
    Slow,
    /// Too many requests from this network's address.
    Limited,
    /// An answer we can't use.
    Strange,
}

impl Failed {
    fn code(self) -> &'static str {
        match self {
            Failed::Offline => "offline",
            Failed::Slow => "slow",
            Failed::Limited => "rate_limited",
            Failed::Strange => "bad_answer",
        }
    }
}

impl From<reqwest::Error> for Failed {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() {
            Failed::Offline
        } else if e.is_timeout() {
            Failed::Slow
        } else {
            Failed::Strange
        }
    }
}

/// The fields of GitHub's answer that are read. The addresses in it are not.
#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
}

/// `Ok(None)`: a proper answer, but not a version to offer.
fn read_answer(body: &[u8]) -> Result<Option<Release>, Failed> {
    let r: GithubRelease = serde_json::from_slice(body).map_err(|_| Failed::Strange)?;
    let Some((major, minor, patch)) = parse_version(&r.tag_name).filter(|_| !r.draft && !r.prerelease) else {
        return Ok(None);
    };
    let notes = r.body.unwrap_or_default().chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_NOTES).collect();
    Ok(Some(Release { version: format!("{major}.{minor}.{patch}"), notes }))
}

async fn ask(url: &str, timeout: Duration) -> Result<Option<Release>, Failed> {
    let client = reqwest::Client::builder()
        .user_agent(format!("OpenWorship/{CURRENT}"))
        .timeout(timeout)
        // A renamed repository answers with a redirect; only ever to the same place.
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let from = a.previous().first().map(|u| u.origin());
            if a.previous().len() <= 3 && from == Some(a.url().origin()) { a.follow() } else { a.stop() }
        }))
        .build()
        .map_err(|_| Failed::Strange)?;
    let mut resp = client.get(url).header(reqwest::header::ACCEPT, "application/vnd.github+json").send().await?;
    match resp.status().as_u16() {
        200 => {}
        403 | 429 => return Err(Failed::Limited),
        _ => return Err(Failed::Strange),
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if body.len() + chunk.len() > MAX_ANSWER {
            return Err(Failed::Strange);
        }
        body.extend_from_slice(&chunk);
    }
    read_answer(&body)
}

/// Where the answers come from and where they are kept.
struct Updates {
    url: String,
    file: PathBuf,
    timeout: Duration,
}

impl Updates {
    /// `None` without a folder of our own (and in unit tests, which never reach the network).
    /// OPENWORSHIP_UPDATES_URL: another server than GitHub, for the browser tests.
    fn here() -> Option<Self> {
        let url = std::env::var("OPENWORSHIP_UPDATES_URL").ok().filter(|u| !u.is_empty());
        if cfg!(test) && url.is_none() {
            return None;
        }
        let file = crate::auth::app_data_dir()?.join("updates.json");
        Some(Self { url: url.unwrap_or_else(|| LATEST_URL.into()), file, timeout: TIMEOUT })
    }

    /// On a thread of its own: a busy file is tried again for a while (src/atomic.rs).
    async fn save(&self, s: &Stored) {
        let (s, file) = (s.clone(), self.file.clone());
        let _ = tokio::task::spawn_blocking(move || s.write(&file)).await;
    }

    /// Ask, if it is time to (`by_hand`: the button, which always asks), and say what is known.
    async fn check(&self, by_hand: bool, now: i64) -> Result<Value, Failed> {
        let _one = CHECKING.lock().await;
        let mut s = Stored::read(&self.file);
        let just_answered = (s.answered_at..s.answered_at + FRESH).contains(&now);
        if just_answered || (!by_hand && !s.due(now)) {
            return Ok(s.answer(now));
        }
        // Noted before asking: however this ends, the next automatic check is a day away.
        s.next_check = now + DAY;
        self.save(&s).await;
        match ask(&self.url, self.timeout).await {
            Ok(latest) => {
                s.answered_at = now;
                s.latest = latest;
            }
            Err(why) => {
                tracing::debug!("No answer about new versions: {}", why.code());
                if why == Failed::Offline {
                    s.next_check = now + OFFLINE_PAUSE;
                }
                self.save(&s).await;
                return if by_hand { Err(why) } else { Ok(s.answer(now)) };
            }
        }
        self.save(&s).await;
        Ok(s.answer(now))
    }

    async fn dismiss(&self, version: &str) {
        let _one = CHECKING.lock().await;
        let mut s = Stored::read(&self.file);
        // As `check` names it: without the tag's "v".
        s.dismissed = version.trim().trim_start_matches('v').to_string();
        self.save(&s).await;
    }
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/updates/check", post(check))
        .route("/api/updates/dismiss", post(dismiss))
}

#[derive(Deserialize)]
struct CheckReq {
    /// The button in Help > About.
    #[serde(default)]
    by_hand: bool,
}

async fn check(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<CheckReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    crate::api::local_only(&peer)?;
    if !req.by_hand && !state.get_settings().check_updates {
        return Ok(Json(Stored { next_check: i64::MAX, ..Stored::default() }.answer(0)));
    }
    let Some(updates) = Updates::here() else {
        return Err((StatusCode::BAD_GATEWAY, Failed::Offline.code().into()));
    };
    // As a task: a console that is reloaded meanwhile doesn't lose the day's answer.
    let checked = tokio::spawn(async move { updates.check(req.by_hand, chrono::Utc::now().timestamp()).await }).await;
    checked.unwrap_or(Err(Failed::Strange)).map(Json).map_err(|e| (StatusCode::BAD_GATEWAY, e.code().into()))
}

#[derive(Deserialize)]
struct DismissReq {
    version: String,
}

async fn dismiss(ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(req): Json<DismissReq>) -> Result<StatusCode, (StatusCode, String)> {
    crate::api::local_only(&peer)?;
    if parse_version(&req.version).is_none() {
        return Err((StatusCode::BAD_REQUEST, "not a version".into()));
    }
    if let Some(updates) = Updates::here() {
        updates.dismiss(&req.version).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const NOW: i64 = 1_800_000_000;

    /// A stand-in for GitHub on this computer: every request gets `answer` as it is (none: the
    /// request hangs), and is noted.
    async fn fake(answer: Option<Vec<u8>>) -> (Updates, Arc<Mutex<Vec<String>>>, tempfile::TempDir) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/latest", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        tokio::spawn(async move {
            let mut hanging = Vec::new();
            while let Ok((mut c, _)) = listener.accept().await {
                let mut buf = vec![0; 8192];
                let n = c.read(&mut buf).await.unwrap_or(0);
                log.lock().unwrap().push(String::from_utf8_lossy(&buf[..n]).to_lowercase());
                match &answer {
                    Some(a) => drop(c.write_all(a).await),
                    None => hanging.push(c),
                }
            }
        });
        let dir = tempfile::tempdir().unwrap();
        (Updates { url, file: dir.path().join("updates.json"), timeout: Duration::from_millis(400) }, seen, dir)
    }

    fn http(status: &str, body: &str) -> Option<Vec<u8>> {
        Some(format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).into_bytes())
    }

    fn release(tag: &str) -> String {
        json!({ "tag_name": tag, "draft": false, "prerelease": false, "body": "## English\r\n\r\n- <b>New</b>\u{1b}", "html_url": "https://example.com/" }).to_string()
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(parse_version("v0.3.10") > parse_version("0.3.9"));
        assert!(parse_version("1.0.0") > parse_version("0.99.99"));
        assert_eq!(parse_version("v0.3.3"), parse_version("0.3.3"));
        for bad in ["", "v", "1.2", "1.2.3.4", "1.2.3-beta.1", "1.2.x", "1..3", "-1.2.3", "+1.2.3", " 1.2.3", "vv1.2.3", "1.2.99999999999"] {
            assert_eq!(parse_version(bad), None, "{bad:?}");
        }
        assert!(parse_version(CURRENT).is_some());
    }

    #[test]
    fn drafts_and_trial_versions_are_not_offered() {
        let answer = |extra: Value| {
            let mut v = json!({ "tag_name": "v99.0.0", "body": null });
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            read_answer(v.to_string().as_bytes())
        };
        assert_eq!(answer(json!({})), Ok(Some(Release { version: "99.0.0".into(), notes: String::new() })));
        assert_eq!(answer(json!({ "draft": true })), Ok(None));
        assert_eq!(answer(json!({ "prerelease": true })), Ok(None));
        assert_eq!(answer(json!({ "tag_name": "v99.0.0-rc1" })), Ok(None));
        assert_eq!(answer(json!({ "tag_name": 7 })), Err(Failed::Strange));
        assert_eq!(read_answer(b"<html>Log in to the Wi-Fi</html>"), Err(Failed::Strange));
        let long = json!({ "tag_name": "v99.0.0", "body": "ж".repeat(MAX_NOTES + 5) }).to_string();
        assert_eq!(read_answer(long.as_bytes()).unwrap().unwrap().notes.chars().count(), MAX_NOTES);
    }

    #[tokio::test]
    async fn asks_once_a_day_and_says_only_name_and_version() {
        let (u, seen, _dir) = fake(http("200 OK", &release("v99.0.1"))).await;
        let v = u.check(false, NOW).await.unwrap();
        assert_eq!(v["latest"], json!({ "version": "99.0.1", "notes": "## English\n\n- <b>New</b>" }), "no address, no control characters");
        assert_eq!((&v["current"], &v["dismissed"], &v["next_check_secs"]), (&json!(CURRENT), &json!(false), &json!(DAY)));
        // Again, also after a restart (the file is all there is): known, without asking.
        for later in [1, FRESH + 1, DAY - 1] {
            assert_eq!(u.check(false, NOW + later).await.unwrap()["latest"]["version"], json!("99.0.1"));
        }
        assert_eq!(seen.lock().unwrap().len(), 1);
        u.check(false, NOW + DAY).await.unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);
        // The button asks at any time, but not twice in a row.
        u.check(true, NOW + DAY + FRESH).await.unwrap();
        u.check(true, NOW + DAY + FRESH + 1).await.unwrap();
        assert_eq!(seen.lock().unwrap().len(), 3);
        // The computer's clock was set back.
        u.check(false, NOW - 30 * DAY).await.unwrap();
        assert_eq!(seen.lock().unwrap().len(), 4);

        let request = seen.lock().unwrap()[0].clone();
        let mut lines: Vec<&str> = request.lines().filter(|l| !l.is_empty() && !l.starts_with("host: 127.0.0.1")).collect();
        lines.sort();
        let agent = format!("user-agent: openworship/{CURRENT}");
        assert_eq!(lines, ["accept: application/vnd.github+json", "get /latest http/1.1", &agent]);
    }

    #[tokio::test]
    async fn hiding_a_version_hides_only_that_one() {
        let (u, _, _dir) = fake(http("200 OK", &release("v99.0.1"))).await;
        u.check(false, NOW).await.unwrap();
        u.dismiss("99.0.1").await;
        assert_eq!(u.check(false, NOW + 1).await.unwrap()["dismissed"], json!(true));
        u.dismiss("v99.0.1").await;
        assert_eq!(u.check(false, NOW + 1).await.unwrap()["dismissed"], json!(true), "named as its tag");
        let (next, _, _dir2) = fake(http("200 OK", &release("v99.0.2"))).await;
        let next = Updates { file: u.file.clone(), ..next };
        let v = next.check(false, NOW + DAY).await.unwrap();
        assert_eq!((&v["latest"]["version"], &v["dismissed"]), (&json!("99.0.2"), &json!(false)));
    }

    #[tokio::test]
    async fn the_same_or_an_older_version_is_nothing_new() {
        for tag in [CURRENT, "v0.0.1"] {
            let (u, _, _dir) = fake(http("200 OK", &release(tag))).await;
            assert_eq!(u.check(true, NOW).await.unwrap()["latest"], Value::Null, "{tag}");
        }
    }

    #[tokio::test]
    async fn trouble_is_silent_unless_the_button_was_pressed() {
        let too_big = release(&"9".repeat(MAX_ANSWER));
        for (answer, why, wait) in [
            (http("403 Forbidden", "{}"), Failed::Limited, DAY),
            (http("429 Too Many Requests", "{}"), Failed::Limited, DAY),
            (http("404 Not Found", "{}"), Failed::Strange, DAY),
            (http("200 OK", "[]"), Failed::Strange, DAY),
            (http("200 OK", &too_big), Failed::Strange, DAY),
            (http("302 Found\r\nlocation: http://localhost:9/", ""), Failed::Strange, DAY),
            (Some(b"nonsense".to_vec()), Failed::Strange, DAY),
            (None, Failed::Slow, DAY),
        ] {
            let (u, _, _dir) = fake(answer).await;
            let quiet = u.check(false, NOW).await.unwrap();
            assert_eq!((&quiet["latest"], &quiet["next_check_secs"]), (&Value::Null, &json!(wait)), "{why:?}");
            assert_eq!(u.check(true, NOW + 1).await, Err(why));
        }
        // Not on the Wi-Fi yet: tried again within the day, and what was known stays.
        let (u, _, _dir) = fake(http("200 OK", &release("v99.0.1"))).await;
        u.check(false, NOW).await.unwrap();
        let gone = Updates { url: "http://127.0.0.1:9/".into(), ..u };
        let v = gone.check(false, NOW + DAY).await.unwrap();
        assert_eq!((&v["latest"]["version"], &v["next_check_secs"]), (&json!("99.0.1"), &json!(OFFLINE_PAUSE)));
        assert_eq!(gone.check(true, NOW + DAY + 1).await, Err(Failed::Offline));
    }
}
