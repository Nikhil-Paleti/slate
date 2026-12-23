//! How results are shown: plain text for people, or JSON (`--json`) for
//! scripts and agents. Errors go to stderr either way, as JSON in JSON mode.

use serde_json::{Value, json};

use crate::api;

#[derive(Debug, Clone, Copy)]
pub struct Out {
    pub json: bool,
}

/// Exit codes: 0 worked, 1 failed, 2 bad arguments (from clap), 3 the
/// server wants a new token.
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_AUTH: i32 = 3;

/// A command's failure, with the code to exit with.
#[derive(Debug)]
pub struct Fail {
    pub code: &'static str,
    pub message: String,
    pub exit: i32,
}

impl Fail {
    pub fn new(message: impl Into<String>) -> Self {
        Fail {
            code: "error",
            message: message.into(),
            exit: EXIT_FAILED,
        }
    }
}

impl From<String> for Fail {
    fn from(m: String) -> Self {
        Fail::new(m)
    }
}

impl From<&str> for Fail {
    fn from(m: &str) -> Self {
        Fail::new(m)
    }
}

/// The server says which fields a task's plan lacks; here they're flags.
fn plan_flags(message: &str) -> String {
    let Some((what, _)) = message.split_once(": send ") else {
        return message.to_owned();
    };
    let flags: Vec<&str> = [("an estimate", "-e 45m"), ("a day", "--on fri")]
        .iter()
        .filter(|(lacks, _)| what.contains(lacks))
        .map(|(_, flag)| *flag)
        .collect();
    format!(
        "{what}: give it {}, or make it a note with slate edit --note",
        flags.join(" and ")
    )
}

impl From<api::Error> for Fail {
    fn from(e: api::Error) -> Self {
        let message = e.to_string();
        match e {
            api::Error::Auth(_) => Fail {
                code: "unauthorized",
                message,
                exit: EXIT_AUTH,
            },
            api::Error::Api { code, .. } if code == "needs_plan" => Fail {
                code: "needs_plan",
                message: plan_flags(&message),
                exit: EXIT_FAILED,
            },
            api::Error::Api { code, .. } => Fail {
                code: match code.as_str() {
                    "not_found" => "not_found",
                    "old_client" => "old_client",
                    "old_server" => "old_server",
                    _ => "api_error",
                },
                message,
                exit: EXIT_FAILED,
            },
            api::Error::Network(_) => Fail {
                code: "network",
                message,
                exit: EXIT_FAILED,
            },
        }
    }
}

pub type Done = Result<(), Fail>;

impl Out {
    /// Prints `value` as JSON in JSON mode, or `text()` otherwise.
    pub fn show(&self, value: &Value, text: impl FnOnce() -> String) {
        if self.json {
            println!("{}", serde_json::to_string_pretty(value).expect("json"));
        } else {
            let t = text();
            if !t.is_empty() {
                println!("{t}");
            }
        }
    }

    pub fn fail(&self, f: &Fail) {
        if self.json {
            eprintln!(
                "{}",
                json!({"error": {"code": f.code, "message": f.message}})
            );
        } else {
            eprintln!("slate: {}", f.message);
        }
    }
}

/// ANSI styling, off when stdout isn't a terminal or `NO_COLOR` is set.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub on: bool,
}

impl Style {
    pub fn detect() -> Self {
        use std::io::IsTerminal;
        Style {
            on: std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal(),
        }
    }

    fn paint(&self, code: &str, s: &str) -> String {
        if self.on && !s.is_empty() {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_owned()
        }
    }

    pub fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
    pub fn red(&self, s: &str) -> String {
        self.paint("31", s)
    }
    pub fn green(&self, s: &str) -> String {
        self.paint("32", s)
    }
    pub fn yellow(&self, s: &str) -> String {
        self.paint("33", s)
    }
    pub fn blue(&self, s: &str) -> String {
        self.paint("34", s)
    }
    pub fn magenta(&self, s: &str) -> String {
        self.paint("35", s)
    }
    pub fn cyan(&self, s: &str) -> String {
        self.paint("36", s)
    }
    /// `s` in a `#rrggbb` colour; plain if the colour doesn't parse.
    pub fn rgb(&self, hex: &str, s: &str) -> String {
        let h = hex.trim_start_matches('#');
        let c = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok());
        match (h.len(), c(0), c(2), c(4)) {
            (6, Some(r), Some(g), Some(b)) => self.paint(&format!("38;2;{r};{g};{b}"), s),
            _ => s.to_owned(),
        }
    }
}

/// Lines up rows of cells into columns, two spaces apart. Widths count
/// characters, ignoring colour codes. The last column isn't padded.
pub fn table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut width = vec![0; cols];
    for row in rows {
        for (n, cell) in row.iter().enumerate() {
            width[n] = width[n].max(visible_len(cell));
        }
    }
    let mut out = String::new();
    for row in rows {
        let mut line = String::new();
        for (n, cell) in row.iter().enumerate() {
            line.push_str(cell);
            if n + 1 < row.len() {
                line.push_str(&" ".repeat(width[n] - visible_len(cell) + 2));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.pop();
    out
}

pub fn visible_len(s: &str) -> usize {
    let mut n = 0;
    let mut in_code = false;
    for c in s.chars() {
        match (in_code, c) {
            (false, '\x1b') => in_code = true,
            (true, 'm') => in_code = false,
            (true, _) => {}
            (false, _) => n += 1,
        }
    }
    n
}

/// Asks before `command` deletes something. Where nobody can answer it
/// fails and says to pass --yes.
pub fn confirm(command: &str, question: &str) -> Done {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return Err(Fail::new(format!(
            "{command} asks first; pass --yes to delete without asking"
        )));
    }
    eprint!("{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        return Ok(());
    }
    Err(Fail {
        code: "cancelled",
        message: "nothing deleted".into(),
        exit: EXIT_FAILED,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_line_up_and_ignore_colour() {
        let st = Style { on: true };
        let t = table(&[
            vec![st.bold("WRK"), "Work".into(), "x".into()],
            vec!["PERSO".into(), "P".into(), String::new()],
        ]);
        assert_eq!(t, "\x1b[1mWRK\x1b[0m    Work  x\nPERSO  P");
        assert_eq!(Style { on: false }.red("x"), "x");
    }

    #[test]
    fn a_missing_plan_is_said_in_flags() {
        assert_eq!(
            plan_flags("7k3m9x2q needs a day: send do_on (YYYY-MM-DD), or make it a note"),
            "7k3m9x2q needs a day: give it --on fri, or make it a note with slate edit --note"
        );
        assert_eq!(
            plan_flags("it needs an estimate and a day: send estimate and do_on"),
            "it needs an estimate and a day: give it -e 45m and --on fri, \
             or make it a note with slate edit --note"
        );
        assert_eq!(plan_flags("no"), "no");
    }
}
