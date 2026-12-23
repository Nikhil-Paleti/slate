//! Saving a task that names labels that don't exist yet. The labels and
//! the task go to the server as one batch, so they are made together or
//! not at all: a task the server refuses leaves no stray labels behind.

use serde_json::{Map, Value, json};

use crate::out::Fail;
use crate::{Ctx, quickadd, tasks};

/// Priorities as the server's tools name them, by number.
const PRIORITIES: [&str; 5] = ["none", "urgent", "high", "medium", "low"];

/// A task body for /api/v2/tasks as the arguments of create_task or
/// update_task, which take the same ids under their own names.
fn tool_args(body: &Map<String, Value>) -> Result<Map<String, Value>, Fail> {
    let mut args = Map::new();
    for (k, v) in body {
        let key = match k.as_str() {
            "topic_id" => "topic",
            "parent_id" => "parent",
            "priority" => {
                let name = v
                    .as_u64()
                    .and_then(|p| PRIORITIES.get(usize::try_from(p).ok()?))
                    .ok_or_else(|| Fail::new(format!("unknown priority {v}")))?;
                args.insert("priority".into(), json!(name));
                continue;
            }
            // To a tool, null means leave it alone.
            "status" if v.is_null() => {
                args.insert("status".into(), json!("none"));
                continue;
            }
            other => other,
        };
        args.insert(key.into(), v.clone());
    }
    Ok(args)
}

/// Makes the task in `body` (or changes `task_id`, when given) and the
/// labels in `new_labels`, in one write. The task gets the
/// labels in `body` plus the new ones. Says which labels it made, on
/// stderr, so a typo that made a label is seen. Returns the task as
/// /api/v2/tasks shows it.
pub fn with_new_labels(
    ctx: &Ctx,
    task_id: Option<&str>,
    body: &Map<String, Value>,
    new_labels: &[String],
) -> Result<Value, Fail> {
    let mut args = tool_args(body)?;
    let mut labels = args
        .remove("labels")
        .and_then(|l| l.as_array().cloned())
        .unwrap_or_default();
    let mut steps = Vec::new();
    for (i, name) in new_labels.iter().enumerate() {
        let r = format!("new_label_{i}");
        steps.push(json!({
            "tool": "create_label",
            "as": r,
            "args": {"name": name, "color": quickadd::label_color(name)},
        }));
        labels.push(json!(format!("@{r}")));
    }
    args.insert("labels".into(), Value::Array(labels));
    steps.push(match task_id {
        Some(id) => {
            args.insert("id".into(), json!(id));
            json!({"tool": "update_task", "args": args})
        }
        None => {
            // slate add makes what it's told, as POST /api/v2/tasks does.
            args.insert("allow_duplicate".into(), json!(true));
            json!({"tool": "create_task", "args": args})
        }
    });
    let out = ctx.api.post("/api/v2/batch", &json!({ "steps": steps }))?;
    let short = out["steps"]
        .as_array()
        .and_then(|s| s.last())
        .and_then(|s| s["item"]["id"].as_str())
        .ok_or_else(|| Fail::new("the server didn't say which task it saved"))?
        .to_owned();
    for name in new_labels {
        eprintln!("Made the new label #{name}");
    }
    tasks::get(ctx, &short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_fields_become_tool_arguments() {
        let body = json!({
            "status": null, "topic_id": null, "parent_id": "p", "spaces": ["a", "b"],
            "priority": 2, "title": "x", "labels": ["l"], "due": "2026-12-24",
        });
        let args = tool_args(body.as_object().unwrap()).unwrap();
        assert_eq!(
            Value::Object(args),
            json!({
                "status": "none", "topic": null, "parent": "p", "spaces": ["a", "b"],
                "priority": "high", "title": "x", "labels": ["l"], "due": "2026-12-24",
            })
        );
        let bad = json!({"priority": 9});
        assert!(tool_args(bad.as_object().unwrap()).is_err());
    }
}
