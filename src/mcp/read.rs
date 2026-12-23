//! Tools that only read.

use std::collections::HashMap;

use serde_json::{Value, json};

use rusqlite::{Connection, OptionalExtension};

use super::names::{Names, priority_number};
use super::tools::{Ctx, ToolError, ToolResult};
use crate::rest::tasks::{self, ListQuery};

pub fn list_spaces_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// `list_spaces`: the map an agent needs before anything else.
pub async fn list_spaces(ctx: &Ctx<'_>) -> ToolResult {
    let only = ctx.spaces.clone();
    let overview = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let progress = super::context::project_progress(c)?;
            Ok(names.overview(&progress))
        })
        .await?;
    Ok(overview)
}

/// Task statuses an agent can filter on, plus `open` and `all`.
const OPEN: &str = "backlog,todo,in_progress";

pub fn list_tasks_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name, e.g. WRK or Personal. Leave out for every space." },
            "status": {
                "description": "open (default: backlog, todo, in_progress), all, or one or more of backlog, todo, in_progress, done, canceled.",
                "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }]
            },
            "query": { "type": "string", "description": "Words that must all appear in the title or description; the start of a word counts, and \"quoted words\" match as a phrase. For checklists, time notes and topics too, use search." },
            "topic": { "type": "string", "description": "Topic name or id." },
            "area": { "type": "string", "description": "Area name or id: its tasks, their own or their topics'. A task in several areas shows for each." },
            "no_area": { "type": "boolean", "description": "true: only tasks in no topic and no area." },
            "label": { "type": "string", "description": "Label name." },
            "priority": { "type": "string", "description": "urgent, high, medium, low or none; u, h, m, l or 1-4 also work." },
            "due_before": { "type": "string", "description": "Only tasks due on or before this date, YYYY-MM-DD." },
            "due_after": { "type": "string", "description": "Only tasks due on or after this date, YYYY-MM-DD. With due_before, a range." },
            "do_on_before": { "type": "string", "description": "Only tasks set to be worked on on or before this date, YYYY-MM-DD." },
            "do_on_after": { "type": "string", "description": "Only tasks set to be worked on on or after this date, YYYY-MM-DD. With do_on_before, a range, like what is planned this week." },
            "unestimated": { "type": "boolean", "description": "true: only tasks with no estimate; false: only tasks with one." },
            "kind": { "type": "string", "enum": ["task", "note", "all"], "description": "task (default) leaves notes out; note lists only notes; all lists both." },
            "parent": { "type": "string", "description": "A task's short id, for its subtasks; or none for top-level tasks only." },
            "archived": { "type": "string", "enum": ["exclude", "only", "include"], "description": "exclude (default) leaves archived work out: archived itself, or with its topic, parent task or area. only lists just archived work; include lists both." },
            "sort": { "type": "string", "enum": ["priority", "due", "do_on", "updated", "created", "manual"], "description": "Default priority (urgent first)." },
            "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Default 50." }
        },
        "additionalProperties": false
    })
}

/// A task filter as `list_tasks` takes it, before names are looked up.
pub struct Filter {
    q: ListQuery,
    space: Option<String>,
    project: Option<String>,
    label: Option<String>,
    interest: Option<String>,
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
        Ok(Filter {
            q: ListQuery {
                status,
                q: arg("query").map(str::to_owned),
                due_before: arg("due_before").map(str::to_owned),
                do_on_before: arg("do_on_before").map(str::to_owned),
                due_after: arg("due_after").map(str::to_owned),
                do_on_after: arg("do_on_after").map(str::to_owned),
                unestimated: args["unestimated"].as_bool(),
                inbox: args["no_area"].as_bool(),
                kind: arg("kind").map(str::to_owned),
                archived: arg("archived").map(str::to_owned),
                sort: arg("sort").map(str::to_owned),
                priority: arg("priority").map(priority_number).transpose()?,
                ..Default::default()
            },
            space: arg("space").map(str::to_owned),
            project: arg("topic").map(str::to_owned),
            label: arg("label").map(str::to_owned),
            interest: arg("area").map(str::to_owned),
            parent: arg("parent").map(str::to_owned),
        })
    }

    /// The space the filter names, once looked up.
    pub fn space_id(&self) -> Option<&str> {
        self.q.space.as_deref()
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
        q.spaces = names.space_ids();
        q.limit = Some(limit);
        if let Some(i) = &self.interest {
            q.interest = Some(
                crate::interests::resolve(c, i)
                    .map_err(|e| ToolError(e.to_string()))?
                    .map_err(ToolError)?,
            );
        }
        if let Some(s) = &self.space {
            q.space = Some(names.space(s)?.id.clone());
        }
        if let Some(p) = &self.project {
            q.project = Some(names.project(p, q.space.as_deref())?.id.clone());
        }
        if let Some(l) = &self.label {
            q.label = Some(names.label(l, q.space.as_deref())?.id.clone());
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
            let spaces = names.by_space(out, "tasks", filter.space_id());
            Ok(Ok(json!({ "spaces": spaces, "more": more })))
        })
        .await?
}

/// A parent's short id, remembered across one list. None for a parent in a
/// space the caller can't see, so its id doesn't leak.
fn parent_key(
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
    let key = match c
        .query_row(
            "SELECT space_id, short_id FROM tasks WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                ))
            },
        )
        .optional()?
    {
        None => Some(id.to_owned()),
        Some((space, short)) => space
            .as_deref()
            .and_then(|s| names.space_key(s))
            .map(|_| short.unwrap_or_else(|| id.to_owned())),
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
/// description, interest, the subtasks the caller may see, its checklist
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
    let areas = crate::interests::of_task(c, task["id"].as_str().unwrap_or_default())?;
    out["areas"] = json!(areas);
    let mut stmt = c.prepare_cached(&format!(
        "{} AND i.parent_id = ?1 ORDER BY i.position, i.created_at, i.rowid",
        *tasks::SELECT
    ))?;
    let all: Vec<Value> = stmt
        .query_map([task["id"].as_str().unwrap_or_default()], tasks::to_json)?
        .collect::<Result<_, _>>()?;
    // A subtask can sit in another space: show only those the caller may
    // see, and count only them.
    let shown: Vec<&Value> = all
        .iter()
        .filter(|ch| {
            ch["space_id"]
                .as_str()
                .and_then(|s| names.space_key(s))
                .is_some()
        })
        .collect();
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
    use crate::mcp::test::{ME, flat, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use axum::http::Method;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn list_spaces_shows_projects_and_labels() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(&app, "list_spaces", json!({})).await;
        assert_eq!(out["spaces"][0]["key"], "WRK");
        assert_eq!(out["spaces"][0]["topics"][0]["name"], "Launch");
        assert_eq!(out["spaces"][0]["topics"][0]["total"], 2);
        assert_eq!(out["spaces"][0]["labels"], json!(["bug"]));
        assert_eq!(out["spaces"][1]["key"], "PER");
        assert_eq!(out["shared_labels"], json!(["errand"]));
    }

    async fn ids(app: &TestApp, args: serde_json::Value) -> Vec<String> {
        let out = tool(app, "list_tasks", args).await;
        flat(&out, "tasks")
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
        assert_eq!(
            ids(&app, json!({"space": "wrk", "label": "BUG"})).await,
            ["00000001"]
        );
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
        let first = &flat(&out, "tasks")[0];
        assert_eq!(first["priority"], "urgent");
        assert_eq!(first["labels"], json!(["bug"]));
        assert_eq!(first["topic"], "Launch");
        assert_eq!(first["space"], "WRK");
        assert!(first.get("description").is_none(), "lists stay short");
    }

    #[tokio::test]
    async fn a_shared_topic_brings_its_tasks_and_notes_to_each_area() {
        let app = TestApp::new().await;
        seed(&app).await;
        for area in ["Home", "Garden"] {
            tool(&app, "create_area", json!({"name": area})).await;
        }
        tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "areas": ["Home", "Garden"]}),
        )
        .await;
        tool(
            &app,
            "create_task",
            json!({"space": "WRK", "title": "Brand kit", "kind": "note", "topic": "Launch"}),
        )
        .await;
        for area in ["Home", "Garden"] {
            let mut args = json!({"area": area});
            assert_eq!(ids(&app, args.clone()).await, ["00000001"], "{area}");
            args["kind"] = json!("note");
            assert_eq!(ids(&app, args).await, ["00000004"], "{area}");
            for (words, id) in [("brand", "00000004"), ("login", "00000001")] {
                let found = tool(&app, "search", json!({"query": words, "area": area})).await;
                assert_eq!(found["results"][0]["id"], id, "{found}");
            }
        }
        let areas = tool(&app, "list_areas", json!({})).await;
        for a in areas["areas"].as_array().unwrap() {
            assert_eq!((&a["open_tasks"], &a["open_notes"]), (&json!(1), &json!(1)));
        }
    }

    #[tokio::test]
    async fn list_tasks_by_interest_and_inbox() {
        let app = TestApp::new().await;
        seed(&app).await;
        assert_eq!(ids(&app, json!({"no_area": true})).await, ["00000003"]);
        tool(&app, "create_area", json!({"name": "Errands"})).await;
        tool(&app, "create_area", json!({"name": "Shipping"})).await;
        tool(
            &app,
            "update_task",
            json!({"id": "00000003", "areas": ["Errands"]}),
        )
        .await;
        tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "areas": ["Shipping"]}),
        )
        .await;
        assert_eq!(
            ids(&app, json!({"no_area": true})).await,
            Vec::<String>::new()
        );
        assert_eq!(ids(&app, json!({"area": "errands"})).await, ["00000003"]);
        assert_eq!(ids(&app, json!({"area": "Shipping"})).await, ["00000001"]);
        let msg = tool_error(&app, "list_tasks", json!({"area": "Chess"})).await;
        assert!(msg.contains("no area \"Chess\""), "{msg}");
    }

    #[tokio::test]
    async fn list_tasks_explains_bad_names() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(&app, "list_tasks", json!({"space": "Home"})).await;
        assert!(msg.contains("WRK (Work)"), "{msg}");
        let msg = tool_error(&app, "list_tasks", json!({"space": "PER", "label": "bug"})).await;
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
            "/api/tasks",
            json!({"id": "a1", "space_id": "w", "title": "Reproduce it", "parent_id": "a",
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
            "n8n=PER;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        // 00000003 has a subtask in Work and a done one in Personal.
        for body in [
            json!({"id": "c1", "space_id": "w", "title": "File the receipt", "parent_id": "c"}),
            json!({"id": "c2", "space_id": "p", "title": "Buy milk", "parent_id": "c",
                   "status": "done"}),
        ] {
            app.request_with(Method::POST, "/api/tasks", Some(body), &ME)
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
            "/api/tasks",
            Some(json!({"id": "a3", "space_id": "p", "title": "Pack", "parent_id": "a"})),
            &ME,
        )
        .await;
        let kid = text(&tool_as(&app, "Claude", "get_task", json!({"id": "00000006"})).await);
        assert_eq!(kid["parent"], "00000001");
        let kid = text(&tool_as(&app, "n8n", "get_task", json!({"id": "00000006"})).await);
        assert!(kid.get("parent").is_none_or(Value::is_null), "{kid}");
        let list = text(&tool_as(&app, "n8n", "list_tasks", json!({"status": "all"})).await);
        assert!(!list.to_string().contains("WRK-"), "{list}");
    }
}
