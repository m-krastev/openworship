//! The icon in the Mac's menu bar: shows that OpenWorship is running when no browser window is
//! open, opens the console, switches the projector to black, theme only or the desktop and back,
//! and quits. The Windows one is in src/tray.rs.
//!
//! macOS wants all of this on the program's first thread, so there the server runs on another
//! one ([`with_main_thread`]). Being a proper Mac app also means that opening OpenWorship again
//! from Finder shows the console, and that logging out closes mpv and the projector window.

use crate::state::AppState;
use crate::sync::Mutex;
use crate::tray::{SCREEN, live, open_console, texts};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSApplicationTerminateReply, NSBezierPath, NSColor, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSSquareStatusItemLength, NSStatusBar,
    NSStatusItem, NSWindingRule,
};
use objc2_foundation::{NSActivityOptions, NSPoint, NSProcessInfo, NSRect, NSSize, NSString};
use std::cell::{Cell, OnceCell};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

/// How the server's thread hands its state to the first thread once it is up.
static TO_MAIN: Mutex<Option<Sender<Arc<AppState>>>> = Mutex::new(None);

/// Run `work` (the whole server) on a thread of its own and keep this one, the first, for the
/// menu bar. The program ends when `work` does.
pub fn with_main_thread(work: impl FnOnce() + Send + 'static) -> ! {
    let (tx, rx) = channel();
    *TO_MAIN.lock().unwrap() = Some(tx);
    let run = move || {
        // The server gone and only the icon left would look as if all were well.
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_ok();
        std::process::exit(if ok { 0 } else { 101 });
    };
    // As much stack as the first thread has.
    let server = std::thread::Builder::new().name("server".into()).stack_size(8 << 20).spawn(run).expect("a thread for the server");
    if let Ok(state) = rx.recv()
        && let Some(mtm) = MainThreadMarker::new()
    {
        run_app(state, mtm);
    }
    let _ = server.join();
    std::process::exit(0)
}

/// Show the icon, unless nobody is at the screen (started over SSH, or as a system service):
/// macOS ends a program that asks for a menu bar there.
pub fn start(state: Arc<AppState>) {
    if !at_the_screen() {
        tracing::info!("No screen session: running without the menu bar icon");
        return;
    }
    if let Some(tx) = TO_MAIN.lock().unwrap().as_ref() {
        let _ = tx.send(state);
    }
}

fn at_the_screen() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSessionCopyCurrentDictionary() -> *const std::ffi::c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const std::ffi::c_void);
    }
    let session = unsafe { CGSessionCopyCurrentDictionary() };
    if session.is_null() {
        return false;
    }
    unsafe { CFRelease(session) };
    true
}

struct Ivars {
    state: Arc<AppState>,
    item: OnceCell<Retained<NSStatusItem>>,
    /// The question is on the screen.
    asking: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OpenWorshipMenuBar"]
    #[ivars = Ivars]
    struct MenuBar;

    unsafe impl NSObjectProtocol for MenuBar {}

    unsafe impl NSApplicationDelegate for MenuBar {
        /// Opened again from Finder or the Dock: Macs don't start a second copy.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopened(&self, _app: &NSApplication, _windows: bool) -> bool {
            open_console(&self.ivars().state);
            false
        }

        /// Logging out or shutting down: close as the console's Quit does. The program ends by
        /// itself when that is done, which is the answer macOS waits for.
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            self.quit_now();
            NSApplicationTerminateReply::TerminateLater
        }
    }

    unsafe impl NSMenuDelegate for MenuBar {
        /// The console's language, or what the projector shows, may have changed since the menu was last open.
        #[unsafe(method(menuNeedsUpdate:))]
        fn needs_update(&self, menu: &NSMenu) {
            self.fill(menu);
        }
    }

    impl MenuBar {
        #[unsafe(method(openConsole:))]
        fn open_clicked(&self, _sender: Option<&AnyObject>) {
            open_console(&self.ivars().state);
        }

        #[unsafe(method(setScreen:))]
        fn screen_clicked(&self, item: &NSMenuItem) {
            if let Some(mode) = usize::try_from(item.tag()).ok().and_then(|i| SCREEN.get(i)) {
                self.ivars().state.set_mask(*mode);
            }
        }

        #[unsafe(method(quitOpenWorship:))]
        fn quit_clicked(&self, _sender: Option<&AnyObject>) {
            if self.ivars().asking.get() {
                return;
            }
            if !live(&self.ivars().state) || self.ask() {
                tracing::info!("Quit from the menu bar");
                self.quit_now();
            }
        }
    }
);

impl MenuBar {
    fn new(state: Arc<AppState>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { state, item: OnceCell::new(), asking: Cell::new(false) });
        unsafe { msg_send![super(this), init] }
    }

    /// As the console's Quit does (/api/quit).
    fn quit_now(&self) {
        self.ivars().state.quit.notify_one();
    }

    fn fill(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        let t = texts(&self.ivars().state.get_settings().language);
        let mask = self.ivars().state.snapshot().layers.mask;
        menu.removeAllItems();
        self.add(menu, t.open, sel!(openConsole:));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        for (i, (mode, name)) in SCREEN.iter().zip(t.screen).enumerate() {
            let item = self.add(menu, name, sel!(setScreen:));
            item.setTag(i as isize);
            if *mode == mask {
                item.setState(NSControlStateValueOn);
            }
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        self.add(menu, t.quit, sel!(quitOpenWorship:));
    }

    fn add(&self, menu: &NSMenu, title: &str, action: Sel) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &NSString::from_str(title),
                Some(action),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(self)) };
        menu.addItem(&item);
        item
    }

    /// Something is on the projector: really quit?
    fn ask(&self) -> bool {
        self.ivars().asking.set(true);
        let alert = self.question();
        // In front of the browser, which has the keyboard.
        #[allow(deprecated)] // its replacement needs macOS 14
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        let answer = alert.runModal();
        self.ivars().asking.set(false);
        answer != NSAlertFirstButtonReturn
    }

    /// The first button, which Return presses, keeps OpenWorship running.
    fn question(&self) -> Retained<NSAlert> {
        let t = texts(&self.ivars().state.get_settings().language);
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        let (question, detail) = t.confirm.split_once("? ").map_or((t.confirm.to_string(), ""), |(q, d)| (format!("{q}?"), d));
        alert.setMessageText(&NSString::from_str(&question));
        alert.setInformativeText(&NSString::from_str(detail));
        alert.addButtonWithTitle(&NSString::from_str(t.cancel)).setKeyEquivalent(&NSString::from_str("\r"));
        alert.addButtonWithTitle(&NSString::from_str(t.quit)).setKeyEquivalent(&NSString::new());
        alert
    }
}

/// The cross of the download page's logo, cut out of a rounded square. A "template": macOS draws
/// it black or white to suit the menu bar.
fn icon() -> Retained<NSImage> {
    let draw = block2::RcBlock::new(|r: NSRect| {
        let u = r.size.width / 32.0;
        let square = NSRect::new(NSPoint::new(2.0 * u, 2.0 * u), NSSize::new(28.0 * u, 28.0 * u));
        let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(square, 6.5 * u, 6.5 * u);
        // The cross as one outline, from its top left corner; y goes up.
        let (l, rt, top, bottom) = (14.2 * u, 17.8 * u, 25.5 * u, 6.5 * u);
        let (al, ar, at, ab) = (9.0 * u, 23.0 * u, 20.8 * u, 17.2 * u);
        path.moveToPoint(NSPoint::new(l, top));
        for (x, y) in [(rt, top), (rt, at), (ar, at), (ar, ab), (rt, ab), (rt, bottom), (l, bottom), (l, ab), (al, ab), (al, at), (l, at)] {
            path.lineToPoint(NSPoint::new(x, y));
        }
        path.closePath();
        path.setWindingRule(NSWindingRule::EvenOdd);
        NSColor::blackColor().setFill();
        path.fill();
        objc2::runtime::Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(18.0, 18.0), false, &draw);
    image.setTemplate(true);
    image
}

fn run_app(state: Arc<AppState>, mtm: MainThreadMarker) {
    // macOS slows down programs without a window ("App Nap"): the clocks, countdowns and slides
    // must not wait. The Mac itself may still go to sleep. Held for good.
    let awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Showing slides on the projector and phones"),
    );
    std::mem::forget(awake);

    let app = NSApplication::sharedApplication(mtm);
    // In the menu bar only: no Dock icon, no menus of its own.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let bar = MenuBar::new(state, mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*bar)));

    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
    if let Some(button) = item.button(mtm) {
        let image = icon();
        image.setAccessibilityDescription(Some(&NSString::from_str("OpenWorship")));
        button.setImage(Some(&image));
        button.setToolTip(Some(&NSString::from_str("OpenWorship")));
    }
    let menu = NSMenu::new(mtm);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*bar)));
    item.setMenu(Some(&menu));
    let _ = bar.ivars().item.set(item);
    // Until the server's thread ends the program.
    app.run();
}
