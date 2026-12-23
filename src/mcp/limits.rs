//! An agent limited to some spaces sees nothing of the others and changes
//! nothing in them, whichever tool or route it calls. Every tool has its
//! calls in [`calls`], so a new one fails here until it has some, and they
//! run beside work in a space the agent can't see, woven into what it can:
//! one that skips the check shows a hidden name or changes a hidden row.

use axum::Extension;
use axum::http::{Method, StatusCode};
use base64::Engine as _;
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Value, json};

use super::AgentSpaces;
use super::test::{ME, tool_as};
use super::tools::TOOLS;
use crate::files::Files;
use crate::testutil::{PNG, TestApp};

/// A call the limited agent makes.
enum Try {
    /// It works, and says nothing of what's hidden.
    Works(Value),
    /// It's refused.
    Refused(Value),
}
use Try::{Refused, Works};

/// In the name of everything the agent can't see.
const NAME: &str = "HIDDEN";
/// In the id of everything the agent can't see.
const ID: &str = "hid-";

/// Work in the hidden space `hid-space` and in Personal, which the agent may
/// use, and every way the two touch. Tasks the agent sees are named after
/// what they share.
struct World {
    app: TestApp,
    _files: tempfile::TempDir,
    /// Short ids, by id.
    short: Vec<(String, String)>,
    /// The id of a picture only hidden work shows.
    picture: String,
}

impl World {
    async fn new() -> World {
        let files = tempfile::tempdir().unwrap();
        let mut app = TestApp::with_proxy().await;
        let limits: AgentSpaces = "n8n=Personal,Garage;Claude=*".parse().unwrap();
        app.router = app
            .router
            .layer(Extension(limits))
            .layer(Extension(Files::in_folder(files.path()).unwrap()));
        let mut w = World {
            app,
            _files: files,
            short: Vec::new(),
            picture: String::new(),
        };
        for (what, body) in [
            (
                "spaces",
                json!({"id": "hid-space", "name": "HIDDEN space", "state": "active", "position": "a"}),
            ),
            (
                "spaces",
                json!({"id": "p", "name": "Personal", "state": "active", "position": "b"}),
            ),
            (
                "spaces",
                json!({"id": "hid-closed", "name": "HIDDEN closed", "state": "archived", "position": "c"}),
            ),
            (
                "spaces",
                json!({"id": "g", "name": "Garage", "state": "archived", "position": "d"}),
            ),
            (
                "labels",
                json!({"id": "bug", "name": "bug", "color": "#ff0000"}),
            ),
            (
                "topics",
                json!({"id": "hid-topic", "name": "HIDDEN topic", "status": "done", "spaces": ["hid-space"]}),
            ),
            (
                "topics",
                json!({"id": "hid-over", "name": "HIDDEN over", "status": "active", "spaces": ["hid-space"]}),
            ),
            (
                "topics",
                json!({"id": "hid-gone", "name": "HIDDEN gone", "status": "active", "spaces": ["hid-space"]}),
            ),
            (
                "topics",
                json!({"id": "shared", "name": "Shared", "status": "done", "spaces": ["hid-space", "p"]}),
            ),
            (
                "topics",
                json!({"id": "asleep", "name": "Asleep", "status": "active", "spaces": ["hid-closed", "g"]}),
            ),
            (
                "topics",
                json!({"id": "own", "name": "Own", "status": "active", "spaces": ["p"]}),
            ),
            (
                "habits",
                json!({"id": "hid-habit", "name": "HIDDEN habit", "space_id": "hid-space"}),
            ),
            (
                "habits",
                json!({"id": "run", "name": "Run", "space_id": "p"}),
            ),
            (
                "tasks",
                json!({"id": "hid-task", "title": "HIDDEN task", "topic_id": "hid-topic", "priority": 1}),
            ),
            (
                "tasks",
                json!({"id": "hid-loose", "title": "HIDDEN loose", "due": "2026-12-01"}),
            ),
            (
                "tasks",
                json!({"id": "hid-deleted", "title": "HIDDEN deleted", "spaces": ["hid-space"]}),
            ),
            (
                "tasks",
                json!({"id": "plain", "title": "Plain", "spaces": ["p"]}),
            ),
            (
                "tasks",
                json!({"id": "both", "title": "Both", "spaces": ["hid-space", "p"], "status": "in_progress", "estimate": 30, "do_on": "2026-12-01"}),
            ),
            (
                "tasks",
                json!({"id": "elsewhere", "title": "Elsewhere", "topic_id": "hid-topic", "spaces": ["p"]}),
            ),
            (
                "tasks",
                json!({"id": "parent", "title": "Parent", "spaces": ["p"]}),
            ),
            (
                "tasks",
                json!({"id": "hid-sub", "title": "HIDDEN sub", "parent_id": "parent", "spaces": ["hid-space"]}),
            ),
            (
                "tasks",
                json!({"id": "child", "title": "Child", "parent_id": "hid-task", "spaces": ["p"]}),
            ),
            (
                "tasks",
                json!({"id": "inshared", "title": "In shared", "topic_id": "shared"}),
            ),
            (
                "tasks",
                json!({"id": "moved", "title": "Moved", "parent_id": "hid-task", "topic_id": "hid-topic", "spaces": ["p"]}),
            ),
            (
                "tasks",
                json!({"id": "note", "title": "Note", "status": null, "topic_id": "asleep"}),
            ),
            (
                "tasks",
                json!({"id": "kept", "title": "Kept", "status": null, "topic_id": "hid-over", "spaces": ["p"]}),
            ),
            (
                "links",
                json!({"from": "plain", "to": "hid-task", "kind": "blocks"}),
            ),
            (
                "links",
                json!({"from": "plain", "to": "both", "kind": "relates"}),
            ),
        ] {
            w.owner(Method::POST, &format!("/api/v2/{what}"), body)
                .await;
        }
        for gone in ["tasks/hid-deleted", "topics/hid-gone"] {
            w.owner(Method::DELETE, &format!("/api/v2/{gone}"), json!({}))
                .await;
        }
        w.owner(
            Method::PATCH,
            "/api/v2/topics/hid-over",
            json!({"closed": true}),
        )
        .await;
        w.short = w.rows("SELECT id, short_id FROM tasks").await;

        for (tool, args) in [
            ("log_time", json!({"id": w.id("hid-sub"), "minutes": 60})),
            ("log_time", json!({"id": w.id("hid-task"), "minutes": 60})),
            ("log_time", json!({"id": w.id("both"), "minutes": 30})),
            ("log_time", json!({"id": w.id("elsewhere"), "minutes": 30})),
            // Moved from hidden work to where the agent sees it, and closed.
            (
                "update_task",
                json!({"id": w.id("moved"), "parent": null, "topic": "Own"}),
            ),
            (
                "update_task",
                json!({"id": w.id("elsewhere"), "status": "done"}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("plain"), "space": "HIDDEN space"}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("child"), "topic": "HIDDEN topic"}),
            ),
            (
                "create_frame",
                json!({"space": "HIDDEN space", "name": "HIDDEN frame", "tasks": [w.id("plain")]}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("hid-task"), "topic": "Shared"}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("plain"), "topic": "Shared"}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("child"), "topic": "Shared"}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("parent"), "topic": "Shared"}),
            ),
            (
                "place_on_canvas",
                json!({"task": w.id("elsewhere"), "topic": "Shared"}),
            ),
            (
                "create_frame",
                json!({"topic": "Shared", "name": "Ideas", "tasks": [w.id("plain")]}),
            ),
        ] {
            let r = tool_as(&w.app, "Claude", tool, args.clone()).await;
            assert_eq!(r["isError"], false, "{tool} {args}: {r}");
        }
        let args = json!({"name": "HIDDEN picture", "data": picture(), "task": w.id("hid-task")});
        let r = tool_as(&w.app, "Claude", "add_file", args).await;
        let file: Value = serde_json::from_str(text(&r)).unwrap();
        w.picture = file["id"].as_str().unwrap().to_owned();
        w
    }

    async fn owner(&self, method: Method, uri: &str, body: Value) {
        let (status, out) = self
            .app
            .request_with(method, uri, Some(body.clone()), &ME)
            .await;
        assert!(status.is_success(), "{uri} {body}: {out}");
    }

    async fn rows(&self, sql: &'static str) -> Vec<(String, String)> {
        self.app
            .engine
            .db
            .call(move |c| {
                let mut stmt = c.prepare(sql)?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .await
            .unwrap()
    }

    /// The short id of a task.
    fn id(&self, id: &str) -> String {
        let found = self.short.iter().find(|(i, _)| i == id);
        found.unwrap_or_else(|| panic!("no task {id}")).1.clone()
    }

    /// The number of an agent's change to a task.
    async fn change(&self, task: &str, field: &str) -> i64 {
        let (task, field) = (task.to_owned(), field.to_owned());
        self.app
            .engine
            .db
            .call(move |c| {
                Ok(c.query_row(
                    "SELECT max(id) FROM agent_changes WHERE task_id = ?1 AND field = ?2",
                    [task, field],
                    |r| r.get(0),
                )?)
            })
            .await
            .unwrap()
    }

    /// The first time entry on a task.
    async fn entry(&self, task: &str) -> String {
        let all = self.rows("SELECT task_id, id FROM timeentries").await;
        all.into_iter().find(|(t, _)| t == task).unwrap().1
    }

    /// Every row of what's hidden, and which visible rows sit in it.
    async fn hidden(&self) -> Vec<String> {
        self.app.engine.db.call(|c| Ok(hidden(c)?)).await.unwrap()
    }

    /// What a call showed of what's hidden, if anything. Its own arguments
    /// aren't news to it.
    fn shown(&self, args: &Value, said: &str) -> Option<String> {
        let args = args.to_string();
        let short = self.short.iter().filter(|(id, _)| id.starts_with(ID));
        let ids = short.map(|(_, short)| short.as_str());
        let all = [NAME, ID, self.picture.as_str()].into_iter().chain(ids);
        let mut all = all.filter(|s| said.contains(s) && !args.contains(s));
        all.next().map(str::to_owned)
    }
}

fn picture() -> String {
    base64::prelude::BASE64_STANDARD.encode(PNG)
}

fn text(r: &Value) -> &str {
    r["content"][0]["text"].as_str().unwrap()
}

/// Tables that hold no one's work, or only copies of it.
const NOT_WORK: &[&str] = &["search", "agent_changes", "task_activity"];

fn hidden(c: &Connection) -> rusqlite::Result<Vec<String>> {
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for table in tables {
        if NOT_WORK.iter().any(|t| table.starts_with(t)) {
            continue;
        }
        let mut stmt = c.prepare(&format!("SELECT * FROM {table}"))?;
        let columns: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let mut row = Vec::new();
            for (n, column) in columns.iter().enumerate() {
                let value = match r.get_ref(n)? {
                    ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                    ValueRef::Integer(i) => i.to_string(),
                    _ => String::new(),
                };
                row.push((column.as_str(), value));
            }
            let whose = |k: &&(&str, String)| matches!(k.0, "id" | "entity_id" | "task_id");
            let visible = matches!(table.as_str(), "tasks" | "topics" | "changes")
                && !row.iter().filter(whose).any(|(_, v)| v.contains(ID));
            if visible {
                // Its own to change, but not to put in or take out of there.
                row.retain(|(k, _)| table != "changes" && k.ends_with("id"));
            }
            if row.iter().any(|(_, v)| v.contains(ID)) {
                out.push(format!("{table} {row:?}"));
            }
        }
    }
    Ok(out)
}

/// What the agent tries with each tool.
async fn calls(w: &World, tool: &str) -> Vec<Try> {
    let id = |t: &str| w.id(t);
    match tool {
        "get_context" => vec![Works(json!({}))],
        "today" => vec![Works(json!({})), Works(json!({"day": "2026-12-01"}))],
        "list_tasks" => vec![
            Works(json!({"status": "all", "kind": "all", "archived": "include"})),
            Works(json!({"no_space": true, "status": "all"})),
            Works(json!({"parent": id("parent"), "status": "all"})),
            Refused(json!({"space": "HIDDEN space"})),
            Refused(json!({"topic": "HIDDEN topic"})),
            Refused(json!({"parent": id("hid-task")})),
        ],
        "get_task" => {
            let sees = [
                "plain",
                "both",
                "elsewhere",
                "parent",
                "child",
                "inshared",
                "moved",
            ];
            let mut all: Vec<Try> = sees.iter().map(|t| Works(json!({"id": id(t)}))).collect();
            all.push(Refused(json!({"id": id("hid-task")})));
            all.push(Refused(json!({"id": id("hid-loose")})));
            all.push(Refused(json!({"id": "hid-sub"})));
            all
        }
        "get_task_history" => vec![
            Works(json!({"id": id("moved")})),
            Refused(json!({"id": id("hid-task")})),
        ],
        "undo_change" => {
            let mut all = Vec::new();
            for field in ["topic_id", "parent_id"] {
                let n = w.change("moved", field).await;
                all.push(Refused(json!({"id": id("moved"), "change": n})));
            }
            let n = w.change("elsewhere", "status").await;
            all.push(Works(json!({"id": id("elsewhere"), "change": n})));
            all.push(Refused(json!({"id": id("hid-task"), "change": 1})));
            all
        }
        "create_task" => vec![
            Works(json!({"title": "New"})),
            Works(json!({"title": "HIDDEN loose"})),
            Works(json!({"title": "Wake up", "topic": "Asleep"})),
            Works(json!({"title": "Part of it", "parent": id("parent")})),
            Works(json!({"title": "Beside", "near": id("plain"), "link": "relates"})),
            Works(json!({"title": "Beside too", "near": id("child"), "topic": "Own"})),
            Refused(json!({"title": "A", "near": id("hid-task")})),
            Refused(json!({"title": "B", "parent": id("elsewhere")})),
            Refused(json!({"title": "C", "parent": id("hid-task")})),
            Refused(json!({"title": "D", "topic": "HIDDEN topic"})),
            Refused(json!({"title": "E", "spaces": ["HIDDEN space"]})),
            Refused(json!({"title": "F", "description": shows(w)})),
        ],
        "update_task" => vec![
            Works(json!({"id": id("both"), "spaces": ["Personal"]})),
            Works(json!({"id": id("both"), "spaces": ["Garage", "Personal"]})),
            Works(
                json!({"id": id("elsewhere"), "status": "todo", "estimate": 5, "do_on": "2026-12-09"}),
            ),
            Works(
                json!({"id": id("note"), "status": "todo", "estimate": 5, "do_on": "2026-12-09"}),
            ),
            Works(
                json!({"id": id("kept"), "status": "todo", "estimate": 5, "do_on": "2026-12-09"}),
            ),
            Works(json!({"id": id("plain"), "after": id("inshared")})),
            Works(json!({"id": id("parent"), "before": id("plain")})),
            Refused(json!({"id": id("both"), "spaces": []})),
            Refused(json!({"id": id("plain"), "before": id("hid-task")})),
            Refused(json!({"id": id("plain"), "parent": id("hid-task")})),
            Refused(json!({"id": id("plain"), "parent": id("elsewhere")})),
            Refused(json!({"id": id("plain"), "topic": "HIDDEN topic"})),
            Refused(json!({"id": id("plain"), "add_spaces": ["HIDDEN space"]})),
            Refused(json!({"id": id("both"), "remove_spaces": ["HIDDEN space"]})),
            Refused(json!({"id": id("plain"), "description": shows(w)})),
            Refused(json!({"id": id("hid-task"), "title": "x"})),
        ],
        "delete_task" => vec![
            Works(json!({"id": id("parent")})),
            Works(json!({"id": id("parent"), "restore": true})),
            Refused(json!({"id": id("hid-task")})),
            Refused(json!({"id": id("hid-deleted"), "restore": true})),
        ],
        "update_tasks" => {
            let set = json!({"priority": "low"});
            vec![
                Works(
                    json!({"where": {"query": "Both"}, "expect": 1, "set": {"spaces": ["Personal"]}}),
                ),
                Refused(json!({"where": {"query": "HIDDEN task"}, "expect": 1, "set": set})),
                Refused(json!({"where": {"status": "all"}, "expect": 100, "set": set})),
            ]
        }
        "batch" => {
            let one = |tool: &str, args: Value| json!({"steps": [{"tool": tool, "args": args}], "key": tool});
            vec![
                Works(one(
                    "create_task",
                    json!({"title": "Batched", "topic": "Shared"}),
                )),
                Works(one(
                    "update_topic",
                    json!({"topic": "Shared", "name": "Shared"}),
                )),
                Works(
                    json!({"steps": [{"tool": "log_time", "args": {"id": id("both"), "minutes": 1}}]}),
                ),
                Refused(one(
                    "update_task",
                    json!({"id": id("hid-task"), "title": "x"}),
                )),
                Refused(one("create_space", json!({"name": "x"}))),
            ]
        }
        "add_checklist_items" => vec![
            Works(json!({"id": id("parent"), "items": ["One"]})),
            Refused(json!({"id": id("hid-task"), "items": ["One"]})),
        ],
        "update_checklist_item" => vec![
            Works(json!({"id": id("parent"), "item": 1, "done": true})),
            Refused(json!({"id": id("hid-task"), "item": 1, "done": true})),
        ],
        "get_canvas" => vec![
            Works(json!({"topic": "Shared"})),
            Works(json!({"space": "Personal"})),
            Refused(json!({"topic": "HIDDEN topic"})),
            Refused(json!({"space": "HIDDEN space"})),
        ],
        "place_on_canvas" => vec![
            Works(json!({"task": id("child"), "space": "Personal"})),
            Works(json!({"task": id("plain"), "topic": "Shared", "out_of_frame": true})),
            Refused(json!({"task": id("elsewhere")})),
            Refused(json!({"task": id("hid-task"), "space": "Personal"})),
            Refused(json!({"task": id("plain"), "topic": "Shared", "near": id("hid-task")})),
            Refused(json!({"task": id("plain"), "space": "HIDDEN space"})),
        ],
        "remove_from_canvas" => vec![
            Works(json!({"task": id("elsewhere"), "topic": "Shared"})),
            Refused(json!({"task": id("plain"), "space": "HIDDEN space"})),
            Refused(json!({"task": id("hid-task"), "topic": "Shared"})),
        ],
        "create_frame" => vec![
            Works(json!({"topic": "Shared", "name": "Mine", "tasks": [id("child")]})),
            Refused(json!({"topic": "Shared", "name": "Not mine", "tasks": [id("hid-task")]})),
            Refused(json!({"space": "HIDDEN space", "name": "Mine"})),
        ],
        "update_frame" => vec![
            Works(json!({"topic": "Shared", "frame": "Ideas", "name": "Thoughts"})),
            Refused(json!({"space": "HIDDEN space", "frame": "HIDDEN frame", "name": "x"})),
        ],
        "delete_frame" => vec![
            Works(json!({"topic": "Shared", "frame": "Thoughts"})),
            Refused(json!({"space": "HIDDEN space", "frame": "HIDDEN frame"})),
        ],
        "link_tasks" => vec![
            Works(json!({"from": id("plain"), "to": id("child"), "kind": "blocks"})),
            Refused(json!({"from": id("plain"), "to": id("hid-task"), "kind": "relates"})),
        ],
        "unlink_tasks" => vec![
            Works(json!({"from": id("plain"), "to": id("child")})),
            Refused(json!({"from": id("plain"), "to": id("hid-task")})),
        ],
        "log_time" => vec![
            Works(json!({"id": id("both"), "minutes": 5})),
            Refused(json!({"id": id("hid-task"), "minutes": 5})),
        ],
        "update_time" => {
            let (mine, theirs) = (w.entry("both").await, w.entry("hid-task").await);
            vec![
                Works(json!({"entry": mine, "note": "Mine"})),
                Refused(json!({"entry": mine, "task": id("hid-task")})),
                Refused(json!({"entry": theirs, "note": "x"})),
            ]
        }
        "delete_time" => {
            let (mine, theirs) = (w.entry("both").await, w.entry("hid-task").await);
            vec![
                Works(json!({"entry": mine})),
                Works(json!({"entry": mine, "restore": true})),
                Refused(json!({"entry": theirs})),
            ]
        }
        "time_report" => vec![
            Works(json!({"from": "2026-12-01", "to": "2027-01-10"})),
            Works(json!({"id": id("parent")})),
            Refused(json!({"id": id("hid-task")})),
        ],
        "list_topics" => vec![
            Works(json!({})),
            Works(json!({"closed": true})),
            Works(json!({"space": "Personal"})),
            Refused(json!({"space": "HIDDEN space"})),
        ],
        "create_topic" => vec![
            Works(json!({"name": "Fresh"})),
            Works(json!({"name": "HIDDEN topic", "spaces": ["Personal"]})),
            Refused(json!({"name": "Fresher", "spaces": ["HIDDEN space"]})),
            Refused(json!({"name": "Freshest", "spaces": ["Personal"], "description": shows(w)})),
        ],
        "update_topic" => vec![
            Works(json!({"topic": "Shared", "spaces": ["Personal"]})),
            Works(json!({"topic": "Shared", "closed": false})),
            Works(json!({"topic": "Asleep", "closed": true})),
            Works(json!({"topic": "Asleep", "closed": false})),
            Works(json!({"topic": "Own", "before": "Shared"})),
            Refused(json!({"topic": "Shared", "spaces": []})),
            Refused(json!({"topic": "Shared", "after": "hid-topic"})),
            Refused(json!({"topic": "Shared", "remove_spaces": ["HIDDEN space"]})),
            Refused(json!({"topic": "Own", "description": shows(w)})),
            Refused(json!({"topic": "hid-topic", "name": "x"})),
        ],
        "delete_topic" => vec![
            Works(json!({"topic": "Shared"})),
            Works(json!({"topic": "Shared", "restore": true})),
            Refused(json!({"topic": "hid-topic"})),
            Refused(json!({"topic": "HIDDEN gone", "restore": true})),
        ],
        "search" => vec![
            Works(json!({"query": "HIDDEN"})),
            Works(json!({"query": "Shared"})),
            Works(json!({"query": "Parent"})),
            Works(json!({"query": "Elsewhere"})),
            Refused(json!({"query": "x", "space": "HIDDEN space"})),
        ],
        "review" => vec![Works(json!({"from": "2026-12-01", "to": "2027-01-10"}))],
        "update_settings" => vec![Refused(json!({"week_start": 0}))],
        "create_label" => vec![Works(json!({"name": "mine"}))],
        "list_habits" => vec![
            Works(json!({"history": 7})),
            Refused(json!({"space": "HIDDEN space"})),
        ],
        "check_in" => vec![
            Works(json!({"habit": "Run", "action": "done"})),
            Refused(json!({"habit": "HIDDEN habit", "action": "done"})),
        ],
        "create_habit" => vec![
            Works(json!({"name": "Swim"})),
            Works(json!({"name": "HIDDEN habit"})),
            Refused(json!({"name": "Row", "space": "HIDDEN space"})),
            Refused(json!({"name": "Row", "space": null})),
            Refused(json!({"name": "Row", "notes": shows(w)})),
        ],
        "update_habit" => vec![
            Works(json!({"habit": "Run", "target": 2})),
            Refused(json!({"habit": "Run", "notes": shows(w)})),
            Refused(json!({"habit": "hid-habit", "target": 2})),
        ],
        "delete_habit" => vec![
            Works(json!({"habit": "Run"})),
            Works(json!({"habit": "Run", "restore": true})),
            Refused(json!({"habit": "hid-habit"})),
        ],
        "list_spaces" => vec![Works(json!({})), Works(json!({"state": "closed"}))],
        // A limit goes by name, so these are for agents without one.
        "create_space" => vec![Refused(json!({"name": "New"}))],
        "update_space" => vec![Refused(json!({"space": "Personal", "why": "x"}))],
        "remove_space" => vec![
            Refused(json!({"space": "Personal", "move_to": "Garage"})),
            Refused(json!({"space": "HIDDEN space", "restore": true})),
        ],
        "make_space_from_topic" => vec![Refused(json!({"topic": "Own"}))],
        "add_file" => vec![
            Works(json!({"name": "Mine", "data": picture(), "task": id("plain")})),
            Refused(json!({"name": "Mine", "data": picture(), "task": id("hid-task")})),
        ],
        "get_file" => vec![Refused(json!({"id": w.picture}))],
        new => panic!("{new} is new: say here what a limited agent may do with it, and what not"),
    }
}

/// Markdown that shows the hidden picture.
fn shows(w: &World) -> String {
    format!("![x](slate-file:{})", w.picture)
}

/// How many parts the tools are tried in, side by side.
const PARTS: usize = 4;

#[tokio::test]
async fn no_tool_reaches_past_an_agents_spaces_1() {
    try_tools(0).await;
}

#[tokio::test]
async fn no_tool_reaches_past_an_agents_spaces_2() {
    try_tools(1).await;
}

#[tokio::test]
async fn no_tool_reaches_past_an_agents_spaces_3() {
    try_tools(2).await;
}

#[tokio::test]
async fn no_tool_reaches_past_an_agents_spaces_4() {
    try_tools(3).await;
}

/// Every [`PARTS`]th tool, from `part` on.
async fn try_tools(part: usize) {
    let mut problems = Vec::new();
    for tool in TOOLS.iter().skip(part).step_by(PARTS) {
        let mut w = World::new().await;
        // Frames and checklists: what the tools before made.
        for (first, args) in before(&w, tool.name) {
            let r = tool_as(&w.app, "Claude", first, args).await;
            assert_eq!(r["isError"], false, "{r}");
        }
        let mut was = w.hidden().await;
        for n in 0..calls(&w, tool.name).await.len() {
            let (args, works) = match calls(&w, tool.name).await.swap_remove(n) {
                Works(args) => (args, true),
                Refused(args) => (args, false),
            };
            let r = tool_as(&w.app, "n8n", tool.name, args.clone()).await;
            let (said, call) = (text(&r), format!("{} {args}", tool.name));
            if r["isError"] == works {
                problems.push(format!(
                    "{call}: it should {}, but: {said}",
                    match works {
                        true => "work",
                        false => "be refused",
                    }
                ));
            }
            if let Some(what) = w.shown(&args, said) {
                problems.push(format!("{call}: shows {what}: {said}"));
            }
            let now = w.hidden().await;
            if now != was {
                let new = now.iter().filter(|r| !was.contains(r));
                let gone = was.iter().filter(|r| !now.contains(r));
                let new: Vec<_> = new.map(|r| format!("\n   now {r}")).collect();
                let gone: Vec<_> = gone.map(|r| format!("\n   was {r}")).collect();
                problems.push(format!(
                    "{call}: changed what's hidden:{}{}",
                    gone.concat(),
                    new.concat()
                ));
                w = World::new().await;
                was = w.hidden().await;
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// What has to be there for a tool's calls.
fn before(w: &World, tool: &str) -> Vec<(&'static str, Value)> {
    match tool {
        "update_checklist_item" => vec![(
            "add_checklist_items",
            json!({"id": w.id("parent"), "items": ["One"]}),
        )],
        "delete_frame" => vec![(
            "create_frame",
            json!({"topic": "Shared", "name": "Thoughts"}),
        )],
        "unlink_tasks" => vec![(
            "link_tasks",
            json!({"from": w.id("plain"), "to": w.id("child"), "kind": "blocks"}),
        )],
        _ => vec![],
    }
}

/// The path of every route in the code.
fn routes() -> Vec<String> {
    fn read(dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                read(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("limits.rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for part in text.split(".route(").skip(1) {
                    let quoted = part.trim_start().strip_prefix('"');
                    let path = quoted.and_then(|p| p.split('"').next());
                    out.push(path.expect("a route's path is written out").to_owned());
                }
            }
        }
    }
    let mut out = Vec::new();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    read(&src, &mut out);
    out
}

/// Only `/mcp` keeps the limit, so every other route is shut, one added
/// later too.
#[tokio::test]
async fn every_other_route_is_shut_to_a_limited_agent() {
    // Says only that slate is up, to anyone.
    const OPEN: &[&str] = &["/mcp", "/healthz"];
    let w = World::new().await;
    let agent = [
        ("x-auth-user", "Nikhil"),
        ("x-auth-agent", "n8n"),
        ("x-auth-scope", "read-write"),
    ];
    let routes = routes();
    assert!(routes.len() > 30, "{routes:?}");
    for route in routes.iter().filter(|r| !OPEN.contains(&r.as_str())) {
        let path = route.replace("{*rest}", "x").replace(['{', '}'], "");
        for method in [
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
        ] {
            let (status, out) = w
                .app
                .request_with(method.clone(), &path, None, &agent)
                .await;
            assert!(
                matches!(
                    status,
                    StatusCode::FORBIDDEN | StatusCode::METHOD_NOT_ALLOWED
                ),
                "{method} {route}: {status} {out}"
            );
        }
    }
}
