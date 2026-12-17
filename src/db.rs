//! SQLite storage: opening the database, pragmas and schema migrations.
//!
//! slate keeps one connection behind a mutex. It's a single-user server and
//! SQLite answers in microseconds, so a pool would only add moving parts.
//! Blocking work runs on tokio's blocking pool through [`Db::call`].

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, bail};
use rusqlite::Connection;

/// Schema migrations, applied in order. Index `i` moves the database from
/// `user_version = i` to `i + 1`. Never edit a migration that has shipped;
/// add a new one.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_spaces_labels.sql"),
    include_str!("../migrations/002_projects.sql"),
    include_str!("../migrations/003_issues.sql"),
    include_str!("../migrations/004_changes.sql"),
    include_str!("../migrations/005_per_space_numbers.sql"),
    include_str!("../migrations/006_change_authors.sql"),
    include_str!("../migrations/007_habits.sql"),
    include_str!("../migrations/008_checklists.sql"),
    include_str!("../migrations/009_time_entries.sql"),
    include_str!("../migrations/010_log_gaps.sql"),
    include_str!("../migrations/011_habit_look.sql"),
    include_str!("../migrations/012_tasks.sql"),
    include_str!("../migrations/013_interests.sql"),
    include_str!("../migrations/014_estimates.sql"),
    include_str!("../migrations/015_budgets.sql"),
    include_str!("../migrations/016_former_ids.sql"),
    include_str!("../migrations/017_notes.sql"),
    include_str!("../migrations/018_task_kind.sql"),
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

/// Current schema version stored in the database.
pub fn schema_version(conn: &Connection) -> rusqlite::Result<usize> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

fn migrate(conn: &mut Connection) -> anyhow::Result<()> {
    run_migrations(conn, MIGRATIONS)
}

fn run_migrations(conn: &mut Connection, migrations: &[&str]) -> anyhow::Result<()> {
    let current = schema_version(conn)?;
    if current > migrations.len() {
        bail!(
            "database schema is version {current}, newer than this slate binary knows ({}); \
             upgrade slate",
            migrations.len()
        );
    }
    for (i, sql) in migrations.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)
            .with_context(|| format!("applying migration {}", i + 1))?;
        tx.pragma_update(None, "user_version", i + 1)?;
        tx.commit()?;
        tracing::info!(version = i + 1, "applied migration");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST: &[&str] = &["CREATE TABLE a (x INTEGER);", "CREATE TABLE b (y INTEGER);"];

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
        let bad = &["CREATE TABLE a (x INTEGER);", "CREATE TABLE c (; nope"];
        assert!(run_migrations(&mut conn, bad).is_err());
        assert_eq!(schema_version(&conn).unwrap(), 1);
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
            count("SELECT count(*) FROM changes WHERE entity = 'task'"),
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
        assert_eq!(seqs(&conn), before, "seqs stay as they were");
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
