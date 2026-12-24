mod common;

use common::Server;
use serde_json::json;

#[test]
fn links_two_tasks_shows_and_removes_them() {
    let s = Server::new();
    for (id, title) in [("a", "Sand the doors"), ("b", "Paint the doors")] {
        s.task(json!({"id": id, "title": title}));
    }

    let out = s.slate(&["link", "task-001", "blocks", "task-002"]).ok();
    assert_eq!(out, "task-001 blocks task-002 Paint the doors\n");
    let out = s.slate(&["show", "task-002"]).ok();
    assert!(
        out.contains("Links\n  blocked by  task-001  ○ Todo  Sand the doors"),
        "{out}"
    );
    let json = s.slate(&["show", "task-001", "--json"]).json();
    assert_eq!(json["links"][0]["role"], "blocks");

    // Two tasks have one link, so another kind takes its place.
    let out = s.slate(&["link", "task-001", "related", "task-002"]).ok();
    assert_eq!(out, "task-001 is related to task-002 Paint the doors\n");
    assert_eq!(s.slate(&["ls", "--blocked"]).ok(), "No tasks.\n");
    let out = s.slate(&["ls", "--related", "task-001"]).ok();
    assert!(out.contains("Paint the doors"), "{out}");
    let out = s
        .slate(&["link", "task-001", "blocked-by", "task-002"])
        .ok();
    assert_eq!(out, "task-001 is blocked by task-002 Paint the doors\n");
    let out = s.slate(&["ls", "--blocked"]).ok();
    assert!(
        out.contains("Sand the doors") && !out.contains("Paint"),
        "{out}"
    );

    let run = s.slate(&["link", "task-001", "parent", "task-002"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("use related, blocks or blocked-by"),
        "{}",
        run.stderr()
    );

    let out = s.slate(&["unlink", "task-002", "task-001"]).ok();
    assert_eq!(out, "Removed the link between task-002 and task-001\n");
    let run = s.slate(&["unlink", "task-001", "task-002"]);
    assert_eq!(run.code(), 1);
    assert_eq!(
        run.stderr(),
        "slate: no link between task-001 and task-002\n"
    );
}
