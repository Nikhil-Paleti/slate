//! `slate login`, `logout` and `whoami`. slate has no login of its own:
//! the CLI uses a tessera token, made on tessera's admin site, which Caddy
//! checks with tessera on every request. No passwords anywhere.

use std::io::{IsTerminal, Read};

use clap::Args;
use serde_json::Value;

use crate::Ctx;
use crate::api::Client;
use crate::out::{Done, Fail};

#[derive(Debug, Args)]
pub struct LoginArgs {
    /// The slate server, if not the usual one.
    #[arg(long)]
    url: Option<String>,

    /// Read the token from stdin instead of asking for it.
    #[arg(long)]
    with_token: bool,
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
        .unwrap_or_else(|| ctx.config.url.clone());
    let token = if args.with_token {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("reading the token from stdin: {e}"))?;
        s
    } else if std::io::stdin().is_terminal() {
        eprintln!("Make a read-write token for slate on tessera's admin site, then paste it here.");
        rpassword::prompt_password("Token: ").map_err(|e| format!("reading the token: {e}"))?
    } else {
        return Err("no terminal to ask for the token on; pipe it in with --with-token".into());
    };
    let token = token.trim().to_owned();
    if token.is_empty() {
        return Err("no token given".into());
    }

    let me = Client::new(&url, Some(token.clone())).get("/api/me")?;
    let mut saved = ctx.config.saved.clone();
    saved.token = Some(token);
    if url != crate::config::DEFAULT_URL || saved.url.is_some() {
        saved.url = Some(url.clone());
    }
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
        "Forgot the saved token. It still works until you revoke it on tessera's admin site.".into()
    });
    Ok(())
}

pub fn whoami(ctx: &Ctx) -> Done {
    let me = ctx.api.get("/api/me")?;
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
