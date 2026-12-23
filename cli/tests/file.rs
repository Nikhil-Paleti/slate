mod common;

use common::Server;
use serde_json::json;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n and the rest";

#[test]
fn adds_a_picture_and_saves_it_again() {
    let s = Server::new();
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).display().to_string();
    std::fs::write(at("Garden gate.png"), PNG).unwrap();
    s.task(json!({"title": "Paint the gate", "description": "In green.\n"}));
    s.task(json!({"title": "Buy paint"}));

    let gate = at("Garden gate.png");
    let markdown = s.slate(&["file", "add", &gate]).ok();
    assert_eq!(markdown, "![A picture](slate-file:f0)\n");
    let sent = s
        .slate(&["file", "add", &gate, "--to", "task-001", "--json"])
        .json();
    assert_eq!(sent["name"], "Garden gate.png");
    assert_eq!(sent["task"], "task-001");
    s.slate(&["file", "add", &gate, "--to", "task-002"]).ok();
    let text = |id: &str| s.api("GET", &format!("/api/v2/tasks/{id}"), None)["description"].clone();
    assert_eq!(text("task-001"), "In green.\n\n![A picture](slate-file:f1)");
    assert_eq!(text("task-002"), "![A picture](slate-file:f2)");

    let copy = at("copy.png");
    let out = s.slate(&["file", "get", "slate-file:f0", "-o", &copy]).ok();
    assert_eq!(out, format!("Saved {copy}\n"));
    assert_eq!(std::fs::read(&copy).unwrap(), PNG);
    assert!(!dir.path().join("copy.png.part").exists());
    let raw = s.slate(&["file", "get", "f0", "-o", "-"]);
    // The harness reads it as text, so not byte for byte.
    assert!(raw.ok().ends_with("PNG\r\n\u{1a}\n and the rest"));
}

#[test]
fn says_why_not() {
    let s = Server::new();
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).display().to_string();
    std::fs::write(at("a.svg"), "<svg/>").unwrap();
    for (args, says) in [
        (&["add", &at("a.svg")][..], "PNG, JPEG"),
        (&["add", &at("nope.png")], "can't read"),
        (&["add", &at("a.svg"), "--to", "task-009"], "no task"),
        (&["get", "f999", "-o", &at("x.png")], "no such file"),
    ] {
        let run = s.slate(&[&["file"], args].concat());
        assert_eq!(run.code(), 1, "{args:?}");
        assert!(run.stderr().contains(says), "{args:?}: {}", run.stderr());
    }
    assert!(!dir.path().join("x.png").exists());
}
