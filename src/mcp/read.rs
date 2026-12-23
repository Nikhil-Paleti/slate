//! Tools that only read.

use std::collections::HashMap;

use serde_json::{Value, json};

use rusqlite::{Connection, OptionalExtension};

use super::names::{Names, priority_number};
use super::tools::{Ctx, ToolError, ToolResult};
use crate::rest::tasks::{self, ListQuery};

/// Task statuses an agent can filter on, plus `open` and `all`.
const OPEN: &str = "backlog,todo,in_progress";

pub fn list_tasks_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "status": {
                "description": "open (default: backlog, todo, in_progress), all, or one or more of backlog, todo, in_progress, done, canceled.",
                "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }]
            },
            "query": { "type": "string", "description": "Words that must all appear in the title or description; the start of a word counts, and \"quoted words\" match as a phrase. For checklists, time notes and topics too, use search." },
            "topic": { "type": "string", "description": "Topic name or id." },
            "space": { "type": "string", "description": "Space name or id: its tasks, their own or their topics'. A task in several spaces shows for each." },
            "no_space": { "type": "boolean", "description": "true: only tasks in no topic and no space." },
            "label": { "type": "string", "description": "Label name." },
            "priority": { "type": "string", "description": "urgent, high, medium, low or none; u, h, m, l or 1-4 also work." },
            "due_before": { "type": "string", "description": "Only tasks due on or before this date, YYYY-MM-DD." },
            "due_after": { "type": "string", "description": "Only tasks due on or after this date, YYYY-MM-DD. With due_before, a range." },
            "do_on_before": { "type": "string", "description": "Only tasks set to be worked on on or before this date, YYYY-MM-DD." },
            "do_on_after": { "type": "string", "description": "Only tasks set to be worked on on or after this date, YYYY-MM-DD. With do_on_before, a range, like what is planned this week." },
            "day": { "type": "string", "description": "Only tasks planned for this day (their do_on): YYYY-MM-DD, today or tomorrow. The today tool shows a day whole." },
            "needs_plan": { "type": "boolean", "description": "true: only open tasks with no estimate or no day (subtasks aside: they're in their parent's plan)." },
            "unestimated": { "type": "boolean", "description": "true: only tasks with no estimate; false: only tasks with one." },
            "kind": { "type": "string", "enum": ["task", "note", "all"], "description": "task (default) leaves notes out; note lists only notes; all lists both." },
            "parent": { "type": "string", "description": "A task's short id, for its subtasks; or none for top-level tasks only." },
            "archived": { "type": "string", "enum": ["exclude", "only", "include"], "description": "exclude (default) leaves archived work out: archived itself, or with its topic, parent task or space. only lists just archived work; include lists both." },
            "sort": { "type": "string", "enum": ["priority", "due", "do_on", "updated", "created", "manual"], "description": "Default priority (urgent first)." },
            "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Default 50." }
        },
        "additionalProperties": false
    })
}

/// A task filter as `list_tasks` takes it, before names are looked up.
pub struct Filter {
    q: ListQuery,
    topic: Option<String>,
    label: Option<String>,
    space: Option<String>,
    parent: Option<String>,
}

impl Filter {
    /// Reads `list_tasks`' filter arguments (all but `limit`).
    pub fn parse(args: &Value) -> Result<Self, ToolError> {
        let arg = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let status = match &args["status"] {
            Value::Null => Some(OPEN.to_owned()),
            Value::String(s) if s == "open" => Some(OPEN.to_owned()),
            Value::String(s) if s == "all" => None,
            Value::String(s) => Some(s.clone()),
            Value::Array(a) => Some(
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            _ => return Err(ToolError("status must be a string or a list".into())),
        };
        let kind = arg("kind").unwrap_or("task");
        let notes = match kind {
            "task" => "exclude",
            "note" => "only",
            "all" => "include",
            other => {
                return Err(ToolError(format!(
                    "unknown kind {other:?}; use task, note or all"
                )));
            }
        };
        // Open work and notes, unless it asks for a status by name.
        let status = match status {
            Some(s) if s == OPEN && kind == "all" => Some(format!("{s},none")),
            s => s,
        };
        let day = match &args["day"] {
            Value::Null => None,
            Value::String(d) => Some(super::today::day(d, "day")?.to_string()),
            _ => return Err(ToolError("day must be text".into())),
        };
        if day.is_some() && !(args["do_on_before"].is_null() && args["do_on_after"].is_null()) {
            return Err(ToolError(
                "send day, or do_on_before and do_on_after, not both".into(),
            ));
        }
        Ok(Filter {
            q: ListQuery {
                status,
                notes: Some(notes.into()),
                q: arg("query").map(str::to_owned),
                due_before: arg("due_before").map(str::to_owned),
                do_on_before: day.clone().or(arg("do_on_before").map(str::to_owned)),
                due_after: arg("due_after").map(str::to_owned),
                do_on_after: day.or(arg("do_on_after").map(str::to_owned)),
                needs_plan: args["needs_plan"].as_bool(),
                unestimated: args["unestimated"].as_bool(),
                no_space: args["no_space"].as_bool(),
                archived: arg("archived").map(str::to_owned),
                sort: arg("sort").map(str::to_owned),
                priority: arg("priority").map(priority_number).transpose()?,
                ..Default::default()
            },
            topic: arg("topic").map(str::to_owned),
            label: arg("label").map(str::to_owned),
            space: arg("space").map(str::to_owned),
            parent: arg("parent").map(str::to_owned),
        })
    }

    /// How many notes the same filter would find, when it leaves them out and
    /// they'd fit it: not when it asks for a status or for what only a task
    /// has.
    fn notes_left_out(&self, c: &Connection, default: bool) -> Result<i64, ToolError> {
        if !default || self.q.notes.as_deref() != Some("exclude") || self.q.needs_plan == Some(true)
        {
            return Ok(0);
        }
        let q = ListQuery {
            status: None,
            notes: Some("only".into()),
            limit: None,
            ..self.q.clone()
        };
        let (sql, args) = tasks::list_sql(&q)?;
        let count = format!("SELECT count(*) FROM ({sql})");
        Ok(c.query_row(&count, rusqlite::params_from_iter(args), |r| r.get(0))?)
    }

    /// The tasks that match, as REST reads them, at most `limit` of them.
    /// Names are looked up first; a name that matches nothing is an error.
    pub fn run(
        &mut self,
        c: &Connection,
        names: &Names,
        limit: i64,
    ) -> Result<Vec<Value>, ToolError> {
        let q = &mut self.q;
        q.only = names.only();
        q.limit = Some(limit);
        if let Some(i) = &self.space {
            q.space = Some(names.space(i)?.id.clone());
        }
        if let Some(p) = &self.topic {
            q.topic = Some(names.topic(p)?.id.clone());
        }
        if let Some(l) = &self.label {
            q.label = Some(names.label(l)?.id.clone());
        }
        q.parent = match self.parent.as_deref() {
            None | Some("none") => self.parent.clone(),
            Some(p) => Some(
                names
                    .find_task(c, p)?
                    .and_then(|i| i["id"].as_str().map(str::to_owned))
                    .ok_or_else(|| ToolError(format!("no task {p:?}")))?,
            ),
        };
        let (sql, sql_args) = tasks::list_sql(q)?;
        let mut stmt = c.prepare_cached(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(sql_args), tasks::to_json)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

/// `list_tasks`: search and filter.
pub async fn list_tasks(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let limit = args["limit"].as_i64().unwrap_or(50).clamp(1, 200);
    let mut filter = Filter::parse(&args)?;
    // Said nothing of a status, or asked for everything.
    let any = args["status"].is_null() || args["status"] == "open" || args["status"] == "all";
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let rows = match filter.run(c, &names, limit + 1) {
                Ok(rows) => rows,
                Err(e) => return Ok(Err(e)),
            };
            let more = rows.len() as i64 > limit;
            let mut parents = HashMap::new();
            let mut out = Vec::new();
            for i in rows.iter().take(limit as usize) {
                let parent = parent_key(c, &names, &mut parents, &i["parent_id"])?;
                out.push(names.task(i, parent.as_deref(), false));
            }
            let mut out = json!({ "tasks": out, "more": more });
            match filter.notes_left_out(c, any) {
                Ok(0) => {}
                Ok(n) => out["notes_left_out"] = json!(n),
                Err(e) => return Ok(Err(e)),
            }
            Ok(Ok(out))
        })
        .await?
}

/// A parent's short id, remembered across one list. None for a parent the
/// caller can't see, so its id doesn't leak.
pub(super) fn parent_key(
    c: &rusqlite::Connection,
    names: &Names,
    seen: &mut HashMap<String, Option<String>>,
    parent_id: &Value,
) -> rusqlite::Result<Option<String>> {
    let Some(id) = parent_id.as_str() else {
        return Ok(None);
    };
    if let Some(k) = seen.get(id) {
        return Ok(k.clone());
    }
    let row: Option<(Option<String>, String)> = c
        .prepare_cached(&format!(
            "SELECT short_id, {} FROM tasks t WHERE id = ?1",
            crate::space_items::task_all("t")
        ))?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let key = match row {
        None => Some(id.to_owned()),
        Some((short, spaces)) => names
            .sees(&serde_json::from_str(&spaces).unwrap_or_default())
            .then(|| short.unwrap_or_else(|| id.to_owned())),
    };
    seen.insert(id.to_owned(), key.clone());
    Ok(key)
}

pub fn get_task_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. 7k3m9x2q." }
        },
        "required": ["id"],
        "additionalProperties": false
    })
}

/// `get_task`: one task in full, with its subtasks and checklist.
pub async fn get_task(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let Some(id) = args["id"].as_str().map(str::to_owned) else {
        return Err(ToolError("id is required, e.g. 7k3m9x2q".into()));
    };
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(task_view(c, &names, &id)?.ok_or_else(|| ToolError(format!("no task {id:?}"))))
        })
        .await?
}

/// One task in full, as `get_task` and every task write answer: its
/// description, space, the subtasks the caller may see, its checklist
/// and its links.
pub fn task_view(
    c: &rusqlite::Connection,
    names: &Names,
    given: &str,
) -> rusqlite::Result<Option<Value>> {
    let Some(task) = names.find_task(c, given)? else {
        return Ok(None);
    };
    let mut seen = HashMap::new();
    let parent = parent_key(c, names, &mut seen, &task["parent_id"])?;
    let mut out = names.task(&task, parent.as_deref(), true);
    super::time::show_entries(c, task["id"].as_str().unwrap_or_default(), &mut out)?;
    let mut stmt = c.prepare_cached(&format!(
        "{} AND i.parent_id = ?1 ORDER BY i.position, i.created_at, i.rowid",
        *tasks::SELECT
    ))?;
    let all: Vec<Value> = stmt
        .query_map([task["id"].as_str().unwrap_or_default()], tasks::to_json)?
        .collect::<Result<_, _>>()?;
    // A subtask can sit in spaces of its own: show only those the caller may
    // see, and count only them.
    let shown: Vec<&Value> = all.iter().filter(|ch| names.sees(&ch["spaces"])).collect();
    if shown.len() < all.len() {
        let done = shown.iter().filter(|ch| ch["status"] == "done").count();
        let o = out.as_object_mut().expect("object");
        o.remove("subtasks");
        if !shown.is_empty() {
            o.insert(
                "subtasks".into(),
                json!({ "total": shown.len(), "done": done }),
            );
        }
    }
    let children: Vec<Value> = shown.iter().map(|ch| names.task(ch, None, false)).collect();
    if !children.is_empty() {
        out["children"] = Value::Array(children);
    }
    let items = crate::checklist::items(c, task["id"].as_str().unwrap_or_default())?;
    if !items.is_empty() {
        out["checklist"] = super::checklist::shape(&items);
    }
    let links = crate::links::of_task(c, task["id"].as_str().unwrap_or_default())?;
    let links = super::links::shape(names, &links);
    if links.as_array().is_some_and(|l| !l.is_empty()) {
        out["links"] = links;
    }
    let canvases = super::canvas::of_task(c, names, task["id"].as_str().unwrap_or_default())?;
    if !canvases.is_empty() {
        out["canvases"] = Value::Array(canvases);
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{ME, items, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use axum::http::Method;
    use serde_json::{Value, json};

    async fn ids(app: &TestApp, args: serde_json::Value) -> Vec<String> {
        let out = tool(app, "list_tasks", args).await;
        items(&out, "tasks")
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn list_tasks_filters_by_name() {
        let app = TestApp::new().await;
        seed(&app).await;
        assert_eq!(
            ids(&app, json!({})).await,
            ["00000001", "00000003"],
            "open only"
        );
        assert_eq!(ids(&app, json!({"status": "all"})).await.len(), 3);
        assert_eq!(ids(&app, json!({"status": ["done"]})).await, ["00000002"]);
        assert_eq!(ids(&app, json!({"space": "personal"})).await, ["00000003"]);
        assert_eq!(ids(&app, json!({"label": "BUG"})).await, ["00000001"]);
        assert_eq!(ids(&app, json!({"label": "errand"})).await, ["00000003"]);
        assert_eq!(
            ids(&app, json!({"topic": "launch", "status": "all"}))
                .await
                .len(),
            2
        );
        assert_eq!(ids(&app, json!({"priority": "urgent"})).await, ["00000001"]);
        assert_eq!(ids(&app, json!({"priority": "u"})).await, ["00000001"]);
        assert_eq!(ids(&app, json!({"priority": "1"})).await, ["00000001"]);
        assert_eq!(ids(&app, json!({"query": "groceries"})).await, ["00000003"]);
        assert_eq!(
            ids(&app, json!({"due_before": "2026-12-31"})).await,
            ["00000003"]
        );
        assert_eq!(
            ids(
                &app,
                json!({"due_after": "2026-12-01", "due_before": "2026-12-07"})
            )
            .await,
            ["00000003"]
        );
        assert!(
            ids(&app, json!({"due_after": "2026-12-08"}))
                .await
                .is_empty()
        );

        let out = tool(&app, "list_tasks", json!({"limit": 1})).await;
        assert_eq!(out["more"], true);
        let first = &items(&out, "tasks")[0];
        assert_eq!(first["priority"], "urgent");
        assert_eq!(first["labels"], json!(["bug"]));
        assert_eq!(first["topic"], "Launch");
        assert_eq!(first["spaces"], json!(["Work"]));
        assert!(first.get("description").is_none(), "lists stay short");
    }

    #[tokio::test]
    async fn a_shared_topic_brings_its_tasks_and_notes_to_each_space() {
        let app = TestApp::new().await;
        seed(&app).await;
        for space in ["Home", "Garden"] {
            tool(&app, "create_space", json!({"name": space})).await;
        }
        tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "spaces": ["Home", "Garden"]}),
        )
        .await;
        tool(
            &app,
            "create_task",
            json!({"title": "Brand kit", "kind": "note", "topic": "Launch"}),
        )
        .await;
        for space in ["Home", "Garden"] {
            let mut args = json!({"space": space});
            assert_eq!(ids(&app, args.clone()).await, ["00000001"], "{space}");
            args["kind"] = json!("note");
            assert_eq!(ids(&app, args).await, ["00000004"], "{space}");
            for (words, id) in [("brand", "00000004"), ("login", "00000001")] {
                let found = tool(&app, "search", json!({"query": words, "space": space})).await;
                assert_eq!(found["results"][0]["id"], id, "{found}");
            }
        }
        let spaces = tool(&app, "list_spaces", json!({})).await;
        for a in spaces["spaces"].as_array().unwrap() {
            if a["name"] == "Work" || a["name"] == "Personal" {
                continue;
            }
            assert_eq!((&a["open_tasks"], &a["open_notes"]), (&json!(1), &json!(1)));
        }
    }

    #[tokio::test]
    async fn list_tasks_by_plan_and_day_and_says_what_it_leaves_out() {
        let app = TestApp::new().await;
        seed(&app).await;
        let plan = json!({"id": "00000003", "estimate": "30m", "do_on": "2026-12-28"});
        tool(&app, "update_task", plan).await;
        assert_eq!(ids(&app, json!({"needs_plan": true})).await, ["00000001"]);
        assert_eq!(ids(&app, json!({"needs_plan": false})).await, ["00000003"]);
        assert_eq!(ids(&app, json!({"day": "2026-12-28"})).await, ["00000003"]);
        assert!(ids(&app, json!({"day": "2026-12-29"})).await.is_empty());
        let both = json!({"day": "today", "do_on_after": "2026-12-01"});
        let msg = tool_error(&app, "list_tasks", both).await;
        assert!(msg.contains("not both"), "{msg}");

        for title in ["Rust book", "Rust talk"] {
            let note = json!({"title": title, "status": "none", "topic": "Launch"});
            tool(&app, "create_task", note).await;
        }
        let left = async |args: Value| {
            let out = tool(&app, "list_tasks", args).await;
            out.get("notes_left_out").cloned()
        };
        assert_eq!(left(json!({})).await, Some(json!(2)));
        assert_eq!(
            left(json!({"topic": "Launch", "query": "book"})).await,
            Some(json!(1))
        );
        for args in [
            json!({"space": "Personal"}),
            json!({"kind": "all"}),
            json!({"kind": "note"}),
            json!({"status": "done"}),
            json!({"needs_plan": true}),
        ] {
            assert_eq!(left(args.clone()).await, None, "{args}");
        }
    }

    #[tokio::test]
    async fn list_tasks_by_space_and_inbox() {
        let app = TestApp::new().await;
        seed(&app).await;
        let take = json!({"id": "00000003", "spaces": []});
        tool(&app, "update_task", take).await;
        assert_eq!(ids(&app, json!({"no_space": true})).await, ["00000003"]);
        tool(&app, "create_space", json!({"name": "Errands"})).await;
        tool(&app, "create_space", json!({"name": "Shipping"})).await;
        tool(
            &app,
            "update_task",
            json!({"id": "00000003", "spaces": ["Errands"]}),
        )
        .await;
        tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "spaces": ["Shipping"]}),
        )
        .await;
        assert_eq!(
            ids(&app, json!({"no_space": true})).await,
            Vec::<String>::new()
        );
        assert_eq!(ids(&app, json!({"space": "errands"})).await, ["00000003"]);
        assert_eq!(ids(&app, json!({"space": "Shipping"})).await, ["00000001"]);
        let msg = tool_error(&app, "list_tasks", json!({"space": "Chess"})).await;
        assert!(msg.contains("no space \"Chess\""), "{msg}");
    }

    #[tokio::test]
    async fn list_tasks_explains_bad_names() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(&app, "list_tasks", json!({"space": "Home"})).await;
        assert!(msg.contains("no space"), "{msg}");
        let msg = tool_error(&app, "list_tasks", json!({"label": "bugz"})).await;
        assert!(msg.contains("no label"), "{msg}");
        let msg = tool_error(&app, "list_tasks", json!({"status": "doing"})).await;
        assert!(msg.contains("unknown status"), "{msg}");
        let msg = tool_error(&app, "list_tasks", json!({"priority": "p1"})).await;
        assert!(msg.contains("priority"), "{msg}");
    }

    #[tokio::test]
    async fn get_task_shows_description_parent_and_children() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.post(
            "/api/v2/tasks",
            json!({"id": "a1", "title": "Reproduce it", "parent_id": "a",
                   "description": "Steps"}),
        )
        .await;
        let a = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(a["id"], "00000001");
        assert_eq!(a["uid"], "a");
        assert_eq!(a["description"], "");
        assert_eq!(a["children"][0]["id"], "00000004");
        assert_eq!(a["subtasks"]["total"], 1);
        let child = tool(&app, "get_task", json!({"id": "00000004"})).await;
        assert_eq!(child["parent"], "00000001");
        assert_eq!(child["description"], "Steps");
        assert_eq!(ids(&app, json!({"parent": "00000001"})).await, ["00000004"]);
        let msg = tool_error(&app, "get_task", json!({"id": "WRK-99"})).await;
        assert!(msg.contains("no task"), "{msg}");
    }

    #[tokio::test]
    async fn get_task_hides_subtasks_in_hidden_spaces() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=Personal;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        // 00000003 has a subtask in Work and a done one in Personal.
        for body in [
            json!({"id": "c1", "title": "File the receipt", "parent_id": "c", "spaces": ["w"]}),
            json!({"id": "c2", "title": "Buy milk", "parent_id": "c", "spaces": ["p"],
                   "status": "done"}),
        ] {
            app.request_with(Method::POST, "/api/v2/tasks", Some(body), &ME)
                .await;
        }
        let text = |r: &Value| -> Value {
            assert_eq!(r["isError"], false, "{r}");
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
        };
        let all = text(&tool_as(&app, "Claude", "get_task", json!({"id": "00000003"})).await);
        assert_eq!(all["children"].as_array().unwrap().len(), 2);
        assert_eq!(all["subtasks"], json!({"total": 2, "done": 1}));

        let some = text(&tool_as(&app, "n8n", "get_task", json!({"id": "00000003"})).await);
        assert_eq!(some["children"].as_array().unwrap().len(), 1, "{some}");
        assert_eq!(some["children"][0]["title"], "Buy milk");
        assert_eq!(some["subtasks"], json!({"total": 1, "done": 1}));

        // A Personal subtask of a Work task doesn't tell n8n the Work task's id.
        app.request_with(
            Method::POST,
            "/api/v2/tasks",
            Some(json!({"id": "a3", "title": "Pack", "parent_id": "a", "spaces": ["p"]})),
            &ME,
        )
        .await;
        let kid = text(&tool_as(&app, "Claude", "get_task", json!({"id": "00000006"})).await);
        assert_eq!(kid["parent"], "00000001");
        let kid = text(&tool_as(&app, "n8n", "get_task", json!({"id": "00000006"})).await);
        assert!(kid.get("parent").is_none_or(Value::is_null), "{kid}");
        let list = text(&tool_as(&app, "n8n", "list_tasks", json!({"status": "all"})).await);
        assert!(!list.to_string().contains("00000001"), "{list}");
    }
}
