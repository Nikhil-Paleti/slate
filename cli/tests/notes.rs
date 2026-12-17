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

#[test]
fn change_and_make_tasks_of_notes() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "launch", "space_id": "p", "name": "Launch"})),
    );
    s.slate(&[
        "note",
        "add",
        "-p",
        "launch",
        "Brand kit",
        "Press list",
        "Venue",
    ])
    .ok();

    let out = s
        .slate(&["note", "done", "-p", "launch", "1", "press"])
        .ok();
    assert!(
        out.contains("Notes 1 open\n  1 ✓ Brand kit\n  2 ✓ Press list\n  3 ○ Venue"),
        "{out}"
    );
    let out = s.slate(&["note", "undo", "-p", "launch", "kit"]).ok();
    assert!(out.contains("  1 ○ Brand kit"), "{out}");

    // A pinned note goes to the top.
    let out = s.slate(&["note", "pin", "-p", "launch", "venue"]).ok();
    assert!(
        out.contains("  1 ○ Venue · pinned\n  2 ○ Brand kit"),
        "{out}"
    );
    let out = s.slate(&["note", "unpin", "-p", "launch", "1"]).ok();
    assert!(out.contains("  3 ○ Venue\n"), "{out}");

    let out = s
        .slate(&[
            "note",
            "edit",
            "-p",
            "launch",
            "1",
            "Brand kit v2",
            "--url",
            "https://example.com/kit",
        ])
        .ok();
    assert!(
        out.contains("  1 ○ Brand kit v2  https://example.com/kit"),
        "{out}"
    );
    let out = s
        .slate(&["note", "edit", "-p", "launch", "kit", "--url", ""])
        .ok();
    assert!(out.contains("  1 ○ Brand kit v2\n"), "{out}");
    let run = s.slate(&["note", "edit", "-p", "launch", "1"]);
    assert_eq!(
        run.stderr(),
        "slate: give the new text, or a link with --url\n"
    );

    // A typo changes nothing.
    let run = s.slate(&["note", "rm", "-p", "launch", "venue", "nope"]);
    assert!(
        run.stderr().contains("no note \"nope\""),
        "{}",
        run.stderr()
    );
    let out = s.slate(&["note", "rm", "-p", "launch", "venue"]).ok();
    assert!(!out.contains("Venue"), "{out}");

    // A project's note becomes a task in the project.
    let out = s.slate(&["note", "task", "-p", "launch", "press"]).ok();
    assert_eq!(
        out,
        "PER-1  Press list\nIn the backlog; the note is off Launch's list.\n"
    );
    let out = s.slate(&["notes", "-p", "launch"]).ok();
    assert_eq!(out, "Launch\nNotes 1 open\n  1 ○ Brand kit v2\n");

    // An interest in no space yet needs one named.
    s.slate(&["interest", "add", "Blender"]).ok();
    s.slate(&["note", "add", "-i", "blender", "Donut tutorial"])
        .ok();
    let run = s.slate(&["note", "task", "-i", "blender", "1"]);
    assert_ne!(run.code(), 0);
    let task = s
        .slate(&[
            "note", "task", "-i", "blender", "1", "--in", "PER", "--json",
        ])
        .json();
    assert_eq!(task["identifier"], "PER-2");
    assert_eq!(task["title"], "Donut tutorial");
}

#[test]
fn show_has_the_notes() {
    let s = Server::with_spaces();
    s.slate(&[
        "project",
        "add",
        "Launch",
        "-s",
        "PER",
        "-d",
        "Ship the **site**.\n\nThen tell people.",
    ])
    .ok();
    let out = s.slate(&["project", "show", "launch"]).ok();
    assert_eq!(
        out,
        "Launch  active  no tasks\n\nShip the **site**.\n\nThen tell people.\n"
    );
    s.slate(&["note", "add", "-p", "launch", "Brand kit", "--pin"])
        .ok();
    let out = s.slate(&["project", "show", "launch"]).ok();
    assert!(
        out.ends_with("Then tell people.\n\nNotes 1 open\n  1 ○ Brand kit · pinned\n"),
        "{out}"
    );
    let json = s.slate(&["project", "show", "launch", "--json"]).json();
    assert_eq!(json["note_list"][0]["text"], "Brand kit");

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
    s.slate(&["note", "add", "-i", "blender", "Donut tutorial"])
        .ok();
    let out = s.slate(&["interest", "show", "blender"]).ok();
    assert!(
        out.contains("Make short films\n\nStart with the donut.\n\n"),
        "{out}"
    );
    assert!(
        out.contains("0m in all\n\nNotes 1 open\n  1 ○ Donut tutorial\n"),
        "{out}"
    );
}
