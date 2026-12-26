//! Open the projector output (`/display`) as a borderless fullscreen window on a chosen monitor,
//! like OpenLP's display screen: a Chromium-family browser in app + kiosk mode, positioned on
//! that monitor. Edge ships with Windows, so this works out of the box on church PCs.

use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

fn candidates() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    // A specific browser for the projector window, e.g. Edge when Chrome is also installed.
    if let Some(p) = std::env::var_os("OPENWORSHIP_DISPLAY_BROWSER") {
        v.push(PathBuf::from(p));
    }
    if cfg!(target_os = "windows") {
        for base in [
            std::env::var("ProgramFiles(x86)").ok(),
            std::env::var("ProgramFiles").ok(),
            std::env::var("LOCALAPPDATA").ok(),
        ]
        .into_iter()
        .flatten()
        {
            v.push(PathBuf::from(&base).join("Microsoft\\Edge\\Application\\msedge.exe"));
            v.push(PathBuf::from(&base).join("Google\\Chrome\\Application\\chrome.exe"));
            v.push(PathBuf::from(&base).join("Chromium\\Application\\chrome.exe"));
        }
    } else if cfg!(target_os = "macos") {
        for app in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ] {
            v.push(PathBuf::from(app));
        }
    } else {
        for name in ["google-chrome", "chromium", "chromium-browser", "microsoft-edge", "brave-browser"] {
            if let Some(paths) = std::env::var_os("PATH") {
                for dir in std::env::split_paths(&paths) {
                    v.push(dir.join(name));
                }
            }
        }
    }
    v
}

pub fn browser_available() -> bool {
    candidates().iter().any(|p| p.exists())
}

/// Where a window goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// Fill the screen, or only this rectangle.
    pub kiosk: bool,
}

/// A window to open, and where.
struct Opening {
    /// The monitor's id where Windows gave one, else empty; for a web page the window's own name.
    on: String,
    url: String,
    place: Place,
    /// Whatever its browser starts ends with it, and all of it with us (Windows).
    #[cfg_attr(not(windows), allow(dead_code))]
    whole: bool,
    args: Vec<String>,
}

fn own_page(port: u16, page: &str) -> String {
    format!("http://127.0.0.1:{port}{page}")
}

/// Fill a monitor found by src/screens.rs, which then keeps the window on it (on the main screen it
/// only opens it). The process id.
#[cfg(windows)]
pub fn launch_on(port: u16, s: &crate::screens::Screen, view: &str) -> Result<u32> {
    let place = Place { left: s.left, top: s.top, width: s.width, height: s.height, kiosk: true };
    launch_for(&Opening { on: s.device.clone(), url: own_page(port, &page(view)), place, whole: false, args: Vec::new() }, None)
}

/// The page for what a screen shows (`SavedScreen::view`).
#[cfg(windows)]
fn page(view: &str) -> String {
    match view {
        "" => "/display".into(),
        v if crate::model::SavedScreen::is_stage(v) => format!("/{v}"),
        output => format!("/display/{output}"),
    }
}

/// Is the program started last for the monitor `on` still running?
pub fn is_running(on: &str) -> bool {
    LAUNCHED.lock().unwrap().iter_mut().any(|l| l.on == on && l.running())
}

/// Did we start the process `pid`?
#[cfg(windows)]
pub fn started(pid: u32) -> bool {
    LAUNCHED.lock().unwrap().iter().any(|l| l.child.id() == pid)
}

/// A browser of its own for each monitor: with a shared one the second start would only hand its
/// window to the first, which doesn't fill the screen.
fn profile_name(on: &str) -> String {
    if on.is_empty() {
        return "openworship-display-profile".into();
    }
    // FNV-1a: short (Windows' paths are limited) and the same every time.
    let id = on.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    format!("openworship-display-profile-{id:08x}")
}

/// Launch `/display` fullscreen (or at a custom rectangle when `kiosk == false`) at the given
/// monitor coordinates (CSS pixels from the browser's Window Management API).
pub fn launch(port: u16, left: i32, top: i32, width: u32, height: u32, kiosk: bool) -> Result<()> {
    let place = Place { left, top, width, height, kiosk };
    launch_for(&Opening { on: String::new(), url: own_page(port, "/display"), place, whole: false, args: Vec::new() }, None).map(drop)
}

/// Open a web page over the slides (src/web_window.rs), in a browser of its own called `on`.
/// `args`: beside those of the projector's. `browser`: another program than the projector's, for tests. The process id.
pub fn launch_page(on: &str, url: &str, place: Place, args: Vec<String>, browser: Option<&Path>) -> Result<u32> {
    launch_for(&Opening { on: on.into(), url: url.into(), place, whole: true, args }, browser)
}

/// The folder of the browser called `on`. A separate one makes the browser honour the window
/// flags even if it's already open.
pub fn profile_dir(on: &str) -> PathBuf {
    std::env::temp_dir().join(profile_name(on))
}

/// The process id.
fn launch_for(o: &Opening, browser: Option<&Path>) -> Result<u32> {
    let Some(exe) = browser.map(Path::to_path_buf).or_else(|| candidates().into_iter().find(|p| p.exists())) else {
        bail!("No Chrome, Edge or Chromium found to open the display window");
    };
    let place = o.place;
    let edge = exe.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("msedge"));
    let mut cmd = Command::new(exe);
    cmd.arg(format!("--app={}", o.url));
    if place.kiosk {
        cmd.arg("--kiosk");
        if edge {
            // Edge's other kiosk type is a browser with tabs that resets itself when idle.
            cmd.arg("--edge-kiosk-type=fullscreen");
        }
    }
    let child = cmd
        .arg(format!("--window-position={},{}", place.left, place.top))
        .arg(format!("--window-size={},{}", place.width.max(320), place.height.max(240)))
        .arg(format!("--user-data-dir={}", profile_dir(&o.on).display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-session-crashed-bubble")
        .arg("--noerrdialogs")
        // Nobody sits at the projector to answer whether a page may use the microphone, or to
        // close what it opens.
        .arg("--deny-permission-prompts")
        .arg("--block-new-web-contents")
        .arg("--autoplay-policy=no-user-gesture-required")
        // The projector window is often behind or beside other windows: Chrome must not
        // throttle its timers and video as if it were a background tab.
        .arg("--disable-background-timer-throttling")
        .arg("--disable-backgrounding-occluded-windows")
        .arg("--disable-renderer-backgrounding")
        // No updates, downloads or extension work starting halfway through a service.
        // (Measured: these don't change memory use; Chrome's built-in extensions still run.)
        .arg("--disable-extensions")
        .arg("--disable-component-update")
        .arg("--disable-background-networking")
        .arg("--disable-sync")
        .arg("--disable-default-apps")
        .arg("--disable-features=Translate,MediaRouter,OptimizationHints")
        .args(&o.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(keep(o, child))
}

struct Launched {
    /// `Opening::on`
    on: String,
    child: std::process::Child,
    /// For `Opening::whole`.
    #[cfg(windows)]
    job: Option<crate::job::Job>,
}

impl Launched {
    fn running(&mut self) -> bool {
        // A browser that starts itself anew (after an update) goes on in another process.
        #[cfg(windows)]
        if self.job.as_ref().is_some_and(|j| j.running()) {
            return true;
        }
        matches!(self.child.try_wait(), Ok(None))
    }

    fn close(mut self) {
        // Still running means it is the browser itself (not a hand-off to one already open).
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        #[cfg(windows)]
        if let Some(job) = self.job {
            job.end();
        }
    }
}

/// Projector windows this OpenWorship opened, closed again when it quits.
static LAUNCHED: crate::sync::Mutex<Vec<Launched>> = crate::sync::Mutex::new(Vec::new());
/// We are quitting: nothing stays open. (Changed with `LAUNCHED` locked.)
static QUITTING: AtomicBool = AtomicBool::new(false);

fn keep(o: &Opening, child: std::process::Child) -> u32 {
    let pid = child.id();
    let new = Launched {
        #[cfg(windows)]
        job: o.whole.then(|| crate::job::Job::of(&child)).flatten(),
        on: o.on.clone(),
        child,
    };
    let mut all = LAUNCHED.lock().unwrap();
    if QUITTING.load(SeqCst) {
        new.close();
        return pid;
    }
    // Without those that ended meanwhile.
    all.retain_mut(Launched::running);
    all.push(new);
    pid
}

/// Close the projector windows we opened (on quit), so no frozen slide stays on the projector.
pub fn close_launched() {
    let mut all = LAUNCHED.lock().unwrap();
    QUITTING.store(true, SeqCst);
    all.drain(..).for_each(Launched::close);
}

/// Close the one on the monitor `on`.
pub fn close_on(on: &str) {
    LAUNCHED.lock().unwrap().extract_if(.., |l| l.on == on).for_each(Launched::close);
}

/// Open a web address in the user's default browser (the console at startup).
pub fn open_url(url: &str) {
    let mut cmd = if cfg!(target_os = "windows") {
        // rundll32 hands the URL to the default browser without flashing a console window.
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(url);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Err(e) = cmd.spawn() {
        tracing::warn!("Could not open {url} in the browser: {e}");
    }
}

/// Tell the user about a startup failure when there is no console window to print it in.
pub fn show_error(message: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Message goes in through an environment variable: no quoting problems.
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
            [System.Windows.Forms.MessageBox]::Show($env:OW_MESSAGE, 'OpenWorship', 'OK', 'Error') | Out-Null";
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("OW_MESSAGE", message)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    eprintln!("{message}");
}
