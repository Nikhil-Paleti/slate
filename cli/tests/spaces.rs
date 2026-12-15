mod common;

use common::Server;

#[test]
fn lists_spaces_and_sets_a_default() {
    let s = Server::with_spaces();
    let out = s.slate(&["spaces"]).ok();
    assert_eq!(out, "   WRK  Work\n   PER  Personal\n");

    let out = s.slate(&["use", "personal"]).ok();
    assert_eq!(out, "Using Personal (PER) when --space is left off.\n");
    let out = s.slate(&["spaces"]).ok();
    assert_eq!(out, "   WRK  Work\n*  PER  Personal\n");

    let json = s.slate(&["spaces", "--json"]).json();
    assert_eq!(json["spaces"][1]["key"], "PER");

    let run = s.slate(&["use", "home"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("no space \"home\"; use WRK, PER"),
        "{}",
        run.stderr()
    );
}

#[test]
fn makes_renames_and_deletes_spaces() {
    let s = Server::start();
    let run = s.slate(&["spaces"]);
    assert!(run.ok().contains("slate space add"), "{}", run.stdout());

    let out = s.slate(&["space", "add", "Side projects"]).ok();
    assert_eq!(
        out,
        "Made Side projects (SP). Its tasks will be SP-1, SP-2 and so on.\n"
    );
    s.slate(&["space", "add", "Garden", "--key", "gdn"]).ok();
    assert_eq!(
        s.slate(&["spaces"]).ok(),
        "   SP   Side projects\n   GDN  Garden\n"
    );

    let bad = s.slate(&["space", "add", "Shed", "--key", "9X"]);
    assert_eq!(bad.code(), 1);
    assert!(
        bad.stderr().contains("won't do as a key"),
        "{}",
        bad.stderr()
    );
    let taken = s.slate(&["space", "add", "Shed", "--key", "SP"]);
    assert_eq!(taken.code(), 1, "{}", taken.stdout());

    let out = s
        .slate(&["space", "rename", "gdn", "Yard", "--key", "YRD"])
        .ok();
    assert_eq!(out, "Now Yard (YRD).\n");

    // With a task, the key stays and delete wants --yes.
    s.slate(&["add", "Mow the lawn", "-s", "YRD"]).ok();
    let locked = s.slate(&["space", "rename", "YRD", "--key", "LAWN"]);
    assert_eq!(locked.code(), 1, "{}", locked.stdout());
    let ask = s.slate(&["space", "rm", "Yard"]);
    assert_eq!(ask.code(), 1);
    assert!(
        ask.stderr()
            .contains("Yard has 1 task, and they'd be deleted too"),
        "{}",
        ask.stderr()
    );
    assert_eq!(
        s.slate(&["space", "rm", "Yard", "--yes"]).ok(),
        "Deleted Yard.\n"
    );
    assert_eq!(s.slate(&["spaces"]).ok(), "   SP  Side projects\n");
    assert_eq!(
        s.slate(&["space", "rm", "SP"]).ok(),
        "Deleted Side projects.\n"
    );
}
