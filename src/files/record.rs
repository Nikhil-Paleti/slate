//! What the database keeps of a file: its name, type and size, never where
//! its bytes are.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::Incoming;
use crate::engine::LocalWriter;
use crate::model::{Entity, SETTINGS_ID};

/// A live file's record, or `None`.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        "SELECT id, name, mime, size, width, height, created_at
         FROM files WHERE id = ?1 AND deleted = 0",
        [id],
        |r| {
            let (id, name): (String, String) = (r.get(0)?, r.get(1)?);
            Ok(json!({
                "markdown": markdown(&id, &name),
                "id": id,
                "name": name,
                "mime": r.get::<_, String>(2)?,
                "size": r.get::<_, i64>(3)?,
                "width": r.get::<_, i64>(4)?,
                "height": r.get::<_, i64>(5)?,
                "created_at": r.get::<_, i64>(6)?,
            }))
        },
    )
    .optional()
}

/// Writes down a file whose bytes are kept, or brings back a removed one.
pub fn save_in(
    w: &mut LocalWriter<'_>,
    id: &str,
    name: &str,
    file: &Incoming,
) -> anyhow::Result<()> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    for (field, value) in [
        ("name", Value::from(name)),
        ("mime", file.picture.mime.into()),
        ("size", i64::try_from(file.size)?.into()),
        ("width", file.picture.width.into()),
        ("height", file.picture.height.into()),
        ("deleted", false.into()),
    ] {
        w.set_server(Entity::File, id, field, value)?;
    }
    // Its days out of use, if it had any, are over.
    w.tx()
        .execute("UPDATE files SET unused_since = NULL WHERE id = ?1", [id])?;
    Ok(())
}

/// The largest file he lets in, in bytes, or `None` for no limit.
pub fn limit(c: &Connection) -> rusqlite::Result<Option<u64>> {
    let mb: Option<i64> = c
        .query_row(
            "SELECT file_max_mb FROM settings WHERE id = ?1 AND deleted = 0",
            [SETTINGS_ID],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(mb.map(|mb| mb.unsigned_abs() * 1024 * 1024))
}

/// The Markdown that shows a file, with its name as the words, as the web
/// app writes it (web/src/lib/markdown.ts).
pub fn markdown(id: &str, name: &str) -> String {
    let bare = name.rsplit_once('.').map_or(name, |(bare, _)| bare);
    let words: String = bare
        .chars()
        .map(|c| if "[]-_".contains(c) { ' ' } else { c })
        .collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = if words.is_empty() { "Picture" } else { &words };
    format!("![{words}](slate-file:{id})")
}

/// The ids of the files a text shows.
pub fn shown_in(text: &str) -> impl Iterator<Item = &str> {
    text.split("(slate-file:")
        .skip(1)
        .filter_map(|rest| rest.split_once(')'))
        .map(|(id, _)| id)
        .filter(|id| crate::model::valid_id(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Author;
    use crate::files::Files;
    use crate::testutil::{OWNER, PNG, TestApp};
    use axum::http::Method;

    #[tokio::test]
    async fn only_the_server_writes_a_file_down() {
        let app = TestApp::new().await;
        let tmp = tempfile::tempdir().unwrap();
        let files = Files::in_folder(tmp.path()).unwrap();
        let body = futures_util::stream::iter([Ok::<_, ()>(PNG.into())]);
        let got = files.receive(body, None).await.unwrap();
        app.engine
            .write(Author::user(OWNER), move |w| {
                save_in(w, "f1", "Garden\n.png", &got)
            })
            .await
            .unwrap();
        let (_, pulled) = app.get("/api/v2/sync/pull?since=0").await;
        assert_eq!(pulled["changes"].as_array().unwrap().len(), 6);

        let hlc = format!("{:016x}-00000-mac", crate::hlc::wall_ms());
        for (id, field, value) in [
            ("f1", "deleted", json!(true)),
            ("f1", "name", json!("x")),
            ("f2", "deleted", json!(false)),
        ] {
            let change =
                json!({"entity": "file", "id": id, "field": field, "value": value, "hlc": hlc});
            let push = json!({"client_id": "mac", "changes": [change]});
            let (_, out) = app
                .request(Method::POST, "/api/v2/sync/push", Some(push))
                .await;
            assert_eq!(out["results"][0]["code"], "read_only", "{out}");
        }
        let (one, two) = app
            .engine
            .db
            .call(|c| Ok((read(c, "f1")?, read(c, "f2")?)))
            .await
            .unwrap();
        let one = one.unwrap();
        assert_eq!(one["name"], "Garden.png");
        assert_eq!(one["markdown"], "![Garden](slate-file:f1)");
        assert_eq!(
            (&one["mime"], &one["size"], &one["width"], &one["height"]),
            (&json!("image/png"), &json!(29), &json!(3), &json!(2))
        );
        assert!(two.is_none());
    }

    #[test]
    fn writes_and_finds_a_picture_in_text() {
        let one = markdown("0198-a", "garden-gate_old.png");
        assert_eq!(one, "![garden gate old](slate-file:0198-a)");
        assert_eq!(
            markdown("b", "a [new].v2.png"),
            "![a new .v2](slate-file:b)"
        );
        assert_eq!(markdown("b", ""), "![Picture](slate-file:b)");
        let text = format!(
            "{one} then\n{}(slate-file:../x) slate-file:c",
            markdown("b", "")
        );
        assert_eq!(shown_in(&text).collect::<Vec<_>>(), ["0198-a", "b"]);
    }
}
