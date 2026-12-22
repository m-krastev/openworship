//! The icon in Windows' notification area (next to the clock): shows that OpenWorship is running
//! when no browser window is open, opens the console, switches the projector to black, theme only
//! or the desktop and back, and quits.
//!
//! One thread with a hidden window that sleeps until Windows sends it something. An ordinary
//! hidden window, not a message-only one: those don't get "TaskbarCreated", which Explorer sends
//! after it restarts and the icons have to be added again. The Mac's is in src/tray_mac.rs;
//! nothing on Linux.

use crate::model::{LayersState, MaskMode};
use crate::state::AppState;
use std::sync::Arc;

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Texts {
    pub open: &'static str,
    /// What the projector shows, in the order of [`SCREEN`].
    pub screen: [&'static str; 4],
    /// What a screen can show (Windows, where the program itself keeps the windows on them):
    /// nothing, the slides, the stage view, chords.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub views: [&'static str; 4],
    #[cfg_attr(not(windows), allow(dead_code))]
    pub screen_no: &'static str,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub main_screen: &'static str,
    pub quit: &'static str,
    /// The console's own question (`quit_confirm` in web/src/lib/i18n.js).
    pub confirm: &'static str,
    /// On the Mac's question; Windows writes its own Yes and No.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub cancel: &'static str,
}

/// The console's buttons over the live slide. One of them is marked in the menu.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) const SCREEN: [MaskMode; 4] = [MaskMode::Normal, MaskMode::Black, MaskMode::Theme, MaskMode::Desktop];

/// The console's language (Settings): English when it is English, else Bulgarian.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn texts(language: &str) -> &'static Texts {
    if language == "en" {
        &Texts {
            open: "Open OpenWorship",
            screen: ["Show slides", "Black screen", "Theme only", "Desktop"],
            views: ["Nothing", "Slides", "Stage view", "Chords"],
            screen_no: "Screen",
            main_screen: "main",
            quit: "Quit OpenWorship",
            confirm: "Quit OpenWorship? The projector screen and any playing video will stop.",
            cancel: "Cancel",
        }
    } else {
        &Texts {
            open: "Отвори OpenWorship",
            screen: ["Покажи слайда", "Черен екран", "Само тема", "Работен плот"],
            views: ["Нищо", "Слайдове", "Сцена", "Акорди"],
            screen_no: "Екран",
            main_screen: "основен",
            quit: "Изход от OpenWorship",
            confirm: "Да се спре ли OpenWorship? Прожекцията и пуснатото видео ще спрат.",
            cancel: "Отказ",
        }
    }
}

/// A screen's line in the menu: "Screen 2 · BenQ GL2460: Slides".
#[cfg_attr(not(windows), allow(dead_code))]
fn screen_line(t: &Texts, s: &crate::screens::Screen, shows: &str) -> String {
    let main = if s.primary { format!(" ({})", t.main_screen) } else { String::new() };
    // "Generic PnP Monitor" is Windows' word for one it knows nothing about.
    let name = if s.label.is_empty() || s.label.starts_with("Generic") { format!("{}×{}", s.width, s.height) } else { s.label.clone() };
    no_shortcut(&format!("{} {}{main} · {name}: {shows}", t.screen_no, s.index + 1))
}

/// In a menu an & would underline the next letter.
#[cfg_attr(not(windows), allow(dead_code))]
fn no_shortcut(s: &str) -> String {
    s.replace('&', "&&")
}

/// What a screen can show, by `SavedScreen::view`: `None` nothing, then the slides, the stage
/// view, chords and the outputs made in the console.
#[cfg_attr(not(windows), allow(dead_code))]
fn choices(t: &Texts, outputs: &[crate::outputs::Output]) -> Vec<(Option<String>, String)> {
    let own = [None, Some(""), Some("stage"), Some("chords")];
    let mut all: Vec<_> = own.iter().zip(t.views).map(|(v, name)| (v.map(String::from), name.to_string())).collect();
    all.extend(outputs.iter().filter(|o| o.id != crate::outputs::MAIN).map(|o| {
        let name = if o.name.trim().is_empty() { &o.id } else { &o.name };
        (Some(o.id.clone()), name.clone())
    }));
    all
}

/// Would quitting now be noticed in the hall? Then the tray asks first. The last slide is kept
/// from one run to the next, so it only counts while a projector window is open. Black, theme
/// only and desktop count too: they hide a slide in the middle of a service.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn something_live(layers: &LayersState, overlay_on: bool, projector_open: bool, media_playing: bool) -> bool {
    let props = &layers.props;
    let shown = layers.slide.item.is_some()
        || props.logo_visible
        || props.countdown_target.is_some()
        || props.alert_text.is_some()
        || overlay_on;
    media_playing || (projector_open && shown)
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn live(state: &AppState) -> bool {
    let snap = state.snapshot();
    let projector_open = state.display_clients.load(std::sync::atomic::Ordering::SeqCst) > 0;
    something_live(&snap.layers, !snap.overlays.active.is_empty(), projector_open, snap.mpv.playing)
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn open_console(state: &AppState) {
    let base = crate::server_port::base_url("127.0.0.1", state.port);
    crate::display_launch::open_url(&format!("{base}/control"));
}

/// The icon as an icon resource holds it (a 32-bit bitmap, bottom row first, then an empty mask):
/// the cross on dark red of the download page (site/index.html), drawn for this very size with
/// its lines on whole pixels, so it is sharp at any scaling.
#[cfg_attr(not(windows), allow(dead_code))]
fn icon_image(size: u32) -> Vec<u8> {
    const RED: [u8; 3] = [0x7a, 0x2b, 0x24];
    const CREAM: [u8; 3] = [0xf4, 0xed, 0xe1];
    let s = size as i32;
    // Positions in the logo's 32 units.
    let at = |units: f32| (units * s as f32 / 32.0).round() as i32;
    let mut line = at(2.6).max(2);
    // As even or odd as the size: the upright line is then exactly in the middle.
    line += (s - line) % 2;
    let left = (s - line) / 2;
    let (top, arm, bar) = (at(6.0), at(9.0), at(13.0) - line / 2);
    let in_cross = |x: i32, y: i32| {
        ((left..left + line).contains(&x) && (top..s - top).contains(&y)) || ((arm..s - arm).contains(&x) && (bar..bar + line).contains(&y))
    };
    // How much of a pixel the rounded square covers, from 4 x 4 points in it.
    let radius = 7.0 * s as f32 / 32.0;
    let alpha = |x: i32, y: i32| {
        let from_corner = |p: f32| (radius - p).max(p - (s as f32 - radius)).max(0.0);
        let point = |i: i32| ((i % 4) as f32 + 0.5) / 4.0;
        let inside = (0..16).filter(|i| from_corner(x as f32 + point(*i)).hypot(from_corner(y as f32 + point(i / 4))) <= radius).count();
        (inside * 255 / 16) as u8
    };

    let mask_row = size.div_ceil(32) * 4;
    let mut out = Vec::with_capacity((40 + size * size * 4 + mask_row * size) as usize);
    // BITMAPINFOHEADER: the height counts the picture and the mask.
    out.extend(40u32.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend((size * 2).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.resize(40, 0);
    for y in (0..s).rev() {
        for x in 0..s {
            let [r, g, b] = if in_cross(x, y) { CREAM } else { RED };
            out.extend([b, g, r, alpha(x, y)]);
        }
    }
    out.resize(out.len() + (mask_row * size) as usize, 0);
    out
}

/// The icon, for as long as this lives.
#[must_use]
pub struct Tray(());

/// Show the icon.
pub fn start(state: Arc<AppState>) -> Tray {
    #[cfg(windows)]
    win::start(state);
    #[cfg(target_os = "macos")]
    crate::tray_mac::start(state);
    #[cfg(not(any(windows, target_os = "macos")))]
    drop(state);
    Tray(())
}

impl Drop for Tray {
    /// Windows would leave the icon of a program that is gone there until the mouse passes over it.
    fn drop(&mut self) {
        #[cfg(windows)]
        win::remove();
    }
}

#[cfg(windows)]
mod win {
    use super::{SCREEN, choices, icon_image, no_shortcut, screen_line, texts};
    use crate::state::AppState;
    use crate::sync::Mutex;
    use std::cell::{Cell, OnceCell};
    use std::ptr::{null, null_mut};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, GetSystemMetricsForDpi, SetThreadDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NINF_KEY,
        NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CheckMenuRadioItem, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW,
        GetForegroundWindow, GetLastActivePopup, GetMessageW, IDYES, KillTimer, LR_DEFAULTCOLOR, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST,
        MB_YESNO, MF_BYCOMMAND, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, MessageBoxW, PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
        SetForegroundWindow, SetMenuDefaultItem, SetTimer, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
        WM_APP, WM_CONTEXTMENU, WM_DPICHANGED, WM_NULL, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    /// From the icon: the mouse or the keyboard on it.
    const WM_ICON: u32 = WM_APP + 1;
    /// To ourselves: add the icon, or draw it again.
    const WM_ADD: u32 = WM_APP + 2;
    const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
    const MENU_OPEN: usize = 1;
    const MENU_QUIT: usize = 2;
    /// And the next ones, in the order of SCREEN.
    const MENU_SCREEN: usize = 10;
    /// What each monitor shows: this + the monitor's number * VIEWS + the choice's.
    const MENU_ON: usize = 100;
    const VIEWS: usize = crate::outputs::MAX_OUTPUTS + 4;
    /// While Windows starts, the taskbar may not be ready: try again this often, for a minute.
    /// (If it comes later still, "TaskbarCreated" tells us.)
    const RETRY_MS: u32 = 2000;
    const RETRIES: u32 = 30;
    /// The second half of a double click, or an impatient click while the browser starts.
    const SAME_CLICK: Duration = Duration::from_millis(1500);

    /// The window the icon belongs to (0: none yet). `None` once the icon was removed for good.
    /// Held while the icon is added or removed, so it can't come back after it was removed.
    static WINDOW: Mutex<Option<usize>> = Mutex::new(Some(0));

    struct Ctx {
        state: Arc<AppState>,
        taskbar_created: u32,
        retries: Cell<u32>,
        opened: Cell<Option<Instant>>,
        /// The menu or the question is open: Windows still sends us clicks meanwhile.
        busy: Cell<bool>,
    }

    thread_local! {
        static CTX: OnceCell<Ctx> = const { OnceCell::new() };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn start(state: Arc<AppState>) {
        let spawned = std::thread::Builder::new().name("tray".into()).spawn(move || unsafe { run(state) });
        if let Err(e) = spawned {
            tracing::warn!("No icon next to the clock: {e}");
        }
    }

    pub fn remove() {
        // The thread itself ends with the program.
        if let Some(w) = WINDOW.lock().unwrap().take().filter(|w| *w != 0) {
            unsafe { Shell_NotifyIconW(NIM_DELETE, &data(w as HWND)) };
        }
    }

    unsafe fn run(state: Arc<AppState>) {
        unsafe {
            // Menu, question and icon in real pixels, not enlarged by Windows (this thread only).
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            CTX.with(|c| {
                let _ = c.set(Ctx { state, taskbar_created, retries: Cell::new(0), opened: Cell::new(None), busy: Cell::new(false) });
            });
            let class = wide("OpenWorshipTray");
            let module = GetModuleHandleW(null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(on_message);
            wc.hInstance = module;
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let title = wide("OpenWorship");
            let hwnd =
                CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), module, null());
            if hwnd.is_null() {
                tracing::warn!("No icon next to the clock: {}", std::io::Error::last_os_error());
                return;
            }
            PostMessageW(hwnd, WM_ADD, 0, 0);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        CTX.with(|c| unsafe {
            let Some(ctx) = c.get() else {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            };
            match msg {
                WM_ICON => match lparam as u32 & 0xffff {
                    NIN_SELECT | NIN_KEYSELECT => ctx.open(hwnd),
                    // Where the click was, or the icon itself when it came from the keyboard.
                    WM_CONTEXTMENU => ctx.menu(hwnd, wparam as i16 as i32, (wparam >> 16) as i16 as i32),
                    _ => {}
                },
                WM_ADD => ctx.add(hwnd),
                WM_TIMER => {
                    KillTimer(hwnd, wparam);
                    ctx.add(hwnd);
                }
                // Posted, not done here: these can arrive in the middle of adding the icon.
                WM_DPICHANGED => {
                    PostMessageW(hwnd, WM_ADD, 0, 0);
                }
                m if m == ctx.taskbar_created && m != 0 => {
                    ctx.retries.set(0);
                    PostMessageW(hwnd, WM_ADD, 0, 0);
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            0
        })
    }

    fn data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = hwnd;
        d.uID = 1;
        d
    }

    impl Ctx {
        /// Add the icon; if it is there already, draw it again (the scaling changed).
        unsafe fn add(&self, hwnd: HWND) {
            let mut window = WINDOW.lock().unwrap();
            if window.is_none() {
                return; // quitting
            }
            unsafe {
                let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd)).clamp(16, 256);
                let image = icon_image(size as u32);
                let icon = CreateIconFromResourceEx(image.as_ptr(), image.len() as u32, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR);
                let mut d = data(hwnd);
                d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
                d.uCallbackMessage = WM_ICON;
                d.hIcon = icon;
                for (to, from) in d.szTip.iter_mut().zip(wide("OpenWorship")) {
                    *to = from;
                }
                // A slow Explorer can add it and still answer too late: then it can be changed.
                let mut ok = Shell_NotifyIconW(NIM_ADD, &d) != 0 || Shell_NotifyIconW(NIM_MODIFY, &d) != 0;
                if ok {
                    d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    ok = Shell_NotifyIconW(NIM_SETVERSION, &d) != 0;
                }
                // The taskbar has its own copy.
                DestroyIcon(icon);
                *window = Some(hwnd as usize);
                if !ok && self.retries.get() < RETRIES {
                    self.retries.set(self.retries.get() + 1);
                    SetTimer(hwnd, 1, RETRY_MS, None);
                } else if !ok {
                    tracing::warn!("Windows didn't take the icon next to the clock");
                }
            }
        }

        /// The console in the browser: one tab for a double click.
        unsafe fn open(&self, hwnd: HWND) {
            if self.opened.get().is_some_and(|t| t.elapsed() < SAME_CLICK) {
                return;
            }
            self.opened.set(Some(Instant::now()));
            // Windows lets the browser come to the front only when we are there ourselves.
            unsafe { SetForegroundWindow(hwnd) };
            super::open_console(&self.state);
        }

        unsafe fn menu(&self, hwnd: HWND, x: i32, y: i32) {
            unsafe {
                if self.busy.get() {
                    // The question may be behind another window.
                    SetForegroundWindow(GetLastActivePopup(hwnd));
                    return;
                }
                self.busy.set(true);
                let t = texts(&self.state.get_settings().language);
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, MENU_OPEN, wide(t.open).as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                for (i, name) in t.screen.iter().enumerate() {
                    AppendMenuW(menu, MF_STRING, MENU_SCREEN + i, wide(name).as_ptr());
                }
                let mask = self.state.snapshot().layers.mask;
                if let Some(i) = SCREEN.iter().position(|m| *m == mask) {
                    let first = MENU_SCREEN as u32;
                    CheckMenuRadioItem(menu, first, first + SCREEN.len() as u32 - 1, first + i as u32, MF_BYCOMMAND);
                }
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                let screens = crate::screens::shown(&self.state);
                let choices = choices(t, &self.state.outputs.list());
                for (i, (s, view)) in screens.iter().enumerate() {
                    // (Gone with its parent.)
                    let sub = CreatePopupMenu();
                    let first = MENU_ON + i * VIEWS;
                    for (j, (_, name)) in choices.iter().enumerate().take(VIEWS) {
                        AppendMenuW(sub, MF_STRING, first + j, wide(&no_shortcut(name)).as_ptr());
                    }
                    let now = choices.iter().position(|(v, _)| v == view).unwrap_or(0);
                    CheckMenuRadioItem(sub, first as u32, (first + VIEWS - 1) as u32, (first + now) as u32, MF_BYCOMMAND);
                    // The only screen: it has the console.
                    let only = if screens.len() < 2 && view.is_none() { MF_GRAYED } else { 0 };
                    AppendMenuW(menu, MF_POPUP | only, sub as usize, wide(&screen_line(t, s, &choices[now].1)).as_ptr());
                }
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(menu, MF_STRING, MENU_QUIT, wide(t.quit).as_ptr());
                SetMenuDefaultItem(menu, MENU_OPEN as u32, 0);
                // Without these two the menu stays open when the user clicks somewhere else
                // (Microsoft's notes on TrackPopupMenu).
                SetForegroundWindow(hwnd);
                let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, 0, hwnd, null());
                PostMessageW(hwnd, WM_NULL, 0, 0);
                DestroyMenu(menu);
                // (Unless the menu was left by a click into another window.)
                if !matches!(chosen as usize, MENU_OPEN | MENU_QUIT) && GetForegroundWindow() == hwnd {
                    crate::screens::back_to_work();
                }
                match chosen as usize {
                    MENU_OPEN => self.open(hwnd),
                    i if i >= MENU_ON => {
                        let (screen, choice) = ((i - MENU_ON) / VIEWS, (i - MENU_ON) % VIEWS);
                        if let (Some((s, _)), Some((view, _))) = (screens.get(screen), choices.get(choice)) {
                            crate::screens::show(&self.state, s, view.as_deref());
                        }
                    }
                    i if (MENU_SCREEN..MENU_SCREEN + SCREEN.len()).contains(&i) => {
                        self.state.set_mask(SCREEN[i - MENU_SCREEN]);
                    }
                    MENU_QUIT if !super::live(&self.state) || ask(hwnd, t.confirm) => {
                        tracing::info!("Quit from the icon next to the clock");
                        // As the console's Quit does (/api/quit).
                        self.state.quit.notify_one();
                    }
                    _ => {}
                }
                self.busy.set(false);
            }
        }
    }

    /// Yes or No, with No for a hasty Enter.
    unsafe fn ask(hwnd: HWND, question: &str) -> bool {
        let style = MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
        unsafe { MessageBoxW(hwnd, wide(question).as_ptr(), wide("OpenWorship").as_ptr(), style) == IDYES }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_speaks_the_console_language() {
        assert_eq!(texts("en").quit, "Quit OpenWorship");
        assert_eq!(texts("bg").quit, "Изход от OpenWorship");
        assert_eq!(texts("bg").open, "Отвори OpenWorship");
        // Anything unknown: Bulgarian.
        assert_eq!(texts(""), texts("bg"));
    }

    #[test]
    fn the_wording_is_the_consoles() {
        let i18n = include_str!("../web/src/lib/i18n.js");
        for t in [texts("en"), texts("bg")] {
            assert!(i18n.contains(&format!("quit_app: '{}'", t.quit)));
            assert!(i18n.contains(&format!("quit_confirm: '{}'", t.confirm)));
            assert!(i18n.contains(&format!(" cancel: '{}'", t.cancel)));
        }
        for (key, name) in ["show_slide", "blank_screen", "blank_theme", "show_desktop"].iter().zip(texts("bg").screen) {
            assert!(i18n.contains(&format!("{key}: '{name}'")), "{name}");
        }
    }

    #[test]
    fn the_screens_are_named_so_people_know_them() {
        let mut s = crate::screens::Screen {
            index: 1, device: "x".into(), label: "BenQ GL2460".into(), left: 1280, top: 0, width: 1920, height: 1080, primary: false,
        };
        assert_eq!(screen_line(texts("en"), &s, "Slides"), "Screen 2 · BenQ GL2460: Slides");
        s.label = "Generic PnP Monitor".into();
        s.primary = true;
        assert_eq!(screen_line(texts("bg"), &s, "Нищо"), "Екран 2 (основен) · 1920×1080: Нищо");
    }

    #[test]
    fn a_screen_can_show_any_output() {
        use crate::outputs::Output;
        let lobby = Output { id: "lobby".into(), name: "Фоайе".into(), ..Output::default() };
        let all = choices(texts("bg"), &[Output::main(), lobby]);
        assert_eq!(all[0], (None, "Нищо".into()));
        assert_eq!(all[1], (Some(String::new()), "Слайдове".into()));
        assert_eq!(all[4], (Some("lobby".into()), "Фоайе".into()));
        assert_eq!(all.len(), 5, "the projector's own output is the slides");
    }

    #[test]
    fn asks_only_when_the_hall_would_notice() {
        let mut l = LayersState::default();
        assert!(!something_live(&l, false, true, false), "an empty projector");
        assert!(something_live(&l, false, false, true), "a video or song audio");
        assert!(something_live(&l, true, true, false), "an overlay");

        l.props.logo_visible = true;
        assert!(something_live(&l, false, true, false), "the logo");
        l.props.logo_visible = false;
        l.props.alert_text = Some("Кола с номер…".into());
        assert!(something_live(&l, false, true, false), "an alert");
        l.props.alert_text = None;

        l.slide.item = serde_json::from_value(serde_json::json!({
            "id": "1", "kind": "custom", "title": "x", "slides": []
        }))
        .unwrap();
        assert!(l.slide.item.is_some());
        assert!(something_live(&l, false, true, false), "a slide");
        l.mask = crate::model::MaskMode::Black;
        assert!(something_live(&l, false, true, false), "a slide behind black");
        assert!(!something_live(&l, true, false, false), "last week's slide, no projector window");
    }

    #[test]
    fn the_icon_is_sharp_at_every_scaling() {
        for size in [16u32, 20, 24, 28, 32, 40, 48, 64] {
            let img = icon_image(size);
            assert_eq!(img.len() as u32, 40 + size * size * 4 + size.div_ceil(32) * 4 * size);
            let px = |x: u32, y: u32| {
                let i = (40 + ((size - 1 - y) * size + x) * 4) as usize;
                [img[i + 2], img[i + 1], img[i], img[i + 3]]
            };
            let mid = size / 2;
            assert_eq!(px(0, 0)[3], 0, "round corner at {size}");
            assert_eq!(px(1, mid), [0x7a, 0x2b, 0x24, 255]);
            assert_eq!(px(mid, mid), [0xf4, 0xed, 0xe1, 255]);
            for y in 0..size {
                for x in 0..size {
                    assert_eq!(px(x, y), px(size - 1 - x, y), "the same on both sides at {size}");
                }
            }
        }
    }
}
