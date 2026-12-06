//! `slate spaces` and `slate use`.

use serde_json::{Value, json};

use crate::Ctx;
use crate::out::{Done, table};
use crate::resolve;

pub fn list(ctx: &Ctx) -> Done {
    let spaces = resolve::spaces(ctx)?;
    let current = ctx
        .config
        .space
        .as_deref()
        .and_then(|d| resolve::pick_space(&spaces, d).ok())
        .and_then(|s| s["id"].as_str());
    let st = ctx.style;
    ctx.out.show(&json!({ "spaces": spaces }), || {
        if spaces.is_empty() {
            return "No spaces yet. Open the web app once to make Work and Personal.".into();
        }
        let rows: Vec<Vec<String>> = spaces
            .iter()
            .map(|s| {
                let is_default = s["id"].as_str() == current;
                vec![
                    if is_default { "*".into() } else { " ".into() },
                    st.bold(s["key"].as_str().unwrap_or("")),
                    s["name"].as_str().unwrap_or("").into(),
                ]
            })
            .collect();
        table(&rows)
    });
    Ok(())
}

/// Saves a default space, so `--space` can be left off.
pub fn use_space(ctx: &Ctx, name: &str) -> Done {
    let spaces = resolve::spaces(ctx)?;
    let space = resolve::pick_space(&spaces, name)?;
    let key = space["key"].as_str().unwrap_or_default().to_owned();
    let mut saved = ctx.config.saved.clone();
    saved.space = Some(key.clone());
    ctx.config.save(&saved)?;
    if std::env::var_os("SLATE_SPACE").is_some() {
        eprintln!("Note: SLATE_SPACE is set, and it wins over the saved default.");
    }
    let name = space["name"].as_str().unwrap_or_default();
    ctx.out.show(&Value::clone(space), || {
        format!("Using {name} ({key}) when --space is left off.")
    });
    Ok(())
}
