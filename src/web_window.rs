//! A web page in a browser window over the slides, for sites that don't let themselves be shown
//! inside the projector page. It is there only while its item is live and not blanked: a page that
//! stays over the slides is the worst thing this could do.
//!
//! One thread opens and closes the window, always for what is wanted now, however quickly the
//! items change. The page has a browser profile of its own, so whoever uses that profile is the
//! page's browser: also when the program we started handed its window to one that was running
//! already (Chrome and Edge do that), or when it was left from before a crash of ours.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::display_launch::{self, Place};
use crate::state::AppState;
use crate::sync::Mutex;
use crate::web_control::{self, News, Visit};
use crate::webpage::Why;

/// The page's browser: its name among the windows we opened, and so its profile's.
const NAME: &str = "web page";
/// The one for the page in Preview, which has no window.
const HIDDEN: &str = "web preview";
/// How often to look whether the window is still there.
const TICK: Duration = Duration::from_millis(500);
#[cfg(windows)]
const TICK_PLACING: Duration = Duration::from_millis(150);
/// A slow laptop's browser may be nowhere to be seen for a while before its window is there.
#[cfg(windows)]
const STARTING: Duration = Duration::from_secs(10);

/// Unit tests never open the browser that is on this computer.
const TEST_BROWSER: Option<&str> = if cfg!(test) { Some("/usr/bin/true") } else { None };

type Gone = Box<dyn Fn(u64, Why) + Send + Sync>;
type Hear = Arc<dyn Fn(u64, News) + Send + Sync>;

struct Inner {
    name: String,
    state: Weak<AppState>,
    /// Another program than the projector's browser, for tests.
    browser: Option<PathBuf>,
    /// Which request the window is for, and what to show.
    want: Mutex<Option<(u64, Visit)>>,
    /// Held while a window is opened or closed.
    busy: Mutex<()>,
    quitting: AtomicBool,
    /// The window ended without being asked to, or could not be opened.
    gone: Gone,
    hear: Hear,
}

pub struct WebWindow {
    inner: Arc<Inner>,
    /// Started with the first page.
    worker: OnceLock<std::thread::Thread>,
}

impl WebWindow {
    pub fn new(state: Weak<AppState>, gone: impl Fn(u64, Why) + Send + Sync + 'static, hear: impl Fn(u64, News) + Send + Sync + 'static) -> Self {
        Self::with(NAME, state, TEST_BROWSER.map(PathBuf::from), Box::new(gone), Arc::new(hear))
    }

    /// For the page in Preview: every [`Visit`] is `hidden`.
    pub fn hidden(state: Weak<AppState>, gone: impl Fn(u64, Why) + Send + Sync + 'static, hear: impl Fn(u64, News) + Send + Sync + 'static) -> Self {
        Self::with(HIDDEN, state, TEST_BROWSER.map(PathBuf::from), Box::new(gone), Arc::new(hear))
    }

    fn with(name: &str, state: Weak<AppState>, browser: Option<PathBuf>, gone: Gone, hear: Hear) -> Self {
        let inner = Inner { name: name.into(), state, browser, want: Mutex::new(None), busy: Mutex::new(()), quitting: AtomicBool::new(false), gone, hear };
        Self { inner: Arc::new(inner), worker: OnceLock::new() }
    }

    /// The page to show (and the number `gone` gets), or none. Returns at once.
    pub fn want(&self, page: Option<(u64, Visit)>) {
        if page.is_none() && self.worker.get().is_none() {
            return;
        }
        *self.inner.want.lock().unwrap() = page;
        self.worker
            .get_or_init(|| {
                let inner = Arc::clone(&self.inner);
                let run = move || Worker { inner, up: None }.run();
                std::thread::Builder::new().name("web window".into()).spawn(run).expect("a thread for the web page").thread().clone()
            })
            .unpark();
    }

    /// At the start: the window from before a crash of ours. (One that is opened closes it itself.)
    pub fn close_leftover(&self) {
        let _busy = self.inner.busy.lock().unwrap();
        if self.worker.get().is_none() {
            close_browser(&self.inner.name);
        }
    }

    #[cfg(test)]
    pub fn wanted(&self) -> Option<Visit> {
        self.inner.want.lock().unwrap().as_ref().map(|(_, v)| v.clone())
    }

    /// Quitting: the window is closed when this returns, and none is opened again.
    pub fn stop(&self) {
        self.inner.quitting.store(true, SeqCst);
        *self.inner.want.lock().unwrap() = None;
        if let Some(worker) = self.worker.get() {
            self.inner.close();
            worker.unpark();
        }
    }
}

impl Drop for WebWindow {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Up {
    ask: u64,
    pid: u32,
    /// Not there since then. (A browser that hands over to another, or starts itself anew after an
    /// update, is gone for a moment.)
    missing: Option<Instant>,
    /// Told that it is gone: nothing left to watch.
    gone: bool,
    /// Its scrolling and clicking, for as long as the window is there.
    control: Option<web_control::Control>,
    #[cfg(windows)]
    window: Option<crate::screens::PageWindow>,
}

struct Worker {
    inner: Arc<Inner>,
    up: Option<Up>,
}

impl Worker {
    fn run(mut self) {
        while !self.inner.quitting.load(SeqCst) {
            let want = self.inner.want.lock().unwrap().clone();
            if self.up.as_ref().map(|u| u.ask) != want.as_ref().map(|(ask, _)| *ask) {
                if self.up.take().is_some() {
                    self.inner.close();
                } else if let Some((ask, visit)) = want {
                    self.up = Some(self.open(ask, visit));
                }
                // Something else may be wanted by now.
                continue;
            }
            match self.watch() {
                Some(wait) => std::thread::park_timeout(wait),
                None => std::thread::park(),
            }
        }
    }

    fn open(&self, ask: u64, visit: Visit) -> Up {
        let mut place = self.inner.state.upgrade().map_or(CORNER, |s| place(&s));
        if visit.hidden {
            // As large as on the projector. (Out of sight: some versions show an empty window.)
            place = Place { left: OUT_OF_SIGHT, top: OUT_OF_SIGHT, kiosk: false, ..place };
        }
        #[cfg(windows)]
        let window = (!visit.hidden).then(|| crate::screens::PageWindow::new(place.kiosk));
        let opened = self.inner.open(&visit, place);
        if let Err(e) = &opened {
            tracing::warn!("Could not open the web page's window: {e:#}");
            (self.inner.gone)(ask, Why::NoBrowser);
        }
        Up {
            ask,
            gone: opened.is_err(),
            missing: None,
            control: opened.is_ok().then(|| {
                let hear = Arc::clone(&self.inner.hear);
                web_control::start(display_launch::profile_dir(&self.inner.name), visit, self.inner.state.clone(), move |news| hear(ask, news))
            }),
            pid: opened.unwrap_or(0),
            #[cfg(windows)]
            window,
        }
    }

    /// Is the window still there, and in its place? When to look again (`None`: nothing to watch).
    fn watch(&mut self) -> Option<Duration> {
        let up = self.up.as_mut().filter(|u| !u.gone)?;
        #[cfg(windows)]
        let patience = if up.window.as_ref().is_some_and(|w| w.appeared()) { TICK } else { STARTING };
        #[cfg(not(windows))]
        let patience = TICK;
        // (Unit tests' stand-in for Preview's browser ends at once, which isn't what they are about.)
        let patience = if cfg!(test) && self.inner.name == HIDDEN { Duration::from_secs(60) } else { patience };
        if display_launch::is_running(&self.inner.name) || owner(&self.inner.name).is_some() {
            up.missing = None;
        } else if up.missing.get_or_insert_with(Instant::now).elapsed() > patience {
            tracing::info!("The web page's window was closed");
            // Said to be closed, it doesn't turn up after all.
            self.inner.close();
            (up.gone, up.control) = (true, None);
            (self.inner.gone)(up.ask, Why::Closed);
            return None;
        }
        #[cfg(windows)]
        if let (Some(window), Some(state)) = (&mut up.window, self.inner.state.upgrade()) {
            let pid = owner(&self.inner.name).unwrap_or(up.pid);
            match window.keep(pid, &state) {
                Some(moving) => return Some(if moving { TICK_PLACING } else { TICK }),
                None => {
                    // Closed with its browser still running, or the projector is gone: Windows would
                    // put the page over the console.
                    self.inner.close();
                    (up.gone, up.control) = (true, None);
                    (self.inner.gone)(up.ask, Why::Closed);
                    return None;
                }
            }
        }
        #[cfg(not(windows))]
        let _ = up.pid;
        Some(TICK)
    }
}

impl Inner {
    fn open(&self, visit: &Visit, place: Place) -> anyhow::Result<u32> {
        // Only an address that was looked at: never something the browser takes for a file or an option.
        let url = crate::webpage::address(&visit.page.url).ok_or_else(|| anyhow::anyhow!("not a web address"))?;
        let _busy = self.busy.lock().unwrap();
        anyhow::ensure!(!self.quitting.load(SeqCst), "OpenWorship is quitting");
        close_browser(&self.name);
        web_control::prepare(&display_launch::profile_dir(&self.name), visit.page.zoom);
        let state = self.state.upgrade();
        let own = state.as_ref().map(|s| crate::webpage::own_hosts(s)).unwrap_or_default();
        let mut args = web_control::browser_args(&own, state.map_or(0, |s| s.port), place.kiosk);
        if visit.hidden {
            args.extend(["--headless=new".into(), "--mute-audio".into()]);
        }
        let first = if visit.starts_empty() { web_control::EMPTY_PAGE } else { url.as_str() };
        display_launch::launch_page(&self.name, first, place, args, self.browser.as_deref())
    }

    fn close(&self) {
        let _busy = self.busy.lock().unwrap();
        close_browser(&self.name);
    }
}

/// End the browser called `name`, whoever started it.
fn close_browser(name: &str) {
    display_launch::close_on(name);
    let until = Instant::now() + Duration::from_secs(3);
    while let Some(pid) = owner(name) {
        if Instant::now() > until {
            tracing::warn!("The web page's browser (process {pid}) could not be closed");
            return;
        }
        end(pid);
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Without a projector: a window that leaves the console in sight.
const CORNER: Place = Place { left: 40, top: 40, width: 960, height: 540, kiosk: false };

const OUT_OF_SIGHT: i32 = -10000;

/// Where the slides are.
#[cfg(not(windows))]
fn place(state: &AppState) -> Place {
    let st = state.get_settings();
    if st.display_custom_geometry {
        return custom(&st);
    }
    st.display_screen.map_or(CORNER, |s| Place { left: s.left, top: s.top, width: s.width, height: s.height, kiosk: true })
}

#[cfg(windows)]
fn place(state: &AppState) -> Place {
    let st = state.get_settings();
    if st.display_custom_geometry { custom(&st) } else { crate::screens::page_place(state).unwrap_or(CORNER) }
}

fn custom(st: &crate::model::AppSettings) -> Place {
    Place { left: st.display_left, top: st.display_top, width: st.display_width, height: st.display_height, kiosk: false }
}

/// The browser that uses the profile called `name`: Chrome keeps its process id in a link there.
#[cfg(unix)]
fn owner(name: &str) -> Option<u32> {
    let profile = display_launch::profile_dir(name);
    let link = std::fs::read_link(profile.join("SingletonLock")).ok()?;
    let pid: u32 = link.to_str()?.rsplit_once('-')?.1.parse().ok()?;
    // The link stays when the browser is ended, and the number may be somebody else's by now.
    let ps = std::process::Command::new("ps").args(["-ww", "-o", "command=", "-p", &pid.to_string()]).output().ok()?;
    uses(&String::from_utf8_lossy(&ps.stdout), &profile).then_some(pid)
}

#[cfg(unix)]
fn uses(command: &str, profile: &Path) -> bool {
    command.contains(&format!("--user-data-dir={}", profile.display()))
}

#[cfg(unix)]
fn end(pid: u32) {
    if let Ok(pid) = i32::try_from(pid) {
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
}

/// The browser that uses the profile called `name`: it has a hidden window for messages, called as
/// the profile's folder (that is how a second start finds the first).
#[cfg(windows)]
fn owner(name: &str) -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowTextW, GetWindowThreadProcessId, HWND_MESSAGE};
    let folder = display_launch::profile_dir(name).file_name()?.to_str()?.to_ascii_lowercase();
    let class: Vec<u16> = "Chrome_MessageWindow\0".encode_utf16().collect();
    let mut w = std::ptr::null_mut();
    loop {
        w = unsafe { FindWindowExW(HWND_MESSAGE, w, class.as_ptr(), std::ptr::null()) };
        if w.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let n = unsafe { GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        if is_profile(&title, &folder) {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(w, &mut pid) };
            return (pid != 0).then_some(pid);
        }
    }
}

/// (By the folder's name alone: Windows has more than one way to write the path to it.)
#[cfg(any(windows, test))]
fn is_profile(title: &str, folder: &str) -> bool {
    Path::new(&title.replace('\\', "/")).file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(folder))
}

#[cfg(windows)]
fn end(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    unsafe {
        let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !p.is_null() {
            TerminateProcess(p, 0);
            CloseHandle(p);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in browser: notes how it was started and does what `then` says.
    struct Browser {
        dir: tempfile::TempDir,
        name: String,
    }

    /// Runs until it is ended, with its command line as Chrome's.
    const STAYS: &str = "exec perl -e 'sleep 60' -- \"$@\"";
    /// Hands its window to a browser that is running already, and ends.
    const HANDS_OVER: &str = r#"for a in "$@"; do case "$a" in --user-data-dir=*) profile="${a#--user-data-dir=}";; esac; done
mkdir -p "$profile"
perl -e 'sleep 60' -- "$@" >/dev/null 2>&1 &
ln -sfn "host-$!" "$profile/SingletonLock""#;

    fn page(url: &str) -> Visit {
        Visit { page: crate::model::WebPage { url: url.into(), window: true, zoom: 100 }, spot: None, hidden: false }
    }

    impl Browser {
        fn new(then: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("log");
            let exe = dir.path().join("browser");
            std::fs::write(&exe, format!("#!/bin/sh\necho \"$$ $*\" >> '{}'\n{then}\n", log.display())).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self { name: format!("test {}", dir.path().display()), dir }
        }

        fn window(&self, gone: impl Fn(u64, Why) + Send + Sync + 'static) -> WebWindow {
            WebWindow::with(&self.name, Weak::new(), Some(self.dir.path().join("browser")), Box::new(gone), Arc::new(|_, _| {}))
        }

        /// The command lines so far: process id and arguments.
        fn starts(&self) -> Vec<(u32, String)> {
            let log = std::fs::read_to_string(self.dir.path().join("log")).unwrap_or_default();
            log.lines().filter_map(|l| l.split_once(' ')).map(|(pid, args)| (pid.parse().unwrap(), args.into())).collect()
        }

        fn running(&self) -> bool {
            display_launch::is_running(&self.name) || owner(&self.name).is_some()
        }
    }

    impl Drop for Browser {
        fn drop(&mut self) {
            close_browser(&self.name);
            let _ = std::fs::remove_dir_all(display_launch::profile_dir(&self.name));
        }
    }

    fn wait(what: &str, mut done: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < until, "waited for: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn alive(pid: u32) -> bool {
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }

    #[test]
    fn a_page_gets_a_browser_of_its_own_and_loses_it() {
        let b = Browser::new(STAYS);
        let w = b.window(|_, why| panic!("{why:?}"));
        w.want(Some((1, page("https://example.org/a b?x=1"))));
        wait("the browser", || !b.starts().is_empty());
        let (pid, args) = b.starts().remove(0);
        assert!(args.starts_with("--app=https://example.org/a%20b?x=1 --window-position=40,40 --window-size=960,540 "), "{args}");
        assert!(!args.contains("--kiosk"), "no projector: never over the console");
        assert!(args.contains(&format!("--user-data-dir={}", display_launch::profile_dir(&b.name).display())), "{args}");
        assert!(args.contains("--deny-permission-prompts") && args.contains("--block-new-web-contents"));
        assert_ne!(display_launch::profile_dir(NAME), display_launch::profile_dir(""), "not the projector's");
        assert!(b.running());
        w.want(None);
        wait("its end", || !b.running() && !alive(pid));
        assert_eq!(b.starts().len(), 1);
    }

    #[test]
    fn the_one_for_preview_has_no_window_and_no_sound() {
        let b = Browser::new(STAYS);
        let w = b.window(|_, why| panic!("{why:?}"));
        w.want(Some((1, Visit { hidden: true, ..page("https://example.org/") })));
        wait("the browser", || !b.starts().is_empty());
        let (_, args) = b.starts().remove(0);
        assert!(args.starts_with("--app=data:text/html,"), "it goes to the page only when we are asked: {args}");
        assert!(args.contains(" --headless=new") && args.contains(" --mute-audio") && !args.contains("--kiosk"), "{args}");
        assert!(args.contains(" --window-position=-10000,-10000 --window-size=960,540 ") && args.contains(" --host-resolver-rules="), "{args}");
        assert!(!args.contains("example.org"));
        assert_ne!(display_launch::profile_dir(HIDDEN), display_launch::profile_dir(NAME));
    }

    #[test]
    fn quick_changes_leave_only_the_last_one() {
        let b = Browser::new(STAYS);
        let w = b.window(|ask, why| panic!("{ask} {why:?}"));
        for ask in 1..=40 {
            w.want(if ask % 3 == 0 { None } else { Some((ask, page(&format!("https://example.org/{ask}")))) });
            std::thread::sleep(Duration::from_millis(ask % 7));
        }
        wait("the last page", || b.starts().last().is_some_and(|(pid, args)| args.contains("example.org/40") && alive(*pid)));
        let starts = b.starts();
        let (last, before) = starts.split_last().unwrap();
        assert!(before.iter().all(|(pid, _)| *pid == last.0 || !alive(*pid)), "an earlier page is still there");
        w.want(Some((41, page("https://example.org/41"))));
        w.want(None);
        wait("nothing", || !b.running());
        std::thread::sleep(Duration::from_millis(300));
        assert!(b.starts().iter().all(|(pid, _)| !alive(*pid)));
    }

    #[test]
    fn a_window_handed_to_a_running_browser_is_closed_too() {
        let b = Browser::new(HANDS_OVER);
        let gone = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&gone);
        let w = b.window(move |_, _| told.store(true, SeqCst));
        w.want(Some((1, page("https://example.org/"))));
        wait("the other browser", || owner(&b.name).is_some());
        let first = owner(&b.name).unwrap();
        std::thread::sleep(TICK * 3);
        assert!(alive(first) && !gone.load(SeqCst), "the page is still there");
        // One that a crash left behind makes room for the next page.
        w.want(Some((2, page("https://example.org/2"))));
        wait("the next one", || owner(&b.name).is_some_and(|pid| pid != first));
        let second = owner(&b.name).unwrap();
        w.stop();
        wait("both to end", || !alive(first) && !alive(second));
        assert!(owner(&b.name).is_none(), "the link that is left names nobody");
        w.want(Some((3, page("https://example.org/3"))));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(b.starts().len(), 2, "nothing opens once we are quitting");
    }

    #[test]
    fn a_window_that_is_closed_by_hand_is_told_once_and_not_opened_again() {
        let b = Browser::new(STAYS);
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let w = b.window(move |ask, why| tx.lock().unwrap().send((ask, why)).unwrap());
        w.want(Some((7, page("https://example.org/"))));
        wait("the browser", || !b.starts().is_empty());
        end(b.starts()[0].0);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok((7, Why::Closed)));
        assert!(rx.recv_timeout(TICK * 2).is_err());
        assert_eq!(b.starts().len(), 1);
        // "Try again" asks anew.
        w.want(Some((8, page("https://example.org/"))));
        wait("a new one", || b.starts().len() == 2 && b.running());
    }

    #[test]
    fn no_browser_and_no_address() {
        let b = Browser::new(STAYS);
        std::fs::remove_file(b.dir.path().join("browser")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let w = b.window(move |ask, why| tx.lock().unwrap().send((ask, why)).unwrap());
        w.want(Some((1, page("https://example.org/"))));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok((1, Why::NoBrowser)));
        w.want(Some((2, page("file:///etc/passwd"))));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok((2, Why::NoBrowser)));
    }

    #[test]
    fn the_profile_is_known_however_its_path_is_written() {
        let folder = "openworship-display-profile-12ab34cd";
        assert!(is_profile(r"C:\Users\CHURCH~1\AppData\Local\Temp\OpenWorship-Display-Profile-12ab34cd", folder));
        assert!(!is_profile(r"C:\Users\Church\AppData\Local\Google\Chrome\User Data", folder));
        assert!(!is_profile(r"C:\Temp\openworship-display-profile", folder));
        assert!(uses("chrome --app=x --user-data-dir=/tmp/p --no-first-run", Path::new("/tmp/p")));
        assert!(!uses("vim /tmp/p", Path::new("/tmp/p")));
    }
}
