//! Open the projector output (`/display`) as a borderless fullscreen window on a chosen monitor,
//! like OpenLP's display screen: a Chromium-family browser in app + kiosk mode, positioned on
//! that monitor. Edge ships with Windows, so this works out of the box on church PCs.
//!
//! Opt-in (`--native-projector`): the native projector window (projector/, a program of its
//! own) instead of the browser, when it is next to this program. It draws the same `/display`
//! from the same WebSocket in a fraction of the memory; the browser stays the fallback.

use anyhow::{Result, bail};
use std::path::PathBuf;
use std::process::{Command, Stdio};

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
    native_projector().is_some() || candidates().iter().any(|p| p.exists())
}

static NATIVE_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Use the native projector window when it is there (`--native-projector`).
pub fn set_native_projector(on: bool) {
    NATIVE_WANTED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `openworship-projector` next to this program, when asked for and there.
fn native_projector() -> Option<PathBuf> {
    if !NATIVE_WANTED.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join(format!("openworship-projector{}", std::env::consts::EXE_SUFFIX));
    path.is_file().then_some(path)
}

fn launch_native(exe: &std::path::Path, on: &str, port: u16, left: i32, top: i32, width: u32, height: u32, kiosk: bool) -> Result<()> {
    let mut cmd = Command::new(exe);
    cmd.arg("--port").arg(port.to_string());
    cmd.args(["--x", &left.to_string(), "--y", &top.to_string()]);
    cmd.args(["--width", &width.max(320).to_string(), "--height", &height.max(240).to_string()]);
    if !kiosk {
        cmd.arg("--windowed");
    }
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    keep(on, child);
    Ok(())
}

/// Fill a monitor found by src/screens.rs, which then keeps the window on it. The process id.
#[cfg(windows)]
pub fn launch_on(port: u16, s: &crate::screens::Screen, view: &str) -> Result<u32> {
    launch_for(&s.device, &page(view), port, s.left, s.top, s.width, s.height, true)?;
    Ok(LAUNCHED.lock().unwrap().last().map_or(0, |(_, c)| c.id()))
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
#[cfg(windows)]
pub fn is_running(on: &str) -> bool {
    LAUNCHED.lock().unwrap().iter_mut().any(|(d, c)| d == on && matches!(c.try_wait(), Ok(None)))
}

/// Did we start the process `pid`?
#[cfg(windows)]
pub fn started(pid: u32) -> bool {
    LAUNCHED.lock().unwrap().iter().any(|(_, c)| c.id() == pid)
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
    launch_for("", "/display", port, left, top, width, height, kiosk)
}

/// `on`: the monitor's id where Windows gave one, else empty.
#[allow(clippy::too_many_arguments)]
fn launch_for(on: &str, page: &str, port: u16, left: i32, top: i32, width: u32, height: u32, kiosk: bool) -> Result<()> {
    // The native window draws only the slides.
    if let Some(exe) = native_projector().filter(|_| page == "/display") {
        match launch_native(&exe, on, port, left, top, width, height, kiosk) {
            Ok(()) => return Ok(()),
            Err(e) => tracing::warn!("Could not start {}: {e}; opening the browser display instead", exe.display()),
        }
    }
    let Some(exe) = candidates().into_iter().find(|p| p.exists()) else {
        bail!("No Chrome, Edge or Chromium found to open the display window");
    };
    // A separate profile makes the browser honour the window flags even if it's already open.
    let profile = std::env::temp_dir().join(profile_name(on));
    let url = format!("http://127.0.0.1:{port}{page}");
    let edge = exe.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("msedge"));
    let mut cmd = Command::new(exe);
    cmd.arg(format!("--app={}", url));
    if kiosk {
        cmd.arg("--kiosk");
        if edge {
            // Edge's other kiosk type is a browser with tabs that resets itself when idle.
            cmd.arg("--edge-kiosk-type=fullscreen");
        }
    }
    let child = cmd
        .arg(format!("--window-position={},{}", left, top))
        .arg(format!("--window-size={},{}", width.max(320), height.max(240)))
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-session-crashed-bubble")
        .arg("--noerrdialogs")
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
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    keep(on, child);
    Ok(())
}

/// Projector windows this OpenWorship opened (and on which monitor), closed again when it quits.
static LAUNCHED: crate::sync::Mutex<Vec<(String, std::process::Child)>> = crate::sync::Mutex::new(Vec::new());

fn keep(on: &str, child: std::process::Child) {
    let mut all = LAUNCHED.lock().unwrap();
    // Those that ended meanwhile.
    all.retain_mut(|(_, c)| matches!(c.try_wait(), Ok(None)));
    all.push((on.to_string(), child));
}

fn close(mut child: std::process::Child) {
    // Still running means it is the browser itself (not a hand-off to one already open).
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Close the projector windows we opened (on quit), so no frozen slide stays on the projector.
pub fn close_launched() {
    LAUNCHED.lock().unwrap().drain(..).for_each(|(_, c)| close(c));
}

/// Close the one on the monitor `on`.
#[cfg(windows)]
pub fn close_on(on: &str) {
    LAUNCHED.lock().unwrap().extract_if(.., |(d, _)| d == on).for_each(|(_, c)| close(c));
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
