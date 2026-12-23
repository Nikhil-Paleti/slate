//! Commands slate no longer has. Each still answers, with what to use
//! instead, so an old habit or script learns the new way from the error.

use crate::out::{Done, EXIT_FAILED, Fail};
use crate::{Command, habits, spaces};

/// Whatever an old command was given: none of it is read.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    rest: Vec<String>,
}

/// Whether a gone command was given --json, which its arguments swallow.
pub fn wants_json(c: &Command) -> bool {
    match c {
        Command::Timer(a)
        | Command::T(a)
        | Command::Hours(a)
        | Command::Week(a)
        | Command::Use(a)
        | Command::Habit(habits::Command::Minutes(a))
        | Command::Space(spaces::Command::Budget(a) | spaces::Command::Rename(a)) => {
            a.rest.iter().any(|r| r == "--json")
        }
        _ => false,
    }
}

fn gone(message: &str) -> Done {
    Err(Fail {
        code: "gone",
        message: message.into(),
        exit: EXIT_FAILED,
    })
}

/// `slate timer` and `slate t`.
pub fn timers() -> Done {
    gone(
        "slate has no timers any more. When the work is done, add the time: \
         slate time add PER-12 1h30",
    )
}

/// Weekly hours and what only fed them: `slate hours`, `slate week`,
/// `slate space budget` and `slate habit minutes`.
pub fn hours() -> Done {
    gone(
        "slate has no weekly hours or budgets any more. See what today adds up to: \
         slate today",
    )
}

/// `slate use`.
pub fn default_space() -> Done {
    gone(
        "slate has no default space any more: tasks are all in one list. \
         Narrow it with -s, like slate ls -s home",
    )
}

/// `slate space rename`.
pub fn rename_space() -> Done {
    gone("rename a space with: slate space edit Home --name House")
}
