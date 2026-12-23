//! Commands slate no longer has say what to use instead.

mod common;

use common::Server;

#[test]
fn old_commands_say_what_to_use() {
    let s = Server::with_spaces();
    let timers = "slate has no timers any more. When the work is done, add the time: \
                  slate time add PER-12 1h30";
    let hours =
        "slate has no weekly hours or budgets any more. See what today adds up to: slate today";
    for (args, says) in [
        (&["timer"][..], timers),
        (&["timer", "start", "PER-1", "-m", "receipts"], timers),
        (&["t", "PER-1", "--switch"], timers),
        (&["t"], timers),
        (&["hours", "WRK", "--week", "40h"], hours),
        (&["week", "-s", "WRK"], hours),
        (&["area", "budget", "kern", "WRK", "4h"], hours),
        (&["habit", "minutes", "build", "1h30"], hours),
    ] {
        let run = s.slate(args);
        assert_eq!(run.code(), 1, "{args:?}");
        assert_eq!(run.stderr(), format!("slate: {says}\n"), "{args:?}");
        let run = s.slate(&[args, &["--json"]].concat());
        let e: serde_json::Value = serde_json::from_str(&run.stderr()).unwrap();
        assert_eq!(e["error"]["code"], "gone", "{args:?}");
    }
    let help = s.slate(&["--help"]).ok();
    assert!(!help.contains("timer") && !help.contains("hours"), "{help}");
}
