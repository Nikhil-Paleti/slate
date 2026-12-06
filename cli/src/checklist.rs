//! `slate checklist PER-12` and `slate check add|done|undo|edit|mv|rm`: the
//! checklist on an issue. Items are named by their number in the list (1 is
//! the first) or by their text.

use clap::Subcommand;
use serde_json::{Value, json};

use crate::issues::get;
use crate::out::{Done, Fail, Style};
use crate::resolve::enc;
use crate::{Ctx, order};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add items to the end: slate check add PER-12 eggs 'oat milk' bread
    Add {
        /// Its short id, like PER-12.
        issue: String,
        /// One item per argument.
        #[arg(required = true)]
        items: Vec<String>,
    },
    /// Tick items: slate check done PER-12 1 3, or by text: milk
    Done(Items),
    /// Untick items.
    Undo(Items),
    /// Change an item's text: slate check edit PER-12 2 'whole milk'
    Edit {
        /// Its short id, like PER-12.
        issue: String,
        /// The item's number or text.
        item: String,
        /// The new text.
        text: String,
    },
    /// Move an item: slate check mv PER-12 4 1 puts item 4 first.
    Mv {
        /// Its short id, like PER-12.
        issue: String,
        /// The item's number or text.
        item: String,
        /// Where it goes: 1 is the top.
        to: usize,
    },
    /// Take items off the checklist.
    #[command(visible_alias = "delete")]
    Rm(Items),
}

#[derive(Debug, clap::Args)]
pub struct Items {
    /// Its short id, like PER-12.
    issue: String,
    /// Item numbers (1 is the first) or texts.
    #[arg(required = true)]
    items: Vec<String>,
}

/// The checklist in `--json`: the issue and its items, numbered from 1.
fn as_json(issue: &Value) -> Value {
    let items: Vec<Value> = items(issue)
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let mut i = i.clone();
            i["n"] = json!(n + 1);
            i
        })
        .collect();
    json!({ "issue": issue["identifier"], "items": items })
}

fn items(issue: &Value) -> Vec<Value> {
    issue["checklist_items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The checklist as text, for `slate show` and after a change.
pub fn text(st: Style, items: &[Value]) -> String {
    let done = items.iter().filter(|i| i["done"] == true).count();
    let width = items.len().to_string().len();
    let mut out = st.bold(&format!("Checklist {done}/{}", items.len()));
    for (n, i) in items.iter().enumerate() {
        let text = i["text"].as_str().unwrap_or_default();
        let line = if i["done"] == true {
            format!("{} {}", st.green("✓"), st.dim(text))
        } else {
            format!("○ {text}")
        };
        out.push_str(&format!("\n  {:>width$} {line}", n + 1));
    }
    out
}

fn print(ctx: &Ctx, issue: &Value) {
    let st = ctx.style;
    ctx.out.show(&as_json(issue), || {
        let list = items(issue);
        let head = st.bold(issue["identifier"].as_str().unwrap_or("?"));
        let title = issue["title"].as_str().unwrap_or("");
        if list.is_empty() {
            format!(
                "{head}  {title}\nNo checklist yet: slate check add {} <items>",
                issue["identifier"].as_str().unwrap_or("?")
            )
        } else {
            format!("{head}  {title}\n{}", text(st, &list))
        }
    });
}

/// `slate checklist PER-12`.
pub fn show(ctx: &Ctx, key: &str) -> Done {
    print(ctx, &get(ctx, key)?);
    Ok(())
}

/// The item `given` names: its number, its exact text (any case), or the
/// one item whose text has it in it.
fn pick<'a>(items: &'a [Value], given: &str) -> Result<&'a Value, Fail> {
    let list = || {
        items
            .iter()
            .enumerate()
            .map(|(n, i)| format!("{} {}", n + 1, i["text"].as_str().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if items.is_empty() {
        return Err(Fail::new("this issue has no checklist yet"));
    }
    let given = given.trim();
    if let Ok(n) = given.parse::<usize>() {
        return n
            .checked_sub(1)
            .and_then(|n| items.get(n))
            .ok_or_else(|| Fail::new(format!("no item {n}; the checklist is {}", list())));
    }
    let want = given.to_lowercase();
    let lower = |i: &Value| i["text"].as_str().unwrap_or_default().to_lowercase();
    if let Some(i) = items.iter().find(|i| lower(i) == want) {
        return Ok(i);
    }
    let found: Vec<&Value> = items.iter().filter(|i| lower(i).contains(&want)).collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::new(format!(
            "no item {given:?}; the checklist is {}",
            list()
        ))),
        _ => Err(Fail::new(format!(
            "{given:?} could be more than one item; use its number: {}",
            list()
        ))),
    }
}

fn item_id(i: &Value) -> String {
    i["id"].as_str().unwrap_or_default().to_owned()
}

fn patch(ctx: &Ctx, id: &str, body: Value) -> Done {
    ctx.api
        .patch(&format!("/api/checklist/{}", enc(id)), &body)?;
    Ok(())
}

pub fn run(ctx: &Ctx, c: Command) -> Done {
    let key = match &c {
        Command::Add { issue, .. }
        | Command::Edit { issue, .. }
        | Command::Mv { issue, .. }
        | Command::Done(Items { issue, .. })
        | Command::Undo(Items { issue, .. })
        | Command::Rm(Items { issue, .. }) => issue.clone(),
    };
    let issue = get(ctx, &key)?;
    let list = items(&issue);
    let path = format!(
        "/api/issues/{}/checklist",
        enc(issue["id"].as_str().unwrap_or_default())
    );
    let done = matches!(c, Command::Done(_));
    match c {
        Command::Add { items: texts, .. } => {
            let texts: Vec<String> = texts.iter().map(|t| t.trim().to_owned()).collect();
            if texts.iter().any(String::is_empty) {
                return Err(Fail::new("an item needs some text"));
            }
            for t in texts {
                ctx.api.post(&path, &json!({ "text": t }))?;
            }
        }
        Command::Done(Items { items: which, .. }) | Command::Undo(Items { items: which, .. }) => {
            // Find them all before changing any, so a typo changes nothing.
            let ids = which
                .iter()
                .map(|w| pick(&list, w).map(item_id))
                .collect::<Result<Vec<_>, _>>()?;
            for id in ids {
                patch(ctx, &id, json!({ "done": done }))?;
            }
        }
        Command::Rm(Items { items: which, .. }) => {
            let ids = which
                .iter()
                .map(|w| pick(&list, w).map(item_id))
                .collect::<Result<Vec<_>, _>>()?;
            for id in ids {
                ctx.api.delete(&format!("/api/checklist/{}", enc(&id)))?;
            }
        }
        Command::Edit { item, text, .. } => {
            let text = text.trim();
            if text.is_empty() {
                return Err(Fail::new("an item needs some text"));
            }
            let id = item_id(pick(&list, &item)?);
            patch(ctx, &id, json!({ "text": text }))?;
        }
        Command::Mv { item, to, .. } => {
            let id = item_id(pick(&list, &item)?);
            for (id, position) in place_at(&list, &id, to.saturating_sub(1)) {
                patch(ctx, &id, json!({ "position": position }))?;
            }
        }
    }
    print(ctx, &get(ctx, &key)?);
    Ok(())
}

/// New positions after moving item `id` to `index` (from 0), like the web
/// app's placeAt: one change, or every item renumbered when there's no room.
fn place_at(list: &[Value], id: &str, index: usize) -> Vec<(String, String)> {
    let pos = |i: &Value| i["position"].as_str().unwrap_or_default().to_owned();
    let others: Vec<&Value> = list.iter().filter(|i| i["id"] != id).collect();
    let at = index.min(others.len());
    let before = if at > 0 {
        pos(others[at - 1])
    } else {
        String::new()
    };
    let after = others.get(at).map(|i| pos(i));
    if let Some(key) = order::between(&before, after.as_deref()) {
        if !(at > 0 && before.is_empty()) {
            return vec![(id.to_owned(), key)];
        }
    }
    let mut ids: Vec<String> = others.iter().map(|i| item_id(i)).collect();
    ids.insert(at, id.to_owned());
    ids.into_iter()
        .zip(order::spread(list.len()))
        .filter(|(i, key)| {
            list.iter()
                .find(|x| x["id"] == i.as_str())
                .is_none_or(|x| pos(x) != *key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, text: &str, position: &str, done: bool) -> Value {
        json!({"id": id, "text": text, "position": position, "done": done})
    }

    #[test]
    fn picks_by_number_or_text() {
        let list = [
            item("a", "Eggs", "i", false),
            item("b", "Oat milk", "r", true),
            item("c", "Egg cups", "v", false),
        ];
        assert_eq!(pick(&list, "2").unwrap()["id"], "b");
        assert_eq!(pick(&list, "eggs").unwrap()["id"], "a");
        assert_eq!(pick(&list, "milk").unwrap()["id"], "b");
        assert!(
            pick(&list, "egg")
                .unwrap_err()
                .message
                .contains("more than one")
        );
        assert!(
            pick(&list, "4")
                .unwrap_err()
                .message
                .contains("1 Eggs, 2 Oat milk")
        );
        assert!(pick(&[], "1").unwrap_err().message.contains("no checklist"));
    }

    #[test]
    fn moves_one_item_or_renumbers() {
        let list = [
            item("a", "", "i", false),
            item("b", "", "r", false),
            item("c", "", "v", false),
        ];
        assert_eq!(place_at(&list, "c", 0), [("c".to_owned(), "9".to_owned())]);
        assert_eq!(place_at(&list, "a", 9), [("a".to_owned(), "x".to_owned())]);
        let tight = [item("a", "", "", false), item("b", "", "", false)];
        let moved = place_at(&tight, "b", 0);
        assert_eq!(moved.len(), 2, "{moved:?}");
        assert_eq!(moved[0].0, "b");
    }

    #[test]
    fn the_text() {
        let st = Style { on: false };
        let list = [item("a", "Eggs", "i", true), item("b", "Milk", "r", false)];
        assert_eq!(text(st, &list), "Checklist 1/2\n  1 ✓ Eggs\n  2 ○ Milk");
    }
}
