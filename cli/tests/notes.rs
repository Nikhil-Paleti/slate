mod common;

use common::Server;
use serde_json::json;

#[test]
fn notes_from_the_terminal() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "launch", "space_id": "p", "name": "Launch"})),
    );

    let out = s.slate(&["notes", "-p", "launch"]).ok();
    assert_eq!(
        out,
        "Launch\nNo notes yet: slate note add -p \"Launch\" <notes>\n"
    );

    let out = s
        .slate(&[
            "note",
            "add",
            "-p",
            "laun",
            "Brand kit",
            "--url",
            "https://example.com/kit",
            "--pin",
        ])
        .ok();
    assert_eq!(
        out,
        "Launch\nNotes 1 open\n  1 ○ Brand kit · pinned  https://example.com/kit\n"
    );
    let out = s
        .slate(&["note", "add", "-p", "Launch", "Press list", " Venue "])
        .ok();
    assert!(out.contains("  2 ○ Press list\n  3 ○ Venue\n"), "{out}");

    let run = s.slate(&[
        "note",
        "add",
        "-p",
        "Launch",
        "a",
        "b",
        "--url",
        "https://x.dev",
    ]);
    assert_eq!(run.stderr(), "slate: --url goes with one note at a time\n");

    // An interest's notes.
    s.slate(&["interest", "add", "Blender"]).ok();
    s.slate(&["note", "add", "-i", "blend", "Donut tutorial"])
        .ok();
    let json = s.slate(&["notes", "-i", "Blender", "--json"]).json();
    assert_eq!(json["interest"], "Blender");
    assert_eq!(json["notes"][0]["n"], 1);
    assert_eq!(json["notes"][0]["text"], "Donut tutorial");

    // Notes aren't tasks.
    let ls = s.slate(&["ls", "-s", "PER"]).ok();
    assert!(!ls.contains("Brand kit"), "{ls}");
}
