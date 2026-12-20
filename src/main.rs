#![recursion_limit = "256"]

mod api;
mod bgcache;
mod db;
mod display_launch;
mod file_picker;
mod model;
mod mpv;
mod osz;
mod pco;
mod state;
mod web;
mod webbible;
mod xml;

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
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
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
    let app = api::router(app_state);

    let addr: SocketAddr = format!("{}:{}", args.host, args.port).parse()?;
    let ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());

    println!();
    println!("  OpenWorship v{} is running!", env!("CARGO_PKG_VERSION"));
    println!("  ----------------------------------------");
    println!("  Control : http://{}:{}/control", ip, args.port);
    println!("  Display : http://{}:{}/display", ip, args.port);
    println!("  Stage   : http://{}:{}/stage", ip, args.port);
    println!("  OBS     : http://{}:{}/obs", ip, args.port);
    println!("  ----------------------------------------");
    println!();

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    // Don't leave the mpv player running (and a video on the projector) after OpenWorship exits.
    mpv_for_shutdown.shutdown().await;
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
