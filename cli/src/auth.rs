//! `slate login`, `logout` and `whoami`. slate has no login of its own:
//! the CLI sends a token made in the login system in front of slate, which
//! checks it on every request. No passwords anywhere.

use std::io::{IsTerminal, Read};

use clap::Args;
use serde_json::Value;

use crate::Ctx;
use crate::api::Client;
use crate::out::{Done, Fail};

#[derive(Debug, Args)]
pub struct LoginArgs {
    /// The slate server, like https://slate.example.com. Needed the first
    /// time; after that slate remembers it.
    #[arg(long)]
    url: Option<String>,

    /// Read the token from stdin instead of asking for it.
    #[arg(long, conflicts_with = "keep_token")]
    with_token: bool,

    /// Keep the saved token and only change the server's address.
    #[arg(long, requires = "url")]
    keep_token: bool,
}

fn describe(me: &Value) -> String {
    let user = me["user"].as_str().unwrap_or("?");
    match me["via"].as_str() {
        Some("token" | "oauth") => format!(
            "{user}, token \"{}\" ({})",
            me["token"].as_str().unwrap_or("?"),
            me["scope"].as_str().unwrap_or("?")
        ),
        Some(via) => format!("{user} ({via})"),
        None => user.to_owned(),
    }
}

pub fn login(ctx: &mut Ctx, args: LoginArgs) -> Done {
    let url = args
        .url
        .map(|u| u.trim().trim_end_matches('/').to_owned())
        .filter(|u| !u.is_empty())
        .or_else(|| ctx.config.url.clone())
        .ok_or("which slate server? run `slate login --url https://…`")?;
    let token = if args.keep_token {
        ctx.config
            .saved
            .token
            .clone()
            .ok_or("no saved token to keep; run `slate login --url …` without --keep-token")?
    } else if args.with_token {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("reading the token from stdin: {e}"))?;
        s
    } else if std::io::stdin().is_terminal() {
        eprintln!(
            "Make a read-write token for slate in the login system in front of it, then paste it here."
        );
        rpassword::prompt_password("Token: ").map_err(|e| format!("reading the token: {e}"))?
    } else {
        return Err("no terminal to ask for the token on; pipe it in with --with-token".into());
    };
    let token = token.trim().to_owned();
    if token.is_empty() {
        return Err("no token given".into());
    }

    let me = Client::new(&url, Some(token.clone())).get("/api/v2/me")?;
    let mut saved = ctx.config.saved.clone();
    saved.token = Some(token);
    saved.url = Some(url.clone());
    ctx.config.save(&saved)?;

    if me["scope"] == "read" {
        eprintln!("Note: this token is read-only, so adding and editing will fail.");
    }
    if std::env::var_os("SLATE_TOKEN").is_some() {
        eprintln!("Note: SLATE_TOKEN is set, and it wins over the saved token.");
    }
    ctx.out
        .show(&me, || format!("Signed in to {url} as {}.", describe(&me)));
    Ok(())
}

pub fn logout(ctx: &Ctx) -> Done {
    let mut saved = ctx.config.saved.clone();
    if saved.token.take().is_none() {
        ctx.out.show(&serde_json::json!({"signed_out": false}), || {
            "No saved token.".into()
        });
        return Ok(());
    }
    ctx.config.save(&saved).map_err(Fail::from)?;
    ctx.out.show(&serde_json::json!({"signed_out": true}), || {
        "Forgot the saved token. It still works until you revoke it where you made it.".into()
    });
    Ok(())
}

pub fn whoami(ctx: &Ctx) -> Done {
    let me = ctx.api.get("/api/v2/me")?;
    ctx.out
        .show(&me, || format!("{} on {}", describe(&me), ctx.api.url));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::describe;
    use serde_json::json;

    #[test]
    fn describes_callers() {
        assert_eq!(
            describe(
                &json!({"user": "Nikhil", "via": "token", "token": "mac", "scope": "read-write"})
            ),
            "Nikhil, token \"mac\" (read-write)"
        );
        assert_eq!(
            describe(&json!({"user": "Nikhil", "via": "session"})),
            "Nikhil (session)"
        );
    }
}
