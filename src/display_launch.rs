//! Open the projector output (`/display`) as a borderless fullscreen window on a chosen monitor,
//! like OpenLP's display screen: a Chromium-family browser in app + kiosk mode, positioned on
//! that monitor. Edge ships with Windows, so this works out of the box on church PCs.
//!
//! Opt-in (Settings > General > Projector, or `--native-projector`): the native projector window
//! (projector/, a program of its own) instead of the browser, when it is next to this program. It
//! draws the same `/display` from the same WebSocket in a fraction of the memory; the browser
//! stays the fallback, also when the native window doesn't open or keeps closing.

use anyhow::{Result, bail};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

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
    native_in_use() || candidates().iter().any(|p| p.exists())
}

/// Whether the slides are to be shown by the native projector window.
struct NativeChoice {
    /// `--native-projector`: whatever the settings say.
    forced: AtomicBool,
    /// The switch in Settings.
    set: AtomicBool,
    /// It didn't work here: the browser, until OpenWorship starts again or the switch is changed.
    gave_up: AtomicBool,
}

impl NativeChoice {
    const fn new() -> Self {
        NativeChoice { forced: AtomicBool::new(false), set: AtomicBool::new(false), gave_up: AtomicBool::new(false) }
    }

    fn set(&self, on: bool) {
        if self.set.swap(on, SeqCst) != on {
            self.gave_up.store(false, SeqCst);
        }
    }

    fn wanted(&self) -> bool {
        (self.forced.load(SeqCst) || self.set.load(SeqCst)) && !self.gave_up.load(SeqCst)
    }
}

static NATIVE: NativeChoice = NativeChoice::new();

/// `--native-projector`.
pub fn force_native_projector(on: bool) {
    NATIVE.forced.store(on, SeqCst);
}

/// The switch in Settings, at start and whenever the settings are saved.
pub fn set_native_projector(on: bool) {
    NATIVE.set(on);
}

/// The native window didn't open, or keeps closing: the browser shows the slides from now on.
pub fn give_up_on_native(why: &str) {
    if !NATIVE.gave_up.swap(true, SeqCst) {
        tracing::warn!("The native projector window {why}; showing the slides in the browser instead");
    }
}

/// Switched on, but it didn't work here: Settings says that the browser shows the slides.
pub fn native_failed() -> bool {
    NATIVE.gave_up.load(SeqCst) && (NATIVE.forced.load(SeqCst) || NATIVE.set.load(SeqCst)) && native_projector().is_some()
}

/// `openworship-projector` next to this program, if it is there (the Windows package has it).
pub fn native_projector() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join(format!("openworship-projector{}", std::env::consts::EXE_SUFFIX));
    path.is_file().then_some(path)
}

/// Asked for, there, and working as far as we know.
pub fn native_in_use() -> bool {
    NATIVE.wanted() && native_projector().is_some()
}

/// A window to open, and where.
#[derive(Clone)]
struct Opening {
    /// The monitor's id where Windows gave one, else empty.
    on: String,
    page: String,
    port: u16,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    /// Fill the screen, or only this rectangle.
    kiosk: bool,
    /// [`look_after`] watches it, not src/screens.rs.
    alone: bool,
}

fn launch_native(exe: &std::path::Path, o: &Opening) -> Result<u32> {
    let mut cmd = Command::new(exe);
    cmd.arg("--port").arg(o.port.to_string());
    cmd.args(["--x", &o.left.to_string(), "--y", &o.top.to_string()]);
    cmd.args(["--width", &o.width.max(320).to_string(), "--height", &o.height.max(240).to_string()]);
    if !o.kiosk {
        cmd.arg("--windowed");
    }
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    Ok(keep(o, child))
}

/// Fill a monitor found by src/screens.rs, which then keeps the window on it. The process id, and
/// whether it is the native projector.
#[cfg(windows)]
pub fn launch_on(port: u16, s: &crate::screens::Screen, view: &str) -> Result<(u32, bool)> {
    launch_for(&on_screen(port, s, view))
}

/// The same on the main screen, where src/screens.rs only opens the window.
#[cfg(windows)]
pub fn launch_on_main(port: u16, s: &crate::screens::Screen, view: &str) -> Result<()> {
    launch_alone(on_screen(port, s, view))
}

#[cfg(windows)]
fn on_screen(port: u16, s: &crate::screens::Screen, view: &str) -> Opening {
    Opening { on: s.device.clone(), page: page(view), port, left: s.left, top: s.top, width: s.width, height: s.height, kiosk: true, alone: false }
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
    LAUNCHED.lock().unwrap().iter_mut().any(|l| l.on == on && matches!(l.child.try_wait(), Ok(None)))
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
    launch_alone(Opening { on: String::new(), page: "/display".into(), port, left, top, width, height, kiosk, alone: false })
}

fn launch_alone(mut o: Opening) -> Result<()> {
    // Without the native projector there is nothing to change to.
    o.alone = o.page == "/display" && native_projector().is_some();
    let (pid, native) = launch_for(&o)?;
    if o.alone {
        std::thread::Builder::new().name("projector".into()).spawn(move || look_after(o, pid, native))?;
    }
    Ok(())
}

/// The slides in a window that src/screens.rs doesn't keep on its screen (on the main one, at a
/// place of its own, or not on Windows): over to the other kind when the switch in Settings is
/// changed, and to the browser when the native window doesn't work. Closed by hand it stays closed.
fn look_after(o: Opening, mut pid: u32, mut native: bool) {
    let mut opened = Instant::now();
    let mut appeared = false;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        match ended(pid) {
            None => return, // closed by us, or another one took its place
            Some(None) => {
                appeared = appeared || !native || crate::screens::has_window(pid);
                if !appeared && opened.elapsed() > Duration::from_secs(30) {
                    give_up_on_native("did not appear within 30 s");
                }
            }
            Some(Some(well)) => {
                if well || !native {
                    drop(take(pid));
                    return;
                }
                give_up_on_native("ended with an error");
            }
        }
        if native_in_use() == native {
            continue;
        }
        let Some(child) = take(pid) else { return };
        close(child);
        tracing::info!("The slides move to the {}", if native { "browser" } else { "native projector window" });
        match launch_for(&o) {
            Ok(now) => (pid, native) = now,
            Err(e) => return tracing::warn!("Could not open the projector window: {e:#}"),
        }
        opened = Instant::now();
        appeared = false;
    }
}

/// The process id, and whether it is the native projector.
fn launch_for(o: &Opening) -> Result<(u32, bool)> {
    // The native window draws only the slides.
    if let Some(exe) = native_projector().filter(|_| o.page == "/display" && NATIVE.wanted()) {
        match launch_native(&exe, o) {
            Ok(pid) => return Ok((pid, true)),
            Err(e) => give_up_on_native(&format!("could not start ({}: {e})", exe.display())),
        }
    }
    let Some(exe) = candidates().into_iter().find(|p| p.exists()) else {
        bail!("No Chrome, Edge or Chromium found to open the display window");
    };
    // A separate profile makes the browser honour the window flags even if it's already open.
    let profile = std::env::temp_dir().join(profile_name(&o.on));
    let url = format!("http://127.0.0.1:{}{}", o.port, o.page);
    let edge = exe.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("msedge"));
    let mut cmd = Command::new(exe);
    cmd.arg(format!("--app={}", url));
    if o.kiosk {
        cmd.arg("--kiosk");
        if edge {
            // Edge's other kiosk type is a browser with tabs that resets itself when idle.
            cmd.arg("--edge-kiosk-type=fullscreen");
        }
    }
    let child = cmd
        .arg(format!("--window-position={},{}", o.left, o.top))
        .arg(format!("--window-size={},{}", o.width.max(320), o.height.max(240)))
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
    Ok((keep(o, child), false))
}

struct Launched {
    /// `Opening::on`
    on: String,
    /// `Opening::alone`: how it ended matters.
    alone: bool,
    child: std::process::Child,
}

/// Projector windows this OpenWorship opened, closed again when it quits.
static LAUNCHED: crate::sync::Mutex<Vec<Launched>> = crate::sync::Mutex::new(Vec::new());
/// We are quitting: nothing stays open. (Changed with `LAUNCHED` locked.)
static QUITTING: AtomicBool = AtomicBool::new(false);

fn keep(o: &Opening, child: std::process::Child) -> u32 {
    let pid = child.id();
    let mut all = LAUNCHED.lock().unwrap();
    if QUITTING.load(SeqCst) {
        close(child);
        return pid;
    }
    // Without those that ended meanwhile.
    all.retain_mut(|l| l.alone || matches!(l.child.try_wait(), Ok(None)));
    all.push(Launched { on: o.on.clone(), alone: o.alone, child });
    pid
}

/// `None`: not one of ours any more. Else whether it has ended, and if so, without an error.
fn ended(pid: u32) -> Option<Option<bool>> {
    let mut all = LAUNCHED.lock().unwrap();
    let l = all.iter_mut().find(|l| l.child.id() == pid)?;
    Some(l.child.try_wait().ok().flatten().map(|s| s.success()))
}

fn take(pid: u32) -> Option<std::process::Child> {
    let mut all = LAUNCHED.lock().unwrap();
    let i = all.iter().position(|l| l.child.id() == pid)?;
    Some(all.remove(i).child)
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
    let mut all = LAUNCHED.lock().unwrap();
    QUITTING.store(true, SeqCst);
    all.drain(..).for_each(|l| close(l.child));
}

/// Close the one on the monitor `on`.
#[cfg(windows)]
pub fn close_on(on: &str) {
    LAUNCHED.lock().unwrap().extract_if(.., |l| l.on == on).for_each(|l| close(l.child));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_native_projector_that_fails_leaves_the_slides_to_the_browser() {
        let n = NativeChoice::new();
        assert!(!n.wanted(), "off by default");
        n.set(true);
        assert!(n.wanted());
        n.gave_up.store(true, SeqCst);
        assert!(!n.wanted());
        // Other settings were saved: still the browser.
        n.set(true);
        assert!(!n.wanted());
        // Switched off and on again: another try.
        n.set(false);
        n.set(true);
        assert!(n.wanted());
        // Started with --native-projector: the switch doesn't matter.
        n.set(false);
        n.forced.store(true, SeqCst);
        assert!(n.wanted());
    }
}
