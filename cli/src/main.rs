//! `slate`: your slate tasks from any terminal. See `slate --help`.

mod api;
mod auth;
mod config;
#[allow(dead_code)] // used by the next commands
mod dates;
mod out;
mod resolve;
mod spaces;

use clap::{Parser, Subcommand};

use crate::config::Config;
use crate::out::{Done, Fail, Out, Style};

/// slate from the terminal.
///
/// Add `--json` to any command for output that scripts and agents can read.
#[derive(Debug, Parser)]
#[command(name = "slate", version, about, long_about)]
struct Cli {
    /// Print JSON instead of text. Errors go to stderr as JSON too.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Save a tessera token for slate.
    Login(auth::LoginArgs),
    /// Forget the saved token.
    Logout,
    /// Show who the saved token signs you in as.
    Whoami,
    /// List spaces (* marks the default).
    Spaces,
    /// Set the space commands use when --space is left off.
    Use {
        /// A space's key or name: WRK, personal.
        space: String,
    },
}

/// Everything a command needs: settings, the server and how to print.
pub struct Ctx {
    pub config: Config,
    pub api: api::Client,
    pub out: Out,
    pub style: Style,
}

impl Ctx {
    fn new(out: Out) -> Result<Self, Fail> {
        let config = Config::load()?;
        let api = api::Client::new(&config.url, config.token.clone());
        Ok(Ctx {
            config,
            api,
            out,
            style: Style::detect(),
        })
    }
}

fn run(cli: Cli, out: Out) -> Done {
    let mut ctx = Ctx::new(out)?;
    match cli.command {
        Command::Login(args) => auth::login(&mut ctx, args),
        Command::Logout => auth::logout(&ctx),
        Command::Whoami => auth::whoami(&ctx),
        Command::Spaces => spaces::list(&ctx),
        Command::Use { space } => spaces::use_space(&ctx, &space),
    }
}

fn main() {
    let cli = Cli::parse();
    let out = Out { json: cli.json };
    if let Err(f) = run(cli, out) {
        out.fail(&f);
        std::process::exit(f.exit);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cli_is_well_formed() {
        use clap::CommandFactory;
        super::Cli::command().debug_assert();
    }
}
