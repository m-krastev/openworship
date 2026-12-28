#![recursion_limit = "256"]
// Release builds on Windows run without a console window: OpenWorship opens its console in the
// browser, logs to a file, and quits from the console's menu or the icon next to the clock.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod api_extras;
mod api_maintenance;
mod api_pictures;
mod api_song_audio;
mod atomic;
mod auth;
mod auth_api;
mod autostart;
mod backup;
mod backup_api;
mod bgcache;
mod bibleimport;
#[cfg(test)]
mod compat_tests;
mod db;
mod display_launch;
mod instance;
mod screens;
#[cfg(windows)]
mod job;
#[cfg(windows)]
mod video_surface;
#[cfg(test)]
mod extras_tests;
#[cfg(test)]
mod lan_guard_tests;
#[cfg(test)]
mod webpage_tests;
#[cfg(test)]
mod live_background_tests;
mod extra_options;
mod file_picker;
mod fonts;
#[cfg(test)]
mod fuzz_tests;
#[cfg(test)]
mod fuzz_util;
mod integrations;
mod model;
mod mpv;
mod mpv_options;
#[cfg(all(test, unix))]
mod mpv_tests;
mod obs_api;
mod obs_text;
mod openlp_settings;
mod osz;
mod outputs;
mod outputs_api;
mod osz_pictures;
mod otz;
mod otz_api;
mod overlays;
mod overlays_api;
mod pco;
mod pco_api;
mod pco_links;
mod pco_lyrics;
mod pdf;
mod pictures;
mod playlists_api;
mod presentations;
mod print;
mod songexport;
mod lyrics;
mod speaker_notes;
mod songimport;
mod own_words;
mod service_history;
mod service_templates;
mod state;
mod server_port;
mod streaming;
mod sync;
mod texts;
mod tray;
#[cfg(target_os = "macos")]
mod tray_mac;
mod updates;
mod video_thumbs;
mod web;
mod webbible;
mod webpage;
mod web_control;
mod web_preview;
mod web_window;
mod xml;
mod youtube;
mod zip_limits;

use anyhow::Context;
use clap::Parser;
use clap::builder::FalseyValueParser;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(
    name = "openworship",
    version,
    about = "Fast, lightweight Rust + Svelte church presentation engine"
)]
struct Args {
    /// Path to OpenLP Data directory (auto-detected if omitted)
    #[arg(long, env = "OPENWORSHIP_DATA_DIR")]
    data_dir: Option<PathBuf>,

    /// Bind address
    #[arg(long, default_value = "0.0.0.0", env = "OPENWORSHIP_HOST")]
    host: String,

    /// HTTP / WebSocket port (default: the one saved in Settings, else 4317, else the next free one)
    #[arg(long, env = "OPENWORSHIP_PORT")]
    port: Option<u16>,

    /// Don't open the console (and projector window) in the browser at startup
    #[arg(long, env = "OPENWORSHIP_NO_OPEN", value_parser = FalseyValueParser::new())]
    no_open: bool,

    /// No icon next to the clock (Windows) or in the menu bar (Mac)
    #[arg(long, env = "OPENWORSHIP_NO_TRAY", value_parser = FalseyValueParser::new())]
    no_tray: bool,

    /// Close a running OpenWorship (as its Quit menu does) and exit. The installer runs this
    /// before it replaces or removes the program.
    #[arg(long)]
    quit: bool,
}

/// No console window to print to (Windows release builds).
const NO_CONSOLE: bool = cfg!(all(windows, not(debug_assertions)));

fn main() {
    let args = Args::parse();
    let server = move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("the async runtime");
        runtime.block_on(start(args));
    };
    // The Mac's menu bar needs the first thread; the server gets another.
    #[cfg(target_os = "macos")]
    tray_mac::with_main_thread(server);
    #[cfg(not(target_os = "macos"))]
    server();
}

async fn start(args: Args) {
    if args.quit {
        // Before logging starts: the log file belongs to the running copy.
        quit_running(args.port).await;
        return;
    }
    // Single-instance enforcement on the host PC (before rotating logs or binding any port):
    // normal launches without `--port` never spawn a second OpenWorship process.
    let _instance_guard = if args.port.is_none() {
        match acquire_host_singleton(&args).await {
            Singleton::Proceed(guard) => guard,
            Singleton::HandledByRunning => return,
        }
    } else {
        None
    };
    init_logging();
    if let Err(e) = run(args).await {
        tracing::error!("{e:#}");
        if NO_CONSOLE {
            display_launch::show_error(&format!("OpenWorship could not start:\n\n{e:#}"));
        } else {
            eprintln!("Error: {e:#}");
        }
        std::process::exit(1);
    }
}

enum Singleton {
    Proceed(Option<instance::InstanceGuard>),
    HandledByRunning,
}

/// Claim the host single-instance lock. If another copy is already running (or still starting up
/// on an older laptop), wait briefly for it to answer, open its console, and exit cleanly. If the
/// previous copy was shutting down and releases the lock while we wait, take over seamlessly.
async fn acquire_host_singleton(args: &Args) -> Singleton {
    match instance::try_acquire() {
        instance::LockResult::Acquired(g) => return Singleton::Proceed(Some(g)),
        instance::LockResult::Unavailable => return Singleton::Proceed(None),
        instance::LockResult::AlreadyRunning => {}
    }

    let deadline = std::time::Instant::now() + STARTING;
    loop {
        let mut ports = Vec::new();
        for p in [server_port::running(), server_port::saved(), Some(server_port::DEFAULT_PORT)] {
            if let Some(port) = p
                && !ports.contains(&port)
            {
                ports.push(port);
            }
        }
        for port in ports {
            if already_running(port, ANSWER).await {
                show_running(args, port);
                return Singleton::HandledByRunning;
            }
        }
        // The earlier copy may have been quitting right as the user clicked OpenWorship again.
        match instance::try_acquire() {
            instance::LockResult::Acquired(g) => return Singleton::Proceed(Some(g)),
            instance::LockResult::Unavailable => return Singleton::Proceed(None),
            instance::LockResult::AlreadyRunning => {}
        }
        if std::time::Instant::now() >= deadline {
            // Still held, but no answer: it hangs, or this computer is very slow. There is no
            // console to open, so say what to do instead of closing without a word.
            const FROZEN: &str = "OpenWorship вече е стартиран, но още не отговаря. Изчакайте минута и опитайте пак. \
                Ако пак не се отвори, рестартирайте компютъра.\n\n\
                OpenWorship is already running but isn't answering yet. Wait a minute and try again. \
                If it still doesn't open, restart the computer.";
            if NO_CONSOLE && !args.no_open {
                display_launch::show_error(FROZEN);
            } else {
                eprintln!("{FROZEN}");
            }
            return Singleton::HandledByRunning;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}

/// Logs of earlier runs that are kept: a volunteer may start the program again more than once
/// before anybody looks at why it closed.
const OLD_LOGS: u32 = 3;

/// A new log, with the last runs' kept as `.log.1` (the newest) to `.log.3`.
///
/// OpenWorship started a second time while it runs (a double click too many) gets here too,
/// before it finds out. The log is then the running copy's: Windows refuses to rename it (see
/// `open_log`), so this start adds its lines to it, and no older log is pushed out.
fn rotate_and_create_log(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    if path.exists() {
        let old = |n: u32| path.with_extension(format!("log.{n}"));
        let aside = path.with_extension("log.0");
        if std::fs::rename(path, &aside).is_ok() {
            for n in (1..OLD_LOGS).rev() {
                let _ = std::fs::rename(old(n), old(n + 1));
            }
            let _ = std::fs::rename(&aside, old(1));
        }
    }
    open_log(path)
}

/// Open the log for adding to. On Windows nobody may rename or delete it while it is open.
fn open_log(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0x1 | 0x2); // FILE_SHARE_READ | FILE_SHARE_WRITE, without FILE_SHARE_DELETE
    }
    opts.open(path)
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_file = NO_CONSOLE
        .then(|| dirs::data_local_dir())
        .flatten()
        .map(|d| d.join("OpenWorship"))
        .and_then(|d| std::fs::create_dir_all(&d).ok().map(|_| d.join("openworship.log")))
        .and_then(|p| rotate_and_create_log(&p).ok());
    match log_file {
        Some(f) => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(f))
            .init(),
        None => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }
    install_panic_hook();
}

/// Record uncaught panics (with location and backtrace) in the log file so Windows builds
/// without a console window (`windows_subsystem = "windows"`) never lose crash diagnostics.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("unknown panic");
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown>".to_string());
        let bt = std::backtrace::Backtrace::force_capture();
        tracing::error!("Panic at {location}: {payload}\n{bt}");
        default_hook(info);
    }));
}

/// `--quit`: ask the OpenWorship on this computer to close (its Quit menu, which stops mpv too),
/// then wait up to 10 s for it to be gone. Nothing running: nothing to do.
async fn quit_running(port: Option<u16>) {
    let port = port.or_else(server_port::running).or_else(server_port::saved).unwrap_or(server_port::DEFAULT_PORT);
    if !already_running(port, ANSWER).await {
        return;
    }
    let Ok(client) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(3)).build() else {
        return;
    };
    let _ = client.post(format!("http://127.0.0.1:{port}/api/quit")).send().await;
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        if !already_running(port, ANSWER).await {
            // The port closes a moment before the process (and its file locks) is gone.
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            return;
        }
    }
}

/// How long a running OpenWorship may take to answer.
const ANSWER: std::time::Duration = std::time::Duration::from_secs(2);
/// The same for one that may be starting: it has its port at once, but answers only when the
/// songs and Bibles are open, which takes an old laptop a while.
const STARTING: std::time::Duration = std::time::Duration::from_secs(15);

/// Is an OpenWorship already answering on this port?
async fn already_running(port: u16, wait: std::time::Duration) -> bool {
    let Ok(client) = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(1))
        .timeout(wait)
        .build()
    else {
        return false;
    };
    match client.get(format!("http://127.0.0.1:{port}/api/info")).send().await {
        Ok(r) => r
            .json::<serde_json::Value>()
            .await
            .is_ok_and(|v| v.get("name").and_then(|n| n.as_str()) == Some("OpenWorship")),
        Err(_) => false,
    }
}

/// Started a second time (a volunteer double-clicked again): show the running one's console.
fn show_running(args: &Args, port: u16) {
    tracing::info!("OpenWorship is already running; opening its console");
    if !args.no_open {
        display_launch::open_url(&console_url(port));
    }
}

/// The console URL the browser opens. 127.0.0.1 (not "localhost") so the browser always
/// reaches us over IPv4 and keeps its screen permission for one origin.
fn console_url(port: u16) -> String {
    format!("{}/control", server_port::base_url("127.0.0.1", port))
}

/// Is it our own OpenWorship that has this port? One that is still opening the songs answers
/// late, so the port it noted gets a long wait, and any other program a short one.
async fn ours(args: &Args, port: u16) -> bool {
    if args.port.is_some() {
        return already_running(port, STARTING).await;
    }
    let first = [server_port::saved(), Some(server_port::DEFAULT_PORT)].contains(&Some(port));
    if first && already_running(port, ANSWER).await {
        return true;
    }
    // Two starts at once: the other one notes its port just after taking it.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    server_port::running() == Some(port) && already_running(port, STARTING).await
}

/// Start listening: on `--port` if given, else on the port saved in Settings, else on 4317, else
/// on one of the ports after it (Settings says why), so a volunteer is never left without a
/// console. `None`: OpenWorship is already running, and its console was opened instead.
async fn listen(args: &Args) -> anyhow::Result<Option<(tokio::net::TcpListener, u16)>> {
    let tries = server_port::tries(args.port, server_port::saved());
    // The running one may have another port: it was changed in Settings since, or was taken.
    if args.port.is_none()
        && let Some(port) = server_port::running().filter(|p| *p != tries[0])
        && already_running(port, STARTING).await
    {
        show_running(args, port);
        return Ok(None);
    }
    let host: std::net::IpAddr = args.host.trim_matches(['[', ']']).parse().with_context(|| format!("--host {}", args.host))?;
    match server_port::choose(&tries, |p| server_port::bind((host, p).into()), async |p| ours(args, p).await).await {
        server_port::Choice::Listen(l, port, problem) => {
            l.set_nonblocking(true)?;
            server_port::set_startup(server_port::Startup { fixed: args.port, problem });
            if args.port.is_none() {
                server_port::set_running(Some(port));
            }
            Ok(Some((tokio::net::TcpListener::from_std(l)?, port)))
        }
        server_port::Choice::Running(port) => {
            show_running(args, port);
            Ok(None)
        }
        server_port::Choice::Nothing(problem) => {
            let why = problem.and_then(|p| p.message).unwrap_or_else(|| "in use by another program".into());
            match args.port {
                Some(p) => anyhow::bail!("Port {p} cannot be used: {why} (pick another one with --port)"),
                None => anyhow::bail!(
                    "Port {} cannot be used: {why}. Ports {} to {} cannot be used either. \
                     Restart the computer, or start OpenWorship with --port and another number.",
                    tries[0], server_port::DEFAULT_PORT, tries[tries.len() - 1]
                ),
            }
        }
    }
}

async fn run(args: Args) -> anyhow::Result<()> {
    let (listener, port) = match listen(&args).await? {
        Some(l) => l,
        None => return Ok(()),
    };
    let own_port = args.port.is_none();

    let data_dir = args.data_dir.unwrap_or_else(db::detect_openlp_data_dir);
    tracing::info!("Using OpenLP data directory: {}", data_dir.display());

    let database = Arc::new(db::Database::open(data_dir)?);
    tracing::info!(
        "Loaded {} songs, {} Bible translations",
        database.songs.count(),
        database.bibles.list().len()
    );

    let mpv = mpv::MpvController::new();
    let mpv_for_shutdown = std::sync::Arc::clone(&mpv);
    let app_state = state::AppState::new(database, mpv, port);
    app_state.prepare_last_service();
    let open_on_start = app_state.get_settings().open_on_start;
    let quit_state = Arc::clone(&app_state);
    let obs_state = Arc::clone(&app_state);
    let web_state = Arc::clone(&app_state);
    // A web page left over the slides when OpenWorship ended without closing it.
    let leftover = Arc::clone(&app_state);
    std::thread::spawn(move || {
        leftover.web.close_leftover();
        leftover.web_preview.close_leftover();
    });
    // Daily backups: before the first song/custom-slide write of each day, and on a schedule.
    backup::install_hook(Arc::clone(&app_state.backup));
    backup::start(Arc::clone(&app_state.backup));
    // Companion's OpenLP API, OBS scenes, MIDI, OSC: only what Settings switched on.
    integrations::start(&app_state, &args.host);
    let integrations_state = Arc::clone(&app_state);
    // The icon next to the clock (Windows) or in the menu bar (Mac), until this function returns.
    let _tray = (!args.no_tray).then(|| tray::start(Arc::clone(&app_state)));
    let app = api::router(app_state);

    let ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());

    println!();
    println!("  OpenWorship v{} is running!", env!("CARGO_PKG_VERSION"));
    println!("  ----------------------------------------");
    let base = server_port::base_url(&ip, port);
    println!("  Control : {base}/control");
    println!("  Phone   : {base}/remote");
    println!("  Display : {base}/display");
    println!("  Stage   : {base}/stage");
    println!("  OBS     : {base}/obs");
    println!("  ----------------------------------------");
    println!();

    let console_url = format!("{}/control", server_port::base_url("127.0.0.1", port));
    // The slides on the second screen, now or when one is connected (src/screens.rs).
    #[cfg(windows)]
    screens::start(Arc::clone(&quit_state), open_on_start && !args.no_open);
    if open_on_start && !args.no_open {
        // Not on Windows: the console opens the projector window on the remembered monitor.
        display_launch::open_url(&console_url);
    }

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = shutdown_signal() => {},
                _ = quit_state.quit.notified() => tracing::info!("Quit from the console"),
            }
            // Now, not when every console has its answer: some wait for a picture of the page.
            tokio::task::spawn_blocking(move || {
                quit_state.web.stop();
                quit_state.web_preview.stop();
            });
        })
        .await?;
    if own_port {
        server_port::set_running(None);
    }
    integrations::stop(&integrations_state);
    // Don't leave the mpv player running (and a video on the projector) after OpenWorship exits.
    mpv_for_shutdown.shutdown().await;
    // OBS text files: don't leave the last slide on the stream, and flush queued state writes.
    let _ = tokio::task::spawn_blocking(move || {
        obs_state.obs_text.blank_and_flush();
        obs_state.flush_persisted();
    })
    .await;
    #[cfg(windows)]
    screens::stop();
    web_state.web.stop();
    web_state.web_preview.stop();
    display_launch::close_launched();
    Ok(())
}

/// Ctrl+C, a terminate signal, or (Windows) closing the console window.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let other = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(windows)]
    let other = async {
        if let Ok(mut s) = tokio::signal::windows::ctrl_close() {
            s.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        _ = ctrl_c => {},
        _ = other => {},
    }
    tracing::info!("Shutting down");
}

#[cfg(test)]
mod tests {
    use super::rotate_and_create_log;
    use std::io::Write;

    #[test]
    fn log_rotation_preserves_previous_crash_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("openworship.log");
        let prev = dir.path().join("openworship.log.1");

        // First startup: creates openworship.log, no .1 yet.
        {
            let mut f = rotate_and_create_log(&log).unwrap();
            writeln!(f, "run 1 panic").unwrap();
        }
        assert!(log.exists());
        assert!(!prev.exists());

        // Second startup: run 1 moves to .log.1, fresh openworship.log created.
        {
            let mut f = rotate_and_create_log(&log).unwrap();
            writeln!(f, "run 2 ok").unwrap();
        }
        assert_eq!(std::fs::read_to_string(&prev).unwrap().trim(), "run 1 panic");
        assert_eq!(std::fs::read_to_string(&log).unwrap().trim(), "run 2 ok");

        // Third startup: run 2 is the newest old log, and the crash is still there.
        {
            let _f = rotate_and_create_log(&log).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&prev).unwrap().trim(), "run 2 ok");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "");
        let older = |n: u32| std::fs::read_to_string(dir.path().join(format!("openworship.log.{n}"))).ok();
        assert_eq!(older(2).unwrap().trim(), "run 1 panic");
        // Only the last three are kept.
        for _ in 0..3 {
            rotate_and_create_log(&log).unwrap();
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1 + super::OLD_LOGS as usize);
        assert!(older(0).is_none() && older(4).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_second_start_leaves_the_running_copys_log_alone() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("openworship.log");
        let mut running = rotate_and_create_log(&log).unwrap();
        writeln!(running, "running").unwrap();
        writeln!(rotate_and_create_log(&log).unwrap(), "second start").unwrap();
        writeln!(running, "still running").unwrap();
        assert!(!dir.path().join("openworship.log.1").exists());
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 3);
    }
}
