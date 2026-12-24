//! `slate`: your slate tasks from any terminal. See `slate --help`.

mod agent;
mod api;
mod auth;
mod canvas;
mod checklist;
mod config;
mod dates;
mod edit;
mod estimate;
mod file;
mod gone;
mod habits;
mod history;
mod labels;
mod links;
mod look;
mod notes;
mod order;
mod out;
#[cfg(test)]
mod parity;
mod pick;
mod plan;
mod quickadd;
mod resolve;
mod review;
mod save;
mod search;
mod settings;
mod spaces;
mod tasks;
mod time;
mod today;
mod topics;
mod view;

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

// Parsed once, so the size of the biggest variant doesn't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Subcommand)]
enum Command {
    /// Save the server's address and a token for it.
    Login(auth::LoginArgs),
    /// Forget the saved token.
    Logout,
    /// Show who the saved token signs you in as.
    Whoami,
    /// Add a task. Quote the line: slate add 'Pay rent 15m fri !high #home'
    ///
    /// A task needs an estimate and the day to do it; slate asks for what's
    /// missing at a terminal. The line reads like the web app's quick-add:
    /// 45m or 1h30 is the estimate, and today, fri, next mon or dec 24 the
    /// day (due fri is the deadline, 3pm the time). !high sets the priority,
    /// #label adds a label (made if new) and @name puts it in a topic or a
    /// space. --note saves a note, which needs none of it. With no line,
    /// slate asks for one, so no quoting is needed.
    Add(tasks::AddArgs),
    /// List tasks, open ones by priority, then notes.
    #[command(visible_alias = "list")]
    Ls(tasks::LsArgs),
    /// Search tasks, notes and topics, archived ones too:
    /// slate search 'tiled matmul' --from 2026-01-01
    Search(search::SearchArgs),
    /// How the past week went: tasks done, time logged, estimates, plans
    /// and when you're busiest. Any other stretch works too:
    /// slate review 2026, slate review --last 6m, slate review --from mon
    Review(review::ReviewArgs),
    /// Show one task: details, description, checklist and links.
    Show {
        /// Its id, like 7k3m9x2q, or the start of it.
        task: String,
    },
    /// Show what agents changed on a task, numbered, newest first.
    History {
        /// Its id, like 7k3m9x2q, or the start of it.
        task: String,
    },
    /// Put back one change an agent made: slate undo 7k3m 3
    Undo {
        /// Its id, like 7k3m9x2q, or the start of it.
        task: String,
        /// The change's number in slate history.
        change: i64,
    },
    /// Put a task before or after another in your order:
    /// slate move 7k3m --before q4vn
    Move(edit::MoveArgs),
    /// Change a task: slate edit 7k3m --status done -p high --due fri
    Edit(edit::EditArgs),
    /// Mark tasks done.
    Done {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Leave this turn of a repeating task out: it moves to its next date.
    Skip {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Mark tasks in progress. One with no day yet is set for today, and one
    /// with no estimate needs it: slate start 7k3m -e 2h
    Start {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
        /// Estimate for each of them: 45m, 2h, 1h30.
        #[arg(short, long, value_name = "LENGTH")]
        estimate: Option<String>,
    },
    /// Set how long tasks should take: slate est 7k3m 1h30
    Est {
        /// Its id, like 7k3m9x2q, or the start of it.
        task: String,
        /// 45m, 2h, 1h30, 1.5h, or none to clear it.
        length: String,
    },
    /// What's planned for today, what's late, and what it adds up to.
    Today,
    /// See or change your settings: slate settings --evening 21:00
    Settings(settings::SettingsArgs),
    /// Mark tasks canceled.
    Cancel {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Put tasks back to todo.
    Reopen {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Archive tasks or notes: they leave lists but stay editable and
    /// searchable.
    Archive {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Bring archived tasks or notes back.
    Unarchive {
        /// Ids, like 7k3m9x2q, or the start of each.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Delete tasks (asks first unless --yes).
    #[command(visible_alias = "delete")]
    Rm(edit::RmArgs),
    /// Bring deleted tasks back: slate restore 7k3m9x2q
    Restore {
        /// The whole ids they had, like 7k3m9x2q.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Show a task's checklist, numbered: slate checklist 7k3m
    Checklist {
        /// Its id, like 7k3m9x2q, or the start of it.
        task: String,
    },
    /// Add, tick, change, move or remove checklist items on a task.
    #[command(subcommand)]
    Check(checklist::Command),
    /// Link two tasks or notes: slate link 7k3m blocks q4vn
    ///
    /// They're related, or one blocks the other. Two have one link, so this
    /// takes the place of the one they had.
    Link {
        /// The first task, like 7k3m.
        from: String,
        /// related, blocks or blocked-by.
        kind: String,
        /// The second task, like q4vn.
        to: String,
    },
    /// Remove the link between two tasks: slate unlink 7k3m q4vn
    Unlink {
        /// One task, like 7k3m.
        one: String,
        /// The other, like q4vn.
        other: String,
        /// Only a link of this kind: related or blocks.
        #[arg(short, long)]
        kind: Option<String>,
    },
    /// Show your notes, the links, ideas and references that aren't tasks:
    /// all of them in the Notes page's order, or a topic's (-t) or a
    /// space's (-s).
    Notes(notes::Whose),
    /// Add notes to a topic or a space.
    #[command(subcommand)]
    Note(notes::Command),
    /// List topics with their progress.
    #[command(alias = "projects")]
    Topics(topics::ListArgs),
    /// Make or change a topic.
    #[command(subcommand, alias = "project")]
    Topic(topics::Command),
    /// Show a topic's or a space's canvas, or arrange its cards and frames.
    #[command(subcommand)]
    Canvas(canvas::Command),
    /// Add a picture to a description, or save one.
    #[command(subcommand, alias = "files")]
    File(file::Command),
    /// List labels.
    Labels,
    /// Make, rename or delete a label.
    #[command(subcommand)]
    Label(labels::Command),
    /// Today's habits: ✓ done, ○ still to do, – skipped, · not today.
    Habits(habits::ListArgs),
    /// Tick, skip, make, change, delete or look back at a habit.
    #[command(subcommand)]
    Habit(habits::Command),
    /// Spaces: what you keep coming back to, with next steps and time.
    #[command(aliases = ["areas", "interests"])]
    Spaces(spaces::ListArgs),
    /// Add, show, change, start, park, close or delete a space.
    #[command(subcommand, aliases = ["area", "interest"])]
    Space(spaces::Command),
    /// List, add, fix or remove time spent on tasks.
    #[command(subcommand)]
    Time(time::Command),
    /// Print a shell completion script: slate completions zsh > _slate
    ///
    /// bash: slate completions bash > ~/.local/share/bash-completion/completions/slate
    /// zsh:  slate completions zsh > ~/.zfunc/_slate (with ~/.zfunc in $fpath)
    /// fish: slate completions fish > ~/.config/fish/completions/slate.fish
    /// PowerShell: slate completions powershell >> $PROFILE
    Completions {
        /// bash, zsh, fish, powershell or elvish.
        shell: clap_complete::Shell,
    },
    #[command(hide = true)]
    Timer(gone::Args),
    #[command(hide = true)]
    T(gone::Args),
    #[command(hide = true)]
    Hours(gone::Args),
    #[command(hide = true)]
    Week(gone::Args),
    /// Everything at a glance: open count, work in progress, today's habits,
    /// spaces and topics. With --json, all of it.
    Context,
    /// Run many changes at once, all or nothing, from a JSON file or stdin.
    ///
    /// Steps are the agent tools (create_task, update_task, create_topic,
    /// ...) with their arguments; "as" names a step for later ones to use as
    /// "@name". Example: slate apply plan.json --dry-run
    Apply(agent::ApplyArgs),
    #[command(hide = true)]
    Use(gone::Args),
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
        let api = api::Client::new(
            config.url.as_deref().unwrap_or_default(),
            config.token.clone(),
        );
        Ok(Ctx {
            config,
            api,
            out,
            style: Style::detect(),
        })
    }
}

fn run(cli: Cli, out: Out) -> Done {
    if let Command::Completions { shell } = cli.command {
        // Needs no settings or server.
        use clap::CommandFactory;
        clap_complete::generate(shell, &mut Cli::command(), "slate", &mut std::io::stdout());
        return Ok(());
    }
    let mut ctx = Ctx::new(out)?;
    match cli.command {
        Command::Timer(_) | Command::T(_) => gone::timers(),
        Command::Hours(_) | Command::Week(_) => gone::hours(),
        Command::Use(_) => gone::default_space(),
        Command::Login(args) => auth::login(&mut ctx, args),
        Command::Logout => auth::logout(&ctx),
        Command::Whoami => auth::whoami(&ctx),
        Command::Add(a) => tasks::add(&ctx, a),
        Command::Ls(a) => tasks::ls(&ctx, a),
        Command::Search(a) => search::search(&ctx, a),
        Command::Review(a) => review::review(&ctx, a),
        Command::Show { task } => tasks::show(&ctx, &task),
        Command::History { task } => history::show(&ctx, &task),
        Command::Undo { task, change } => history::undo(&ctx, &task, change),
        Command::Move(a) => edit::place(&ctx, a),
        Command::Edit(a) => edit::edit(&ctx, a),
        Command::Done { tasks } => edit::set_status(&ctx, &tasks, "done"),
        Command::Skip { tasks } => edit::skip(&ctx, &tasks),
        Command::Start { tasks, estimate } => edit::start(&ctx, &tasks, estimate.as_deref()),
        Command::Est { task, length } => edit::estimate(&ctx, &task, &length),
        Command::Today => today::today(&ctx),
        Command::Settings(a) => settings::settings(&ctx, a),
        Command::Cancel { tasks } => edit::set_status(&ctx, &tasks, "canceled"),
        Command::Reopen { tasks } => edit::reopen(&ctx, &tasks),
        Command::Archive { tasks } => edit::archive(&ctx, &tasks, true),
        Command::Unarchive { tasks } => edit::archive(&ctx, &tasks, false),
        Command::Rm(a) => edit::rm(&ctx, a),
        Command::Restore { tasks } => edit::restore(&ctx, &tasks),
        Command::Checklist { task } => checklist::show(&ctx, &task),
        Command::Check(c) => checklist::run(&ctx, c),
        Command::Link { from, kind, to } => links::link(&ctx, &from, &kind, &to),
        Command::Unlink { one, other, kind } => links::unlink(&ctx, &one, &other, kind.as_deref()),
        Command::Notes(w) => notes::list(&ctx, w),
        Command::Note(c) => notes::run(&ctx, c),
        Command::Topics(a) => topics::list(&ctx, a),
        Command::Topic(c) => topics::run(&ctx, c),
        Command::Canvas(c) => canvas::run(&ctx, c),
        Command::File(c) => file::run(&ctx, c),
        Command::Labels => labels::list(&ctx),
        Command::Label(c) => labels::run(&ctx, c),
        Command::Habits(a) => habits::list(&ctx, a),
        Command::Habit(c) => habits::run(&ctx, c),
        Command::Spaces(a) => spaces::list(&ctx, a),
        Command::Space(c) => spaces::run(&ctx, c),
        Command::Time(c) => time::run(&ctx, c),
        Command::Completions { .. } => unreachable!("handled above"),
        Command::Context => agent::context(&ctx),
        Command::Apply(a) => agent::apply(&ctx, a),
    }
}

fn main() {
    let cli = Cli::parse();
    let out = Out {
        json: cli.json || gone::wants_json(&cli.command),
    };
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
