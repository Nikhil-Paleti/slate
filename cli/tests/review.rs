mod common;

use common::Server;
use serde_json::json;

#[test]
fn reviews_this_year_by_interest_and_project() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/interests",
        Some(json!({"id": "k", "name": "Kernels"})),
    );
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "mm", "space_id": "p", "name": "Matmul", "interest_id": "k"})),
    );
    for (id, fields) in [
        (
            "a",
            json!({"space_id": "p", "title": "Tile it", "project_id": "mm", "status": "done"}),
        ),
        (
            "b",
            json!({"space_id": "p", "title": "Groceries", "status": "done", "archived_at": 1_800_000_000_000_i64}),
        ),
        ("c", json!({"space_id": "p", "title": "Still open"})),
    ] {
        let mut body = fields;
        body["id"] = json!(id);
        s.api("POST", "/api/tasks", Some(body));
    }

    let r = s.slate(&["review", "--json"]).json();
    assert_eq!(r["done"], 2, "archived work counts: {r}");
    let text = s.slate(&["review", "--tasks"]).ok();
    assert!(text.contains("2 tasks done"), "{text}");
    assert!(
        text.contains("Kernels") && text.contains("Matmul"),
        "{text}"
    );
    assert!(text.contains("PER-1 Tile it"), "{text}");
    let r = s.slate(&["review", "--last", "6m", "--json"]).json();
    assert_eq!(r["done"], 2);
    let r = s.slate(&["review", "2001", "--json"]).json();
    assert_eq!(r["done"], 0);
}
