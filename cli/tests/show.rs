mod common;

use common::Server;
use serde_json::json;

#[test]
fn shows_an_task_with_its_subtasks() {
    let s = Server::new();
    s.api("POST", "/api/tasks", Some(json!({"id": "a", "space_id": "p", "title": "Ship v1", "description": "Notes here", "priority": 2})));
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "a1", "space_id": "p", "title": "Write tests", "parent_id": "a"})),
    );

    let out = s.slate(&["show", "per-1"]).ok();
    assert_eq!(
        out,
        "PER-1  Ship v1\n◌ Backlog · High\n\nNotes here\n\nSubtasks 0/1\n  PER-2  ◌ Backlog  ·  Write tests\n"
    );
    let out = s.slate(&["show", "PER-2"]).ok();
    assert!(out.contains("Subtask of PER-1 Ship v1"), "{out}");

    let json = s.slate(&["show", "PER-1", "--json"]).json();
    assert_eq!(json["children"][0]["identifier"], "PER-2");

    let run = s.slate(&["show", "PER-9"]);
    assert_eq!(run.code(), 1);
    assert_eq!(run.stderr(), "slate: no task PER-9\n");
}
