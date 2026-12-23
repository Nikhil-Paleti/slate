//! Schema migrations that say what they changed, for `slate migrate` to
//! print before an upgrade. Each one's work is its SQL file; the code here
//! only reads what it did.

use rusqlite::Transaction;

/// Migration 41: timers that still run stop at the upgrade.
pub fn end_timers(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    let running: Vec<(String, String)> = tx
        .prepare(
            "SELECT e.id, coalesce(t.title, '') FROM timeentries e
             LEFT JOIN tasks t ON t.id = e.task_id
             WHERE e.ended_at IS NULL AND e.started_at IS NOT NULL AND e.deleted = 0
             ORDER BY e.started_at, e.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    tx.execute_batch(include_str!("../migrations/041_end_timers.sql"))?;
    let mut said = Vec::with_capacity(running.len());
    for (id, title) in running {
        let minutes: i64 = tx.query_row(
            "SELECT (ended_at - started_at) / 60000 FROM timeentries WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )?;
        said.push(format!(
            "the timer on {title:?} stopped at {minutes} minutes; fix it on the task if that's wrong"
        ));
    }
    Ok(said)
}

/// Migration 42: every task gets a random id, and keeps the ones it had.
pub fn task_ids(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    let (tables, log) = include_str!("../migrations/042_task_ids.sql")
        .split_once("-- short ids --")
        .expect("the file is in two parts");
    tx.execute_batch(tables)?;
    let given = crate::ids::give_all(tx)?;
    tx.execute_batch(log)?;
    let old: i64 = tx.query_row("SELECT count(*) FROM old_ids", [], |r| r.get(0))?;
    Ok(match given {
        0 => Vec::new(),
        _ => vec![format!(
            "{given} tasks and notes got a random id; their {old} old ids still find them"
        )],
    })
}

/// Migration 45: a note is a task with no status, and one ticked off is an
/// archived one.
pub fn notes(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    let ticked: i64 = tx.query_row(
        "SELECT count(*) FROM tasks WHERE kind = 'note' AND deleted = 0
           AND status IN ('done', 'canceled') AND archived_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    tx.execute_batch(include_str!("../migrations/045_notes.sql"))?;
    Ok(match ticked {
        0 => Vec::new(),
        1 => vec!["1 note that was ticked off is in the archive now".into()],
        n => vec![format!(
            "{n} notes that were ticked off are in the archive now"
        )],
    })
}

#[cfg(test)]
mod tests {
    use crate::db::migrate_to;
    use rusqlite::Connection;

    #[test]
    fn running_timers_stop_and_an_offline_stop_still_wins() {
        let mut c = Connection::open_in_memory().unwrap();
        migrate_to(&mut c, 40).unwrap();
        c.execute_batch(
            "INSERT INTO tasks (id, title, created_at, updated_at) VALUES ('t', 'Tune', 0, 0);
             INSERT INTO timeentries (id, task_id, started_at, ended_at, created_at, updated_at) VALUES
                 ('run', 't', 1000, NULL, 0, 0), ('null', 't', 2000, NULL, 0, 0),
                 ('ahead', 't', 99999999999999, NULL, 0, 0), ('past', 't', 1000, 61000, 0, 0),
                 ('half', 't', NULL, NULL, 0, 0);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id) VALUES
                 ('timeentry', 'null', 'ended_at', 'null', '0000000000002000-00000-mac', 'mac'),
                 ('timeentry', 'past', 'ended_at', '61000', '0000000000061000-00000-mac', 'mac');",
        )
        .unwrap();
        let said = migrate_to(&mut c, 41).unwrap();
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(
            said[0].starts_with("the timer on \"Tune\" stopped at "),
            "{said:?}"
        );
        let ended = |id: &str| -> Option<i64> {
            c.query_row(
                "SELECT ended_at FROM timeentries WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert!(ended("run").unwrap() > 1_700_000_000_000);
        assert_eq!(
            ended("ahead"),
            Some(99_999_999_999_999),
            "never before its start"
        );
        assert_eq!(ended("past"), Some(61_000));
        assert_eq!(ended("half"), None, "its start may still be on its way");
        let logged = |id: &str| -> (i64, String) {
            c.query_row(
                "SELECT value, hlc FROM changes WHERE entity_id = ?1 AND field = 'ended_at'",
                [id],
                |r| Ok((r.get::<_, String>(0)?.parse().unwrap(), r.get(1)?)),
            )
            .unwrap()
        };
        assert_eq!(
            logged("run"),
            (
                ended("run").unwrap(),
                "0000000000000000-00000-server".into()
            ),
            "the oldest clock, so a stop made offline still wins"
        );
        assert_eq!(
            logged("null"),
            (ended("null").unwrap(), "0000000000002000-00000-mac".into()),
            "the clock it had"
        );
    }

    /// Every id a task ever had still finds it, a live space's before a
    /// deleted one's, and a write from a device wins over what the move made.
    #[test]
    fn tasks_get_random_ids_and_keep_their_old_ones() {
        let mut c = Connection::open_in_memory().unwrap();
        migrate_to(&mut c, 41).unwrap();
        c.execute_batch(
            "INSERT INTO spaces (id, name, key, deleted, created_at, updated_at) VALUES
                 ('gone', 'Old work', 'WRK', 1, 0, 0), ('w', 'Work', 'WRK', 0, 0, 0),
                 ('p', 'Personal', 'PER', 0, 0, 0);
             INSERT INTO tasks (id, title, space_id, number, kind, deleted, created_at, updated_at) VALUES
                 ('old1', 'Gone', 'gone', 1, 'task', 0, 0, 0), ('old2', 'Gone too', 'gone', 2, 'task', 0, 0, 0),
                 ('w1', 'Plan', 'w', 1, 'task', 0, 0, 0), ('p12', 'Moved', 'p', 12, 'task', 0, 0, 0),
                 ('note', 'Idea', 'p', 13, 'note', 0, 0, 0), ('del', 'Deleted', 'p', 14, 'task', 1, 0, 0),
                 ('bare', 'No space yet', NULL, NULL, 'task', 0, 0, 0);
             INSERT INTO task_former_ids (space_id, number, task_id) VALUES ('w', 5, 'p12');",
        )
        .unwrap();
        let said = migrate_to(&mut c, 42).unwrap();
        assert_eq!(
            said,
            ["7 tasks and notes got a random id; their 6 old ids still find them"]
        );
        for (given, task) in [
            ("WRK-1", Some("w1")),
            ("wrk-2", Some("old2")),
            ("WRK-5", Some("p12")),
            (" per-12 ", Some("p12")),
            ("PER-13", Some("note")),
            ("PER-14", Some("del")),
            ("PER-1", None),
            ("old1", Some("old1")),
        ] {
            assert_eq!(
                crate::ids::find(&c, given).unwrap().as_deref(),
                task,
                "{given}"
            );
        }
        let all = |sql: &str| -> Vec<(String, Option<String>, Option<String>)> {
            c.prepare(sql)
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let tasks = all("SELECT id, short_id, old_id FROM tasks ORDER BY id");
        for (id, short, old) in &tasks {
            let short = short.as_deref().unwrap();
            assert_eq!(slate_core::short_id::read(short).as_deref(), Some(short));
            let want = match id.as_str() {
                "old2" => Some("WRK-2"),
                "w1" => Some("WRK-1"),
                "p12" => Some("PER-12"),
                "note" => Some("PER-13"),
                "del" => Some("PER-14"),
                // Its WRK-1 is the live space's now.
                _ => None,
            };
            assert_eq!(old.as_deref(), want, "{id}");
        }
        let logged = all(
            "SELECT entity_id, max(json_extract(value, '$')) FILTER (WHERE field = 'short_id'),
                    max(json_extract(value, '$')) FILTER (WHERE field = 'old_id')
             FROM changes WHERE entity = 'task' AND hlc = '0000000000000000-00000-server'
             GROUP BY entity_id ORDER BY entity_id",
        );
        assert_eq!(logged, tasks, "devices learn both through sync");
    }

    /// Migration 45: notes lose their status, ticked-off ones go to the
    /// archive, and each change keeps its clock.
    #[test]
    fn notes_have_no_status() {
        let mut c = Connection::open_in_memory().unwrap();
        migrate_to(&mut c, 44).unwrap();
        c.execute_batch(
            r#"INSERT INTO tasks (id, title, status, kind, closed_at, completed_at, archived_at, created_at, updated_at) VALUES
                ('task', 'Work', 'done', 'task', 70, 70, NULL, 0, 0),
                ('bare', 'Never said', 'todo', 'task', NULL, NULL, NULL, 0, 0),
                ('note', 'A link', 'todo', 'note', NULL, NULL, NULL, 0, 0),
                ('tick', 'Read', 'done', 'note', 50, 50, NULL, 0, 0),
                ('kept', 'Read and put away', 'canceled', 'note', 50, NULL, 60, 0, 0);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author, agent) VALUES
                ('task', 'task', 'status', '"done"', '5', 'mac', 'me', NULL),
                ('task', 'task', 'kind', '"task"', '2', 'mac', 'me', NULL),
                ('task', 'note', 'status', '"todo"', '3', 'mac', 'me', NULL),
                ('task', 'note', 'kind', '"note"', '4', 'mac', 'me', 'claude'),
                ('task', 'tick', 'status', '"done"', '9', 'mac', 'me', NULL),
                ('task', 'tick', 'kind', '"note"', '2', 'mac', 'me', NULL),
                ('task', 'kept', 'archived_at', '60', '8', 'mac', 'me', NULL);
             INSERT INTO agent_changes (task_id, field, old, value, agent, hlc, at) VALUES
                ('note', 'kind', '"task"', '"note"', 'claude', '4', 4);"#,
        )
        .unwrap();
        let said = migrate_to(&mut c, 45).unwrap();
        assert_eq!(said, ["1 note that was ticked off is in the archive now"]);
        let all = |sql: &str| -> Vec<String> {
            c.prepare(sql)
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(
            all("SELECT json_array(id, status, closed_at, archived_at) FROM tasks ORDER BY id"),
            [
                r#"["bare","todo",null,null]"#,
                r#"["kept",null,null,60]"#,
                r#"["note",null,null,null]"#,
                r#"["task","done",70,null]"#,
                r#"["tick",null,null,50]"#,
            ]
        );
        let none = "0000000000000000-00000-server";
        assert_eq!(
            all("SELECT entity_id || ' ' || field || ' ' || value || ' ' || hlc || coalesce(' ' || agent, '')
                 FROM changes ORDER BY entity_id, field"),
            [
                format!("bare status \"todo\" {none}"),
                "kept archived_at 60 8".to_owned(),
                format!("kept status null {none}"),
                "note status null 4 claude".to_owned(),
                "task status \"done\" 5".to_owned(),
                format!("tick archived_at 50 {none}"),
                "tick status null 2".to_owned(),
            ]
        );
        assert_eq!(
            all("SELECT field || ' ' || value || ' ' || settled FROM agent_changes"),
            ["status null changed"]
        );
    }
}
