mod common;

use common::Server;
use serde_json::json;

#[test]
fn shows_an_task_with_its_subtasks() {
    let s = Server::with_spaces();
    s.api("POST", "/api/tasks", Some(json!({"id": "a", "space_id": "w", "title": "Ship v1", "description": "Notes here", "priority": 2})));
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "a1", "space_id": "w", "title": "Write tests", "parent_id": "a"})),
    );

    let out = s.slate(&["show", "wrk-1"]).ok();
    assert_eq!(
        out,
        "WRK-1  Ship v1\n○ Todo · High · no estimate\n\nNotes here\n\nSubtasks 0/1\n  WRK-2  ○ Todo  ·  Write tests\n"
    );
    let out = s.slate(&["show", "WRK-2"]).ok();
    assert!(out.contains("Subtask of WRK-1 Ship v1"), "{out}");

    let json = s.slate(&["show", "WRK-1", "--json"]).json();
    assert_eq!(json["children"][0]["identifier"], "WRK-2");

    let run = s.slate(&["show", "WRK-9"]);
    assert_eq!(run.code(), 1);
    assert_eq!(run.stderr(), "slate: no task WRK-9\n");
}
