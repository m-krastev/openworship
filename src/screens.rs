//! Which monitors this computer has, and keeping the projector window on the right one.
//!
//! On Windows the program looks for the monitors itself and fills the second one with the slides
//! at start, or as soon as a projector is connected, as OpenLP does. Nothing has to be picked
//! first and the browser doesn't have to be asked for permission to see the screens. It then
//! keeps the window there: put back when it opened somewhere else or the resolution changed,
//! hidden while the projector is unplugged (Windows moves it over the console otherwise).
//!
//! Elsewhere [`list`] is empty and the console asks the browser, as before.

use crate::model::SavedScreen;
use serde::Serialize;

/// The title of the `/display` page (web/src/views/Display.svelte): how its window is found.
#[cfg_attr(not(windows), allow(dead_code))]
pub const PROJECTOR_TITLE: &str = "OpenWorship Projector";

/// Edge's kiosk mode adds " - [InPrivate]". An ordinary browser window with `/display` in a tab
/// ends in the browser's name: that is the user's own, never moved.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_projector_title(title: &str) -> bool {
    title.strip_prefix(PROJECTOR_TITLE).is_some_and(|rest| rest.is_empty() || rest == " - [InPrivate]")
}

/// The console in a browser: "OpenWorship — Mozilla Firefox", "OpenWorship and 2 more pages -
/// Personal - Microsoft Edge"…
#[cfg_attr(not(windows), allow(dead_code))]
fn is_console_window(title: &str, class: &str) -> bool {
    let browser = class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass";
    browser && title.starts_with("OpenWorship") && !title.starts_with(PROJECTOR_TITLE)
}

/// One monitor, in real pixels on the Windows desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Screen {
    /// Position in Windows' list (0 = first).
    pub index: u32,
    /// Windows' id of the monitor itself: the same after a restart or on another socket.
    pub device: String,
    pub label: String,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub type Rect = (i32, i32, u32, u32);

#[cfg_attr(not(windows), allow(dead_code))]
impl Screen {
    pub fn rect(&self) -> Rect {
        (self.left, self.top, self.width, self.height)
    }
}

/// The screen for the slides: the one chosen before if it is connected, else the first that isn't
/// the main one (a new projector, another hall). `None` with a single screen: that one shows the
/// console.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn choose<'a>(screens: &'a [Screen], saved: Option<&SavedScreen>) -> Option<&'a Screen> {
    if screens.len() < 2 {
        return None;
    }
    let remembered = saved.and_then(|s| {
        screens
            .iter()
            .find(|x| !s.device.is_empty() && x.device == s.device)
            .or_else(|| screens.iter().find(|x| s.device.is_empty() && x.rect() == (s.left, s.top, s.width, s.height)))
    });
    remembered.or_else(|| screens.iter().find(|x| !x.primary))
}

/// Where videos go: the screen set in Settings (1 = first), else with the slides. With no second
/// screen, a corner of the only one, so a video never covers the console.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn video_rect(screens: &[Screen], video_screen: u32, projector: Option<&Screen>) -> Option<Rect> {
    let set = video_screen.checked_sub(1).and_then(|i| screens.get(i as usize));
    if let Some(s) = set.or(projector) {
        return Some(s.rect());
    }
    let main = screens.iter().find(|s| s.primary).or(screens.first())?;
    let (w, h) = (main.width / 3, main.height / 3);
    Some((main.left + (main.width - w) as i32 - 24, main.top + (main.height - h) as i32 - 64, w, h))
}

#[cfg(not(windows))]
pub fn list() -> Vec<Screen> {
    Vec::new()
}

/// Two screens showing the same picture (Windows+P, "Duplicate").
#[cfg(not(windows))]
pub fn duplicated() -> bool {
    false
}

#[cfg(windows)]
pub use win::{duplicated, list, set_target, start};

#[cfg(windows)]
mod win {
    use super::{Rect, Screen, choose, is_console_window, is_projector_title, video_rect};
    use crate::state::AppState;
    use crate::sync::Mutex;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Devices::Display::{GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, HWND_TOP, HWND_TOPMOST, IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY, SW_HIDE,
        SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos,
        ShowWindowAsync, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };

    const TICK: Duration = Duration::from_millis(1000);
    const TICK_PLACING: Duration = Duration::from_millis(150);
    const FOCUS_WATCH: Duration = Duration::from_secs(4);

    fn text(buf: &[u16]) -> String {
        String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
    }

    unsafe extern "system" fn each_monitor(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> i32 {
        let out = unsafe { &mut *(out as *mut Vec<Screen>) };
        let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO) } == 0 {
            return 1;
        }
        let mut dev: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dev.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        let known = unsafe { EnumDisplayDevicesW(info.szDevice.as_ptr(), 0, &mut dev, 0) } != 0;
        let r = info.monitorInfo.rcMonitor;
        out.push(Screen {
            index: out.len() as u32,
            device: if known { text(&dev.DeviceID) } else { text(&info.szDevice) },
            label: if known { text(&dev.DeviceString) } else { String::new() },
            left: r.left,
            top: r.top,
            width: (r.right - r.left).max(0) as u32,
            height: (r.bottom - r.top).max(0) as u32,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
        1
    }

    /// Real pixels on every monitor, whatever its scaling (for this thread only).
    pub fn real_pixels() {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    }

    /// The monitors, in the order mpv counts them too.
    pub fn list() -> Vec<Screen> {
        let mut out: Vec<Screen> = Vec::new();
        unsafe {
            let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each_monitor), &mut out as *mut _ as LPARAM);
            if !before.is_null() {
                SetThreadDpiAwarenessContext(before);
            }
        }
        out
    }

    pub fn duplicated() -> bool {
        let (mut paths, mut modes) = (0u32, 0u32);
        let ok = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) } == 0;
        ok && paths >= 2 && list().len() == 1
    }

    /// The projector window opened last: whose it is, and the monitor it belongs on.
    #[derive(Clone)]
    struct Target {
        pid: u32,
        device: String,
        opened: Instant,
        /// Who had the keyboard: it goes back there once the projector window is up.
        focus: usize,
    }

    static TARGET: Mutex<Option<Target>> = Mutex::new(None);

    /// A projector window was started (by its process id) for the monitor `device`.
    pub fn set_target(pid: u32, device: &str) {
        let focus = unsafe { GetForegroundWindow() } as usize;
        *TARGET.lock().unwrap() = Some(Target { pid, device: device.to_string(), opened: Instant::now(), focus });
    }

    struct Search {
        pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn each_window(w: HWND, search: LPARAM) -> i32 {
        let search = unsafe { &mut *(search as *mut Search) };
        unsafe {
            if IsWindowVisible(w) == 0 {
                return 1;
            }
            let (title, class, pid) = (title_of(w), class_of(w), pid_of(w));
            // Not the browser's own bubbles and menus (an offer to translate the page, say): they
            // belong to the same program, but have an owner or are tool windows.
            let popup = !GetWindow(w, GW_OWNER).is_null() || GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            let ours = search.pid != 0 && pid == search.pid && (class.starts_with("Chrome_WidgetWin") || class.contains("winit"));
            if !popup && (is_projector_title(&title) || ours) {
                search.found = w;
                return 0;
            }
        }
        1
    }

    fn find_window(pid: u32) -> Option<HWND> {
        let mut s = Search { pid, found: std::ptr::null_mut() };
        unsafe { EnumWindows(Some(each_window), &mut s as *mut _ as LPARAM) };
        (!s.found.is_null()).then_some(s.found)
    }

    fn title_of(w: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        text(&buf[..n])
    }

    fn class_of(w: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(w, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        text(&buf[..n])
    }

    fn pid_of(w: HWND) -> u32 {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(w, &mut pid) };
        pid
    }

    fn rect_of(w: HWND) -> Option<Rect> {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        (unsafe { GetWindowRect(w, &mut r) } != 0)
            .then(|| (r.left, r.top, (r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32))
    }

    /// Put the window over the whole monitor. True when it was already there.
    fn place(w: HWND, s: &Screen) -> bool {
        let on_top = unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0;
        // On the main screen it stays an ordinary window, or nobody could reach the console.
        let wants_top = !s.primary;
        let there = rect_of(w) == Some(s.rect());
        if there && (on_top || !wants_top) {
            return true;
        }
        let mut flags = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        if on_top == wants_top {
            flags |= SWP_NOZORDER;
        }
        let after = if wants_top { HWND_TOPMOST } else { HWND_TOP };
        unsafe { SetWindowPos(w, after, s.left, s.top, s.width as i32, s.height as i32, flags) };
        false
    }

    struct ConsoleSearch {
        projector_pid: u32,
        found: HWND,
    }

    /// The console's window: a browser showing its page. Not the projector's browser, whose page
    /// has the same title until it has loaded.
    fn console_window(projector: HWND) -> Option<HWND> {
        unsafe extern "system" fn each(w: HWND, search: LPARAM) -> i32 {
            let search = unsafe { &mut *(search as *mut ConsoleSearch) };
            if unsafe { IsWindowVisible(w) } != 0 && pid_of(w) != search.projector_pid && is_console_window(&title_of(w), &class_of(w)) {
                search.found = w;
                return 0;
            }
            1
        }
        let mut s = ConsoleSearch { projector_pid: pid_of(projector), found: std::ptr::null_mut() };
        unsafe { EnumWindows(Some(each), &mut s as *mut _ as LPARAM) };
        (!s.found.is_null()).then_some(s.found)
    }

    /// Give the keyboard back to the window that had it (`before`), so its shortcuts and a clicker
    /// keep working after the projector window opened. Just after the program started that is the
    /// console, whatever had the keyboard until then. True when done; false to try again.
    fn give_focus_back(projector: HWND, before: HWND, at_start: bool) -> bool {
        let usable = |w: HWND| {
            // (Firefox opens links through an invisible window.)
            let ok = !w.is_null() && w != projector && unsafe { IsWindowVisible(w) } != 0;
            // The taskbar and the desktop have no use for the keyboard.
            ok && !matches!(class_of(w).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW")
        };
        let had = usable(before).then_some(before);
        let to = if at_start { console_window(projector).or(had) } else { had.or_else(|| console_window(projector)) };
        let now = unsafe { GetForegroundWindow() };
        if now != projector && usable(now) {
            // The projector hasn't taken it yet, or somebody clicked elsewhere.
            return false;
        }
        let Some(to) = to else { return false };
        let me = unsafe { GetCurrentThreadId() };
        // Windows lets a program hand on the focus only from the thread that has it.
        let owner = unsafe { GetWindowThreadProcessId(projector, std::ptr::null_mut()) };
        unsafe {
            AttachThreadInput(me, owner, 1);
            SetForegroundWindow(to);
            AttachThreadInput(me, owner, 0);
        }
        let done = unsafe { GetForegroundWindow() } == to;
        if done {
            let console = is_console_window(&title_of(to), &class_of(to));
            tracing::info!("The keyboard is back with {}", if console { "the console" } else { "the window that had it" });
        }
        done
    }

    /// Watch the monitors for as long as the program runs. `auto_open`: open the projector window
    /// by itself when there is a second screen.
    pub fn start(state: Arc<AppState>, auto_open: bool) {
        let run = move || {
            real_pixels();
            let started = Instant::now();
            let mut opened_for: Option<String> = None;
            let mut window: Option<usize> = None;
            let mut hidden = false;
            // Of the window opened last: has it appeared (and the keyboard gone back)?
            let mut appeared = true;
            // The window can be there a moment before it takes the keyboard: watched until then.
            let mut focus_until: Option<Instant> = None;
            let mut target_seen: Option<Instant> = None;
            let mut last: Vec<Screen> = Vec::new();
            loop {
                let settings = state.get_settings();
                let screens = list();
                if screens != last {
                    for s in &screens {
                        let main = if s.primary { " (main)" } else { "" };
                        tracing::info!("Screen {}{main}: {}x{} at {},{} {} {}", s.index + 1, s.width, s.height, s.left, s.top, s.label, s.device);
                    }
                    if duplicated() {
                        tracing::info!("Windows shows the same picture on two screens (Windows+P, Duplicate)");
                    }
                    last = screens.clone();
                }
                let chosen = choose(&screens, settings.display_screen.as_ref()).cloned();

                let mut target = TARGET.lock().unwrap().clone();
                if target.as_ref().map(|t| t.opened) != target_seen {
                    // Opened anew: maybe another window, on another screen.
                    target_seen = target.as_ref().map(|t| t.opened);
                    window = None;
                    hidden = false;
                    appeared = false;
                    focus_until = None;
                }
                if window.is_some_and(|w| unsafe { IsWindow(w as HWND) } == 0) {
                    window = None;
                    hidden = false;
                }
                if window.is_none() {
                    window = find_window(target.as_ref().map_or(0, |t| t.pid)).map(|w| w as usize);
                }

                let starting = target.as_ref().is_some_and(|t| t.opened.elapsed() < Duration::from_secs(30));
                match &chosen {
                    // Once for each time the screen turns up: closed by hand, it stays closed.
                    Some(s) if auto_open && opened_for.as_deref() != Some(&s.device) => {
                        opened_for = Some(s.device.clone());
                        if window.is_none() && !starting && !settings.display_custom_geometry {
                            tracing::info!("Second screen found ({}x{} at {},{}): opening the slides on it", s.width, s.height, s.left, s.top);
                            match crate::display_launch::launch_on(state.port, s) {
                                Ok(()) => *state.display_launched_at.lock().unwrap() = Some(Instant::now()),
                                Err(e) => tracing::warn!("Could not open the projector window: {e:#}"),
                            }
                            target = TARGET.lock().unwrap().clone();
                        }
                    }
                    None => opened_for = None,
                    _ => {}
                }

                // The keyboard goes back to whoever had it last before the projector window came:
                // at start-up the console opens meanwhile, in the user's own browser.
                if !appeared && window.is_none()
                    && let Some(t) = TARGET.lock().unwrap().as_mut()
                {
                    let now = unsafe { GetForegroundWindow() };
                    if !now.is_null() && pid_of(now) != t.pid {
                        t.focus = now as usize;
                    }
                }

                let mut placing = starting && window.is_none();
                // A window left from before a crash has no target: it belongs on the chosen screen.
                let device = target.as_ref().map(|t| t.device.clone()).or(chosen.as_ref().map(|s| s.device.clone()));
                let on = device.and_then(|d| screens.iter().find(|s| s.device == d).cloned());
                if let (Some(w), false) = (window, settings.display_custom_geometry) {
                    let w = w as HWND;
                    match &on {
                        Some(s) => {
                            if hidden {
                                unsafe { ShowWindowAsync(w, SW_SHOWNOACTIVATE) };
                                hidden = false;
                            }
                            placing |= !place(w, s);
                            if !appeared {
                                appeared = true;
                                focus_until = (!s.primary).then(|| Instant::now() + FOCUS_WATCH);
                            }
                            if let (Some(until), Some(t)) = (focus_until, &target) {
                                if give_focus_back(w, t.focus as HWND, started.elapsed() < Duration::from_secs(30)) || Instant::now() > until {
                                    focus_until = None;
                                } else {
                                    placing = true;
                                }
                            }
                        }
                        // The projector is off or unplugged: not over the console meanwhile.
                        None if !hidden && target.is_some() => {
                            tracing::info!("The projector's screen is gone: its window waits until it is back");
                            unsafe { ShowWindowAsync(w, SW_HIDE) };
                            hidden = true;
                        }
                        None => {}
                    }
                } else if window.is_none() && target_seen.is_some() && !starting && !appeared {
                    appeared = true;
                    tracing::warn!("The projector window did not appear within 30 s");
                }

                crate::video_surface::set_rect(video_rect(&screens, settings.video_screen, on.as_ref().filter(|s| !s.primary).or(chosen.as_ref())));
                std::thread::sleep(if placing { TICK_PLACING } else { TICK });
            }
        };
        if let Err(e) = std::thread::Builder::new().name("screens".into()).spawn(run) {
            tracing::warn!("Could not watch the screens: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(index: u32, device: &str, left: i32, width: u32, height: u32, primary: bool) -> Screen {
        Screen { index, device: device.into(), label: String::new(), left, top: 0, width, height, primary }
    }

    fn saved(device: &str, left: i32, width: u32, height: u32) -> SavedScreen {
        SavedScreen { index: 1, label: String::new(), device: device.into(), left, top: 0, width, height }
    }

    #[test]
    fn a_fresh_install_takes_the_second_screen() {
        // The laptop needn't be first in Windows' list.
        let s = [screen(0, "PROJ", 1280, 1024, 768, false), screen(1, "LAPTOP", 0, 1280, 800, true)];
        assert_eq!(choose(&s, None).unwrap().device, "PROJ");
    }

    #[test]
    fn the_projector_window_is_known_by_its_title() {
        assert!(is_projector_title("OpenWorship Projector"));
        assert!(is_projector_title("OpenWorship Projector - [InPrivate]"));
        assert!(!is_projector_title("OpenWorship Projector - Google Chrome"), "a tab in the user's own browser");
        assert!(!is_projector_title("Translate page from Bulgarian?"));
    }

    #[test]
    fn the_console_is_known_by_its_browser_window() {
        assert!(is_console_window("OpenWorship — Mozilla Firefox", "MozillaWindowClass"));
        assert!(is_console_window("OpenWorship and 2 more pages - Personal - Microsoft Edge", "Chrome_WidgetWin_1"));
        assert!(!is_console_window("OpenWorship Projector - [InPrivate]", "Chrome_WidgetWin_1"));
        assert!(!is_console_window("OpenWorship", "CabinetWClass"), "its folder in Explorer");
    }

    #[test]
    fn a_single_screen_is_never_covered() {
        let s = [screen(0, "LAPTOP", 0, 1280, 800, true)];
        assert!(choose(&s, None).is_none());
        assert!(choose(&s, Some(&saved("LAPTOP", 0, 1280, 800))).is_none());
    }

    #[test]
    fn the_chosen_monitor_wins_even_after_it_moved_or_changed_size() {
        let s = [screen(0, "LAPTOP", 0, 1280, 800, true), screen(1, "TV", 1280, 1920, 1080, false), screen(2, "PROJ", -1024, 1024, 768, false)];
        assert_eq!(choose(&s, Some(&saved("PROJ", 1280, 800, 600))).unwrap().device, "PROJ");
        assert_eq!(choose(&s, Some(&saved("LAPTOP", 0, 1280, 800))).unwrap().device, "LAPTOP", "chosen on purpose");
    }

    #[test]
    fn a_missing_or_old_choice_falls_back_to_the_second_screen() {
        let s = [screen(0, "LAPTOP", 0, 1280, 800, true), screen(1, "NEW", 1280, 1920, 1080, false)];
        assert_eq!(choose(&s, Some(&saved("PROJ", 1280, 1024, 768))).unwrap().device, "NEW");
        // 0.1.0 remembered no id, only the place.
        assert_eq!(choose(&s, Some(&saved("", 1280, 1920, 1080))).unwrap().device, "NEW");
        assert_eq!(choose(&s, Some(&saved("", 1536, 1536, 864))).unwrap().device, "NEW");
    }

    #[test]
    fn videos_go_with_the_slides_and_never_cover_the_only_screen() {
        let s = [screen(0, "LAPTOP", 0, 1280, 800, true), screen(1, "PROJ", 1280, 1024, 768, false)];
        assert_eq!(video_rect(&s, 0, Some(&s[1])), Some((1280, 0, 1024, 768)));
        assert_eq!(video_rect(&s, 1, Some(&s[1])), Some((0, 0, 1280, 800)), "a set screen wins");
        assert_eq!(video_rect(&s, 7, Some(&s[1])), Some((1280, 0, 1024, 768)), "a screen that isn't there");
        let (l, t, w, h) = video_rect(&s[..1], 0, None).unwrap();
        assert!(w < 1280 / 2 && h < 800 / 2 && l > 0 && t > 0 && l + w as i32 <= 1280 && t + h as i32 <= 800);
        assert_eq!(video_rect(&[], 0, None), None);
    }
}
