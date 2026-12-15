use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

/// slate server: a personal Linear-style task tracker.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Address to listen on. Must be loopback (Caddy sits in front) unless
    /// `--dev` is set.
    #[arg(long, env = "SLATE_ADDR", default_value = "127.0.0.1:7878")]
    addr: SocketAddr,

    /// Path to the SQLite database file. Created if missing.
    #[arg(long, env = "SLATE_DB", default_value = "slate.db")]
    db: PathBuf,

    /// Local development: skip tessera and treat every request as this user.
    /// Never set this on the server.
    #[arg(long, env = "SLATE_DEV", value_name = "USER")]
    dev: Option<String>,

    /// File holding the secret the proxy sends in `X-Slate-Proxy-Secret`:
    /// one line, or two while you rotate it. Must be `chmod 600`. Make one
    /// with `openssl rand -hex 32`.
    #[arg(long, env = "SLATE_PROXY_SECRET_FILE", value_name = "PATH")]
    proxy_secret_file: Option<PathBuf>,

    /// The one user slate serves, exactly as the proxy names them. Anyone
    /// else the proxy lets through is refused.
    #[arg(long, env = "SLATE_OWNER", value_name = "USER")]
    owner: Option<String>,

    /// The header the proxy names the signed-in user in.
    #[arg(long, env = "SLATE_USER_HEADER", default_value = slate::auth::IdentityHeaders::DEFAULT_USER)]
    user_header: String,

    /// The header the proxy names an agent's token or app in; absent, empty
    /// or `-` means a person. Unset: slate can't tell agents apart.
    #[arg(long, env = "SLATE_AGENT_HEADER", value_name = "HEADER")]
    agent_header: Option<String>,

    /// The header the proxy sends `read` or `read-write` in; anything else,
    /// or nothing, is read only. Unset: every caller may write.
    #[arg(long, env = "SLATE_SCOPE_HEADER", value_name = "HEADER")]
    scope_header: Option<String>,

    /// Limit agents to some spaces over MCP, by tessera token or app name:
    /// `Claude=WRK,PER;n8n=PER`. Agents not listed may use every space.
    #[arg(long, env = "SLATE_AGENT_SPACES", default_value = "")]
    agent_spaces: slate::mcp::AgentSpaces,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let auth = match args.dev.filter(|u| !u.trim().is_empty()) {
        Some(user) => {
            tracing::warn!(%user, "dev mode: no login, every request is this user");
            slate::auth::Auth::Dev(user)
        }
        None => {
            // The identity headers prove nothing to a request that skips the proxy.
            anyhow::ensure!(
                args.addr.ip().is_loopback(),
                "SLATE_ADDR must be a loopback address behind Caddy (got {}); use --dev to test",
                args.addr
            );
            let path = args.proxy_secret_file.as_deref().context(
                "set SLATE_PROXY_SECRET_FILE: slate refuses to start without the proxy's secret",
            )?;
            let owner = args
                .owner
                .as_deref()
                .context("set SLATE_OWNER to the user the proxy names you as")?;
            slate::auth::Auth::Proxy {
                secrets: slate::auth::ProxySecrets::from_file(path)?,
                owner: slate::auth::Owner::new(owner)?,
                headers: slate::auth::IdentityHeaders::new(
                    &args.user_header,
                    args.agent_header.as_deref(),
                    args.scope_header.as_deref(),
                )?,
            }
        }
    };
    let db = slate::db::Db::open(&args.db)?;
    tracing::info!(path = %args.db.display(), "database ready");
    let engine = slate::engine::Engine::open(db).await?;
    let app = slate::app(engine.clone(), auth).layer(axum::Extension(args.agent_spaces));

    let listener = tokio::net::TcpListener::bind(args.addr)
        .await
        .with_context(|| format!("binding {}", args.addr))?;
    tracing::info!(addr = %args.addr, "slate listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            // Open change streams never end on their own.
            engine.close();
        })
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
