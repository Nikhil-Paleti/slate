//! Full-text search over tasks (notes too) and projects, archived work
//! included. The index lives in migration 31: triggers keep it in step with
//! every write, so nothing here writes to it.

#[cfg(test)]
mod tests {
    use crate::engine::Author;
    use crate::model::Entity;
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    async fn set(app: &TestApp, entity: Entity, id: &str, fields: Value) {
        let id = id.to_owned();
        app.engine
            .write(Author::user("me"), move |w| {
                for (f, v) in fields.as_object().unwrap() {
                    w.set(entity, &id, f, v.clone())?;
                }
                Ok(())
            })
            .await
            .unwrap();
    }

    /// Kind and id of every row the index matches, in id order.
    async fn matches(app: &TestApp, query: &str) -> Vec<(String, String)> {
        let query = query.to_owned();
        app.engine
            .db
            .call(move |c| {
                Ok(c.prepare(
                    "SELECT s.kind, s.id FROM search JOIN search_ids s ON s.n = search.rowid
                     WHERE search MATCH ?1 ORDER BY s.kind, s.id",
                )?
                .query_map([query], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?)
            })
            .await
            .unwrap()
    }

    fn hit(kind: &str, id: &str) -> (String, String) {
        (kind.to_owned(), id.to_owned())
    }

    #[tokio::test]
    async fn the_index_follows_every_write() {
        let app = TestApp::new().await;
        set(
            &app,
            Entity::Space,
            "p",
            json!({"name": "Personal", "key": "PER"}),
        )
        .await;
        set(
            &app,
            Entity::Project,
            "k",
            json!({"space_id": "p", "name": "Kernels", "description": "Learn CUDA tiling"}),
        )
        .await;
        set(
            &app,
            Entity::Task,
            "t",
            json!({"space_id": "p", "title": "Write a matmul", "description": "Use shared memory"}),
        )
        .await;
        set(
            &app,
            Entity::CheckItem,
            "c",
            json!({"task_id": "t", "text": "Profile with Nsight"}),
        )
        .await;
        set(&app, Entity::TimeEntry, "e", json!({"task_id": "t", "started_at": 1_800_000_000_000_i64, "ended_at": 1_800_000_060_000_i64, "note": "bank conflicts"})).await;

        assert_eq!(matches(&app, "matmul").await, [hit("task", "t")]);
        assert_eq!(
            matches(&app, "nsight").await,
            [hit("task", "t")],
            "checklist"
        );
        assert_eq!(
            matches(&app, "conflicts").await,
            [hit("task", "t")],
            "time note"
        );
        assert_eq!(matches(&app, "cuda").await, [hit("project", "k")]);
        assert_eq!(
            matches(&app, "til*").await,
            [hit("project", "k")],
            "word starts"
        );

        set(&app, Entity::Task, "t", json!({"title": "Write a GEMM"})).await;
        assert_eq!(matches(&app, "matmul").await, []);
        assert_eq!(matches(&app, "gemm").await, [hit("task", "t")]);
        set(&app, Entity::CheckItem, "c", json!({"deleted": true})).await;
        assert_eq!(matches(&app, "nsight").await, []);
        set(&app, Entity::Task, "t", json!({"deleted": true})).await;
        assert_eq!(matches(&app, "gemm").await, []);
        set(&app, Entity::Task, "t", json!({"deleted": false})).await;
        assert_eq!(matches(&app, "gemm").await, [hit("task", "t")]);
        // Archive leaves it findable.
        set(
            &app,
            Entity::Task,
            "t",
            json!({"archived_at": 1_800_000_000_000_i64}),
        )
        .await;
        assert_eq!(matches(&app, "gemm").await, [hit("task", "t")]);
    }

    #[test]
    fn migrating_indexes_what_is_there() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let c = db.into_connection();
        let n: i64 = c
            .query_row("SELECT count(*) FROM search", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "an empty database has an empty index");
    }
}
