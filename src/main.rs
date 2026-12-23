use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

/// slate server: a personal Linear-style task tracker.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Address to listen on. Must be loopback, with the login proxy on the
    /// same machine, unless `--allow-non-loopback` is set.
    #[arg(long, env = "SLATE_ADDR", default_value = "127.0.0.1:7878")]
    addr: SocketAddr,

    /// Listen on this Unix socket instead of `SLATE_ADDR`. slate makes it
    /// read-write for its own user and group only.
    #[arg(long, env = "SLATE_SOCKET", value_name = "PATH")]
    socket: Option<PathBuf>,

    /// Let `SLATE_ADDR` be an address other machines can reach, as when the
    /// proxy runs elsewhere. Every request still needs the proxy's secret.
    #[arg(long, env = "SLATE_ALLOW_NON_LOOPBACK")]
    allow_non_loopback: bool,

    /// Path to the SQLite database file. Created if missing.
    #[arg(long, env = "SLATE_DB", default_value = "slate.db", global = true)]
    db: PathBuf,

    /// Folder for the pictures he adds; `files` beside the database if unset.
    #[arg(long, env = "SLATE_FILES", value_name = "DIR")]
    files: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,

    /// Local development: skip login and treat every request as this user.
    /// Debug builds only; a release build has no such mode.
    #[cfg(debug_assertions)]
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

    /// Limit agents to some spaces over MCP, by the agent name the proxy sends:
    /// `Claude=Work,Personal;n8n=Personal;mac-cli=*`. Once set, an agent no
    /// entry covers sees nothing; `*=Personal` covers agents not listed. Needs
    /// SLATE_AGENT_HEADER.
    #[arg(long, env = "SLATE_AGENT_SPACES", default_value = "")]
    agent_spaces: slate::mcp::AgentSpaces,

    /// Where the web app's Sign out goes: the login service's sign-out page.
    /// Unset, the web app shows no Sign out.
    #[arg(long, env = "SLATE_SIGN_OUT_URL", value_name = "URL")]
    sign_out_url: Option<slate::web::SignOutUrl>,
}

#[derive(Debug, clap::Subcommand)]
enum Command {
    /// Remove a deleted space and everything deleted in it for good: its
    /// tasks, topics, habits, time and their change history. Delete the
    /// space in the app first, stop slate, and back up the database. Without
    /// --yes it only says what would go.
    PurgeSpace {
        /// The deleted space's name, its id, or the key it once had, like WRK.
        space: String,
        /// Really remove it.
        #[arg(long)]
        yes: bool,
    },
    /// Bring the database up to this version's schema and print what moved,
    /// then exit. Run it on a copy first to see what an upgrade will do:
    /// `cp slate.db /tmp/try.db && slate migrate --db /tmp/try.db`.
    Migrate,
}

fn migrate(db: &std::path::Path) -> anyhow::Result<()> {
    let m = slate::db::migrate_file(db)?;
    for line in &m.said {
        println!("{line}");
    }
    if m.from == m.to {
        println!("{} is already at schema {}.", db.display(), m.to);
    } else {
        println!("{} went from schema {} to {}.", db.display(), m.from, m.to);
    }
    Ok(())
}

async fn purge(db: &std::path::Path, space: &str, yes: bool) -> anyhow::Result<()> {
    if !db.exists() {
        anyhow::bail!("no database at {}", db.display());
    }
    let db = slate::db::Db::open(db)?;
    let space = space.to_owned();
    let (name, purged) = db
        .call(move |c| {
            let (id, name) = slate::purge::find_deleted(c, &space)?;
            Ok((name, slate::purge::purge_space(c, &id, !yes)?))
        })
        .await?;
    if yes {
        println!("Purged {name}: {purged}.");
    } else {
        println!("Purging {name} would remove {purged}.");
        println!(
            "Nothing changed. Stop slate, back up the database, then run this again with --yes."
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    if let Some(Command::PurgeSpace { space, yes }) = &args.command {
        return purge(&args.db, space, *yes).await;
    }
    if let Some(Command::Migrate) = &args.command {
        return migrate(&args.db);
    }
    if args.socket.is_none() {
        check_addr(args.addr, args.allow_non_loopback)?;
    }
    let auth = match dev_mode(&args)? {
        Some(auth) => auth,
        None => {
            let path = args.proxy_secret_file.as_deref().context(
                "set SLATE_PROXY_SECRET_FILE: slate refuses to start without the proxy's secret",
            )?;
            let owner = args
                .owner
                .as_deref()
                .context("set SLATE_OWNER to the user the proxy names you as")?;
            if !args.agent_spaces.is_empty() && args.agent_header.is_none() {
                anyhow::bail!(
                    "SLATE_AGENT_SPACES needs SLATE_AGENT_HEADER: without it slate can't tell agents apart, so the limits would never apply"
                );
            }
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
    let schema = engine
        .db
        .call(|c| Ok(slate::db::schema_version(c)?))
        .await?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), schema, "slate ready");
    let dir = args
        .files
        .unwrap_or_else(|| args.db.with_file_name("files"));
    let files = slate::files::Files::in_folder(&dir)
        .with_context(|| format!("using {} for files", dir.display()))?;
    tracing::info!(path = %dir.display(), "files ready");
    tokio::spawn(slate::archive::keep_sweeping(engine.clone()));
    tokio::spawn(files.clone().keep_sweeping(engine.clone()));
    let mut app = slate::app(engine.clone(), auth)
        .layer(axum::Extension(args.agent_spaces))
        .layer(axum::Extension(files));
    if let Some(url) = args.sign_out_url {
        tracing::info!(url = url.as_str(), "sign out goes to the login service");
        app = app.layer(axum::Extension(url));
    }

    let shutdown = async move {
        shutdown_signal().await;
        // Open change streams never end on their own.
        engine.close();
    };
    if let Some(path) = &args.socket {
        let listener = bind_socket(path)?;
        tracing::info!(socket = %path.display(), "slate listening");
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown)
            .await?;
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    let listener = tokio::net::TcpListener::bind(args.addr)
        .await
        .with_context(|| format!("binding {}", args.addr))?;
    tracing::info!(addr = %args.addr, "slate listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(())
}

#[cfg(debug_assertions)]
fn dev_mode(args: &Args) -> anyhow::Result<Option<slate::auth::Auth>> {
    Ok(args
        .dev
        .clone()
        .filter(|u| !u.trim().is_empty())
        .map(|user| {
            tracing::warn!(%user, "dev mode: no login, every request is this user");
            slate::auth::Auth::Dev(user)
        }))
}

/// Release builds have no dev mode. Say so rather than quietly ignore
/// SLATE_DEV, so nobody thinks a server is open when it isn't, or the
/// other way round.
#[cfg(not(debug_assertions))]
fn dev_mode(_: &Args) -> anyhow::Result<Option<slate::auth::Auth>> {
    anyhow::ensure!(
        std::env::var_os("SLATE_DEV").is_none(),
        "SLATE_DEV is set, but this is a release build, which always needs login; unset it"
    );
    Ok(None)
}

/// slate trusts its login proxy, so by default only programs on this
/// machine may reach it. Anything wider has to be asked for by name.
fn check_addr(addr: SocketAddr, allow_non_loopback: bool) -> anyhow::Result<()> {
    if addr.ip().is_loopback() {
        return Ok(());
    }
    anyhow::ensure!(
        allow_non_loopback,
        "SLATE_ADDR {addr} can be reached from other machines; use a loopback \
         address (127.0.0.1) or SLATE_SOCKET with the proxy on this machine, or set \
         SLATE_ALLOW_NON_LOOPBACK=true if the proxy runs elsewhere"
    );
    tracing::warn!(
        %addr,
        "SLATE_ALLOW_NON_LOOPBACK: listening where other machines can reach slate; \
         only the proxy's secret keeps them out, so send it over TLS or a private network"
    );
    Ok(())
}

#[cfg(unix)]
fn bind_socket(path: &std::path::Path) -> anyhow::Result<tokio::net::UnixListener> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    // A socket left by an earlier run is safe to replace; anything else isn't.
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        anyhow::ensure!(
            meta.file_type().is_socket(),
            "{} exists and isn't a socket",
            path.display()
        );
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
    }
    let listener = tokio::net::UnixListener::bind(path)
        .with_context(|| format!("binding {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))
        .with_context(|| format!("setting {}'s mode", path.display()))?;
    Ok(listener)
}

#[cfg(not(unix))]
fn bind_socket(_: &std::path::Path) -> anyhow::Result<tokio::net::TcpListener> {
    anyhow::bail!("SLATE_SOCKET needs a Unix system; use SLATE_ADDR")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_unless_asked() {
        for ok in ["127.0.0.1:8001", "[::1]:8001", "127.0.0.2:1"] {
            assert!(check_addr(ok.parse().unwrap(), false).is_ok(), "{ok}");
        }
        for wide in ["0.0.0.0:8001", "[::]:8001", "192.168.1.5:8001"] {
            assert!(check_addr(wide.parse().unwrap(), false).is_err(), "{wide}");
            assert!(check_addr(wide.parse().unwrap(), true).is_ok(), "{wide}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_socket_is_private_and_replaces_only_a_socket() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slate.sock");
        drop(bind_socket(&path).unwrap());
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o660);
        // An earlier run's socket is replaced.
        drop(bind_socket(&path).unwrap());
        // A file is not.
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "keep me").unwrap();
        assert!(bind_socket(&file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep me");
    }
}
