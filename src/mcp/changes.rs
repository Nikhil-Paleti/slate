//! What agents changed on a task, and putting a change back: the same
//! history and Undo as in the app (see [`crate::agent_log`]).

use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::{Names, priority_name};
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::{in_write, show, stays_in};
use crate::agent_log;
use crate::model::Entity;
use crate::rest::{self, Fields};

pub fn task_history_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "Short id, e.g. 7k3m9x2q." }
        },
        "required": ["id"],
        "additionalProperties": false
    })
}

pub fn undo_change_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. 7k3m9x2q." },
            "change": { "type": "integer", "description": "The change's number, from get_task_history." }
        },
        "required": ["id", "change"],
        "additionalProperties": false
    })
}

/// Fields the server sets as others change, so they aren't changes of their
/// own.
const FOLLOWS: &[&str] = &["completed_at", "closed_at"];

/// A field's name and value as the tools name them: names instead of ids.
fn named(
    c: &Connection,
    names: &Names,
    field: &str,
    v: &Value,
) -> rusqlite::Result<(String, Value)> {
    let id = v.as_str();
    let or_id = |name: Option<String>| name.map_or(v.clone(), Value::from);
    let own = |s: &str| Some(s.to_owned());
    Ok(match field {
        "topic_id" => (
            "topic".into(),
            or_id(id.and_then(|i| names.topic_name(i)).and_then(own)),
        ),
        "space_id" => {
            let space = match id {
                Some(i) => crate::spaces::read(c, i)?,
                None => None,
            };
            (
                "space".into(),
                or_id(space.and_then(|a| a["name"].as_str().and_then(own))),
            )
        }
        "parent_id" => {
            let parent = match id {
                Some(i) => names.find_task(c, i)?,
                None => None,
            };
            (
                "parent".into(),
                or_id(parent.and_then(|p| p["short_id"].as_str().and_then(own))),
            )
        }
        "labels" => (
            field.into(),
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|l| names.label_name(l).unwrap_or(l))
                .collect(),
        ),
        "priority" => (
            field.into(),
            json!(priority_name(v.as_i64().unwrap_or_default())),
        ),
        "archived_at" => ("archived".into(), json!(!v.is_null())),
        _ => (field.into(), v.clone()),
    })
}

/// A task's changes as `get_task_history` answers.
fn history(c: &Connection, names: &Names, given: &str) -> Result<Value, ToolError> {
    let task = names
        .find_task(c, given)?
        .ok_or_else(|| ToolError(format!("no task {given:?}")))?;
    let log = agent_log::read(c, task["id"].as_str().unwrap_or_default())?;
    let mut changes = Vec::new();
    for e in log["changes"].as_array().into_iter().flatten() {
        let field = e["field"].as_str().unwrap_or_default();
        if FOLLOWS.contains(&field) {
            continue;
        }
        let mut out = json!({
            "change": e["id"],
            "agent": e["agent"],
            "at": super::time::local(e["at"].as_i64().unwrap_or_default()),
            "state": e["settled"].as_str().unwrap_or("stands"),
        });
        if field == agent_log::MADE {
            out["made"] = json!(true);
        } else {
            let (name, to) = named(c, names, field, &e["value"])?;
            out["field"] = json!(name);
            out["from"] = named(c, names, field, &e["old"])?.1;
            out["to"] = to;
        }
        changes.push(out);
    }
    Ok(json!({
        "id": task["short_id"],
        "kept_since": super::time::local(log["since"].as_i64().unwrap_or_default()),
        "changes": changes,
    }))
}

/// `get_task_history`.
pub async fn task_history(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(history(c, &names, args["id"].as_str().unwrap_or_default()))
        })
        .await?
}

/// `undo_change`: writes the value from before the change, as an ordinary
/// change that keeps the task's rules.
pub async fn undo_change(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let Some(n) = args["change"].as_i64() else {
        return Err(ToolError("change is a number from get_task_history".into()));
    };
    let id = in_write(ctx, move |w, names| {
        let given = args["id"].as_str().unwrap_or_default();
        let task = names
            .find_task(w.tx(), given)?
            .ok_or_else(|| ToolError(format!("no task {given:?}")))?;
        let key = task["short_id"].as_str().unwrap_or(given);
        let id = task["id"].as_str().unwrap_or_default().to_owned();
        let log = agent_log::read(w.tx(), &id)?;
        let change = log["changes"]
            .as_array()
            .and_then(|l| l.iter().find(|e| e["id"] == n))
            .ok_or_else(|| ToolError(format!("{key} has no change {n}; see get_task_history")))?;
        match change["settled"].as_str() {
            Some("undone") => return Err(ToolError(format!("change {n} is undone already"))),
            Some(_) => {
                return Err(ToolError(format!(
                    "change {n} was written over since, so undoing it would lose the newer value; \
                     set what you want with update_task"
                )));
            }
            None => {}
        }
        let field = change["field"].as_str().unwrap_or_default();
        if field == agent_log::MADE {
            return Err(ToolError(format!(
                "change {n} made the task; delete_task takes it away"
            )));
        }
        let mut f = Fields::new();
        f.insert(field.into(), change["old"].clone());
        rest::update_in(w, Entity::Task, &id, f)?;
        stays_in(w, names, &id, Some(&task))?;
        Ok(id)
    })
    .await?;
    show(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{ME, seed, tool_as};
    use crate::testutil::TestApp;
    use axum::http::Method;
    use serde_json::{Value, json};

    async fn as_agent(app: &TestApp, name: &str, args: Value) -> Result<Value, String> {
        let r = tool_as(app, "Claude", name, args).await;
        let text = r["content"][0]["text"].as_str().unwrap().to_owned();
        match r["isError"] == true {
            true => Err(text),
            false => Ok(serde_json::from_str(&text).unwrap()),
        }
    }

    #[tokio::test]
    async fn a_limited_agent_puts_nothing_back_out_of_its_sight() {
        let mut app = TestApp::with_proxy().await;
        let limits: crate::mcp::AgentSpaces = "n8n=Personal;Claude=*".parse().unwrap();
        app.router = app.router.layer(axum::Extension(limits));
        seed(&app).await;
        // Moved out of Work's topic to Personal. The second was in Personal
        // too, so undone it would still be in sight.
        let body = Some(json!({"spaces": ["p"]}));
        app.request_with(Method::PATCH, "/api/v2/tasks/00000002", body, &ME)
            .await;
        for id in ["00000001", "00000002"] {
            let args = json!({"id": id, "topic": null, "spaces": ["Personal"]});
            as_agent(&app, "update_task", args).await.unwrap();
            let r = tool_as(&app, "n8n", "get_task_history", json!({"id": id})).await;
            let said: Value =
                serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
            let changes = said["changes"].as_array().unwrap();
            let moved = changes.iter().find(|c| c["field"] == "topic").unwrap();
            let args = json!({"id": id, "change": moved["change"]});
            let r = tool_as(&app, "n8n", "undo_change", args).await;
            assert_eq!(r["isError"], true, "{id}: {r}");
        }
    }

    #[tokio::test]
    async fn an_agent_reads_a_tasks_history_and_undoes_a_change() {
        let app = TestApp::with_proxy().await;
        seed(&app).await;
        let change = json!({"id": "00000001", "priority": "low", "topic": null, "labels": []});
        as_agent(&app, "update_task", change).await.unwrap();
        let id = json!({"id": "00000001"});
        let log = as_agent(&app, "get_task_history", id.clone())
            .await
            .unwrap();
        let find = |log: &Value, field: &str| -> Value {
            let all = log["changes"].as_array().unwrap();
            all.iter().find(|c| c["field"] == field).unwrap().clone()
        };
        assert_eq!(log["changes"].as_array().unwrap().len(), 3, "{log}");
        let topic = find(&log, "topic");
        assert_eq!(
            (&topic["from"], &topic["to"]),
            (&json!("Launch"), &json!(null))
        );
        assert_eq!(
            (&topic["agent"], &topic["state"]),
            (&json!("Claude"), &json!("stands"))
        );
        let labels = find(&log, "labels");
        assert_eq!(
            (&labels["from"], &labels["to"]),
            (&json!(["bug"]), &json!([]))
        );
        let priority = find(&log, "priority");
        assert_eq!(
            (&priority["from"], &priority["to"]),
            (&json!("urgent"), &json!("low"))
        );

        let undo = json!({"id": "00000001", "change": topic["change"]});
        let task = as_agent(&app, "undo_change", undo.clone()).await.unwrap();
        assert_eq!(task["topic"], "Launch");
        let log = as_agent(&app, "get_task_history", id.clone())
            .await
            .unwrap();
        assert_eq!(log["changes"].as_array().unwrap().len(), 3, "{log}");
        assert_eq!(find(&log, "topic")["state"], "undone");
        let msg = as_agent(&app, "undo_change", undo).await.unwrap_err();
        assert!(msg.contains("undone already"), "{msg}");

        // One the owner has changed since stays as he left it.
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/v2/tasks/a",
                Some(json!({"priority": 3})),
                &ME,
            )
            .await;
        assert!(status.is_success());
        let undo = json!({"id": "00000001", "change": priority["change"]});
        let msg = as_agent(&app, "undo_change", undo).await.unwrap_err();
        assert!(msg.contains("written over"), "{msg}");
        let undo = json!({"id": "00000003", "change": labels["change"]});
        let msg = as_agent(&app, "undo_change", undo).await.unwrap_err();
        assert!(msg.starts_with("00000003 has no change"), "{msg}");

        // A task an agent made.
        let new = json!({"title": "From Claude"});
        as_agent(&app, "create_task", new).await.unwrap();
        let id = json!({"id": "00000004"});
        let log = as_agent(&app, "get_task_history", id).await.unwrap();
        assert_eq!(log["changes"][0]["made"], true, "{log}");
        let undo = json!({"id": "00000004", "change": log["changes"][0]["change"]});
        let msg = as_agent(&app, "undo_change", undo).await.unwrap_err();
        assert!(msg.contains("delete_task"), "{msg}");
    }
}
