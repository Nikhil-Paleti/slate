mod common;

use common::{Server, TOKEN};

const PLAN: &str = r#"[
  {"tool": "create_interest", "args": {"name": "Rust", "state": "active"}},
  {"tool": "create_project", "args": {"space": "WRK", "name": "Kernels", "interest": "Rust"}, "as": "k"},
  {"tool": "create_task", "as": "t",
   "args": {"space": "WRK", "title": "Write a matmul kernel", "project": "@k", "checklist": ["Naive"]}},
  {"tool": "update_task", "args": {"id": "@t", "status": "in_progress", "estimate": "2h"}},
  {"tool": "create_task", "args": {"space": "PER", "title": "Book a court"}}
]"#;

#[test]
fn apply_runs_steps_and_context_shows_each_space() {
    let s = Server::with_spaces();

    let out = s
        .slate_with(
            &["apply", "--dry-run"],
            &[("SLATE_TOKEN", TOKEN)],
            Some(PLAN),
        )
        .ok();
    assert!(out.ends_with("Dry run: nothing was saved.\n"), "{out}");

    let out = s
        .slate_with(
            &["apply", "-", "--key", "k1"],
            &[("SLATE_TOKEN", TOKEN)],
            Some(PLAN),
        )
        .ok();
    assert_eq!(
        out,
        " 1. create_interest  Rust\n 2. create_project  Kernels\n \
         3. create_task  WRK-1 Write a matmul kernel\n \
         4. update_task  WRK-1 Write a matmul kernel\n 5. create_task  PER-1 Book a court\n"
    );
    let again = s
        .slate_with(
            &["apply", "--key", "k1"],
            &[("SLATE_TOKEN", TOKEN)],
            Some(PLAN),
        )
        .ok();
    assert_eq!(
        again,
        "Already ran with this key, so nothing was done again.\n"
    );

    // Moving WRK-1 to in_progress started its timer.
    let out = s.slate(&["context"]).ok();
    assert_eq!(
        out,
        "Work (WRK)  1 open\n  timer  WRK-1 Write a matmul kernel (0 min)\n  \
         doing  WRK-1 Write a matmul kernel\n  into   Rust\n  projects Kernels 0/1\n\n\
         Personal (PER)  1 open\n"
    );
    let json = s.slate(&["context", "--json"]).json();
    assert_eq!(json["spaces"][1]["key"], "PER");

    let bad = s.slate_with(
        &["apply"],
        &[("SLATE_TOKEN", TOKEN)],
        Some(r#"{"steps": [{"tool": "update_task", "args": {"id": "WRK-9", "title": "x"}}]}"#),
    );
    assert_eq!(bad.code(), 1);
    assert!(
        bad.stderr()
            .contains("step 1 (update_task): no task \"WRK-9\"; nothing was saved"),
        "{}",
        bad.stderr()
    );
}
