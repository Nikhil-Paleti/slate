mod common;

use common::Server;
use serde_json::json;

#[test]
fn links_two_tasks_shows_and_removes_them() {
    let s = Server::with_spaces();
    for (id, title) in [("a", "Sand the doors"), ("b", "Paint the doors")] {
        s.api(
            "POST",
            "/api/tasks",
            Some(json!({"id": id, "space_id": "w", "title": title})),
        );
    }

    let out = s.slate(&["link", "WRK-1", "blocks", "wrk-2"]).ok();
    assert_eq!(out, "WRK-1 blocks WRK-2 Paint the doors\n");
    let out = s.slate(&["show", "WRK-2"]).ok();
    assert!(
        out.contains("Links\n  blocked by  WRK-1  Sand the doors"),
        "{out}"
    );
    let json = s.slate(&["show", "WRK-1", "--json"]).json();
    assert_eq!(json["links"][0]["role"], "blocks");

    let run = s.slate(&["link", "WRK-1", "parent", "WRK-2"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("use blocks, relates or source"),
        "{}",
        run.stderr()
    );

    let out = s.slate(&["unlink", "WRK-2", "WRK-1"]).ok();
    assert_eq!(out, "Removed 1 link between WRK-2 and WRK-1\n");
    let run = s.slate(&["unlink", "WRK-1", "WRK-2"]);
    assert_eq!(run.code(), 1);
    assert_eq!(run.stderr(), "slate: no link between WRK-1 and WRK-2\n");
}
