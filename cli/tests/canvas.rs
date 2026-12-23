mod common;

use common::Server;
use serde_json::json;

#[test]
fn shows_and_arranges_a_canvas() {
    let s = Server::new();
    s.space("life", "Life");
    s.slate(&["topic", "add", "Kitchen", "-s", "life"]).ok();
    let show = ["canvas", "show", "-t", "kitchen"];
    assert_eq!(s.slate(&show).ok(), "Nothing on it yet.\n");
    for line in ["Pick tiles 1h fri @kitchen", "Order tiles 1h fri @kitchen"] {
        s.slate(&["add", line]).ok();
    }
    s.slate(&["link", "task-001", "blocks", "task-002"]).ok();
    let out = s
        .slate(&[
            "canvas", "frame", "add", "Now", "task-001", "-t", "kitchen", "--lane", "todo",
            "--color", "teal",
        ])
        .ok();
    assert_eq!(
        out,
        "Now  Todo lane\n  task-001  Pick tiles  Todo\n\n\
         No frame\n  task-002  Order tiles  Todo\n\n\
         Links\n  task-001 blocks task-002\n"
    );

    let frame = |args: &[&str]| s.slate(&[&["canvas"], args, &["--json"]].concat()).json();
    let out = frame(&["put", "task-001", "--out"]);
    assert_eq!(out["frames"][0]["cards"], json!([]));
    let out = frame(&["put", "task-001", "--frame", "now"]);
    assert_eq!(out["frames"][0]["cards"][0]["task"], "task-001");
    let out = frame(&[
        "frame", "edit", "now", "-t", "kitchen", "--name", "Next", "--lane", "none", "--color",
        "none",
    ]);
    assert_eq!(out["frames"][0]["name"], "Next");
    assert!(out["frames"][0].get("lane").is_none(), "{out}");
    let out = frame(&["frame", "rm", "next", "-t", "kitchen"]);
    assert_eq!(out["frames"], json!([]));
    let out = frame(&["frame", "restore", "next", "-t", "kitchen"]);
    assert_eq!(out["frames"].as_array().unwrap().len(), 1);

    // On another canvas and off it again.
    let out = frame(&["put", "task-002", "-s", "life"]);
    assert_eq!(out["cards"][0]["lives_in"], "Kitchen");
    let out = frame(&["off", "task-002", "-s", "life"]);
    assert_eq!(out["cards"], json!([]));
    let run = s.slate(&["canvas", "off", "task-002"]);
    assert!(
        run.stderr().contains("lives in Kitchen"),
        "{}",
        run.stderr()
    );
    assert_eq!(s.slate(&["canvas", "show"]).code(), 2, "whose?");
}
