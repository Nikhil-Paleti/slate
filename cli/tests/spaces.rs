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
