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

impl From<api::Error> for Fail {
    fn from(e: api::Error) -> Self {
        let message = e.to_string();
        match e {
            api::Error::Auth(_) => Fail {
                code: "unauthorized",
                message,
                exit: EXIT_AUTH,
            },
            api::Error::Api { code, .. } => Fail {
                code: if code == "not_found" {
                    "not_found"
                } else {
                    "api_error"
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
