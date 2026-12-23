//! Names for ids. Agents talk in names (the Kernels space, the "bug" label,
//! the Launch topic, 7k3m9x2q); the database keeps ids. This loads the small
//! tables once per call so both directions are a lookup.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{Value, json};

use super::tools::ToolError;
use crate::resolve::{Pick, either, exact, pick};

#[derive(Debug)]
pub struct Space {
    pub id: String,
    pub name: String,
}

#[derive(Debug)]
pub struct Label {
    pub id: String,
    pub name: String,
}

#[derive(Debug)]
pub struct Topic {
    pub id: String,
    pub name: String,
    /// Archived itself or with its spaces: still named, left out of the
    /// overview.
    pub archived: bool,
}

/// Every live space, label and topic the caller may see.
pub struct Names {
    pub spaces: Vec<Space>,
    pub labels: Vec<Label>,
    pub topics: Vec<Topic>,
    space_name: HashMap<String, String>,
    label_name: HashMap<String, String>,
    topic_name: HashMap<String, String>,
    /// Limited to the spaces in `spaces` (see [`super::AgentSpaces`]).
    pub limited: bool,
}

/// The ids of the spaces that `only` names, or None when that's everything:
/// each is a space's name, or the key an old space had (PER), which stands
/// for what that space became. One that fits nothing gives nothing.
fn allowed(
    c: &Connection,
    spaces: &[Space],
    only: &[String],
) -> rusqlite::Result<Option<Vec<String>>> {
    let mut ids = Vec::new();
    for given in only {
        let given = given.trim();
        let named = spaces
            .iter()
            .find(|a| a.name.trim().to_lowercase() == given.to_lowercase());
        if let Some(a) = named {
            ids.push(a.id.clone());
            continue;
        }
        // Null: it was the only space, so it held everything.
        let was: Vec<Option<String>> = c
            .prepare_cached("SELECT space_id FROM retired_spaces WHERE key = upper(?1)")?
            .query_map([given], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if was.contains(&None) {
            return Ok(None);
        }
        ids.extend(was.into_iter().flatten());
    }
    Ok(Some(ids))
}

impl Names {
    /// Loads what the caller may see: everything, or only the spaces in
    /// `only` with their topics. Labels are everyone's.
    pub fn load(c: &Connection, only: Option<&[String]>) -> rusqlite::Result<Self> {
        let mut spaces: Vec<Space> = c
            .prepare_cached(
                "SELECT id, name FROM spaces WHERE deleted = 0 ORDER BY position, created_at",
            )?
            .query_map([], |r| {
                Ok(Space {
                    id: r.get(0)?,
                    name: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let ids = match only {
            Some(only) => allowed(c, &spaces, only)?,
            None => None,
        };
        if let Some(ids) = &ids {
            spaces.retain(|a| ids.contains(&a.id));
        }
        let labels: Vec<Label> = c
            .prepare_cached("SELECT id, name FROM labels WHERE deleted = 0 ORDER BY name")?
            .query_map([], |r| {
                Ok(Label {
                    id: r.get(0)?,
                    name: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mine: Vec<&str> = spaces.iter().map(|a| a.id.as_str()).collect();
        let topics: Vec<Topic> = c
            .prepare_cached(&format!(
                "SELECT id, name, {} FROM topics p WHERE deleted = 0 AND (?1 IS NULL OR {})
                 ORDER BY position, created_at",
                crate::archive::topic_sql("p"),
                crate::space_items::topic_in_any("p", "?1")
            ))?
            .query_map([ids.as_ref().map(|_| json!(mine).to_string())], |r| {
                Ok(Topic {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    archived: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(Names {
            limited: ids.is_some(),
            space_name: spaces
                .iter()
                .map(|a| (a.id.clone(), a.name.clone()))
                .collect(),
            label_name: labels
                .iter()
                .map(|l| (l.id.clone(), l.name.clone()))
                .collect(),
            topic_name: topics
                .iter()
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect(),
            spaces,
            labels,
            topics,
        })
    }

    /// Whether the caller may see work in these spaces (a list of ids).
    pub fn sees(&self, spaces: &Value) -> bool {
        !self.limited
            || spaces
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|a| self.space_name.contains_key(a))
    }

    /// A task by any of its ids, if the caller may see it.
    pub fn find_task(&self, c: &Connection, given: &str) -> rusqlite::Result<Option<Value>> {
        let found = crate::rest::tasks::read(c, given.trim())?;
        let mut found = found.filter(|i| self.sees(&i["spaces"]));
        if let Some(task) = &mut found {
            self.count_seen(c, task)?;
        }
        Ok(found)
    }

    /// Takes subtasks the caller can't see, and their time, out of a task's
    /// counts: one can sit in spaces of its own.
    pub fn count_seen(&self, c: &Connection, task: &mut Value) -> rusqlite::Result<()> {
        if !self.limited || task["subtasks"]["total"] == 0 {
            return Ok(());
        }
        let mut stmt = c.prepare_cached(&format!(
            "SELECT {}, coalesce(k.status = 'done', 0), {} FROM tasks k
             WHERE k.parent_id = ?1 AND k.deleted = 0",
            crate::space_items::task_all("k"),
            crate::timer::own_sql("k.id")
        ))?;
        let rows: Vec<(String, i64, i64)> = stmt
            .query_map([task["id"].as_str()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<Result<_, _>>()?;
        for (spaces, done, ms) in rows {
            if self.sees(&serde_json::from_str(&spaces).unwrap_or_default()) {
                continue;
            }
            for (part, field, less) in [
                ("subtasks", "total", 1),
                ("subtasks", "done", done),
                ("time", "total_ms", ms),
            ] {
                task[part][field] = json!(task[part][field].as_i64().unwrap_or(0) - less);
            }
        }
        Ok(())
    }

    /// The ids of the spaces the caller is limited to, if it is.
    pub fn only(&self) -> Option<Vec<String>> {
        self.limited
            .then(|| self.spaces.iter().map(|a| a.id.clone()).collect())
    }

    /// The spaces a limited caller's new work goes in when it names none.
    pub fn home(&self) -> Option<&Space> {
        self.spaces.first().filter(|_| self.limited)
    }

    pub fn space_name(&self, id: &str) -> Option<&str> {
        self.space_name.get(id).map(String::as_str)
    }

    /// The names of the spaces in a list of ids, without any the caller
    /// can't see.
    pub fn space_names(&self, ids: &Value) -> Vec<&str> {
        ids.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|id| self.space_name(id))
            .collect()
    }

    pub fn label_name(&self, id: &str) -> Option<&str> {
        self.label_name.get(id).map(String::as_str)
    }

    pub fn topic_name(&self, id: &str) -> Option<&str> {
        self.topic_name.get(id).map(String::as_str)
    }

    /// A topic's name, or the id of one that's gone; none for one the caller
    /// can't see.
    fn topic_or_id<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        self.topic_name(id).or((!self.limited).then_some(id))
    }

    /// A space by name or id, as [`crate::resolve::pick`] reads names.
    pub fn space(&self, given: &str) -> Result<&Space, ToolError> {
        let given = given.trim();
        match pick(given, &self.spaces, |a| &a.id, |a| vec![&a.name]) {
            Pick::One(a) => Ok(a),
            Pick::Many(m) => Err(ToolError(format!(
                "{given:?} could be the space {}; give more of the name",
                either(m.iter().map(|a| &a.name))
            ))),
            Pick::None => Err(ToolError(format!("no space {given:?}; see list_spaces"))),
        }
    }

    /// A label by name or id, as [`crate::resolve::pick`] reads names.
    pub fn label(&self, given: &str) -> Result<&Label, ToolError> {
        let given = given.trim().trim_start_matches('#');
        match pick(given, &self.labels, |l| &l.id, |l| vec![&l.name]) {
            Pick::One(l) => Ok(l),
            Pick::Many(m) => Err(ToolError(format!(
                "{given:?} could be the label {}; give more of the name",
                either(m.iter().map(|l| &l.name))
            ))),
            Pick::None => Err(ToolError(format!(
                "no label {given:?}{}; call get_context for the labels, or pass it \
                 in new_labels to make it",
                did_you_mean(given, self.labels.iter().map(|l| l.name.as_str()))
            ))),
        }
    }

    /// The label called `name`, if one is: the whole name, not a start of
    /// one.
    pub fn label_named(&self, name: &str) -> Option<&Label> {
        let name = name.trim().trim_start_matches('#');
        match exact(name, &self.labels, |l| &l.id, |l| vec![&l.name]) {
            Pick::One(l) => Some(l),
            Pick::Many(m) => m.first().copied(),
            Pick::None => None,
        }
    }

    /// A topic by name or id, as [`crate::resolve::pick`] reads names.
    pub fn topic(&self, given: &str) -> Result<&Topic, ToolError> {
        let given = given.trim();
        match pick(given, &self.topics, |p| &p.id, |p| vec![&p.name]) {
            Pick::One(p) => Ok(p),
            Pick::Many(m) => Err(ToolError(format!(
                "{given:?} could be the topic {}; give more of the name, or its id",
                either(m.iter().map(|p| &p.name))
            ))),
            Pick::None => Err(ToolError(format!(
                "no topic {given:?}{}; call get_context for the topics",
                did_you_mean(given, self.topics.iter().map(|p| p.name.as_str()))
            ))),
        }
    }

    /// Whether a topic is called `name`: the whole name.
    pub fn has_topic(&self, name: &str) -> bool {
        !matches!(
            exact(name, &self.topics, |p| &p.id, |p| vec![&p.name]),
            Pick::None
        )
    }
}

/// `; did you mean "x"?` for the known name closest to a mistyped one, or
/// nothing when none is close: a few letters off, or one holding the other.
pub fn did_you_mean<'a>(given: &str, known: impl Iterator<Item = &'a str>) -> String {
    let given = given.to_lowercase();
    let close = known
        .map(|k| (distance(&given, &k.to_lowercase()), k))
        .filter(|(d, k)| {
            let k = k.to_lowercase();
            *d <= (given.chars().count() / 3).max(1)
                || (given.len() >= 3 && (k.contains(&given) || given.contains(&k)))
        })
        .min_by_key(|(d, _)| *d);
    match close {
        Some((_, k)) => format!("; did you mean {k:?}?"),
        None => String::new(),
    }
}

/// Edit distance: letters to add, drop or change to get from one to the other.
pub fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(prev + usize::from(ca != *cb));
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Priority as people say it. 0 means none.
pub const PRIORITIES: &[&str] = &slate_core::priority::NAMES;

pub fn priority_name(p: i64) -> &'static str {
    slate_core::priority::name(p)
}

/// Reads a priority as the web app and the CLI do: its name, a short form
/// (u, h, med or m, l, no) or its number (1 urgent to 4 low, 0 none).
pub fn priority_number(given: &str) -> Result<i64, ToolError> {
    slate_core::priority::parse(given).ok_or_else(|| {
        ToolError(format!(
            "priority must be one of {} (or u, h, m, l, 1-4)",
            PRIORITIES.join(", ")
        ))
    })
}

impl Names {
    /// A task as agents see it: names instead of ids, its short id as `id`.
    /// `parent` is the parent's short id, looked up by the caller.
    pub fn task(&self, i: &Value, parent: Option<&str>, full: bool) -> Value {
        let ids = |v: &Value| -> Vec<String> {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|id| self.label_name(id).unwrap_or(id).to_owned())
                .collect()
        };
        let mut out = json!({
            "id": i["short_id"].as_str().or(i["id"].as_str()),
            "title": i["title"],
            "priority": priority_name(i["priority"].as_i64().unwrap_or(0)),
        });
        let o = out.as_object_mut().expect("object");
        if let Some(old) = i["old_id"].as_str() {
            o.insert("old_id".into(), json!(old));
        }
        match &i["status"] {
            Value::Null => o.insert("kind".into(), json!("note")),
            status => o.insert("status".into(), status.clone()),
        };
        if i["archived"] == true {
            o.insert("archived".into(), json!(true));
        }
        if let Some(p) = i["topic_id"].as_str().and_then(|p| self.topic_or_id(p)) {
            o.insert("topic".into(), json!(p));
        }
        let spaces = self.space_names(&i["spaces"]);
        if full || !spaces.is_empty() {
            o.insert("spaces".into(), json!(spaces));
        }
        let labels = ids(&i["labels"]);
        if !labels.is_empty() {
            o.insert("labels".into(), json!(labels));
        }
        if !i["due"].is_null() {
            o.insert("due".into(), i["due"].clone());
        }
        if let Some(m) = i["estimate"].as_i64() {
            o.insert("estimate_minutes".into(), json!(m));
        }
        if !i["do_on"].is_null() {
            o.insert("do_on".into(), i["do_on"].clone());
            if !i["do_at"].is_null() {
                o.insert("do_at".into(), i["do_at"].clone());
            }
        }
        if let Some(parent) = parent {
            o.insert("parent".into(), json!(parent));
        }
        if i["subtasks"]["total"].as_i64().unwrap_or(0) > 0 {
            o.insert("subtasks".into(), i["subtasks"].clone());
        }
        if i["checklist"]["total"].as_i64().unwrap_or(0) > 0 {
            o.insert("checklist".into(), i["checklist"].clone());
        }
        let total = i["time"]["total_ms"].as_i64().unwrap_or(0);
        if total > 0 {
            let min = |ms: i64| (ms + 30_000) / 60_000;
            let own = i["time"]["own_ms"].as_i64().unwrap_or(0);
            let mut time = json!({ "minutes": min(own) });
            if total != own {
                time["with_subtasks"] = json!(min(total));
            }
            o.insert("time".into(), time);
        }
        if full {
            o.insert("description".into(), i["description"].clone());
            o.insert("uid".into(), i["id"].clone());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> Connection {
        let c = crate::db::Db::open_in_memory().unwrap().into_connection();
        c.execute_batch(
            "INSERT INTO spaces (id, name, position, created_at, updated_at) VALUES
                 ('w', 'Work', 'a', 0, 0), ('p', 'Personal', 'b', 0, 0);
             INSERT INTO topics (id, space_id, name, position, created_at, updated_at) VALUES
                 ('l', 'w', 'Launch', 'a', 0, 0), ('lp', 'w', 'Launch party', 'b', 0, 0),
                 ('q', 'p', 'Q1 planning', 'c', 0, 0);
             INSERT INTO labels (id, name, created_at, updated_at) VALUES
                 ('lb', 'bug', 0, 0), ('lk', 'blocked', 0, 0);
             INSERT INTO retired_spaces (id, key, name, space_id) VALUES
                 ('ow', 'WRK', 'Work', 'w'), ('ox', 'ALL', 'Everything', NULL);",
        )
        .unwrap();
        c
    }

    fn names() -> Names {
        Names::load(&database(), None).unwrap()
    }

    /// A limit names spaces, or old spaces by their keys, and one that fits
    /// nothing lets nothing through.
    #[test]
    fn a_limit_goes_by_space_name_or_old_key() {
        let c = database();
        let load = |only: &[&str]| {
            let only: Vec<String> = only.iter().map(|s| s.to_string()).collect();
            let n = Names::load(&c, Some(&only)).unwrap();
            let spaces: Vec<String> = n.spaces.iter().map(|a| a.id.clone()).collect();
            (n.limited, spaces.join(","), n.topics.len())
        };
        assert_eq!(load(&["personal"]), (true, "p".into(), 1));
        assert_eq!(load(&["wrk"]), (true, "w".into(), 2));
        assert_eq!(load(&["WRK", "Personal"]), (true, "w,p".into(), 3));
        assert_eq!(load(&["ALL"]), (false, "w,p".into(), 3));
        assert_eq!(load(&["PER"]), (true, "".into(), 0), "no such space");
        assert_eq!(load(&[]), (true, "".into(), 0));
        let n = Names::load(&c, Some(&["wrk".into()])).unwrap();
        assert!(n.sees(&json!(["p", "w"])));
        assert!(!n.sees(&json!(["p"])));
        assert!(!n.sees(&json!([])), "loose work is no space's");
    }

    #[test]
    fn names_resolve_by_id_whole_name_then_start() {
        let n = names();
        assert_eq!(n.space("wo").unwrap().id, "w");
        assert_eq!(n.space("per").unwrap().id, "p");
        assert_eq!(n.topic("launch").unwrap().id, "l");
        assert_eq!(n.topic("q1-planning").unwrap().id, "q");
        assert_eq!(n.topic("q1").unwrap().id, "q");
        let e = n.topic("lau").unwrap_err().0;
        assert!(e.contains("\"Launch\" or \"Launch party\""), "{e}");
        assert_eq!(n.label("#bu").unwrap().id, "lb");
        let e = n.label("b").unwrap_err().0;
        assert!(e.contains("\"blocked\" or \"bug\""), "{e}");
        // Whether a name is taken goes by whole names only.
        assert!(n.label_named("bu").is_none());
        assert!(n.label_named("Bug").is_some());
        assert!(!n.has_topic("Laun"));
        assert!(n.has_topic("launch party"));
    }

    #[test]
    fn suggests_close_names_only() {
        let known = || ["bug", "errand", "Launch", "Kernels"].into_iter();
        assert_eq!(did_you_mean("bugz", known()), "; did you mean \"bug\"?");
        assert_eq!(did_you_mean("lanch", known()), "; did you mean \"Launch\"?");
        assert_eq!(
            did_you_mean("kernel", known()),
            "; did you mean \"Kernels\"?"
        );
        assert_eq!(did_you_mean("groceries", known()), "");
    }
}
