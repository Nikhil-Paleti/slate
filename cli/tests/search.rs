mod common;

use common::Server;
use serde_json::json;

#[test]
fn finds_words_in_tasks_notes_and_topics() {
    let s = Server::new();
    s.space("life", "Life");
    s.api(
        "POST",
        "/api/v2/topics",
        Some(json!({"id": "mm", "name": "Matmul", "description": "tiling study", "spaces": ["life"]})),
    );
    for (id, fields) in [
        (
            "a",
            json!({"title": "Write a tiled kernel", "topic_id": "mm"}),
        ),
        (
            "b",
            json!({"title": "Old sketch", "description": "tiles on paper", "archived_at": 1_800_000_000_000_i64}),
        ),
        ("c", json!({"title": "Groceries"})),
    ] {
        let mut body = fields;
        body["id"] = json!(id);
        s.task(body);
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
        text.contains("task-001") && text.contains("archived"),
        "{text}"
    );
    assert!(text.contains("tiles on paper"), "snippet: {text}");

    let live = s.slate(&["search", "til", "--live", "--json"]).json();
    assert_eq!(live["results"].as_array().unwrap().len(), 2);
    let only = s
        .slate(&["search", "til", "--archived", "--kind", "task", "--json"])
        .json();
    assert_eq!(only["results"][0]["task"]["title"], "Old sketch");
    let topics = s
        .slate(&["search", "tiling", "-k", "topic", "--json"])
        .json();
    assert_eq!(topics["results"][0]["topic"]["name"], "Matmul");
    assert_eq!(
        s.slate(&["search", "nothing", "here"]).ok().trim(),
        "Nothing found."
    );
}
