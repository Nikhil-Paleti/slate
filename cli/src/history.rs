//! `slate history` and `slate undo`: what agents changed on a task, and
//! putting one of those changes back.

use serde_json::{Value, json};

use crate::out::{Done, table};
use crate::{Ctx, tasks};

/// A field's value in a line of the history: `none` when it's empty, and
/// only the start of a long text.
fn short(v: &Value) -> String {
    let text = match v {
        Value::Null => String::new(),
        Value::String(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        v => v.to_string(),
    };
    match text.chars().count() {
        0 => "none".into(),
        n if n > 40 => text.chars().take(39).chain(['…']).collect(),
        _ => text,
    }
}

/// `slate history 7k3m`.
pub fn show(ctx: &Ctx, task: &str) -> Done {
    let id = tasks::get(ctx, task)?["short_id"].clone();
    let log = ctx.api.tool("get_task_history", &json!({ "id": id }))?;
    let st = ctx.style;
    ctx.out.show(&log, || {
        let changes = log["changes"].as_array().cloned().unwrap_or_default();
        if changes.is_empty() {
            return "No agent has changed it.".into();
        }
        let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let rows: Vec<Vec<String>> = changes
            .iter()
            .map(|c| {
                let what = if c["made"] == true {
                    "made it".into()
                } else {
                    let (from, to) = (short(&c["from"]), short(&c["to"]));
                    format!("{} {from} → {to}", word(&c["field"]))
                };
                let state = match c["state"].as_str() {
                    Some("stands") | None => String::new(),
                    Some(s) => st.dim(s),
                };
                vec![
                    c["change"].to_string(),
                    st.dim(&word(&c["at"]).replace('T', " ")),
                    word(&c["agent"]),
                    what,
                    state,
                ]
            })
            .collect();
        table(&rows)
    });
    Ok(())
}

/// `slate undo 7k3m 3`.
pub fn undo(ctx: &Ctx, task: &str, change: i64) -> Done {
    let id = tasks::get(ctx, task)?["short_id"].clone();
    let after = ctx
        .api
        .tool("undo_change", &json!({ "id": id, "change": change }))?;
    ctx.out.show(&after, || {
        format!("Undid change {change} on {}", id.as_str().unwrap_or(task))
    });
    Ok(())
}
