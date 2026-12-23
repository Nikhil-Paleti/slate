mod common;

use common::Server;
use serde_json::json;

#[test]
fn make_and_tick_habits() {
    let s = Server::with_spaces();
    let read = s
        .slate(&["habit", "add", "Read", "-s", "per", "--json"])
        .json();
    assert_eq!(read["schedule"], json!({"every": "day"}));
    assert_eq!(read["target"], 1);
    assert_eq!(read["space_id"], "p");
    let today = s.slate(&["habits", "--json"]).json()["today"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(read["starts"], today.as_str());

    let out = s
        .slate(&["habit", "add", "Water", "-s", "per", "--target", "8"])
        .ok();
    assert_eq!(out, "Added habit Water in PER  every day, 8× a day\n");
    let run = s
        .slate(&[
            "habit",
            "add",
            "Run",
            "-s",
            "per",
            "--days",
            "fri,mon,WED",
            "--json",
        ])
        .json();
    assert_eq!(run["schedule"], json!({"days": [1, 3, 5]}));
    let gym = s
        .slate(&[
            "habit",
            "add",
            "Gym",
            "-s",
            "per",
            "--per-week",
            "3",
            "--json",
        ])
        .json();
    assert_eq!(gym["schedule"], json!({"per_week": 3}));
    assert_eq!(
        (gym["color"].as_str(), gym["icon"].as_str()),
        (Some(""), Some(""))
    );
    let piano = s
        .slate(&[
            "habit", "add", "Piano", "-s", "per", "--color", "pink", "--icon", "Music", "--json",
        ])
        .json();
    assert_eq!(piano["color"], "pink");
    assert_eq!(piano["icon"], "music");
    let r = s.slate(&["habit", "add", "Swim", "-s", "per", "--icon", "a b"]);
    assert_eq!(
        r.stderr(),
        "slate: \"a b\" isn't an icon name; use lowercase letters, digits and -, like book\n"
    );
    let r = s.slate(&["habit", "add", "read", "-s", "per"]);
    assert_eq!(r.stderr(), "slate: there's already a habit \"read\"\n");
    let r = s.slate(&["habit", "add", "Swim", "-s", "per", "--days", "funday"]);
    assert_eq!(
        r.stderr(),
        "slate: \"funday\" isn't a weekday; use mon, tue, … sun\n"
    );

    assert_eq!(
        s.slate(&["habit", "done", "read"]).ok(),
        "Done Read  1 day\n"
    );
    let again = s.slate(&["habit", "done", "read", "--json"]).json();
    assert_eq!(again["date"], today.as_str());
    assert_eq!(
        again["habit"]["stats"]["today"]["count"], 1,
        "a plain habit ticked twice stays at one"
    );

    s.slate(&["habit", "done", "wat"]).ok();
    assert_eq!(
        s.slate(&["habit", "done", "water"]).ok(),
        "Water 2/8  no streak\n"
    );
    let full = s
        .slate(&["habit", "done", "water", "--count", "8", "--json"])
        .json();
    assert_eq!(full["habit"]["stats"]["today"]["done"], true);

    let out = s.slate(&["habits", "-s", "per"]).ok();
    let line = |name: &str| {
        out.lines()
            .find(|l| l.contains(name))
            .unwrap_or_else(|| panic!("{name} in {out}"))
            .to_owned()
    };
    assert_eq!(line("Read"), "✓  Read   1 day");
    assert_eq!(line("Water"), "✓  Water  1 day      8/8");
    assert!(line("Gym").ends_with("0/3 this week"), "{out}");
    let all = s.slate(&["habits", "-s", "all"]).ok();
    assert!(all.contains("PER  Read"), "{all}");

    assert_eq!(
        s.slate(&["habit", "skip", "gym"]).ok(),
        "Skipped Gym  no streak\n"
    );
    assert_eq!(
        s.slate(&["habit", "undo", "read"]).ok(),
        "Cleared Read  no streak\n"
    );

    let r = s.slate(&["habit", "done", "read", "--date", "tomorrow"]);
    assert_eq!(r.stderr(), "slate: \"tomorrow\" hasn't come yet\n");
    let r = s.slate(&["habit", "done", "r"]);
    assert_eq!(
        r.stderr(),
        "slate: \"r\" could be Read or Run; say more, or pass --space\n"
    );
    let r = s.slate(&["habit", "done", "swim"]);
    assert_eq!(r.stderr(), "slate: no habit \"swim\"\n");
}

#[test]
fn back_days_streaks_and_log() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/habits",
        Some(json!({"id": "read", "space_id": "p", "name": "Read", "starts": "2026-01-01"})),
    );
    s.slate(&["use", "per"]).ok();
    let y = s
        .slate(&["habit", "done", "read", "--date", "yesterday", "--json"])
        .json();
    assert_eq!(y["habit"]["stats"]["current"], 1, "{y}");
    let out = s.slate(&["habit", "done", "read"]).ok();
    assert_eq!(out, "Done Read  2 days\n");

    let log = s.slate(&["habit", "log", "read", "--weeks", "4"]).ok();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 9, "{log}");
    assert_eq!(lines[0], "Read  every day");
    assert!(lines[1].starts_with("Mon  "), "{log}");
    assert_eq!(log.matches('■').count(), 2, "{log}");
    assert!(lines[8].starts_with("Streak 2 days, best 2 days"), "{log}");

    let out = s.slate(&["habit", "archive", "read"]).ok();
    assert_eq!(out, "Archived Read\n");
    assert_eq!(
        s.slate(&["habits"]).ok(),
        "No habits yet. Add one: slate habit add Read\n"
    );
    let all = s.slate(&["habits", "--all"]).ok();
    assert!(all.contains("Read (archived)"), "{all}");
    assert_eq!(
        s.slate(&["habit", "unarchive", "read"]).ok(),
        "Brought back Read\n"
    );
    assert!(s.slate(&["habits"]).ok().contains("✓  Read"));
}

#[test]
fn change_delete_and_restore_a_habit() {
    let s = Server::with_spaces();
    s.area("music", "Music");
    s.slate(&["habit", "add", "Piano", "-s", "per"]).ok();
    let out = s
        .slate(&[
            "habit",
            "edit",
            "pia",
            "--name",
            "Piano practice",
            "--days",
            "fri,mon",
            "--target",
            "2",
        ])
        .ok();
    assert_eq!(out, "Updated habit Piano practice  mon fri, 2× a day\n");
    let edit = |args: &[&str]| {
        s.slate(&[&["habit", "edit", "piano", "--json"], args].concat())
            .json()
    };
    let h = edit(&[
        "-n",
        "Scales",
        "--starts",
        "2026-12-01",
        "--color",
        "pink",
        "--icon",
        "music",
        "-a",
        "music",
        "--per-week",
        "7",
    ]);
    assert_eq!(h["schedule"], json!({"every": "day"}));
    assert_eq!(
        (&h["notes"], &h["starts"]),
        (&json!("Scales"), &json!("2026-12-01"))
    );
    assert_eq!((&h["color"], &h["icon"]), (&json!("pink"), &json!("music")));
    assert_eq!(h["interest_id"], "music");
    let h = edit(&["--color", "none", "--icon", "none", "-a", "none"]);
    assert_eq!((&h["color"], &h["icon"]), (&json!(""), &json!("")));
    assert_eq!(h["interest_id"], json!(null));
    let run = s.slate(&["habit", "edit", "piano"]);
    assert!(run.stderr().contains("nothing to change"));

    s.slate(&["habit", "done", "piano"]).ok();
    let out = s.slate(&["habit", "rm", "piano"]).ok();
    assert!(out.starts_with("Deleted habit Piano practice."), "{out}");
    assert!(s.slate(&["habits"]).ok().starts_with("No habits"));
    s.slate(&["habit", "restore", "piano practice"]).ok();
    let list = s.slate(&["habits", "--json"]).json();
    assert_eq!(list["habits"][0]["stats"]["today"]["count"], 1, "{list}");
}
