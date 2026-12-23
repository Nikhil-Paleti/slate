mod common;

use common::Server;
use serde_json::json;

#[test]
fn shows_an_task_with_its_subtasks() {
    let s = Server::new();
    s.task(json!({"id": "a", "title": "Ship v1", "description": "Notes here", "priority": 2}));
    s.task(json!({"id": "a1", "title": "Write tests", "parent_id": "a"}));

    let out = s.slate(&["show", "task-001"]).ok();
    assert_eq!(
        out,
        format!(
            "task-001  Ship v1\n{}/t/task-001\n○ Todo · High · do on Jan 2 2030 · est 30m\n\n\
             Notes here\n\nSubtasks 0/1\n  task-002  ◌ Backlog  ·  Write tests\n",
            s.url
        )
    );
    let out = s.slate(&["show", "task-002"]).ok();
    assert!(out.contains("Subtask of task-001 Ship v1"), "{out}");

    let json = s.slate(&["show", "task-001", "--json"]).json();
    assert_eq!(json["children"][0]["short_id"], "task-002");

    let run = s.slate(&["show", "task-009"]);
    assert_eq!(run.code(), 1);
    assert_eq!(run.stderr(), "slate: no task task-009\n");
}

#[test]
fn the_start_of_an_id_is_enough() {
    let s = Server::new();
    s.task(json!({"id": "a", "title": "Ship v1"}));
    s.task(json!({"id": "b", "title": "Buy bread"}));
    s.slate(&["archive", "b"]).ok();
    let id = s.short_id(1);
    for given in [&id[..4], &id[..4].to_uppercase(), &id, "PER-1"] {
        let out = s.slate(&["show", given]).ok();
        assert!(out.starts_with("task-001  Ship v1"), "{given}: {out}");
    }
    let start = &s.short_id(2)[..4];
    assert!(
        s.slate(&["show", start]).ok().contains("Buy bread"),
        "archived too"
    );
    s.slate(&["time", "add", start, "30m"]).ok();

    let run = s.slate(&["show", &id[..2]]);
    assert_eq!(
        run.stderr(),
        format!("slate: no task {}\n", &id[..2]),
        "too short"
    );

    // Deleting needs the whole id.
    let run = s.slate(&["rm", "-y", &id[..4]]);
    assert_eq!(run.stderr(), format!("slate: no task {}\n", &id[..4]));
    assert_eq!(s.slate(&["rm", "-y", &id]).ok(), "Deleted task-001\n");
}
