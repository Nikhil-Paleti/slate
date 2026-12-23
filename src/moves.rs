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
}
