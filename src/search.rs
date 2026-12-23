//! Full-text search over tasks (notes too) and topics, archived work
//! included. The index lives in migration 31: triggers keep it in step with
//! every write, so nothing here writes to it.
//!
//! Every word must match; the start of a word counts ("kern" finds
//! "kernel"), and words in double quotes match as a phrase.

use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

use crate::archive::Show;
use crate::model;

/// Most results one search returns.
pub const MAX_RESULTS: i64 = 500;
/// Results when no limit is given.
pub const DEFAULT_RESULTS: i64 = 50;

/// The index's columns, in order, as a result names them.
const FIELDS: [&str; 4] = ["title", "description", "checklist", "notes"];

/// What to search for and where.
#[derive(Debug, Default, Clone)]
pub struct Query {
    pub q: String,
    /// Only work in these spaces (an agent limited to them).
    pub only: Option<Vec<String>>,
    pub topic: Option<String>,
    /// Work of this space: a task in a topic counts for the topic's.
    pub space: Option<String>,
    /// `task`, `note`, `topic`, or None for all three.
    pub kind: Option<String>,
    /// Statuses, any of them.
    pub status: Vec<String>,
    /// `[from, to)` in Unix ms, on when work closed, or was made if open.
    pub between: Option<(i64, i64)>,
    pub archived: Option<Show>,
    pub limit: Option<i64>,
}

/// Turns what he typed into an FTS5 query: each word becomes a quoted
/// prefix, each quoted phrase stays a phrase, and all must match. None
/// when there's nothing to search for.
pub fn fts_query(typed: &str) -> Option<String> {
    let mut terms = Vec::new();
    for (n, part) in typed.split('"').enumerate() {
        if n % 2 == 1 {
            let phrase = words(part).join(" ");
            if !phrase.is_empty() {
                terms.push(format!("\"{phrase}\""));
            }
        } else {
            terms.extend(words(part).into_iter().map(|w| format!("\"{w}\"*")));
        }
    }
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// The words in `s`: runs of letters and digits, as the index splits them.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Runs a search: live work first, then archived, each best match first.
pub fn run(c: &Connection, q: &Query) -> Result<Vec<Value>, String> {
    let Some(fts) = fts_query(&q.q) else {
        return Err("q needs at least one word".into());
    };
    let kind = q.kind.as_deref();
    if let Some(k) = kind {
        if !["task", "note", "topic"].contains(&k) {
            return Err(format!("unknown kind {k:?}; use task, note or topic"));
        }
    }
    for s in &q.status {
        if !model::TASK_STATUSES.contains(&s.as_str())
            && !model::TOPIC_STATUSES.contains(&s.as_str())
        {
            return Err(format!("unknown status {s:?}"));
        }
    }
    let show = q.archived.unwrap_or(Show::All);
    let limit = q.limit.unwrap_or(DEFAULT_RESULTS).clamp(1, MAX_RESULTS);
    let mut found: Vec<(bool, f64, Value)> = Vec::new();
    if kind != Some("topic") {
        found.extend(tasks(c, q, &fts, show).map_err(|e| e.to_string())?);
    }
    if kind.is_none() || kind == Some("topic") {
        found.extend(topics(c, q, &fts, show).map_err(|e| e.to_string())?);
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    Ok(found
        .into_iter()
        .take(limit as usize)
        .map(|(_, _, v)| v)
        .collect())
}

/// A snippet without the pictures in it: `![Kitchen](slate-file:ID)` shows
/// as Kitchen. One can be cut off at either end of the snippet.
fn without_pictures(snippet: &str) -> String {
    const LINK: &str = "](slate-file:";
    let mut out = String::new();
    // The end of one that starts before the snippet.
    let mut rest = match snippet.strip_prefix('…').map(|s| (s, s.find(')'))) {
        Some((s, Some(end)))
            if !s[..end].contains(|c: char| c.is_whitespace() || c == '(')
                && s[..end].contains(|c: char| c.is_ascii_digit()) =>
        {
            out.push('…');
            &s[end + 1..]
        }
        _ => snippet,
    };
    while let Some(at) = rest.find(LINK) {
        let words = &rest[..at];
        match words.rfind("![") {
            Some(from) => {
                out.push_str(&words[..from]);
                out.push_str(&words[from + 2..]);
            }
            None => out.push_str(words),
        }
        let after = &rest[at + LINK.len()..];
        rest = after.find(')').map_or("", |end| &after[end + 1..]);
        if rest.is_empty() && snippet.ends_with('…') {
            out.push('…');
        }
    }
    out.push_str(rest);
    out
}

/// The snippet and matched fields, as SQL columns over the matched row.
fn hit_columns() -> String {
    let mut cols = vec![
        "bm25(search, 10.0, 3.0, 2.0, 1.0)".to_owned(),
        "snippet(search, -1, '**', '**', '…', 16)".to_owned(),
    ];
    for n in 0..FIELDS.len() {
        cols.push(format!(
            "instr(snippet(search, {n}, char(1), char(2), '', 1), char(1)) > 0"
        ));
    }
    cols.join(", ")
}

fn matched(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Vec<&'static str>> {
    let mut out = Vec::new();
    for (n, name) in FIELDS.iter().enumerate() {
        if r.get::<_, bool>(first + n)? {
            out.push(*name);
        }
    }
    Ok(out)
}

struct Where {
    sql: String,
    args: Vec<Sql>,
}

impl Where {
    fn new(fts: &str) -> Self {
        Where {
            sql: String::new(),
            args: vec![Sql::Text(fts.to_owned())],
        }
    }

    fn add(&mut self, clause: &str, v: Sql) {
        self.args.push(v);
        self.sql
            .push_str(&clause.replace('?', &format!("?{}", self.args.len())));
    }

    fn any(&mut self, column: &str, values: &[String]) {
        self.sql.push_str(&format!(" AND {column} IN (''"));
        for v in values {
            self.add(",?", Sql::Text(v.clone()));
        }
        self.sql.push(')');
    }
}

fn tasks(
    c: &Connection,
    q: &Query,
    fts: &str,
    show: Show,
) -> rusqlite::Result<Vec<(bool, f64, Value)>> {
    let archived = crate::archive::task_sql("i");
    let mut w = Where::new(fts);
    w.sql.push_str(&show.clause(&archived));
    match q.kind.as_deref() {
        Some("task") => w.sql.push_str(" AND i.status IS NOT NULL"),
        Some("note") => w.sql.push_str(" AND i.status IS NULL"),
        _ => {}
    }
    if let Some(only) = &q.only {
        w.add(
            &format!(" AND {}", crate::space_items::task_in_any("i", "?")),
            Sql::Text(json!(only).to_string()),
        );
    }
    if let Some(topic) = &q.topic {
        w.add(" AND i.topic_id = ?", Sql::Text(topic.clone()));
    }
    if let Some(space) = &q.space {
        w.add(
            &format!(" AND {}", crate::space_items::task_in("i", "?")),
            Sql::Text(space.clone()),
        );
    }
    if !q.status.is_empty() {
        w.any("i.status", &q.status);
    }
    if let Some((from, to)) = q.between {
        w.add(
            " AND coalesce(i.closed_at, i.created_at) >= ?",
            Sql::Integer(from),
        );
        w.add(
            " AND coalesce(i.closed_at, i.created_at) < ?",
            Sql::Integer(to),
        );
    }
    let sql = format!(
        "SELECT s.id, {archived}, {hits}
         FROM search JOIN search_ids s ON s.n = search.rowid AND s.kind = 'task'
         JOIN tasks i ON i.id = s.id AND i.deleted = 0
         WHERE search MATCH ?1{}",
        w.sql,
        hits = hit_columns(),
    );
    let rows: Vec<(String, bool, f64, String, Vec<&str>)> = c
        .prepare(&sql)?
        .query_map(rusqlite::params_from_iter(w.args), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, matched(r, 4)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, archived, rank, snippet, matched) in rows {
        if let Some(task) = crate::rest::tasks::read(c, &id)? {
            let kind = match task["status"].is_null() {
                true => "note",
                false => "task",
            };
            out.push((
                archived,
                rank,
                json!({"kind": kind, "task": task, "matched": matched, "snippet": without_pictures(&snippet)}),
            ));
        }
    }
    Ok(out)
}

fn topics(
    c: &Connection,
    q: &Query,
    fts: &str,
    show: Show,
) -> rusqlite::Result<Vec<(bool, f64, Value)>> {
    let archived = crate::archive::topic_sql("p");
    let mut w = Where::new(fts);
    w.sql.push_str(&show.clause(&archived));
    if let Some(only) = &q.only {
        w.add(
            &format!(" AND {}", crate::space_items::topic_in_any("p", "?")),
            Sql::Text(json!(only).to_string()),
        );
    }
    if let Some(topic) = &q.topic {
        w.add(" AND p.id = ?", Sql::Text(topic.clone()));
    }
    if let Some(space) = &q.space {
        w.add(
            &format!(" AND {}", crate::space_items::topic_in("p", "?")),
            Sql::Text(space.clone()),
        );
    }
    if !q.status.is_empty() {
        w.any("p.status", &q.status);
    }
    if let Some((from, to)) = q.between {
        w.add(
            " AND coalesce(p.closed_at, p.created_at) >= ?",
            Sql::Integer(from),
        );
        w.add(
            " AND coalesce(p.closed_at, p.created_at) < ?",
            Sql::Integer(to),
        );
    }
    let sql = format!(
        "SELECT s.id, {archived}, {hits}
         FROM search JOIN search_ids s ON s.n = search.rowid AND s.kind = 'topic'
         JOIN topics p ON p.id = s.id AND p.deleted = 0
         WHERE search MATCH ?1{}",
        w.sql,
        hits = hit_columns(),
    );
    let rows: Vec<(String, bool, f64, String, Vec<&str>)> = c
        .prepare(&sql)?
        .query_map(rusqlite::params_from_iter(w.args), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, matched(r, 4)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, archived, rank, snippet, matched) in rows {
        if let Some(topic) = crate::rest::topics::read(c, &id)? {
            let matched: Vec<&str> = matched
                .into_iter()
                .map(|f| if f == "title" { "name" } else { f })
                .collect();
            out.push((
                archived,
                rank,
                json!({"kind": "topic", "topic": topic, "matched": matched, "snippet": without_pictures(&snippet)}),
            ));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::engine::Author;
    use crate::model::Entity;
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[test]
    fn a_snippet_leaves_pictures_out() {
        let id = "slate-file:0198c1aa-0000-7000-8000-00000000abcd";
        for (snippet, want) in [
            (
                format!("Sand ![Kitchen **sink**]({id}) then paint"),
                "Sand Kitchen **sink** then paint",
            ),
            (format!("![a]({id}) and ![b]({id})"), "a and b"),
            (format!("Sand ![Kitchen]({}…", &id[..24]), "Sand Kitchen…"),
            (
                "…8000-00000000abcd) then **paint**".into(),
                "… then **paint**",
            ),
            ("…see it) then **paint**".into(), "…see it) then **paint**"),
            ("no pictures (at all)".into(), "no pictures (at all)"),
        ] {
            assert_eq!(super::without_pictures(&snippet), want, "{snippet}");
        }
    }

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
        set(&app, Entity::Space, "p", json!({"name": "Personal"})).await;
        set(
            &app,
            Entity::Topic,
            "k",
            json!({"name": "Kernels", "description": "Learn CUDA tiling"}),
        )
        .await;
        set(
            &app,
            Entity::Task,
            "t",
            json!({"title": "Write a matmul", "description": "Use shared memory"}),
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
        assert_eq!(matches(&app, "cuda").await, [hit("topic", "k")]);
        assert_eq!(
            matches(&app, "til*").await,
            [hit("topic", "k")],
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
    fn typed_words_become_prefixes_and_phrases() {
        use super::fts_query;
        assert_eq!(
            fts_query("kern tile").as_deref(),
            Some("\"kern\"* \"tile\"*")
        );
        assert_eq!(
            fts_query("ppo \"clip ratio\"").as_deref(),
            Some("\"ppo\"* \"clip ratio\"")
        );
        assert_eq!(
            fts_query("C++ (rust) AND").as_deref(),
            Some("\"C\"* \"rust\"* \"AND\"*")
        );
        assert_eq!(fts_query("  \"\" -- "), None);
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
