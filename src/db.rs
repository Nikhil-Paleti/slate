//! SQLite storage: opening the database, pragmas and schema migrations.
//!
//! slate keeps one connection behind a mutex. It's a single-user server and
//! SQLite answers in microseconds, so a pool would only add moving parts.
//! Blocking work runs on tokio's blocking pool through [`Db::call`].

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, bail};
use rusqlite::{Connection, Transaction};

/// One schema step: plain SQL, or Rust for a move that SQL can't say
/// well. A Rust step runs inside the migration's transaction and returns
/// one line for each thing it changed, for `slate migrate` to print.
#[derive(Clone, Copy)]
pub enum Migration {
    Sql(&'static str),
    Rust(fn(&Transaction) -> anyhow::Result<Vec<String>>),
}

/// Schema migrations, applied in order. Index `i` moves the database from
/// `user_version = i` to `i + 1`. Never edit a migration that has shipped;
/// add a new one.
const MIGRATIONS: &[Migration] = &[
    Migration::Sql(include_str!("../migrations/001_spaces_labels.sql")),
    Migration::Sql(include_str!("../migrations/002_projects.sql")),
    Migration::Sql(include_str!("../migrations/003_issues.sql")),
    Migration::Sql(include_str!("../migrations/004_changes.sql")),
    Migration::Sql(include_str!("../migrations/005_per_space_numbers.sql")),
    Migration::Sql(include_str!("../migrations/006_change_authors.sql")),
    Migration::Sql(include_str!("../migrations/007_habits.sql")),
    Migration::Sql(include_str!("../migrations/008_checklists.sql")),
    Migration::Sql(include_str!("../migrations/009_time_entries.sql")),
    Migration::Sql(include_str!("../migrations/010_log_gaps.sql")),
    Migration::Sql(include_str!("../migrations/011_habit_look.sql")),
    Migration::Sql(include_str!("../migrations/012_tasks.sql")),
    Migration::Sql(include_str!("../migrations/013_interests.sql")),
    Migration::Sql(include_str!("../migrations/014_estimates.sql")),
    Migration::Sql(include_str!("../migrations/015_budgets.sql")),
    Migration::Sql(include_str!("../migrations/016_former_ids.sql")),
    Migration::Sql(include_str!("../migrations/017_notes.sql")),
    Migration::Sql(include_str!("../migrations/018_task_kind.sql")),
    Migration::Rust(crate::note_move::notes_to_tasks),
    Migration::Rust(crate::task_home::tasks_follow_projects),
    Migration::Sql(include_str!("../migrations/021_drop_notes.sql")),
    Migration::Sql(include_str!("../migrations/022_settings.sql")),
    Migration::Sql(include_str!("../migrations/023_do_at.sql")),
    Migration::Sql(include_str!("../migrations/024_links.sql")),
    Migration::Sql(include_str!("../migrations/025_canvases.sql")),
    Migration::Sql(include_str!("../migrations/026_frames.sql")),
    Migration::Sql(include_str!("../migrations/027_week_start.sql")),
    Migration::Sql(include_str!("../migrations/028_archive.sql")),
    Migration::Sql(include_str!("../migrations/029_closed_at.sql")),
    Migration::Sql(include_str!("../migrations/030_archive_after.sql")),
    Migration::Sql(include_str!("../migrations/031_search.sql")),
    Migration::Sql(include_str!("../migrations/032_timer_agent.sql")),
    Migration::Sql(include_str!("../migrations/033_purged_ids.sql")),
    Migration::Sql(include_str!("../migrations/034_open_in.sql")),
    Migration::Sql(include_str!("../migrations/035_area_items.sql")),
    Migration::Sql(include_str!("../migrations/036_agent_changes.sql")),
    Migration::Sql(include_str!("../migrations/037_default_views.sql")),
    Migration::Sql(include_str!("../migrations/038_theme_color.sql")),
    Migration::Sql(include_str!("../migrations/039_topic_color.sql")),
    Migration::Sql(include_str!("../migrations/040_expand_subtasks.sql")),
    Migration::Rust(crate::moves::end_timers),
    Migration::Rust(crate::moves::task_ids),
    Migration::Sql(include_str!("../migrations/046_files.sql")),
];

/// Handle to the database, cheap to clone.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    /// Opens (or creates) the database at `path` and migrates it.
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("opening database {}", path.display()))?;
        Self::init(conn)
    }

    /// Opens a private in-memory database, for tests.
    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> anyhow::Result<Self> {
        // WAL lets reads run alongside a write and survives power loss well.
        // NORMAL sync is safe under WAL and much kinder to an SD card.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Takes the connection out, for tests that work on it directly.
    #[cfg(test)]
    pub fn into_connection(self) -> Connection {
        match Arc::try_unwrap(self.conn) {
            Ok(m) => m.into_inner().unwrap(),
            Err(_) => panic!("other Db handles alive"),
        }
    }

    /// Runs `f` with the connection on the blocking thread pool.
    pub async fn call<T, F>(&self, f: F) -> anyhow::Result<T>
    where
        F: FnOnce(&mut Connection) -> anyhow::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut guard)
        })
        .await?
    }
}

/// What [`migrate_file`] did: the schema before and after, and a line for
/// each thing the Rust steps changed.
pub struct Migrated {
    pub from: usize,
    pub to: usize,
    pub said: Vec<String>,
}

/// Brings the database at `path` up to this binary's schema, for
/// `slate migrate`: run it on a copy to see what an upgrade will do.
pub fn migrate_file(path: &Path) -> anyhow::Result<Migrated> {
    if !path.exists() {
        bail!("no database at {}", path.display());
    }
    let mut conn =
        Connection::open(path).with_context(|| format!("opening database {}", path.display()))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    let from = schema_version(&conn)?;
    let said = migrate(&mut conn)?;
    Ok(Migrated {
        from,
        to: schema_version(&conn)?,
        said,
    })
}

/// Current schema version stored in the database.
pub fn schema_version(conn: &Connection) -> rusqlite::Result<usize> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

fn migrate(conn: &mut Connection) -> anyhow::Result<Vec<String>> {
    run_migrations(conn, MIGRATIONS)
}

/// Brings a test's database up to schema `version`, to fill it in as it
/// stood then.
#[cfg(test)]
pub fn migrate_to(conn: &mut Connection, version: usize) -> anyhow::Result<Vec<String>> {
    run_migrations(conn, &MIGRATIONS[..version])
}

/// Applies the migrations the database hasn't had, each in its own
/// transaction, and returns what the Rust steps said they changed.
fn run_migrations(conn: &mut Connection, migrations: &[Migration]) -> anyhow::Result<Vec<String>> {
    let current = schema_version(conn)?;
    if current > migrations.len() {
        bail!(
            "database schema is version {current}, newer than this slate binary knows ({}); \
             upgrade slate",
            migrations.len()
        );
    }
    let mut said = Vec::new();
    for (i, step) in migrations.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        match step {
            Migration::Sql(sql) => tx.execute_batch(sql).map_err(anyhow::Error::from),
            Migration::Rust(f) => f(&tx).map(|lines| said.extend(lines)),
        }
        .with_context(|| format!("applying migration {}", i + 1))?;
        tx.pragma_update(None, "user_version", i + 1)?;
        tx.commit()?;
        tracing::info!(version = i + 1, "applied migration");
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST: &[Migration] = &[
        Migration::Sql("CREATE TABLE a (x INTEGER);"),
        Migration::Sql("CREATE TABLE b (y INTEGER);"),
    ];

    #[test]
    fn migrations_apply_once_in_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &TEST[..1]).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 1);
        run_migrations(&mut conn, TEST).unwrap();
        run_migrations(&mut conn, TEST).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 2);
        conn.execute("INSERT INTO b (y) VALUES (1)", []).unwrap();
    }

    #[test]
    fn failed_migration_rolls_back() {
        let mut conn = Connection::open_in_memory().unwrap();
        let bad = &[
            Migration::Sql("CREATE TABLE a (x INTEGER);"),
            Migration::Sql("CREATE TABLE c (; nope"),
        ];
        assert!(run_migrations(&mut conn, bad).is_err());
        assert_eq!(schema_version(&conn).unwrap(), 1);
    }

    #[test]
    fn rust_steps_run_in_order_and_report() {
        fn fill(tx: &Transaction) -> anyhow::Result<Vec<String>> {
            tx.execute("INSERT INTO a (x) VALUES (1), (2)", [])?;
            Ok(vec!["filled a".into()])
        }
        fn fail(tx: &Transaction) -> anyhow::Result<Vec<String>> {
            tx.execute("INSERT INTO a (x) VALUES (3)", [])?;
            bail!("no")
        }
        let mut conn = Connection::open_in_memory().unwrap();
        let steps = &[TEST[0], Migration::Rust(fill), Migration::Rust(fail)];
        assert_eq!(
            run_migrations(&mut conn, &steps[..2]).unwrap(),
            ["filled a"]
        );
        // A Rust step that fails leaves nothing behind.
        assert!(run_migrations(&mut conn, steps).is_err());
        assert_eq!(schema_version(&conn).unwrap(), 2);
        let n: i64 = conn
            .query_row("SELECT count(*) FROM a", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn search_starts_with_what_is_there() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..30]).unwrap();
        conn.execute_batch(
            "INSERT INTO tasks (id, title, description, deleted, created_at, updated_at) VALUES
                 ('t', 'Tune PPO', 'clip ratio', 0, 0, 0),
                 ('gone', 'Tune SAC', '', 1, 0, 0);
             INSERT INTO checkitems (id, task_id, text, created_at, updated_at)
                 VALUES ('c', 't', 'entropy bonus', 0, 0);
             INSERT INTO projects (id, name, description, created_at, updated_at)
                 VALUES ('p', 'RL', 'policy gradients', 0, 0);",
        )
        .unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..31]).unwrap();
        let hits = |q: &str| -> Vec<String> {
            conn.prepare(
                "SELECT s.id FROM search JOIN search_ids s ON s.n = search.rowid
                 WHERE search MATCH ?1 ORDER BY s.id",
            )
            .unwrap()
            .query_map([q], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        assert_eq!(hits("tune"), ["t"], "deleted work isn't indexed");
        assert_eq!(hits("entropy"), ["t"]);
        assert_eq!(hits("gradients"), ["p"]);
    }

    #[test]
    fn closed_work_gets_its_closed_at() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..28]).unwrap();
        conn.execute_batch(
            "INSERT INTO tasks (id, status, completed_at, created_at, updated_at) VALUES
                 ('done', 'done', 500, 0, 900),
                 ('gone', 'canceled', NULL, 0, 900),
                 ('old', 'canceled', NULL, 0, 700),
                 ('open', 'todo', NULL, 0, 900);
             INSERT INTO projects (id, status, created_at, updated_at) VALUES
                 ('shipped', 'done', 0, 800), ('live', 'active', 0, 800);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id) VALUES
                 ('task', 'gone', 'status', '\"canceled\"', '0000000000000600-00000-mac', 'mac'),
                 ('project', 'shipped', 'status', '\"done\"', '0000000000000650-00000-mac', 'mac');",
        )
        .unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..29]).unwrap();
        let closed = |table: &str| -> Vec<(String, Option<i64>)> {
            conn.prepare(&format!("SELECT id, closed_at FROM {table} ORDER BY id"))
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let row = |id: &str, at: Option<i64>| (id.to_owned(), at);
        assert_eq!(
            closed("tasks"),
            [
                row("done", Some(500)),
                row("gone", Some(600)),
                row("old", Some(700)),
                row("open", None)
            ]
        );
        assert_eq!(
            closed("projects"),
            [row("live", None), row("shipped", Some(650))]
        );
    }

    #[test]
    fn tasks_in_projects_drop_their_own_interest() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..19]).unwrap();
        conn.execute_batch(
            "INSERT INTO spaces (id, key, position, created_at, updated_at)
                 VALUES ('w', 'WRK', 'a', 0, 0);
             INSERT INTO interests (id, name, created_at, updated_at)
                 VALUES ('rl', 'RL', 0, 0), ('k', 'Kernels', 0, 0);
             INSERT INTO projects (id, space_id, name, interest_id, deleted, created_at, updated_at)
                 VALUES ('ppo', 'w', 'PPO', 'rl', 0, 0, 0), ('old', 'w', 'Old', NULL, 1, 0, 0);
             INSERT INTO tasks (id, number, space_id, project_id, interest_id, title,
                                created_at, updated_at) VALUES
                 ('a', 1, 'w', 'ppo', 'k', 'Tune', 0, 0),
                 ('b', 2, 'w', 'ppo', NULL, 'Plot', 0, 0),
                 ('c', 3, 'w', NULL, 'k', 'Loose', 0, 0),
                 ('d', 4, 'w', 'old', 'k', 'In a deleted project', 0, 0);",
        )
        .unwrap();
        let said = run_migrations(&mut conn, &MIGRATIONS[..20]).unwrap();
        assert_eq!(
            said,
            ["WRK-1 \"Tune\" follows its project \"PPO\"'s interest now"]
        );
        let own: Vec<(String, Option<String>)> = conn
            .prepare("SELECT id, interest_id FROM tasks ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let k = Some("k".to_owned());
        assert_eq!(
            own,
            [
                ("a".to_owned(), None),
                ("b".to_owned(), None),
                ("c".to_owned(), k.clone()),
                ("d".to_owned(), k)
            ]
        );
        let logged: i64 = conn
            .query_row(
                "SELECT count(*) FROM changes WHERE entity = 'task' AND entity_id = 'a'
                   AND field = 'interest_id' AND client_id = 'server'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(logged, 1, "devices hear of it");
    }

    #[test]
    fn notes_become_tasks_of_kind_note() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..18]).unwrap();
        conn.execute_batch(
            "INSERT INTO spaces (id, key, position, created_at, updated_at)
                 VALUES ('w', 'WRK', 'a', 0, 0), ('p', 'PER', 'b', 0, 0);
             INSERT INTO task_counters (space_id, last) VALUES ('p', 54);
             INSERT INTO projects (id, space_id, name, created_at, updated_at)
                 VALUES ('house', 'p', 'House', 0, 0);
             INSERT INTO interests (id, name, created_at, updated_at)
                 VALUES ('rl', 'RL', 0, 0), ('art', 'Art', 0, 0);
             INSERT INTO tasks (id, number, space_id, interest_id, title, created_at, updated_at)
                 VALUES ('t', 1, 'p', 'rl', 'Read', 0, 0);
             INSERT INTO notes (id, project_id, interest_id, text, url, done, pinned,
                                position, deleted, created_at, updated_at) VALUES
                 ('n1', 'house', NULL, 'Paint colours', '', 0, 0, 'a', 0, 5, 5),
                 ('n2', 'house', NULL, '', 'https://example.com/plan', 0, 1, 'b', 0, 6, 6),
                 ('n3', NULL, 'rl', 'Sutton and Barto', '', 1, 0, 'a', 0, 7, 7),
                 ('n4', NULL, 'art', 'Gone', '', 0, 0, 'a', 1, 8, 8),
                 ('n5', NULL, 'art', 'Shapes', '', 0, 0, 'a', 0, 9, 9);",
        )
        .unwrap();
        let said = run_migrations(&mut conn, &MIGRATIONS[..19]).unwrap();
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(
            said[0].starts_with("PER-55 todo \"https://example.com/plan\""),
            "{said:?}"
        );
        let rows: Vec<(String, String, String, String, i64, String)> = conn
            .prepare(
                "SELECT t.id, s.key || '-' || t.number, t.title, t.status, t.created_at,
                        t.position
                 FROM tasks t JOIN spaces s ON s.id = t.space_id
                 WHERE t.kind = 'note' ORDER BY s.key, t.number",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let short: Vec<_> = rows
            .iter()
            .map(|r| (r.1.as_str(), r.3.as_str(), r.4))
            .collect();
        // The pinned house note first; the RL note in RL's space and done;
        // the Art note, whose interest reaches no space, in the first space.
        assert_eq!(
            short,
            [
                ("PER-55", "todo", 6),
                ("PER-56", "todo", 5),
                ("PER-57", "done", 7),
                ("WRK-1", "todo", 9)
            ]
        );
        assert!(rows[0].5 < rows[1].5, "pinned first: {rows:?}");
        assert_eq!(rows[1].2, "Paint colours");
        // Devices hear of each new task through the change log.
        let logged: i64 = conn
            .query_row(
                "SELECT count(*) FROM changes WHERE entity = 'task' AND entity_id = 'note-n3'
                   AND field IN ('kind', 'title', 'status', 'interest_id', 'number')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(logged, 5);
    }

    #[test]
    fn old_notes_table_goes() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..20]).unwrap();
        conn.execute_batch(
            "INSERT INTO changes (entity, entity_id, field, value, hlc, client_id) VALUES
                 ('note', 'n1', 'text', '\"Paint\"', 'h1', 'mac'),
                 ('task', 't1', 'title', '\"Read\"', 'h2', 'mac');",
        )
        .unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..21]).unwrap();
        let tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'notes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        let left: Vec<String> = conn
            .prepare("SELECT entity FROM changes ORDER BY seq")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(left, ["task"]);
    }

    #[test]
    fn migrate_file_reports_the_versions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        assert!(migrate_file(&path).is_err(), "no file, no new database");
        let mut conn = Connection::open(&path).unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..17]).unwrap();
        drop(conn);
        let m = migrate_file(&path).unwrap();
        assert_eq!((m.from, m.to), (17, MIGRATIONS.len()));
        assert!(m.said.is_empty());
    }

    #[test]
    fn refuses_newer_database() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, TEST).unwrap();
        let err = run_migrations(&mut conn, &TEST[..1]).unwrap_err();
        assert!(err.to_string().contains("newer"));
    }

    #[test]
    fn file_database_uses_wal() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("slate.db")).unwrap();
        let mode: String = db
            .conn
            .lock()
            .unwrap()
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn real_migrations_apply() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), MIGRATIONS.len());
    }

    #[test]
    fn agent_changes_migration_only_adds_its_tables() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..35]).unwrap();
        conn.execute_batch(
            "INSERT INTO tasks (id, number, space_id, title, created_at, updated_at)
             VALUES ('a', 1, 'w', 'By claude', 5, 5), ('b', 2, 'w', 'By him', 5, 5);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author, agent)
             VALUES ('task', 'a', 'title', '\"By claude\"', 'h1', 'server', 'me', 'claude'),
                    ('task', 'b', 'title', '\"By him\"', 'h2', 'mac', 'me', NULL);",
        )
        .unwrap();
        let dump = |conn: &Connection| -> Vec<String> {
            ["tasks", "changes"]
                .iter()
                .flat_map(|t| {
                    let mut stmt = conn.prepare(&format!("SELECT * FROM {t}")).unwrap();
                    let n = stmt.column_count();
                    stmt.query_map([], |r| {
                        (0..n)
                            .map(|i| r.get_ref(i).map(|v| format!("{v:?}")))
                            .collect::<Result<Vec<_>, _>>()
                            .map(|v| v.join("|"))
                    })
                    .unwrap()
                    .map(Result::unwrap)
                    .collect::<Vec<_>>()
                })
                .collect()
        };
        let before = dump(&conn);
        assert_eq!(before.len(), 4);
        run_migrations(&mut conn, &MIGRATIONS[..36]).unwrap();
        assert_eq!(dump(&conn), before);
        // It counts from now on: nothing is made up for the time before.
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM agent_changes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn per_space_numbers_migration_keeps_issues() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..4]).unwrap();
        conn.execute_batch(
            "INSERT INTO issues (id, number, space_id, title, created_at, updated_at)
             VALUES ('a', 1, 'w', 'a', 0, 0), ('b', 2, 'p', 'b', 0, 0),
                    ('c', 3, 'w', 'c', 0, 0);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        let titles: i64 = conn
            .query_row("SELECT count(*) FROM tasks WHERE title != ''", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(titles, 3);
        let counters: Vec<(String, i64)> = conn
            .prepare("SELECT space_id, last FROM task_counters ORDER BY space_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(counters, [("p".to_string(), 2), ("w".to_string(), 3)]);
        // The same number in two spaces is fine now; twice in one is not.
        conn.execute(
            "INSERT INTO tasks (id, number, space_id, created_at, updated_at)
             VALUES ('d', 1, 'p', 0, 0)",
            [],
        )
        .unwrap();
        assert!(
            conn.execute(
                "INSERT INTO tasks (id, number, space_id, created_at, updated_at)
                 VALUES ('e', 1, 'p', 0, 0)",
                [],
            )
            .is_err()
        );
    }

    #[test]
    fn tasks_migration_keeps_every_row_and_change() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&mut conn, &MIGRATIONS[..11]).unwrap();
        conn.execute_batch(
            "INSERT INTO issues (id, number, space_id, parent_id, title, created_at, updated_at)
             VALUES ('a', 1, 'w', NULL, 'Parent', 0, 0), ('b', 2, 'w', 'a', 'Child', 0, 0);
             INSERT INTO issue_counters (space_id, last) VALUES ('w', 2);
             INSERT INTO checkitems (id, issue_id, text, created_at, updated_at)
             VALUES ('k', 'a', 'milk', 0, 0);
             INSERT INTO timeentries (id, issue_id, started_at, ended_at, created_at, updated_at)
             VALUES ('t', 'b', 1, 2, 0, 0);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id) VALUES
                ('issue', 'a', 'title', '\"Parent\"', 'h1', 'mac'),
                ('issue', 'b', 'parent_id', '\"a\"', 'h2', 'mac'),
                ('checkitem', 'k', 'issue_id', '\"a\"', 'h3', 'mac'),
                ('timeentry', 't', 'issue_id', '\"b\"', 'h4', 'mac'),
                ('space', 'w', 'name', '\"Work\"', 'h5', 'mac');",
        )
        .unwrap();
        let seqs = |conn: &Connection| -> Vec<i64> {
            conn.prepare("SELECT seq FROM changes ORDER BY seq")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let before = seqs(&conn);
        migrate(&mut conn).unwrap();
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM tasks"), 2);
        assert_eq!(
            count("SELECT count(*) FROM tasks WHERE id = 'b' AND parent_id = 'a'"),
            1
        );
        assert_eq!(
            count("SELECT last FROM task_counters WHERE space_id = 'w'"),
            2
        );
        assert_eq!(
            count("SELECT count(*) FROM checkitems WHERE task_id = 'a'"),
            1
        );
        assert_eq!(
            count("SELECT count(*) FROM timeentries WHERE task_id = 'b'"),
            1
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM changes WHERE entity = 'task' AND field NOT IN ('short_id', 'old_id')"
            ),
            2
        );
        assert_eq!(
            count("SELECT count(*) FROM changes WHERE field = 'task_id'"),
            2
        );
        assert_eq!(
            count("SELECT count(*) FROM changes WHERE entity = 'issue' OR field = 'issue_id'"),
            0
        );
        assert_eq!(
            seqs(&conn)[..before.len()],
            before,
            "seqs stay as they were"
        );
        // No table or index is still named after issues.
        assert_eq!(
            count("SELECT count(*) FROM sqlite_schema WHERE name LIKE '%issue%'"),
            0
        );
    }

    #[tokio::test]
    async fn call_runs_on_blocking_pool() {
        let db = Db::open_in_memory().unwrap();
        let one: i64 = db
            .call(|c| Ok(c.query_row("SELECT 1", [], |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(one, 1);
    }
}
