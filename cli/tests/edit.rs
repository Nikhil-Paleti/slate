mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::new();
    s.space("life", "Life");
    s.api(
        "POST",
        "/api/v2/labels",
        Some(json!({"id": "errand", "name": "errand", "color": "#ff0000"})),
    );
    s.api(
        "POST",
        "/api/v2/topics",
        Some(json!({"id": "home", "name": "Home", "spaces": ["life"]})),
    );
    s.task(json!({"id": "a", "title": "Pay rent", "labels": ["errand"], "due": "2030-01-04", "description": "old notes"}));
    s.task(json!({"id": "b", "title": "Fix the sink"}));
    s
}

#[test]
fn edits_fields() {
    let s = seed();
    let task = s
        .slate(&[
            "edit",
            "task-001",
            "-t",
            "Pay March rent",
            "--status",
            "started",
            "--est",
            "1h",
            "-p",
            "urgent",
            "--topic",
            "home",
            "-l",
            "bills",
            "--unlabel",
            "errand",
            "--json",
        ])
        .json();
    assert_eq!(task["title"], "Pay March rent");
    assert_eq!(task["status"], "in_progress");
    assert_eq!(task["priority"], 1);
    assert_eq!(task["topic_id"], "home");
    assert_eq!(task["due"], "2030-01-04", "untouched");
    let labels = task["labels"].as_array().unwrap();
    assert_eq!(labels.len(), 1);
    let made = s.api(
        "GET",
        &format!("/api/v2/labels/{}", labels[0].as_str().unwrap()),
        None,
    );
    assert_eq!(made["name"], "bills");

    let task = s
        .slate(&[
            "edit", "task-001", "--due", "none", "--topic", "none", "--json",
        ])
        .json();
    assert_eq!(task["due"], serde_json::Value::Null);
    assert_eq!(task["topic_id"], serde_json::Value::Null);

    let role = || s.api("GET", "/api/v2/tasks/task-002", None)["links"][0]["role"].clone();
    let out = s.slate(&["edit", "task-002", "--related", "task-001"]).ok();
    assert!(out.starts_with("Updated task-002"), "{out}");
    assert!(out.contains("\nRelated to task-001 "), "{out}");
    assert_eq!(role(), "relates");
    // With a change of its own, and in place of how they were.
    let block = &["edit", "task-002", "-p", "high", "--blocked-by", "task-001"];
    assert!(s.slate(block).ok().contains("High"));
    assert_eq!(role(), "blocked_by");
    let run = s.slate(&["edit", "task-002", "--related", "task-002"]);
    assert_eq!(run.stderr(), "slate: a link joins two different tasks\n");
    let run = s.slate(&["edit", "task-002", "--parent", "none"]);
    assert!(run.stderr().contains("slate unlink"), "{}", run.stderr());
}

#[test]
fn edit_needs_a_change_and_good_values() {
    let s = seed();
    let run = s.slate(&["edit", "task-001"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("nothing to change"),
        "{}",
        run.stderr()
    );

    let run = s.slate(&["edit", "task-001", "-p", "huge"]);
    assert_eq!(run.stderr(), "slate: unknown priority \"huge\"\n");

    let run = s.slate(&["edit", "task-009", "-p", "high"]);
    assert_eq!(run.stderr(), "slate: no task task-009\n");

    let run = s.slate(&["edit", "task-001", "--unlabel", "nope"]);
    assert_eq!(run.stderr(), "slate: no label \"nope\"\n");
}

#[test]
fn edits_the_description_in_the_editor() {
    let s = seed();
    let run = s.slate_with(
        &["edit", "task-001", "--editor", "--json"],
        &[
            ("SLATE_TOKEN", common::TOKEN),
            ("EDITOR", "sed -i s/old/new/"),
        ],
        None,
    );
    assert_eq!(run.json()["description"], "new notes");

    // Saving without changes leaves it alone.
    let run = s.slate_with(
        &["edit", "task-001", "--editor"],
        &[("SLATE_TOKEN", common::TOKEN), ("EDITOR", "true")],
        None,
    );
    assert!(run.ok().starts_with("Unchanged task-001"));

    let run = s.slate_with(
        &["edit", "task-001", "--editor"],
        &[("SLATE_TOKEN", common::TOKEN), ("EDITOR", "false")],
        None,
    );
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("nothing saved"), "{}", run.stderr());
}

#[test]
fn status_shortcuts() {
    let s = seed();
    let found = s.slate(&["done", "task-001", "task-002", "--json"]).json();
    let tasks = found["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|i| i["status"] == "done"));

    s.unplanned(json!({"title": "Oil the hinges"}));
    let run = s.slate(&["start", "task-003"]);
    assert_eq!(run.code(), 1, "In progress needs an estimate");
    let out = s.slate(&["start", "task-003", "-e", "1h"]).ok();
    assert!(out.starts_with("task-003  ◐"), "{out}");
    let day = &s.api("GET", "/api/v2/tasks/task-003", None)["do_on"];
    assert!(day.is_string(), "starting it is planning it for today");
    s.slate(&["cancel", "task-001"]).ok();
    assert_eq!(
        s.api("GET", "/api/v2/tasks/task-001", None)["status"],
        "canceled"
    );
    s.slate(&["reopen", "task-001"]).ok();
    assert_eq!(
        s.api("GET", "/api/v2/tasks/task-001", None)["status"],
        "todo"
    );
    s.slate(&["add", "Swept", "--status", "done"]).ok();
    let out = s.slate(&["reopen", "task-004"]).ok();
    assert!(out.contains("Backlog"), "it has no plan: {out}");

    let run = s.slate(&["done", "task-001", "task-009"]);
    assert_eq!(run.stderr(), "slate: no task task-009\n");
}

#[test]
fn rm_asks_first() {
    let s = seed();
    let run = s.slate(&["rm", "task-001"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("--yes"), "{}", run.stderr());
    s.api("GET", "/api/v2/tasks/task-001", None);

    let out = s.slate(&["rm", "task-001", "task-002", "-y"]).ok();
    assert_eq!(out, "Deleted task-001, task-002\n");
    let run = s.slate(&["show", "task-001"]);
    assert_eq!(run.code(), 1);

    let out = s.slate(&["restore", "task-001", "task-002"]).ok();
    assert_eq!(out.lines().count(), 2, "{out}");
    s.api("GET", "/api/v2/tasks/task-001", None);
    let run = s.slate(&["restore", "task-001"]);
    assert_eq!(run.stderr(), "slate: task-001 isn't deleted\n");

    let s = seed();
    let found = s.slate(&["delete", "-y", "task-002", "--json"]).json();
    assert_eq!(found, json!({"deleted": ["task-002"]}));
}

#[test]
fn turns_a_task_into_a_note_and_back() {
    let s = seed();
    let note = s
        .slate(&["edit", "task-002", "--note", "--topic", "home", "--json"])
        .json();
    assert!(note["status"].is_null());
    assert_eq!(note["estimate"], 30, "its plan stays");
    let open = s.slate(&["ls", "--tasks", "--json"]).json();
    assert!(!open.to_string().contains("Fix the sink"), "{open}");

    let task = s.slate(&["edit", "task-002", "--task", "--json"]).json();
    assert_eq!(
        task["status"], "todo",
        "planned already, so it needs nothing"
    );
    let note = s
        .slate(&["edit", "task-002", "--status", "none", "--json"])
        .json();
    assert!(note["status"].is_null());
    s.slate(&["edit", "task-002", "--status", "todo"]).ok();

    let run = s.slate(&["edit", "task-001", "--note", "--task"]);
    assert_eq!(run.code(), 2);
}

#[test]
fn new_labels_come_with_the_change_or_not_at_all() {
    let s = seed();
    // The change fails (a task can have 50 labels), so none is made.
    let many: Vec<String> = (0..51).map(|n| format!("typo{n}")).collect();
    let mut args = vec!["edit", "task-002"];
    args.extend(many.iter().flat_map(|name| ["-l", name]));
    let run = s.slate(&args);
    assert_eq!(run.code(), 1, "{}", run.stderr());
    let labels = s.api("GET", "/api/v2/labels", None).to_string();
    assert!(!labels.contains("typo"), "{labels}");

    let run = s.slate(&["edit", "task-002", "-l", "bills", "-l", "errand"]);
    let out = run.ok();
    assert!(out.contains("#bills"), "{out}");
    assert!(out.contains("#errand"), "{out}");
    assert_eq!(run.stderr(), "Made the new label #bills\n");
}

#[test]
fn moves_a_task_among_others() {
    let s = seed();
    let order = |a: &str, b: &str| {
        let out = s.slate(&["ls", "--sort", "manual", "--tasks"]).ok();
        out.find(a).unwrap() < out.find(b).unwrap()
    };
    s.slate(&["move", "task-002", "--before", "task-001"]).ok();
    assert!(order("task-002", "task-001"));
    let out = s.slate(&["move", "task-002", "--after", "task-001"]).ok();
    assert!(out.starts_with("task-002"), "{out}");
    assert!(order("task-001", "task-002"));
    assert_eq!(s.slate(&["move", "task-002"]).code(), 2, "says where");
}

#[test]
fn history_shows_what_agents_changed_and_undo_puts_it_back() {
    // The command's token is an agent of its own.
    let s = seed();
    // Long after it was made, so the change isn't part of making it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    s.slate(&["edit", "task-001", "-p", "high", "--unlabel", "errand"])
        .ok();
    let out = s.slate(&["history", "task-001"]).ok();
    assert!(out.contains("test-cli  priority none → high"), "{out}");
    assert!(out.contains("labels errand → none"), "{out}");
    assert!(out.contains("made it"), "{out}");
    let log = s.slate(&["history", "task-001", "--json"]).json();
    let all = log["changes"].as_array().unwrap();
    let priority = all.iter().find(|c| c["field"] == "priority").unwrap();
    let n = priority["change"].to_string();
    s.slate(&["undo", "task-001", &n]).ok();
    assert_eq!(s.api("GET", "/api/v2/tasks/task-001", None)["priority"], 0);
    let run = s.slate(&["undo", "task-001", &n]);
    assert!(run.stderr().contains("undone already"), "{}", run.stderr());
}
