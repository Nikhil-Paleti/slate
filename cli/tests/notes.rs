mod common;

use common::Server;
use serde_json::json;

#[test]
fn notes_from_the_terminal() {
    let s = Server::with_spaces();
    s.area("around", "Around");
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "launch", "space_id": "p", "name": "Launch", "areas": ["around"]})),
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
        ])
        .ok();
    assert_eq!(
        out,
        "Launch\nNotes 1 open\n  PER-1 ○ Brand kit  https://example.com/kit\n"
    );
    let out = s
        .slate(&["note", "add", "-p", "Launch", "Press list", " Venue "])
        .ok();
    assert!(
        out.contains("  PER-2 ○ Press list\n  PER-3 ○ Venue\n"),
        "{out}"
    );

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

    // A note is a task of kind note: the task commands work on it.
    s.slate(&["done", "PER-2"]).ok();
    let out = s.slate(&["notes", "-p", "launch"]).ok();
    assert!(out.contains("Notes 2 open"), "{out}");
    assert!(out.contains("  PER-2 ✓ Press list"), "{out}");

    // Notes aren't tasks.
    let ls = s.slate(&["ls", "-s", "PER"]).ok();
    assert!(!ls.contains("Brand kit"), "{ls}");

    // An interest's notes go in the space it's in, or the one named.
    s.slate(&["interest", "add", "Blender"]).ok();
    let run = s.slate(&["note", "add", "-i", "blend", "Donut tutorial"]);
    assert!(run.stderr().contains("which space?"), "{}", run.stderr());
    s.slate(&["note", "add", "-i", "blend", "-s", "PER", "Donut tutorial"])
        .ok();
    let json = s.slate(&["notes", "-i", "Blender", "--json"]).json();
    assert_eq!(json["interest"], "Blender");
    assert_eq!(json["notes"][0]["identifier"], "PER-4");
    assert_eq!(json["notes"][0]["title"], "Donut tutorial");
}

#[test]
fn show_has_the_notes() {
    let s = Server::with_spaces();
    s.area("around", "Around");
    s.slate(&[
        "project",
        "add",
        "Launch",
        "-s",
        "PER",
        "-i",
        "around",
        "-d",
        "Ship the **site**.\n\nThen tell people.",
    ])
    .ok();
    let out = s.slate(&["project", "show", "launch"]).ok();
    assert_eq!(
        out,
        "Launch  active  no tasks\n\nShip the **site**.\n\nThen tell people.\n"
    );
    s.slate(&["note", "add", "-p", "launch", "Brand kit"]).ok();
    let out = s.slate(&["project", "show", "launch"]).ok();
    assert!(
        out.ends_with("Then tell people.\n\nNotes 1 open\n  PER-1 ○ Brand kit\n"),
        "{out}"
    );
    let json = s.slate(&["project", "show", "launch", "--json"]).json();
    assert_eq!(json["note_list"][0]["title"], "Brand kit");

    let blender = s
        .slate(&[
            "interest",
            "add",
            "Blender",
            "--why",
            "Make short films",
            "--json",
        ])
        .json();
    s.api(
        "PATCH",
        &format!("/api/interests/{}", blender["id"].as_str().unwrap()),
        Some(json!({"notes": "Start with the donut."})),
    );
    s.slate(&[
        "note",
        "add",
        "-i",
        "blender",
        "-s",
        "PER",
        "Donut tutorial",
    ])
    .ok();
    let out = s.slate(&["interest", "show", "blender"]).ok();
    assert!(
        out.contains("Make short films\n\nStart with the donut.\n\n"),
        "{out}"
    );
    assert!(
        out.contains("0m in all\n\nNotes 1 open\n  PER-2 ○ Donut tutorial\n"),
        "{out}"
    );
}
