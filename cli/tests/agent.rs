mod common;

use common::{Server, TOKEN};

const PLAN: &str = r#"[
  {"tool": "create_space", "args": {"name": "Rust", "state": "active"}},
  {"tool": "create_topic", "args": {"name": "Kernels", "spaces": ["Rust"]}, "as": "k"},
  {"tool": "create_task", "as": "t",
   "args": {"title": "Write a matmul kernel", "topic": "@k", "checklist": ["Naive"],
            "estimate": "2h", "do_on": "2030-01-02"}},
  {"tool": "update_task", "args": {"id": "@t", "status": "in_progress"}},
  {"tool": "create_task", "args": {"title": "Book a court", "status": "none", "spaces": ["Rust"]}}
]"#;

#[test]
fn apply_runs_steps_and_context_shows_each_space() {
    let s = Server::new();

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
        " 1. create_space  Rust\n 2. create_topic  Kernels\n \
         3. create_task  task-001 Write a matmul kernel\n \
         4. update_task  task-001 Write a matmul kernel\n 5. create_task  task-002 Book a court\n"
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

    let out = s.slate(&["context"]).ok();
    assert_eq!(
        out,
        "1 open\n  doing  task-001 Write a matmul kernel\n  spaces Rust\n  topics Kernels 0/1\n"
    );
    let json = s.slate(&["context", "--json"]).json();
    assert_eq!(json["open_tasks"], 1);

    let bad = s.slate_with(
        &["apply"],
        &[("SLATE_TOKEN", TOKEN)],
        Some(r#"{"steps": [{"tool": "update_task", "args": {"id": "task-009", "title": "x"}}]}"#),
    );
    assert_eq!(bad.code(), 1);
    assert!(
        bad.stderr()
            .contains("step 1 (update_task): no task \"task-009\"; nothing was saved"),
        "{}",
        bad.stderr()
    );
}
