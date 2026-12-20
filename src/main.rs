#![recursion_limit = "256"]

mod api;
mod db;
mod model;
mod mpv;
mod pco;
mod state;
mod web;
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
    axum::serve(listener, app).await?;
    Ok(())
}
