mod common;

use common::Server;
use serde_json::json;

#[test]
fn links_two_tasks_shows_and_removes_them() {
    let s = Server::new();
    for (id, title) in [("a", "Sand the doors"), ("b", "Paint the doors")] {
        s.api(
            "POST",
            "/api/tasks",
            Some(json!({"id": id, "space_id": "p", "title": title})),
        );
    }

    let out = s.slate(&["link", "PER-1", "blocks", "per-2"]).ok();
    assert_eq!(out, "PER-1 blocks PER-2 Paint the doors\n");
    let out = s.slate(&["show", "PER-2"]).ok();
    assert!(
        out.contains("Links\n  blocked by  PER-1  Sand the doors"),
        "{out}"
    );
    let json = s.slate(&["show", "PER-1", "--json"]).json();
    assert_eq!(json["links"][0]["role"], "blocks");

    let run = s.slate(&["link", "PER-1", "parent", "PER-2"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("use blocks, relates or source"),
        "{}",
        run.stderr()
    );

    let out = s.slate(&["unlink", "PER-2", "PER-1"]).ok();
    assert_eq!(out, "Removed 1 link between PER-2 and PER-1\n");
    let run = s.slate(&["unlink", "PER-1", "PER-2"]);
    assert_eq!(run.code(), 1);
    assert_eq!(run.stderr(), "slate: no link between PER-1 and PER-2\n");
}
