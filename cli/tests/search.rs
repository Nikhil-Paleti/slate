mod common;

use common::Server;
use serde_json::json;

#[test]
fn finds_words_in_tasks_notes_and_projects() {
    let s = Server::with_spaces();
    s.area("around", "Around");
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "mm", "space_id": "p", "name": "Matmul", "description": "tiling study", "areas": ["around"]})),
    );
    for (id, fields) in [
        (
            "a",
            json!({"space_id": "p", "title": "Write a tiled kernel", "project_id": "mm"}),
        ),
        (
            "b",
            json!({"space_id": "p", "title": "Old sketch", "description": "tiles on paper", "archived_at": 1_800_000_000_000_i64}),
        ),
        ("c", json!({"space_id": "p", "title": "Groceries"})),
    ] {
        let mut body = fields;
        body["id"] = json!(id);
        s.api("POST", "/api/tasks", Some(body));
    }

    let found = s.slate(&["search", "til", "--json"]).json();
    let results = found["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{found}");
    assert_eq!(
        results.last().unwrap()["task"]["title"],
        "Old sketch",
        "archived last"
    );

    let text = s.slate(&["search", "til"]).ok();
    assert!(
        text.contains("PER-1") && text.contains("archived"),
        "{text}"
    );
    assert!(text.contains("tiles on paper"), "snippet: {text}");

    let live = s.slate(&["search", "til", "--live", "--json"]).json();
    assert_eq!(live["results"].as_array().unwrap().len(), 2);
    let only = s
        .slate(&["search", "til", "--archived", "--kind", "task", "--json"])
        .json();
    assert_eq!(only["results"][0]["task"]["title"], "Old sketch");
    let projects = s
        .slate(&["search", "tiling", "-k", "project", "--json"])
        .json();
    assert_eq!(projects["results"][0]["project"]["name"], "Matmul");
    assert_eq!(
        s.slate(&["search", "nothing", "here"]).ok().trim(),
        "Nothing found."
    );
}
