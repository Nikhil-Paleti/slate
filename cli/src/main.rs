//! `slate`: your slate tasks from any terminal. See `slate --help`.

mod agent;
mod api;
mod areas;
mod auth;
mod canvas;
mod checklist;
mod config;
mod dates;
mod edit;
mod estimate;
mod habits;
mod history;
mod hours;
mod labels;
mod links;
mod notes;
mod order;
mod out;
mod pick;
mod quickadd;
mod resolve;
mod review;
mod save;
mod search;
mod settings;
mod spaces;
mod tasks;
mod time;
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
    /// Add a task. Quote the line: slate add 'Pay rent !high #home fri'
    ///
    /// The line reads like the web app's quick-add: !high sets the
    /// priority, #label adds a label (made if new), @topic sets the
    /// topic, and today, fri, next mon, dec 24 set the due date. With no
    /// line, slate asks for one, so no quoting is needed.
    Add(tasks::AddArgs),
    /// List tasks: open ones in the default space, by priority.
    #[command(visible_alias = "list")]
    Ls(tasks::LsArgs),
    /// Search tasks, notes and topics, archived ones too:
    /// slate search 'tiled matmul' --from 2026-01-01
    Search(search::SearchArgs),
    /// What got done in a year or a stretch of months, by area and
    /// topic, with the time tracked: slate review 2026, slate review --last 6m
    Review(review::ReviewArgs),
    /// Show one task: details, description, checklist, links and subtasks.
    Show {
        /// Its short id, like WRK-12.
        task: String,
    },
    /// Show what agents changed on a task, numbered, newest first.
    History {
        /// Its short id, like WRK-12.
        task: String,
    },
    /// Put back one change an agent made: slate undo WRK-12 3
    Undo {
        /// Its short id, like WRK-12.
        task: String,
        /// The change's number in slate history.
        change: i64,
    },
    /// Put a task before or after another in your order:
    /// slate move WRK-12 --before WRK-3
    Move(edit::MoveArgs),
    /// Change a task: slate edit WRK-12 --status done -p high --due fri
    Edit(edit::EditArgs),
    /// Mark tasks done; stops a timer running on one.
    Done {
        /// Short ids, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Mark tasks in progress, which starts a timer on each.
    /// In progress needs an estimate: slate start WRK-12 -e 2h
    Start {
        /// Short ids, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
        /// Estimate for each of them: 45m, 2h, 1h30.
        #[arg(short, long, value_name = "LENGTH")]
        estimate: Option<String>,
    },
    /// Set how long tasks should take: slate est WRK-12 1h30
    Est {
        /// Its short id, like WRK-12.
        task: String,
        /// 45m, 2h, 1h30, 1.5h, or none to clear it.
        length: String,
    },
    /// What's on for today: open tasks set for today or earlier, or due.
    Today(tasks::TodayArgs),
    /// Your hours for each space: slate hours WRK --week 40h --day 8h
    Hours(hours::HoursArgs),
    /// This week against your hours: planned, tracked, left or over.
    Week(hours::WeekArgs),
    /// Your day settings: slate settings --evening 21:00
    Settings(settings::SettingsArgs),
    /// Mark tasks canceled; stops a timer running on one.
    Cancel {
        /// Short ids, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Put tasks back to todo.
    Reopen {
        /// Short ids, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Archive tasks or notes: they leave lists but stay editable and
    /// searchable. Their subtasks go with them.
    Archive {
        /// Short ids, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Bring archived tasks or notes back.
    Unarchive {
        /// Short ids, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Delete tasks (asks first unless --yes).
    #[command(visible_alias = "delete")]
    Rm(edit::RmArgs),
    /// Bring deleted tasks back: slate restore WRK-12
    Restore {
        /// The short ids they had, like WRK-12 PER-3.
        #[arg(required = true)]
        tasks: Vec<String>,
    },
    /// Show a task's checklist, numbered: slate checklist PER-12
    Checklist {
        /// Its short id, like PER-12.
        task: String,
    },
    /// Add, tick, change, move or remove checklist items on a task.
    #[command(subcommand)]
    Check(checklist::Command),
    /// Link two tasks: slate link PER-9 blocks PER-17
    ///
    /// The kind is blocks (the first blocks the second), relates, or source
    /// (the first led to the second, like a note and the task it started).
    Link {
        /// The first task, like PER-9.
        from: String,
        /// blocks, relates or source.
        kind: String,
        /// The second task, like PER-17.
        to: String,
    },
    /// Remove the links between two tasks: slate unlink PER-9 PER-17
    Unlink {
        /// One task, like PER-9.
        one: String,
        /// The other, like PER-17.
        other: String,
        /// Only links of this kind: blocks, relates or source.
        #[arg(short, long)]
        kind: Option<String>,
    },
    /// Show the notes on a topic (-t) or an area (-a): links, ideas
    /// and references that aren't tasks.
    Notes(notes::Whose),
    /// Add notes to a topic or an area.
    #[command(subcommand)]
    Note(notes::Command),
    /// List topics with their progress.
    #[command(alias = "projects")]
    Topics(topics::ListArgs),
    /// Make or change a topic.
    #[command(subcommand, alias = "project")]
    Topic(topics::Command),
    /// Show a topic's or an area's canvas, or arrange its cards and frames.
    #[command(subcommand)]
    Canvas(canvas::Command),
    /// List labels.
    Labels(labels::ListArgs),
    /// Make a label.
    #[command(subcommand)]
    Label(labels::Command),
    /// Today's habits: ✓ done, ○ still to do, – skipped, · not today.
    Habits(habits::ListArgs),
    /// Tick, skip, make or look back at a habit.
    #[command(subcommand)]
    Habit(habits::Command),
    /// Areas: what you keep coming back to, with next steps and time.
    #[command(alias = "interests")]
    Areas(areas::ListArgs),
    /// Add, show, start, park, close or edit an area.
    #[command(subcommand, alias = "interest")]
    Area(areas::Command),
    /// Show the running timers, or start or stop one: slate timer start PER-2
    Timer {
        #[command(subcommand)]
        command: Option<time::TimerCommand>,
    },
    /// Start or stop a timer in one go: slate t PER-2 starts one beside the
    /// others (or stops PER-2's when it runs), and a bare slate t stops all.
    T {
        /// Its short id, like PER-12.
        task: Option<String>,
        /// What the time is for.
        #[arg(short, long, requires = "task")]
        message: Option<String>,
        /// Stop the other timers and time only this task.
        #[arg(short, long, requires = "task")]
        switch: bool,
    },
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
    /// Each space at a glance: open count, work in progress, today's habits,
    /// areas, topics and the running timer. With --json, all of it.
    Context,
    /// Run many changes at once, all or nothing, from a JSON file or stdin.
    ///
    /// Steps are the agent tools (create_task, update_task, create_topic,
    /// ...) with their arguments; "as" names a step for later ones to use as
    /// "@name". Example: slate apply plan.json --dry-run
    Apply(agent::ApplyArgs),
    /// List spaces (* marks the default).
    Spaces,
    /// Make, rename or delete a space.
    #[command(subcommand)]
    Space(spaces::Command),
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
        Command::Start { tasks, estimate } => edit::start(&ctx, &tasks, estimate.as_deref()),
        Command::Est { task, length } => edit::estimate(&ctx, &task, &length),
        Command::Today(a) => tasks::today(&ctx, a),
        Command::Hours(a) => hours::hours(&ctx, a),
        Command::Settings(a) => settings::settings(&ctx, a),
        Command::Week(a) => hours::week(&ctx, a),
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
        Command::Labels(a) => labels::list(&ctx, a),
        Command::Label(c) => labels::run(&ctx, c),
        Command::Habits(a) => habits::list(&ctx, a),
        Command::Habit(c) => habits::run(&ctx, c),
        Command::Areas(a) => areas::list(&ctx, a),
        Command::Area(c) => areas::run(&ctx, c),
        Command::Timer { command } => time::run_timer(&ctx, command),
        Command::T {
            task,
            message,
            switch,
        } => time::toggle(&ctx, task, message, switch),
        Command::Time(c) => time::run(&ctx, c),
        Command::Completions { .. } => unreachable!("handled above"),
        Command::Context => agent::context(&ctx),
        Command::Apply(a) => agent::apply(&ctx, a),
        Command::Spaces => spaces::list(&ctx),
        Command::Space(c) => spaces::run(&ctx, c),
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
