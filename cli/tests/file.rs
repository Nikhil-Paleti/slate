mod common;

use common::Server;
use serde_json::json;

/// The start of a PNG, 3 by 2 pixels: all slate reads of one.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0";

#[test]
fn adds_a_picture_and_saves_it_again() {
    let s = Server::new();
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).display().to_string();
    std::fs::write(at("Garden gate.png"), PNG).unwrap();
    s.task(json!({"title": "Paint the gate", "description": "In green.\n"}));
    s.task(json!({"title": "Buy paint"}));

    let gate = at("Garden gate.png");
    let alone = s.slate(&["file", "add", &gate]).ok();
    let id = alone
        .trim_end()
        .strip_prefix("![Garden gate](slate-file:")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{alone}"));
    let send = |to: &str| {
        s.slate(&["file", "add", &gate, "--to", to, "--json"])
            .json()
    };
    let sent = send("task-001");
    assert_eq!(sent["name"], "Garden gate.png");
    assert_eq!(
        (&sent["width"], &sent["task"]),
        (&json!(3), &json!("task-001"))
    );
    let other = send("task-002");
    let text = |id: &str| s.api("GET", &format!("/api/v2/tasks/{id}"), None)["description"].clone();
    let shown = |f: &serde_json::Value| f["markdown"].as_str().unwrap().to_owned();
    assert_eq!(text("task-001"), format!("In green.\n\n{}", shown(&sent)));
    assert_eq!(text("task-002"), shown(&other));

    let copy = at("copy.png");
    let named = format!("slate-file:{id}");
    let out = s.slate(&["file", "get", &named, "-o", &copy]).ok();
    assert_eq!(out, format!("Saved {copy}\n"));
    assert_eq!(std::fs::read(&copy).unwrap(), PNG);
    assert!(!dir.path().join("copy.png.part").exists());
    let raw = s.slate(&["file", "get", id, "-o", "-"]);
    // The harness reads it as text, so not byte for byte.
    assert!(raw.ok().contains("IHDR"));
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
