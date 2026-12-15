//! `slate spaces`, `slate space add/rename/rm` and `slate use`.

use clap::Subcommand;
use serde_json::{Value, json};

use crate::Ctx;
use crate::order;
use crate::out::{Done, Fail, table};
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
            return "No spaces yet. Make one with: slate space add Garden".into();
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

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a space.
    Add {
        /// Its name: Garden, "Side projects".
        name: String,
        /// The start of its task ids, like GDN for GDN-12: up to 5 capital
        /// letters or digits, starting with a letter. Default: made from the name.
        #[arg(short, long)]
        key: Option<String>,
    },
    /// Rename a space, or change its key while it has no tasks.
    Rename {
        /// The space's key or name.
        space: String,
        /// Its new name.
        name: Option<String>,
        /// A new key. Only while the space has no tasks, since their ids use it.
        #[arg(short, long)]
        key: Option<String>,
    },
    /// Delete a space with its tasks, projects, habits and labels.
    Rm {
        /// The space's key or name.
        space: String,
        /// Delete it even though it has tasks.
        #[arg(short, long)]
        yes: bool,
    },
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    match cmd {
        Command::Add { name, key } => add(ctx, &name, key.as_deref()),
        Command::Rename { space, name, key } => {
            rename(ctx, &space, name.as_deref(), key.as_deref())
        }
        Command::Rm { space, yes } => rm(ctx, &space, yes),
    }
}

/// A key's rule, as the server has it: 1 to 5 capital letters or digits, a letter first.
fn check_key(key: &str) -> Result<String, Fail> {
    let k = key.trim().to_ascii_uppercase();
    let ok = (1..=5).contains(&k.len())
        && k.starts_with(|c: char| c.is_ascii_uppercase())
        && k.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if ok {
        Ok(k)
    } else {
        Err(Fail::new(format!(
            "{key:?} won't do as a key; use up to 5 capital letters or digits, starting with a letter"
        )))
    }
}

/// A key from the name, as the web app makes it: the first letters of each
/// word for two words or more ("Side projects" is SP), else the first three
/// letters ("Garden" is GAR), with a number on the end if it's taken.
pub fn suggest_key(name: &str, spaces: &[Value]) -> String {
    let upper = name.to_ascii_uppercase();
    let words: Vec<&str> = upper
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .skip_while(|w| !w.starts_with(|c: char| c.is_ascii_uppercase()))
        .collect();
    let key: String = match words.as_slice() {
        [] => return String::new(),
        [one] => one.chars().take(3).collect(),
        many => many
            .iter()
            .filter_map(|w| w.chars().next())
            .take(4)
            .collect(),
    };
    let taken = |k: &str| {
        spaces
            .iter()
            .any(|s| s["key"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(k)))
    };
    if !taken(&key) {
        return key;
    }
    let stem: String = key.chars().take(4).collect();
    (2..10)
        .map(|n| format!("{stem}{n}"))
        .find(|k| !taken(k))
        .unwrap_or(key)
}

fn add(ctx: &Ctx, name: &str, key: Option<&str>) -> Done {
    let name = name.trim();
    if name.is_empty() {
        return Err("the space needs a name".into());
    }
    let spaces = resolve::spaces(ctx)?;
    let key = match key {
        Some(k) => check_key(k)?,
        None => check_key(&suggest_key(name, &spaces))
            .map_err(|_| Fail::new("couldn't make a key from that name; pass one with --key"))?,
    };
    let last = spaces
        .iter()
        .filter_map(|s| s["position"].as_str())
        .max()
        .unwrap_or("");
    let made = ctx.api.post(
        "/api/spaces",
        &json!({"name": name, "key": key, "position": order::after(last).unwrap_or_default()}),
    )?;
    ctx.out.show(&made, || {
        format!("Made {name} ({key}). Its tasks will be {key}-1, {key}-2 and so on.")
    });
    Ok(())
}

fn rename(ctx: &Ctx, which: &str, name: Option<&str>, key: Option<&str>) -> Done {
    let spaces = resolve::spaces(ctx)?;
    let space = resolve::pick_space(&spaces, which)?;
    let mut body = serde_json::Map::new();
    if let Some(n) = name {
        let n = n.trim();
        if n.is_empty() {
            return Err("the name can't be empty".into());
        }
        body.insert("name".into(), json!(n));
    }
    if let Some(k) = key {
        body.insert("key".into(), json!(check_key(k)?));
    }
    if body.is_empty() {
        return Err(Fail::new("nothing to change; give a new name or --key"));
    }
    let id = space["id"].as_str().unwrap_or_default();
    let updated = ctx
        .api
        .patch(&format!("/api/spaces/{id}"), &Value::Object(body))?;
    let (n, k) = (
        updated["name"].as_str().unwrap_or_default().to_owned(),
        updated["key"].as_str().unwrap_or_default().to_owned(),
    );
    ctx.out.show(&updated, || format!("Now {n} ({k})."));
    Ok(())
}

fn rm(ctx: &Ctx, which: &str, yes: bool) -> Done {
    let spaces = resolve::spaces(ctx)?;
    let space = resolve::pick_space(&spaces, which)?;
    let id = space["id"].as_str().unwrap_or_default();
    let name = space["name"].as_str().unwrap_or_default().to_owned();
    let tasks = ctx.api.get(&format!("/api/tasks?space={id}"))?;
    let count = tasks["tasks"].as_array().map_or(0, Vec::len);
    if count > 0 && !yes {
        let many = if count == 1 {
            "1 task".into()
        } else {
            format!("{count} tasks")
        };
        return Err(Fail::new(format!(
            "{name} has {many}, and they'd be deleted too; run it again with --yes to delete them"
        )));
    }
    ctx.api.delete(&format!("/api/spaces/{id}"))?;
    ctx.out
        .show(&json!({"deleted": id}), || format!("Deleted {name}."));
    Ok(())
}
