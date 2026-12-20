//! Open the projector output (`/display`) as a borderless fullscreen window on a chosen monitor,
//! like OpenLP's display screen: a Chromium-family browser in app + kiosk mode, positioned on
//! that monitor. Edge ships with Windows, so this works out of the box on church PCs.

use anyhow::{Result, bail};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn candidates() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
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

/// Launch `/display` fullscreen at the given monitor rectangle (CSS pixels from the browser's
/// Window Management API, which match the OS desktop coordinates Chromium uses).
pub fn launch(port: u16, left: i32, top: i32, width: u32, height: u32) -> Result<()> {
    let Some(exe) = candidates().into_iter().find(|p| p.exists()) else {
        bail!("No Chrome, Edge or Chromium found to open the display window");
    };
    // A separate profile makes the browser honour the window flags even if it's already open.
    let profile = std::env::temp_dir().join("openworship-display-profile");
    let url = format!("http://127.0.0.1:{}/display", port);
    Command::new(exe)
        .arg(format!("--app={}", url))
        .arg("--kiosk")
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
    Ok(())
}
