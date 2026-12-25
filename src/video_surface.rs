//! Where mpv draws videos on Windows: a plain black surface of our own over the projector, which
//! mpv gets with `--wid`. mpv then has no window of its own: nothing in the taskbar, nothing to
//! drag to the other screen, and it never takes the keyboard from the console. The surface shows
//! only while a video plays (sound alone shows nothing); src/screens.rs says where it goes.

use crate::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GW_CHILD, GetMessageW, GetWindow, HWND_TOPMOST, IsWindowVisible, MA_NOACTIVATE,
    MSG, PostMessageW, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow, WM_CLOSE,
    WM_MOUSEACTIVATE, WM_TIMER, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::screens::Rect;

struct Surface {
    window: Option<usize>,
    rect: Option<Rect>,
}

static SURFACE: Mutex<Surface> = Mutex::new(Surface { window: None, rect: None });

/// The surface's window, made the first time. `None`: mpv opens a window of its own instead.
pub fn handle() -> Option<usize> {
    let mut s = SURFACE.lock().unwrap();
    if s.window.is_none() {
        let rect = s.rect.unwrap_or((0, 0, 640, 360));
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("video surface".into()).spawn(move || run(rect, tx)).ok()?;
        s.window = rx.recv_timeout(Duration::from_secs(5)).ok().flatten();
        if s.window.is_none() {
            tracing::warn!("No surface for videos: mpv opens its own window");
        }
    }
    s.window
}

/// Whether a video (not audio-only) is actively playing in mpv. Driven by `MpvController` so
/// the topmost video surface hides immediately when a video stops or finishes, even if mpv keeps
/// an idle child window around.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Blank/Theme/Desktop mask is on: hide the video surface so the projector shows Black, Theme,
/// or the real Desktop underneath.
static ASIDE: AtomicBool = AtomicBool::new(false);

fn wake_surface() {
    if let Some(w) = SURFACE.lock().unwrap().window {
        unsafe { PostMessageW(w as HWND, WM_TIMER, 1, 0) };
    }
}

pub fn set_active(on: bool) {
    if ACTIVE.swap(on, SeqCst) != on {
        wake_surface();
    }
}

pub fn step_aside(on: bool) {
    if ASIDE.swap(on, SeqCst) != on {
        wake_surface();
    }
}

/// Move it (the projector was chosen, connected or changed its resolution).
pub fn set_rect(rect: Option<Rect>) {
    let Some(rect) = rect else { return };
    let mut s = SURFACE.lock().unwrap();
    if s.rect == Some(rect) {
        return;
    }
    s.rect = Some(rect);
    if let Some(w) = s.window {
        let (l, t, wd, h) = rect;
        unsafe { SetWindowPos(w as HWND, std::ptr::null_mut(), l, t, wd as i32, h as i32, SWP_NOACTIVATE | SWP_NOZORDER) };
    }
}

fn run(rect: Rect, ready: mpsc::Sender<Option<usize>>) {
    let class: Vec<u16> = "OpenWorshipVideo\0".encode_utf16().collect();
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(on_message);
        wc.hInstance = module;
        wc.hbrBackground = GetStockObject(BLACK_BRUSH);
        wc.lpszClassName = class.as_ptr();
        RegisterClassExW(&wc);
        let (l, t, w, h) = rect;
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            l,
            t,
            w as i32,
            h as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        );
        if window.is_null() {
            let _ = ready.send(None);
            return;
        }
        SetTimer(window, 1, 100, None);
        let _ = ready.send(Some(window as usize));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn on_message(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // mpv's picture is a child window that exists only while there is a video.
            WM_TIMER => {
                let playing = ACTIVE.load(SeqCst) && !GetWindow(window, GW_CHILD).is_null();
                let shown = IsWindowVisible(window) != 0;
                let show = playing && !ASIDE.load(SeqCst);
                if show && !shown {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOMOVE, SWP_NOSIZE};
                    SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                } else if !show && shown {
                    ShowWindow(window, SW_HIDE);
                }
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            // Alt+F4 or "Close window": the player in it would be gone until a restart.
            WM_CLOSE => 0,
            _ => DefWindowProcW(window, msg, w, l),
        }
    }
}
