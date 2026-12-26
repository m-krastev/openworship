//! Which monitors this computer has, and keeping the projector window on the right one.
//!
//! On Windows the program looks for the monitors itself and fills the second one with the slides
//! at start, or as soon as a projector is connected, as OpenLP does. Nothing has to be picked
//! first and the browser doesn't have to be asked for permission to see the screens. More screens
//! can be ticked in the menu of the icon next to the clock (src/tray.rs). It then
//! keeps each window there: put back when it opened somewhere else or the resolution changed,
//! hidden while the projector is unplugged (Windows moves it over the console otherwise) and in
//! "Desktop" mode, opened again when it was closed or its browser crashed. On the second screen
//! it is no window to work with: not in the taskbar or Alt+Tab, and the keyboard never stays in it.
//!
//! Elsewhere [`list`] is empty and the console asks the browser, as before.

use crate::model::SavedScreen;
use serde::Serialize;
use std::time::Duration;

/// The title of the `/display` page (web/src/views/Display.svelte): how its window is found.
#[cfg_attr(not(windows), allow(dead_code))]
pub const PROJECTOR_TITLE: &str = "OpenWorship Projector";

/// The same of `/stage` and `/chords` (web/src/views/Stage.svelte).
#[cfg_attr(not(windows), allow(dead_code))]
pub const STAGE_TITLE: &str = "OpenWorship Stage";

/// Edge's kiosk mode adds " - [InPrivate]". An ordinary browser window with `/display` in a tab
/// ends in the browser's name: that is the user's own, never moved.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_page_title(title: &str, page: &str) -> bool {
    title.strip_prefix(page).is_some_and(|rest| rest.is_empty() || rest == " - [InPrivate]")
}

/// The console in a browser: "OpenWorship — Mozilla Firefox", "OpenWorship and 2 more pages -
/// Personal - Microsoft Edge"…
#[cfg_attr(not(windows), allow(dead_code))]
fn is_console_window(title: &str, class: &str) -> bool {
    let browser = class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass";
    browser && title.starts_with("OpenWorship") && !title.starts_with(PROJECTOR_TITLE) && !title.starts_with(STAGE_TITLE)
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
    saved.and_then(|s| find(screens, s)).or_else(|| screens.iter().find(|x| !x.primary))
}

/// The same monitor as last time, wherever it is now.
fn find<'a>(screens: &'a [Screen], s: &SavedScreen) -> Option<&'a Screen> {
    screens
        .iter()
        .find(|x| !s.device.is_empty() && x.device == s.device)
        .or_else(|| screens.iter().find(|x| s.device.is_empty() && x.rect() == (s.left, s.top, s.width, s.height)))
}

/// The screens in use and what each shows (`SavedScreen::view`): the projector's first
/// ([`choose`]), then the others that were given something.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn shown_on<'a>(screens: &'a [Screen], saved: Option<&'a SavedScreen>, extra: &'a [SavedScreen]) -> Vec<(&'a Screen, &'a str)> {
    let mut on: Vec<(&Screen, &str)> = Vec::new();
    if let Some(s) = choose(screens, saved) {
        // Another one stands in for a projector that isn't connected: with the slides.
        let view = saved.filter(|m| find(screens, m) == Some(s)).map_or("", |m| m.view.as_str());
        on.push((s, view));
        for (s, view) in extra.iter().filter_map(|e| Some((find(screens, e)?, e.view.as_str()))) {
            if !s.primary && !on.iter().any(|(x, _)| x.device == s.device) {
                on.push((s, view));
            }
        }
    }
    on
}

/// In the menu, `s` was given `view` (`None`: nothing). The projector's screen and the others
/// from now on; `None`: no screen is left. (Then the old choice stays saved, so that the next
/// start isn't one without slides.) `on`: the screens are switched on at all.
#[cfg_attr(not(windows), allow(dead_code))]
fn assigned(
    screens: &[Screen],
    saved: Option<&SavedScreen>,
    extra: &[SavedScreen],
    on: bool,
    s: &Screen,
    view: Option<&str>,
) -> Option<(SavedScreen, Vec<SavedScreen>)> {
    let now = if on { shown_on(screens, saved, extra) } else { Vec::new() };
    let keep = |s: &Screen, view: &str| SavedScreen { view: view.into(), ..s.into() };
    let mut all: Vec<SavedScreen> = now.into_iter().filter(|(x, _)| !x.primary).map(|(x, v)| keep(x, v)).collect();
    // By its id: the name may come from another list.
    match (all.iter().position(|x| x.device == s.device), view) {
        (Some(i), Some(v)) => all[i].view = v.into(),
        (Some(i), None) => drop(all.remove(i)),
        (None, Some(v)) => all.push(keep(s, v)),
        (None, None) => {}
    }
    if all.is_empty() {
        return None;
    }
    // Those that aren't connected just now keep what they had.
    all.extend(saved.into_iter().chain(extra).filter(|e| find(screens, e).is_none()).cloned());
    let main = all.remove(0);
    Some((main, all))
}

impl From<&Screen> for SavedScreen {
    fn from(s: &Screen) -> Self {
        SavedScreen {
            index: s.index,
            label: s.label.clone(),
            device: s.device.clone(),
            left: s.left,
            top: s.top,
            width: s.width,
            height: s.height,
            view: String::new(),
        }
    }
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

/// How long to wait before opening a projector window again that was there for `lived`: at once
/// when somebody closed it, less and less often when its browser keeps crashing. `last`: the wait
/// before this one.
#[cfg_attr(not(windows), allow(dead_code))]
fn wait_to_reopen(lived: Duration, last: Duration) -> Duration {
    if lived > Duration::from_secs(60) { Duration::ZERO } else { (last * 2).clamp(Duration::from_secs(1), Duration::from_secs(60)) }
}

/// Is a web page's window given up, that has been missing for `since`? One that was there
/// (`appeared`) was closed, though its browser may run on without it; a new one may take its time.
#[cfg_attr(not(windows), allow(dead_code))]
fn page_given_up(appeared: bool, since: Duration) -> bool {
    since > Duration::from_secs(if appeared { 3 } else { 120 })
}

#[cfg(not(windows))]
pub fn list() -> Vec<Screen> {
    Vec::new()
}

/// As [`list`], with the names on the monitors themselves.
#[cfg(not(windows))]
pub fn list_named() -> Vec<Screen> {
    Vec::new()
}

/// Two screens showing the same picture (Windows+P, "Duplicate").
#[cfg(not(windows))]
pub fn duplicated() -> bool {
    false
}

/// The live display mask changed (Normal, ClearText, Black, Theme, or Desktop).
#[cfg(not(windows))]
pub fn set_mask(_mask: crate::model::MaskMode) {}

#[cfg(windows)]
pub use win::{PageWindow, back_to_work, duplicated, list, list_named, open, page_place, set_mask, show, shown, start, stop};

#[cfg(windows)]
mod win {
    use super::{Rect, Screen, choose, assigned, is_console_window, is_page_title, page_given_up, shown_on, video_rect, wait_to_reopen, PROJECTOR_TITLE, STAGE_TITLE};
    use crate::display_launch::Place;
    use crate::model::{AppSettings, SavedScreen};
    use crate::state::AppState;
    use crate::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TARGET_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
    };
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EDD_GET_DEVICE_INTERFACE_NAME, EnumWindows, GW_HWNDPREV, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, HWND_TOP, HWND_TOPMOST, IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY, PostMessageW, SW_HIDE,
        SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
        ShowWindowAsync, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };

    const TICK: Duration = Duration::from_millis(1000);
    const TICK_PLACING: Duration = Duration::from_millis(150);
    const FOCUS_WATCH: Duration = Duration::from_secs(4);
    /// An old laptop with a slow disk takes its time to start the browser: only then try again.
    const SLOW_START: Duration = Duration::from_secs(120);

    /// The slides are to be on their screens. Off: all unticked in the tray menu, or started with
    /// `--no-open`.
    static WANTED: AtomicBool = AtomicBool::new(false);
    /// The console asked for the slides on this monitor (its id).
    static ASKED: Mutex<Option<String>> = Mutex::new(None);
    static DESKTOP: AtomicBool = AtomicBool::new(false);
    /// The thread of [`start`], to be woken when one of these changes.
    static KEEPER: OnceLock<std::thread::Thread> = OnceLock::new();
    /// Held while a projector window is opened, so that none appears once we are quitting.
    static OPENING: Mutex<()> = Mutex::new(());

    fn wake() {
        if let Some(t) = KEEPER.get() {
            t.unpark();
        }
    }

    /// The projector windows: none of them is to have the keyboard.
    static WINDOWS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    /// Nor is a web page's ([`PageWindow`]; 0: none).
    static PAGE: AtomicUsize = AtomicUsize::new(0);

    pub fn set_mask(mask: crate::model::MaskMode) {
        use crate::model::MaskMode;
        // Hide the topmost Windows video surface for Black, Theme, and Desktop so blanking works
        // over a playing video, not only when showing the Desktop.
        let hide_video = matches!(mask, MaskMode::Black | MaskMode::Theme | MaskMode::Desktop);
        crate::video_surface::step_aside(hide_video);
        let desktop = mask == MaskMode::Desktop;
        if DESKTOP.swap(desktop, SeqCst) != desktop {
            wake();
        }
    }

    /// What the main screen shows in its window, if there is one (never saved).
    static ON_MAIN: Mutex<String> = Mutex::new(String::new());

    /// The screens in use and what they show. An output that was deleted: the slides.
    fn in_use<'a>(state: &AppState, screens: &'a [Screen], st: &'a AppSettings) -> Vec<(&'a Screen, &'a str)> {
        let mut on = shown_on(screens, st.display_screen.as_ref(), &st.display_extra);
        for (_, view) in &mut on {
            if !view.is_empty() && !SavedScreen::is_stage(view) && state.outputs.get(view).is_none() {
                *view = "";
            }
        }
        on
    }

    /// The monitors, and what they show (`SavedScreen::view`; `None`: nothing).
    pub fn shown(state: &AppState) -> Vec<(Screen, Option<String>)> {
        let screens = list_named();
        let st = state.get_settings();
        let on = if WANTED.load(SeqCst) { in_use(state, &screens, &st) } else { Vec::new() };
        let view = |s: &Screen| {
            if s.primary {
                crate::display_launch::is_running(&s.device).then(|| ON_MAIN.lock().unwrap().clone())
            } else {
                on.iter().find(|(x, _)| x.device == s.device).map(|(_, v)| v.to_string())
            }
        };
        screens.iter().map(|s| (s.clone(), view(s))).collect()
    }

    /// Show `view` on the screen `s` from now on (`None`: nothing).
    pub fn show(state: &Arc<AppState>, s: &Screen, view: Option<&str>) {
        if s.primary {
            // An ordinary window over the console, for now only: nothing to remember or keep.
            match view {
                Some(v) => {
                    *ON_MAIN.lock().unwrap() = v.into();
                    ask_for(s);
                }
                None => crate::display_launch::close_on(&s.device),
            }
            return;
        }
        let mut st = state.get_settings();
        let next = assigned(&list_named(), st.display_screen.as_ref(), &st.display_extra, WANTED.load(SeqCst), s, view);
        tracing::info!("Screen {} is to show {}", s.index + 1, view.map_or("nothing", |v| if v.is_empty() { "the slides" } else { v }));
        WANTED.store(next.is_some(), SeqCst);
        if let Some((main, extra)) = next {
            st.display_screen = Some(main);
            st.display_extra = extra;
            state.update_settings(st);
        }
        wake();
    }

    fn ask_for(s: &Screen) {
        *ASKED.lock().unwrap() = Some(s.device.clone());
        wake();
    }

    /// From the console: `s` is the projector's screen from now on.
    pub fn open(state: &Arc<AppState>, s: &Screen) {
        // With a single screen it is only for now: the projector comes later.
        if list().len() > 1 {
            let mut st = state.get_settings();
            st.display_extra.retain(|e| e.device != s.device);
            st.display_screen = Some(s.into());
            state.update_settings(st);
            WANTED.store(true, SeqCst);
        }
        ON_MAIN.lock().unwrap().clear();
        ask_for(s);
    }

    /// Quitting: from here on nothing is opened again.
    pub fn stop() {
        let _opening = OPENING.lock().unwrap();
        WANTED.store(false, SeqCst);
    }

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

    /// As [`list`], with the monitors' own names ("BenQ GL2460") where they tell them.
    pub fn list_named() -> Vec<Screen> {
        let mut screens = list();
        let names = names();
        for s in &mut screens {
            // The same monitor under the other kind of id: "MONITOR\\BNQ7F33\\{…}\\0002" here,
            // "\\\\?\\DISPLAY#BNQ7F33#5&…" there. They meet through the adapter's list.
            if let Some(name) = interface_of(&s.device).and_then(|i| names.iter().find(|(path, _)| path.eq_ignore_ascii_case(&i))) {
                s.label = name.1.clone();
            }
        }
        screens
    }

    fn interface_of(device: &str) -> Option<String> {
        let mut adapter: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        adapter.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        for a in 0..32 {
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), a, &mut adapter, 0) } == 0 {
                break;
            }
            for m in 0..16 {
                let mut dev = adapter;
                if unsafe { EnumDisplayDevicesW(adapter.DeviceName.as_ptr(), m, &mut dev, 0) } == 0 {
                    break;
                }
                if text(&dev.DeviceID) == device && unsafe { EnumDisplayDevicesW(adapter.DeviceName.as_ptr(), m, &mut dev, EDD_GET_DEVICE_INTERFACE_NAME) } != 0 {
                    return Some(text(&dev.DeviceID));
                }
            }
        }
        None
    }

    /// (interface path, name) of the monitors in use.
    fn names() -> Vec<(String, String)> {
        let (mut np, mut nm) = (0u32, 0u32);
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 {
                return Vec::new();
            }
            let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![std::mem::zeroed(); np as usize];
            let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![std::mem::zeroed(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
                return Vec::new();
            }
            paths.truncate(np as usize);
            let name = |p: &DISPLAYCONFIG_PATH_INFO| {
                let mut t: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
                t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
                t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
                t.header.adapterId = p.targetInfo.adapterId;
                t.header.id = p.targetInfo.id;
                (DisplayConfigGetDeviceInfo(&mut t.header) == 0).then(|| (text(&t.monitorDevicePath), text(&t.monitorFriendlyDeviceName)))
            };
            paths.iter().filter_map(name).filter(|(_, n)| !n.trim().is_empty()).collect()
        }
    }

    pub fn duplicated() -> bool {
        let (mut paths, mut modes) = (0u32, 0u32);
        let ok = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) } == 0;
        ok && paths >= 2 && list().len() == 1
    }

    struct Search<'a> {
        /// The process, or 0 for one that this OpenWorship didn't start; those in `not` are taken.
        pid: u32,
        not: &'a [usize],
        /// Its title, to know it by.
        title: &'a str,
        found: HWND,
    }

    unsafe extern "system" fn each_window(w: HWND, search: LPARAM) -> i32 {
        let search = unsafe { &mut *(search as *mut Search) };
        unsafe {
            if IsWindowVisible(w) == 0 || rect_of(w).is_some_and(|(_, _, w, h)| w == 0 || h == 0) {
                return 1;
            }
            let (title, class, pid) = (title_of(w), class_of(w), pid_of(w));
            // Not the browser's own bubbles and menus (an offer to translate the page, say): they
            // belong to the same program, but have an owner or are tool windows.
            // (So is a projector window once `out_of_the_way` had it, but that has its title.)
            let tool = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            let popup = !GetWindow(w, GW_OWNER).is_null() || (tool && !is_page_title(&title, search.title));
            let ours = search.pid != 0 && pid == search.pid && class.starts_with("Chrome_WidgetWin");
            let left_over = search.pid == 0
                && is_page_title(&title, search.title)
                && !search.not.contains(&(w as usize))
                && !crate::display_launch::started(pid);
            if !popup && (ours || left_over) {
                search.found = w;
                return 0;
            }
        }
        1
    }

    fn find_window(pid: u32, title: &str, not: &[usize]) -> Option<HWND> {
        let mut s = Search { pid, title, not, found: std::ptr::null_mut() };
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

    /// Take the window out of the taskbar and Alt+Tab. True when it was already.
    fn out_of_the_way(w: HWND) -> bool {
        const QUIET: u32 = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        unsafe {
            let style = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32;
            if style & QUIET == QUIET {
                return true;
            }
            // The taskbar looks at this only when a window is shown.
            ShowWindowAsync(w, SW_HIDE);
            SetWindowLongPtrW(w, GWL_EXSTYLE, ((style | QUIET) & !WS_EX_APPWINDOW) as isize);
            ShowWindowAsync(w, SW_SHOWNOACTIVATE);
        }
        false
    }

    struct ConsoleSearch {
        found: HWND,
    }

    /// The console's window: a browser showing its page. Not the projector's browser, whose page
    /// has the same title until it has loaded.
    fn console_window() -> Option<HWND> {
        unsafe extern "system" fn each(w: HWND, search: LPARAM) -> i32 {
            let search = unsafe { &mut *(search as *mut ConsoleSearch) };
            if unsafe { IsWindowVisible(w) } != 0 && !crate::display_launch::started(pid_of(w)) && is_console_window(&title_of(w), &class_of(w)) {
                search.found = w;
                return 0;
            }
            1
        }
        let mut s = ConsoleSearch { found: std::ptr::null_mut() };
        unsafe { EnumWindows(Some(each), &mut s as *mut _ as LPARAM) };
        (!s.found.is_null()).then_some(s.found)
    }

    /// Is `w` a window to type in?
    fn can_type(w: HWND) -> bool {
        // (Firefox opens links through an invisible window, and the icon next to the clock has one.)
        let there = !w.is_null() && unsafe { IsWindowVisible(w) } != 0;
        // The taskbar and the desktop have no use for the keyboard.
        there && !matches!(class_of(w).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "Progman" | "WorkerW")
    }

    /// The window that had the keyboard last, apart from the projector's: the console, mostly.
    static HAD_FOCUS: AtomicUsize = AtomicUsize::new(0);

    /// After the menu of the icon next to the clock, whose own window has the keyboard then.
    pub fn back_to_work() {
        let w = HAD_FOCUS.load(SeqCst) as HWND;
        if can_type(w) {
            unsafe { SetForegroundWindow(w) };
        }
    }

    /// Give the keyboard back to the window that had it (`before`), so its shortcuts and a clicker
    /// keep working after the projector window opened. Just after the program started that is the
    /// console, whatever had the keyboard until then. True when done; false to try again.
    fn give_focus_back(projector: HWND, before: HWND, at_start: bool) -> bool {
        let ours = |w: HWND| w as usize == PAGE.load(SeqCst) || WINDOWS.lock().unwrap().contains(&(w as usize));
        let usable = |w: HWND| w != projector && !ours(w) && can_type(w);
        let had = usable(before).then_some(before);
        let to = if at_start { console_window().or(had) } else { had.or_else(|| console_window()) };
        let now = unsafe { GetForegroundWindow() };
        if usable(now) {
            // The projector hasn't taken it yet, or somebody clicked elsewhere.
            return false;
        }
        let Some(to) = to else { return false };
        let me = unsafe { GetCurrentThreadId() };
        // Windows lets a program hand on the focus only from the thread that has it.
        let owner = unsafe { GetWindowThreadProcessId(projector, std::ptr::null_mut()) };
        unsafe {
            AttachThreadInput(me, owner, 1);
            // After a mouse click Windows allows it only to the program the last input came from:
            // a movement by nothing makes that us (as PowerToys does).
            let mut nothing: INPUT = std::mem::zeroed();
            nothing.r#type = INPUT_MOUSE;
            SendInput(1, &nothing, size_of::<INPUT>() as i32);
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

    /// The projector window on one monitor.
    struct Kept {
        device: String,
        /// `SavedScreen::view`
        view: String,
        /// The program that shows it (0: none started yet).
        pid: u32,
        opened: Instant,
        window: Option<usize>,
        hidden: bool,
        /// Of the window opened last: has it appeared?
        appeared: bool,
        said: bool,
        /// The window can be there a moment before it takes the keyboard: watched until then.
        focus_until: Option<Instant>,
        shown_since: Instant,
        wait: Duration,
        again_at: Instant,
        /// Tries left to change the window: a browser that changes it back must not flicker.
        quiet_tries: u32,
    }

    /// What the keeper knows about the rest of the screen.
    struct Around<'a> {
        state: &'a AppState,
        /// The windows on the other monitors.
        others: Vec<usize>,
        /// Who had the keyboard last, apart from the projector windows.
        had_focus: usize,
        at_start: bool,
    }

    impl Kept {
        fn new(device: &str, view: &str) -> Self {
            let now = Instant::now();
            Kept {
                device: device.into(),
                view: view.into(),
                pid: 0,
                opened: now,
                window: None,
                hidden: false,
                appeared: true,
                said: false,
                focus_until: None,
                shown_since: now,
                wait: Duration::ZERO,
                again_at: now,
                quiet_tries: 0,
            }
        }

        fn close(&mut self) {
            crate::display_launch::close_on(&self.device);
            // Its browser may be one from before a crash of ours.
            if let Some(w) = self.window.take() {
                unsafe { PostMessageW(w as HWND, WM_CLOSE, 0, 0) };
            }
            self.hidden = false;
        }

        fn launch(&mut self, s: &Screen, state: &AppState) {
            let _opening = OPENING.lock().unwrap();
            if !WANTED.load(SeqCst) {
                return; // quitting, or just switched off
            }
            let what = if self.view.is_empty() { "the slides" } else { &self.view };
            tracing::info!("Opening {what} on screen {} ({}x{} at {},{})", s.index + 1, s.width, s.height, s.left, s.top);
            crate::display_launch::close_on(&self.device);
            match crate::display_launch::launch_on(state.port, s, &self.view) {
                Ok(pid) => {
                    self.pid = pid;
                    self.opened = Instant::now();
                    self.appeared = false;
                    self.said = false;
                    self.focus_until = None;
                    *state.display_launched_at.lock().unwrap() = Some(self.opened);
                }
                Err(e) => {
                    tracing::warn!("Could not open the projector window: {e:#}");
                    self.again_at = Instant::now() + Duration::from_secs(60);
                }
            }
        }

        /// Open, place, hide or show the window, as things are now. `screen`: its monitor, if it
        /// is connected. True: something is still moving, look again soon.
        fn tick(&mut self, screen: Option<&Screen>, around: &Around) -> bool {
            if self.window.is_some_and(|w| unsafe { IsWindow(w as HWND) } == 0) {
                tracing::info!("The projector window was closed");
                self.window = None;
                self.hidden = false;
                self.wait = wait_to_reopen(self.shown_since.elapsed(), self.wait);
                self.again_at = Instant::now() + self.wait;
            }
            if self.window.is_none() {
                let title = if SavedScreen::is_stage(&self.view) { STAGE_TITLE } else { PROJECTOR_TITLE };
                let mut found = (self.pid != 0).then(|| find_window(self.pid, title, &[])).flatten();
                if found.is_none() && !crate::display_launch::is_running(&self.device) {
                    // One left from before a crash of ours: also when its browser took the window
                    // that we wanted to open.
                    found = find_window(0, title, &around.others);
                }
                if let Some(w) = found {
                    self.window = Some(w as usize);
                    self.shown_since = Instant::now();
                    self.quiet_tries = 3;
                }
            }
            let Some(w) = self.window.map(|w| w as HWND) else {
                let coming = !self.appeared && self.opened.elapsed() < SLOW_START;
                if let Some(s) = screen
                    && !coming
                    && Instant::now() >= self.again_at
                {
                    self.launch(s, around.state);
                }
                if !self.appeared && !self.said && self.opened.elapsed() > Duration::from_secs(30) {
                    self.said = true;
                    tracing::warn!("The projector window did not appear within 30 s");
                }
                return !self.appeared && !self.said;
            };
            let desktop = DESKTOP.load(SeqCst) && self.appeared && !SavedScreen::is_stage(&self.view);
            let Some(s) = screen.filter(|_| !desktop) else {
                // "Desktop": the real one, which the page in the window can't show. Or the
                // projector is off or unplugged: not over the console meanwhile.
                if !self.hidden {
                    if screen.is_none() {
                        tracing::info!("The projector's screen is gone: its window waits until it is back");
                    }
                    unsafe { ShowWindowAsync(w, SW_HIDE) };
                    self.hidden = true;
                }
                return false;
            };
            if self.hidden {
                unsafe { ShowWindowAsync(w, SW_SHOWNOACTIVATE) };
                self.hidden = false;
            }
            let mut moving = !place(w, s);
            if !self.appeared {
                self.appeared = true;
                self.focus_until = Some(Instant::now() + FOCUS_WATCH);
            }
            let had_focus = around.had_focus as HWND;
            if let Some(until) = self.focus_until {
                if give_focus_back(w, had_focus, around.at_start) || Instant::now() > until {
                    self.focus_until = None;
                } else {
                    moving = true;
                }
            } else {
                // Somebody clicked on it: the console's keys must go on working. (Looked at again
                // soon: a click has two halves.)
                if unsafe { GetForegroundWindow() } == w {
                    give_focus_back(w, had_focus, false);
                    moving = true;
                }
                // Hides it for a moment, so only when the keyboard is where it belongs.
                if self.quiet_tries > 0 && !out_of_the_way(w) {
                    self.quiet_tries -= 1;
                    moving = true;
                }
            }
            moving
        }
    }

    /// The screen the slides are on.
    fn projector<'a>(on: &[(&'a Screen, &str)], screens: &'a [Screen], settings: &AppSettings) -> Option<&'a Screen> {
        let slides = on.iter().find(|(s, v)| v.is_empty() && !s.primary).map(|(s, _)| *s);
        slides.or_else(|| choose(screens, settings.display_screen.as_ref()))
    }

    /// The same for a web page's window (src/web_window.rs), which never fills the main screen.
    fn page_screen(state: &AppState) -> Option<Screen> {
        real_pixels();
        let (screens, settings) = (list(), state.get_settings());
        let on = if WANTED.load(SeqCst) { in_use(state, &screens, &settings) } else { Vec::new() };
        projector(&on, &screens, &settings).filter(|s| !s.primary).cloned()
    }

    /// Where a web page opens: over the slides, or with no projector in a corner, as videos do.
    pub fn page_place(state: &AppState) -> Option<Place> {
        if let Some(s) = page_screen(state) {
            return Some(Place { left: s.left, top: s.top, width: s.width, height: s.height, kiosk: true });
        }
        let (left, top, width, height) = corner()?;
        Some(Place { left, top, width, height, kiosk: false })
    }

    fn corner() -> Option<Rect> {
        video_rect(&list(), 0, None)
    }

    /// Is a projector window above `w`?
    fn slides_above(w: HWND) -> bool {
        let slides = WINDOWS.lock().unwrap().clone();
        let mut above = w;
        for _ in 0..1000 {
            above = unsafe { GetWindow(above, GW_HWNDPREV) };
            if above.is_null() {
                return false;
            }
            if slides.contains(&(above as usize)) {
                return true;
            }
        }
        false
    }

    /// The window with a web page, kept over the slides like a projector window on its monitor.
    pub struct PageWindow {
        window: Option<usize>,
        /// It has been there.
        appeared: bool,
        /// Without a window since then.
        missing: Instant,
        /// It fills a projector, and isn't in a corner of the only screen.
        over_slides: bool,
        /// Tries left to put it in the corner; from then on it is where the user moves it.
        corner_tries: u32,
        focus_until: Option<Instant>,
        quiet_tries: u32,
    }

    impl Drop for PageWindow {
        fn drop(&mut self) {
            PAGE.store(0, SeqCst);
        }
    }

    impl PageWindow {
        /// `over_slides`: it was opened to fill the projector, which may be gone by now.
        pub fn new(over_slides: bool) -> Self {
            PageWindow {
                window: None,
                appeared: false,
                missing: Instant::now(),
                over_slides,
                corner_tries: 10,
                focus_until: None,
                quiet_tries: 3,
            }
        }

        pub fn appeared(&self) -> bool {
            self.appeared
        }

        /// `pid`: its browser. True: something is still moving, look again soon. `None`: it was
        /// closed, or the projector it was on is gone.
        pub fn keep(&mut self, pid: u32, state: &AppState) -> Option<bool> {
            real_pixels();
            let custom = state.get_settings().display_custom_geometry;
            let screen = if custom { None } else { page_screen(state) };
            if self.over_slides && screen.is_none() {
                return None;
            }
            self.over_slides = screen.is_some();
            if self.window.is_some_and(|w| unsafe { IsWindow(w as HWND) } == 0) {
                // Closed, or the browser put another in its place.
                self.window = None;
                self.missing = Instant::now();
            }
            if self.window.is_none() {
                // (By its program: the title is the page's own. This one is nobody's.)
                self.window = find_window(pid, "\0", &[]).map(|w| w as usize);
                PAGE.store(self.window.unwrap_or(0), SeqCst);
                if self.window.is_some() {
                    self.appeared = true;
                    self.focus_until = Some(Instant::now() + FOCUS_WATCH);
                    self.quiet_tries = 3;
                }
            }
            let Some(w) = self.window.map(|w| w as HWND) else {
                return (!page_given_up(self.appeared, self.missing.elapsed())).then_some(true);
            };
            let mut moving = match &screen {
                Some(s) => {
                    let there = place(w, s);
                    if there && slides_above(w) {
                        unsafe { SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
                    }
                    !there
                }
                // Where the settings say, as the browser reads them: like the projector page there.
                None if custom => false,
                None => self.to_the_corner(w),
            };
            let had_focus = HAD_FOCUS.load(SeqCst) as HWND;
            if let Some(until) = self.focus_until {
                if give_focus_back(w, had_focus, false) || Instant::now() > until {
                    self.focus_until = None;
                } else {
                    moving = true;
                }
            } else if screen.is_some() {
                // Somebody clicked in the page: the console's keys must go on working.
                if unsafe { GetForegroundWindow() } == w {
                    give_focus_back(w, had_focus, false);
                    moving = true;
                }
                if self.quiet_tries > 0 && !out_of_the_way(w) {
                    self.quiet_tries -= 1;
                    moving = true;
                }
            }
            Some(moving)
        }

        /// The browser was told the place in real pixels and takes them for its own bigger ones
        /// where Windows enlarges everything (125%, 150%): much of the window would be off the screen.
        fn to_the_corner(&mut self, w: HWND) -> bool {
            let Some((left, top, width, height)) = corner().filter(|r| self.corner_tries > 0 && rect_of(w) != Some(*r)) else {
                self.corner_tries = 0;
                return false;
            };
            self.corner_tries -= 1;
            let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS;
            unsafe { SetWindowPos(w, std::ptr::null_mut(), left, top, width as i32, height as i32, flags) };
            true
        }
    }

    /// Watch the monitors for as long as the program runs. `auto_open`: show the slides on their
    /// screens by itself, and keep them there.
    pub fn start(state: Arc<AppState>, auto_open: bool) {
        WANTED.store(auto_open, SeqCst);
        set_mask(state.snapshot().layers.mask);
        let run = move || {
            let _ = KEEPER.set(std::thread::current());
            real_pixels();
            let started = Instant::now();
            let mut kept: Vec<Kept> = Vec::new();
            // The main screen, when that is the chosen one: opened once, as an ordinary window,
            // or nobody could get rid of it.
            let mut on_main: Option<String> = None;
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
                let wanted = WANTED.load(SeqCst) && !settings.display_custom_geometry;
                let on = if wanted { in_use(&state, &screens, &settings) } else { Vec::new() };

                let asked = ASKED.lock().unwrap().take();
                if let Some(k) = kept.iter_mut().find(|k| asked.as_ref() == Some(&k.device)) {
                    // It is there already, but the user doesn't see it: a new one.
                    k.close();
                    k.again_at = Instant::now();
                }
                let main = screens.iter().find(|s| s.primary);
                if let Some(s) = main {
                    let chosen = on.iter().any(|(x, _)| *x == s);
                    if asked.as_ref() == Some(&s.device) || (chosen && on_main.as_ref() != Some(&s.device)) {
                        crate::display_launch::close_on(&s.device);
                        if let Err(e) = crate::display_launch::launch_on(state.port, s, &ON_MAIN.lock().unwrap()) {
                            tracing::warn!("Could not open the projector window: {e:#}");
                        }
                    } else if on_main.is_some() && !chosen {
                        // Another screen was chosen.
                        crate::display_launch::close_on(&s.device);
                    }
                    on_main = chosen.then(|| s.device.clone());
                }

                kept.retain_mut(|k| {
                    let connected = screens.iter().any(|s| s.device == k.device);
                    let stays = if connected { on.iter().any(|(s, v)| s.device == k.device && *v == k.view && !s.primary) } else { wanted && k.window.is_some() };
                    if !stays {
                        k.close();
                    }
                    stays
                });
                for (s, view) in on.iter().filter(|(s, _)| !s.primary) {
                    if !kept.iter().any(|k| k.device == s.device) {
                        kept.push(Kept::new(&s.device, view));
                    }
                }

                let now = unsafe { GetForegroundWindow() };
                if can_type(now) && now as usize != PAGE.load(SeqCst) && !crate::display_launch::started(pid_of(now)) && !kept.iter().any(|k| k.window == Some(now as usize)) {
                    HAD_FOCUS.store(now as usize, SeqCst);
                }
                let mut moving = false;
                for i in 0..kept.len() {
                    let others = kept.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, k)| k.window).collect();
                    let around = Around { state: &state, others, had_focus: HAD_FOCUS.load(SeqCst), at_start: started.elapsed() < Duration::from_secs(30) };
                    let screen = screens.iter().find(|s| s.device == kept[i].device);
                    moving |= kept[i].tick(screen, &around);
                }
                *WINDOWS.lock().unwrap() = kept.iter().filter_map(|k| k.window).collect();

                // Videos go with the slides: not over the musicians' chords.
                let projector = projector(&on, &screens, &settings);
                crate::video_surface::set_rect(video_rect(&screens, settings.video_screen, projector));
                std::thread::park_timeout(if moving { TICK_PLACING } else { TICK });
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
        SavedScreen { index: 1, label: String::new(), device: device.into(), left, top: 0, width, height, view: String::new() }
    }

    #[test]
    fn a_closed_projector_window_comes_back_but_a_crashing_browser_gets_a_rest() {
        let s = Duration::from_secs;
        assert_eq!(wait_to_reopen(s(600), s(0)), s(0), "closed in the middle of a service");
        assert_eq!(wait_to_reopen(s(600), s(60)), s(0), "the crashes are over");
        let mut wait = s(0);
        let waits: Vec<u64> = (0..8)
            .map(|_| {
                wait = wait_to_reopen(s(3), wait);
                wait.as_secs()
            })
            .collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
    }

    #[test]
    fn a_page_whose_window_is_gone_is_given_up_but_a_slow_start_is_not() {
        let s = Duration::from_secs;
        assert!(!page_given_up(true, s(1)), "the browser may put another in its place");
        assert!(page_given_up(true, s(4)));
        assert!(!page_given_up(false, s(60)), "an old laptop");
        assert!(page_given_up(false, s(121)));
    }

    #[test]
    fn a_fresh_install_takes_the_second_screen() {
        // The laptop needn't be first in Windows' list.
        let s = [screen(0, "PROJ", 1280, 1024, 768, false), screen(1, "LAPTOP", 0, 1280, 800, true)];
        assert_eq!(choose(&s, None).unwrap().device, "PROJ");
    }

    #[test]
    fn the_projector_window_is_known_by_its_title() {
        assert!(is_page_title("OpenWorship Projector", PROJECTOR_TITLE));
        assert!(is_page_title("OpenWorship Projector - [InPrivate]", PROJECTOR_TITLE));
        assert!(!is_page_title("OpenWorship Projector - Google Chrome", PROJECTOR_TITLE), "a tab in the user's own browser");
        assert!(!is_page_title("Translate page from Bulgarian?", PROJECTOR_TITLE));
    }

    #[test]
    fn the_console_is_known_by_its_browser_window() {
        assert!(is_console_window("OpenWorship — Mozilla Firefox", "MozillaWindowClass"));
        assert!(is_console_window("OpenWorship and 2 more pages - Personal - Microsoft Edge", "Chrome_WidgetWin_1"));
        assert!(!is_console_window("OpenWorship Projector - [InPrivate]", "Chrome_WidgetWin_1"));
        assert!(!is_console_window("OpenWorship", "CabinetWClass"), "its folder in Explorer");
    }

    fn three() -> Vec<Screen> {
        vec![screen(0, "laptop", 0, 1280, 800, true), screen(1, "projector", 1280, 1920, 1080, false), screen(2, "foyer", 3200, 1920, 1080, false)]
    }

    fn names(on: Vec<(&Screen, &str)>) -> Vec<String> {
        on.iter().map(|(s, view)| if view.is_empty() { s.device.clone() } else { format!("{}={view}", s.device) }).collect()
    }

    #[test]
    fn every_screen_can_show_something_of_its_own() {
        let all = three();
        // The menu knows the monitors by their names, the keeper doesn't.
        let named = |s: &Screen| Screen { label: "BenQ".into(), ..s.clone() };
        // A fresh install: the second screen. Then the foyer gets the slides as well.
        assert_eq!(names(shown_on(&all, None, &[])), ["projector"]);
        let (main, extra) = assigned(&all, None, &[], true, &named(&all[2]), Some("")).unwrap();
        assert_eq!(names(shown_on(&all, Some(&main), &extra)), ["projector", "foyer"]);
        // Then the musicians' chords, and an output on the projector.
        let (main, extra) = assigned(&all, Some(&main), &extra, true, &named(&all[2]), Some("chords")).unwrap();
        let (main, extra) = assigned(&all, Some(&main), &extra, true, &named(&all[1]), Some("lobby")).unwrap();
        assert_eq!(names(shown_on(&all, Some(&main), &extra)), ["projector=lobby", "foyer=chords"]);
        // The foyer's TV is off for a while: it keeps what it had, whatever else is changed.
        assert_eq!(names(shown_on(&all[..2], Some(&main), &extra)), ["projector=lobby"]);
        let (main, extra) = assigned(&all[..2], Some(&main), &extra, true, &all[1], Some("")).unwrap();
        assert_eq!(names(shown_on(&all, Some(&main), &extra)), ["projector", "foyer=chords"]);
        // Nothing on the projector, then on the last one: that isn't remembered.
        let (main, extra) = assigned(&all, Some(&main), &extra, true, &named(&all[1]), None).unwrap();
        assert_eq!(names(shown_on(&all, Some(&main), &extra)), ["foyer=chords"]);
        assert_eq!(assigned(&all, Some(&main), &extra, true, &all[2], None), None);
        // On again.
        let (main, extra) = assigned(&all, Some(&main), &extra, false, &all[1], Some("")).unwrap();
        assert_eq!(names(shown_on(&all, Some(&main), &extra)), ["projector"]);
        // Only the laptop is left: never over the console.
        assert!(shown_on(&all[..1], Some(&main), &[(&all[0]).into()]).is_empty());
    }

    #[test]
    fn a_choice_survives_an_unplugged_screen() {
        let all = three();
        let saved = SavedScreen { view: "stage".into(), ..(&all[1]).into() };
        let two = [all[0].clone(), all[2].clone()];
        // The foyer stands in for the projector, with the slides.
        assert_eq!(names(shown_on(&two, Some(&saved), &[])), ["foyer"]);
        let (main, extra) = assigned(&two, Some(&saved), &[], true, &all[2], Some("chords")).unwrap();
        assert_eq!(names(shown_on(&all, Some(&main), &extra)), ["foyer=chords", "projector=stage"]);
        assert_eq!(assigned(&two, Some(&saved), &[], true, &all[2], None), None);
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
