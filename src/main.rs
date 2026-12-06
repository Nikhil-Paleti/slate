use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

/// slate server: a personal Linear-style task tracker.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Address to listen on. Use the Tailscale IP to keep it off the LAN.
    #[arg(long, env = "SLATE_ADDR", default_value = "127.0.0.1:7878")]
    addr: SocketAddr,

    /// Path to the SQLite database file. Created if missing.
    #[arg(long, env = "SLATE_DB", default_value = "slate.db")]
    db: PathBuf,

    /// Require `Authorization: Bearer <token>` on the API. Prefer the
    /// environment variable so the token stays out of `ps`.
    #[arg(long, env = "SLATE_TOKEN", hide_env_values = true)]
    token: Option<String>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let db = slate::db::Db::open(&args.db)?;
    tracing::info!(path = %args.db.display(), "database ready");
    let engine = slate::engine::Engine::open(db).await?;
    if args.token.is_none() {
        tracing::warn!("SLATE_TOKEN not set: anyone who can reach this address can use the API");
    }
    let app = slate::app(engine, args.token.filter(|t| !t.is_empty()));

    let listener = tokio::net::TcpListener::bind(args.addr)
        .await
        .with_context(|| format!("binding {}", args.addr))?;
    tracing::info!(addr = %args.addr, "slate listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
    tracing::info!("shutting down");
}
