mod common;

use common::Server;
use serde_json::json;

#[test]
fn shows_and_arranges_a_canvas() {
    let s = Server::with_spaces();
    s.area("life", "Life");
    s.slate(&["topic", "add", "Kitchen", "-s", "per", "-a", "life"])
        .ok();
    let show = ["canvas", "show", "-t", "kitchen"];
    assert_eq!(s.slate(&show).ok(), "Nothing on it yet.\n");
    for line in ["Pick tiles @kitchen", "Order tiles @kitchen"] {
        s.slate(&["add", line, "-s", "per"]).ok();
    }
    s.slate(&["est", "PER-1", "1h"]).ok();
    s.slate(&["link", "PER-1", "blocks", "PER-2"]).ok();
    let out = s
        .slate(&[
            "canvas", "frame", "add", "Now", "PER-1", "-t", "kitchen", "--lane", "todo", "--color",
            "teal",
        ])
        .ok();
    assert_eq!(
        out,
        "Now  Todo lane\n  PER-1  Pick tiles  Todo\n\n\
         No frame\n  PER-2  Order tiles  Backlog\n\n\
         Links\n  PER-1 blocks PER-2\n"
    );

    let frame = |args: &[&str]| s.slate(&[&["canvas"], args, &["--json"]].concat()).json();
    let out = frame(&["put", "PER-1", "--out"]);
    assert_eq!(out["frames"][0]["cards"], json!([]));
    let out = frame(&["put", "PER-1", "--frame", "now"]);
    assert_eq!(out["frames"][0]["cards"][0]["task"], "PER-1");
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
    let out = frame(&["put", "PER-2", "-a", "life"]);
    assert_eq!(out["cards"][0]["lives_in"], "Kitchen");
    let out = frame(&["off", "PER-2", "-a", "life"]);
    assert_eq!(out["cards"], json!([]));
    let run = s.slate(&["canvas", "off", "PER-2"]);
    assert!(
        run.stderr().contains("lives in Kitchen"),
        "{}",
        run.stderr()
    );
    assert_eq!(s.slate(&["canvas", "show"]).code(), 2, "whose?");
}
