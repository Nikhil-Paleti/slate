mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::with_spaces();
    s.area("life", "Life");
    s.api(
        "POST",
        "/api/labels",
        Some(json!({"id": "errand", "space_id": "p", "name": "errand", "color": "#ff0000"})),
    );
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "home", "space_id": "p", "name": "Home", "areas": ["life"]})),
    );
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "a", "space_id": "p", "title": "Pay rent", "labels": ["errand"], "due": "2030-01-04", "description": "old notes"})),
    );
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "b", "space_id": "p", "title": "Fix the sink"})),
    );
    s
}

#[test]
fn edits_fields() {
    let s = seed();
    let task = s
        .slate(&[
            "edit",
            "PER-1",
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
    assert_eq!(task["project_id"], "home");
    assert_eq!(task["due"], "2030-01-04", "untouched");
    let labels = task["labels"].as_array().unwrap();
    assert_eq!(labels.len(), 1);
    let made = s.api(
        "GET",
        &format!("/api/labels/{}", labels[0].as_str().unwrap()),
        None,
    );
    assert_eq!(made["name"], "bills");

    let task = s
        .slate(&[
            "edit", "per-1", "--due", "none", "--topic", "none", "--json",
        ])
        .json();
    assert_eq!(task["due"], serde_json::Value::Null);
    assert_eq!(task["project_id"], serde_json::Value::Null);

    let out = s.slate(&["edit", "PER-2", "--parent", "PER-1"]).ok();
    assert!(out.starts_with("Updated PER-2"), "{out}");
    assert_eq!(s.api("GET", "/api/tasks/PER-2", None)["parent_id"], "a");
    s.slate(&["edit", "PER-2", "--parent", "none"]).ok();
    assert_eq!(
        s.api("GET", "/api/tasks/PER-2", None)["parent_id"],
        serde_json::Value::Null
    );
}

#[test]
fn edit_needs_a_change_and_good_values() {
    let s = seed();
    let run = s.slate(&["edit", "PER-1"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("nothing to change"),
        "{}",
        run.stderr()
    );

    let run = s.slate(&["edit", "PER-1", "-p", "huge"]);
    assert_eq!(run.stderr(), "slate: unknown priority \"huge\"\n");

    let run = s.slate(&["edit", "PER-9", "-p", "high"]);
    assert_eq!(run.stderr(), "slate: no task PER-9\n");

    let run = s.slate(&["edit", "PER-1", "--unlabel", "nope"]);
    assert_eq!(run.stderr(), "slate: no label \"nope\"\n");
}

#[test]
fn edits_the_description_in_the_editor() {
    let s = seed();
    let run = s.slate_with(
        &["edit", "PER-1", "-e", "--json"],
        &[
            ("SLATE_TOKEN", common::TOKEN),
            ("EDITOR", "sed -i s/old/new/"),
        ],
        None,
    );
    assert_eq!(run.json()["description"], "new notes");

    // Saving without changes leaves it alone.
    let run = s.slate_with(
        &["edit", "PER-1", "-e"],
        &[("SLATE_TOKEN", common::TOKEN), ("EDITOR", "true")],
        None,
    );
    assert!(run.ok().starts_with("Unchanged PER-1"));

    let run = s.slate_with(
        &["edit", "PER-1", "-e"],
        &[("SLATE_TOKEN", common::TOKEN), ("EDITOR", "false")],
        None,
    );
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("nothing saved"), "{}", run.stderr());
}

#[test]
fn status_shortcuts() {
    let s = seed();
    let found = s.slate(&["done", "PER-1", "PER-2", "--json"]).json();
    let tasks = found["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|i| i["status"] == "done"));

    let run = s.slate(&["start", "PER-2"]);
    assert_eq!(run.code(), 1, "In progress needs an estimate");
    let out = s.slate(&["start", "PER-2", "-e", "1h"]).ok();
    assert!(out.starts_with("PER-2  ◐"), "{out}");
    s.slate(&["cancel", "PER-1"]).ok();
    assert_eq!(s.api("GET", "/api/tasks/PER-1", None)["status"], "canceled");
    s.slate(&["reopen", "PER-1"]).ok();
    assert_eq!(
        s.api("GET", "/api/tasks/PER-1", None)["status"],
        "backlog",
        "no estimate"
    );

    let run = s.slate(&["done", "PER-1", "PER-9"]);
    assert_eq!(run.stderr(), "slate: no task PER-9\n");
}

#[test]
fn rm_asks_first() {
    let s = seed();
    let run = s.slate(&["rm", "PER-1"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("--yes"), "{}", run.stderr());
    s.api("GET", "/api/tasks/PER-1", None);

    let out = s.slate(&["rm", "PER-1", "PER-2", "-y"]).ok();
    assert_eq!(out, "Deleted PER-1, PER-2\n");
    let run = s.slate(&["show", "PER-1"]);
    assert_eq!(run.code(), 1);

    let out = s.slate(&["restore", "PER-1", "per-2"]).ok();
    assert_eq!(out.lines().count(), 2, "{out}");
    s.api("GET", "/api/tasks/PER-1", None);
    let run = s.slate(&["restore", "PER-1"]);
    assert_eq!(run.stderr(), "slate: PER-1 isn't deleted\n");

    let s = seed();
    let found = s.slate(&["delete", "-y", "PER-2", "--json"]).json();
    assert_eq!(found, json!({"deleted": ["PER-2"]}));
}

#[test]
fn moves_a_task_to_another_space() {
    let s = seed();
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "launch", "space_id": "w", "name": "Launch", "areas": ["life"]})),
    );
    let task = s
        .slate(&[
            "edit", "PER-1", "--space", "work", "--topic", "launch", "--json",
        ])
        .json();
    assert_eq!(task["space_id"], "w");
    assert_eq!(task["project_id"], "launch", "looked up in the new space");
    assert_eq!(task["labels"], json!([]), "errand is Personal's");
    assert_eq!(task["identifier"], "WRK-1");
    // The old id still finds it.
    let old = s.slate(&["show", "PER-1", "--json"]).json();
    assert_eq!(old["id"], "a");
}

#[test]
fn turns_a_task_into_a_note_and_back() {
    let s = seed();
    // A note needs a topic or an area to live on.
    let run = s.slate(&["edit", "PER-2", "--note"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("needs a topic or an area"),
        "{}",
        run.stderr()
    );
    let note = s
        .slate(&["edit", "PER-2", "--note", "--topic", "home", "--json"])
        .json();
    assert_eq!(note["kind"], "note");
    let open = s.slate(&["ls", "-s", "per", "--json"]).json();
    assert!(!open.to_string().contains("Fix the sink"), "{open}");

    let task = s.slate(&["edit", "PER-2", "--task", "--json"]).json();
    assert_eq!(task["kind"], "task");

    // A task with a subtask can't become a note; the server says why.
    s.slate(&["edit", "PER-2", "--parent", "PER-1"]).ok();
    let run = s.slate(&["edit", "PER-1", "--note"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("subtask"), "{}", run.stderr());
    let run = s.slate(&["edit", "PER-1", "--note", "--task"]);
    assert_eq!(run.code(), 2);
}

#[test]
fn new_labels_come_with_the_change_or_not_at_all() {
    let s = seed();
    // The change fails (a note needs a home), so the label isn't made.
    let run = s.slate(&["edit", "PER-2", "--note", "-l", "typo"]);
    assert_eq!(run.code(), 1, "{}", run.stderr());
    let labels = s.api("GET", "/api/labels", None).to_string();
    assert!(!labels.contains("typo"), "{labels}");

    let run = s.slate(&["edit", "PER-2", "-l", "bills", "-l", "errand"]);
    let out = run.ok();
    assert!(out.contains("#bills"), "{out}");
    assert!(out.contains("#errand"), "{out}");
    assert_eq!(run.stderr(), "Made the new label #bills\n");
}

#[test]
fn moves_a_task_among_others() {
    let s = seed();
    s.slate(&["move", "PER-2", "--before", "PER-1"]).ok();
    let ids = || -> Vec<String> {
        let out = s.api("GET", "/api/tasks?space=p&status=backlog&sort=manual", None);
        let id = |t: &serde_json::Value| t["identifier"].as_str().unwrap().to_owned();
        out["tasks"].as_array().unwrap().iter().map(id).collect()
    };
    assert_eq!(ids(), ["PER-2", "PER-1"]);
    let out = s.slate(&["move", "PER-2", "--after", "per-1"]).ok();
    assert!(out.starts_with("PER-2"), "{out}");
    assert_eq!(ids(), ["PER-1", "PER-2"]);
    assert_eq!(s.slate(&["move", "PER-2"]).code(), 2, "says where");
}

#[test]
fn history_shows_what_agents_changed_and_undo_puts_it_back() {
    // The command's token is an agent of its own.
    let s = seed();
    // Long after it was made, so the change isn't part of making it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    s.slate(&["edit", "PER-1", "-p", "high", "--unlabel", "errand"])
        .ok();
    let out = s.slate(&["history", "PER-1"]).ok();
    assert!(out.contains("test-cli  priority none → high"), "{out}");
    assert!(out.contains("labels errand → none"), "{out}");
    assert!(out.contains("made it"), "{out}");
    let log = s.slate(&["history", "PER-1", "--json"]).json();
    let all = log["changes"].as_array().unwrap();
    let priority = all.iter().find(|c| c["field"] == "priority").unwrap();
    let n = priority["change"].to_string();
    s.slate(&["undo", "PER-1", &n]).ok();
    assert_eq!(s.api("GET", "/api/tasks/PER-1", None)["priority"], 0);
    let run = s.slate(&["undo", "PER-1", &n]);
    assert!(run.stderr().contains("undone already"), "{}", run.stderr());
}
