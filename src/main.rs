#![recursion_limit = "256"]
// Release builds on Windows run without a console window: OpenWorship opens its console in the
// browser, logs to a file, and quits from the console's menu.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod api_extras;
mod api_maintenance;
mod api_pictures;
mod atomic;
mod auth;
mod auth_api;
mod backup;
mod backup_api;
mod bgcache;
mod db;
mod display_launch;
#[cfg(test)]
mod extras_tests;
#[cfg(test)]
mod lan_guard_tests;
mod file_picker;
mod model;
mod mpv;
mod obs_api;
mod obs_text;
mod openlp_settings;
mod osz;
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
mod presentations;
mod print;
mod songimport;
mod state;
mod streaming;
mod web;
mod webbible;
mod xml;
mod zip_limits;

use clap::Parser;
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

    /// HTTP / WebSocket port
    #[arg(long, default_value_t = 4317, env = "OPENWORSHIP_PORT")]
    port: u16,

    /// Don't open the console (and projector window) in the browser at startup
    #[arg(long, env = "OPENWORSHIP_NO_OPEN")]
    no_open: bool,
}

/// No console window to print to (Windows release builds).
const NO_CONSOLE: bool = cfg!(all(windows, not(debug_assertions)));

#[tokio::main]
async fn main() {
    init_logging();
    if let Err(e) = run(Args::parse()).await {
        tracing::error!("{e:#}");
        if NO_CONSOLE {
            display_launch::show_error(&format!("OpenWorship could not start:\n\n{e:#}"));
        } else {
            eprintln!("Error: {e:#}");
        }
        std::process::exit(1);
    }
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_file = NO_CONSOLE
        .then(|| dirs::data_local_dir())
        .flatten()
        .map(|d| d.join("OpenWorship"))
        .and_then(|d| std::fs::create_dir_all(&d).ok().map(|_| d.join("openworship.log")))
        .and_then(|p| std::fs::File::create(p).ok());
    match log_file {
        Some(f) => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(f))
            .init(),
        None => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }
}

/// Is an OpenWorship already answering on this port?
async fn already_running(port: u16) -> bool {
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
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

async fn run(args: Args) -> anyhow::Result<()> {
    // The console URL the browser opens. 127.0.0.1 (not "localhost") so the browser always
    // reaches us over IPv4 and keeps its screen permission for one origin.
    let console_url = format!("http://127.0.0.1:{}/control", args.port);
    let addr: SocketAddr = format!("{}:{}", args.host, args.port).parse()?;
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && already_running(args.port).await => {
            // Started a second time (a volunteer double-clicked again): show the running one.
            tracing::info!("OpenWorship is already running; opening its console");
            if !args.no_open {
                display_launch::open_url(&console_url);
            }
            return Ok(());
        }
        Err(e) => {
            return Err(anyhow::Error::new(e).context(format!(
                "Port {} is in use by another program (start OpenWorship with --port to pick another)",
                args.port
            )));
        }
    };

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
    let app_state = state::AppState::new(database, mpv, args.port);
    let open_on_start = app_state.get_settings().open_on_start;
    let quit_state = Arc::clone(&app_state);
    let obs_state = Arc::clone(&app_state);
    // Daily backups: before the first song/custom-slide write of each day, and on a schedule.
    backup::install_hook(Arc::clone(&app_state.backup));
    backup::start(Arc::clone(&app_state.backup));
    let app = api::router(app_state);

    let ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());

    println!();
    println!("  OpenWorship v{} is running!", env!("CARGO_PKG_VERSION"));
    println!("  ----------------------------------------");
    println!("  Control : http://{}:{}/control", ip, args.port);
    println!("  Phone   : http://{}:{}/remote", ip, args.port);
    println!("  Display : http://{}:{}/display", ip, args.port);
    println!("  Stage   : http://{}:{}/stage", ip, args.port);
    println!("  Chords  : http://{}:{}/chords", ip, args.port);
    println!("  OBS     : http://{}:{}/obs", ip, args.port);
    println!("  ----------------------------------------");
    println!();

    if open_on_start && !args.no_open {
        // The console then opens the projector window on the remembered monitor by itself.
        display_launch::open_url(&console_url);
    }

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = shutdown_signal() => {},
                _ = quit_state.quit.notified() => tracing::info!("Quit from the console"),
            }
        })
        .await?;
    // Don't leave the mpv player running (and a video on the projector) after OpenWorship exits.
    mpv_for_shutdown.shutdown().await;
    // OBS text files: don't leave the last slide on the stream.
    let _ = tokio::task::spawn_blocking(move || obs_state.obs_text.blank_and_flush()).await;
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
