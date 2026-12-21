//! Names for ids. Agents talk in names (the Work space, the "bug" label, the
//! Launch project, WRK-12); the database keeps ids. This loads the small
//! tables once per call so both directions are a lookup.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{Value, json};

use super::tools::ToolError;
use crate::resolve::{Pick, either, exact, pick};

#[derive(Debug)]
pub struct Space {
    pub id: String,
    pub key: String,
    pub name: String,
    /// His hours for the space in a week, in minutes, if he set them.
    pub weekly_min: Option<i64>,
    /// How long his day is in the space, in minutes, if he set it.
    pub day_min: Option<i64>,
}

#[derive(Debug)]
pub struct Label {
    pub id: String,
    pub name: String,
    /// None: shared by every space.
    pub space_id: Option<String>,
}

#[derive(Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub space_id: Option<String>,
    /// Archived itself or with its interest: still named, left out of
    /// the overview.
    pub archived: bool,
}

/// Every live space, label and project.
pub struct Names {
    pub spaces: Vec<Space>,
    pub labels: Vec<Label>,
    pub projects: Vec<Project>,
    space_key: HashMap<String, String>,
    label_name: HashMap<String, String>,
    project_name: HashMap<String, String>,
    /// Limited to some spaces (an agent with a space scope).
    pub limited: bool,
}

impl Names {
    /// Loads what the caller may see: every space, or only the space keys
    /// in `only`, with their projects and labels plus the shared labels.
    pub fn load(c: &Connection, only: Option<&[String]>) -> rusqlite::Result<Self> {
        let mut spaces: Vec<Space> = c
            .prepare_cached(
                "SELECT id, key, name, weekly_min, day_min FROM spaces WHERE deleted = 0
                 ORDER BY position, created_at",
            )?
            .query_map([], |r| {
                Ok(Space {
                    id: r.get(0)?,
                    key: r.get(1)?,
                    name: r.get(2)?,
                    weekly_min: r.get(3)?,
                    day_min: r.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        if let Some(only) = only {
            spaces.retain(|s| only.iter().any(|k| k.eq_ignore_ascii_case(&s.key)));
        }
        let visible = |id: &Option<String>| match id {
            None => true,
            Some(id) => spaces.iter().any(|s| &s.id == id),
        };
        let mut labels: Vec<Label> = c
            .prepare_cached(
                "SELECT id, name, space_id FROM labels WHERE deleted = 0 ORDER BY name",
            )?
            .query_map([], |r| {
                Ok(Label {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    space_id: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        labels.retain(|l| visible(&l.space_id));
        let mut projects: Vec<Project> = c
            .prepare_cached(&format!(
                "SELECT id, name, space_id, {} FROM projects WHERE deleted = 0
                 ORDER BY position, created_at",
                crate::archive::project_sql("projects")
            ))?
            .query_map([], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    space_id: r.get(2)?,
                    archived: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        projects.retain(|p| p.space_id.is_some() && visible(&p.space_id));
        Ok(Names {
            limited: only.is_some(),
            space_key: spaces
                .iter()
                .map(|s| (s.id.clone(), s.key.clone()))
                .collect(),
            label_name: labels
                .iter()
                .map(|l| (l.id.clone(), l.name.clone()))
                .collect(),
            project_name: projects
                .iter()
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect(),
            spaces,
            labels,
            projects,
        })
    }

    /// A task by short id or id, if it is in a space the caller may see.
    pub fn find_task(&self, c: &Connection, given: &str) -> rusqlite::Result<Option<Value>> {
        Ok(crate::rest::tasks::read(c, given.trim())?.filter(|i| {
            i["space_id"]
                .as_str()
                .is_some_and(|s| self.space_key.contains_key(s))
        }))
    }

    /// Space ids the caller may see, when limited.
    pub fn space_ids(&self) -> Option<Vec<String>> {
        self.limited
            .then(|| self.spaces.iter().map(|s| s.id.clone()).collect())
    }

    pub fn space_key(&self, id: &str) -> Option<&str> {
        self.space_key.get(id).map(String::as_str)
    }

    pub fn label_name(&self, id: &str) -> Option<&str> {
        self.label_name.get(id).map(String::as_str)
    }

    pub fn project_name(&self, id: &str) -> Option<&str> {
        self.project_name.get(id).map(String::as_str)
    }

    /// Splits items by their `space` key into one group per space, in space
    /// order, so Work and Personal never mix: `[{key, name, <field>: [...]}]`.
    /// Every space the caller sees gets a group, empty or not, or only
    /// `only` (a space id) when given. Items in no known space come last,
    /// under a null key.
    pub fn by_space(&self, items: Vec<Value>, field: &str, only: Option<&str>) -> Vec<Value> {
        let mut groups: Vec<(Option<&Space>, Vec<Value>)> = self
            .spaces
            .iter()
            .filter(|s| only.is_none_or(|id| s.id == id))
            .map(|s| (Some(s), Vec::new()))
            .collect();
        for item in items {
            let key = item["space"].as_str();
            match groups
                .iter_mut()
                .find(|(s, _)| s.is_some_and(|s| Some(s.key.as_str()) == key))
            {
                Some((_, list)) => list.push(item),
                None => match groups.iter_mut().find(|(s, _)| s.is_none()) {
                    Some((_, list)) => list.push(item),
                    None => groups.push((None, vec![item])),
                },
            }
        }
        groups
            .into_iter()
            .map(|(s, list)| {
                json!({
                    "key": s.map(|s| s.key.as_str()),
                    "name": s.map_or("No space", |s| s.name.as_str()),
                    field: list,
                })
            })
            .collect()
    }

    /// A space by key ("WRK"), name ("Work") or id, as
    /// [`crate::resolve::pick`] reads names.
    pub fn space(&self, given: &str) -> Result<&Space, ToolError> {
        let given = given.trim();
        match pick(given, &self.spaces, |s| &s.id, |s| vec![&s.key, &s.name]) {
            Pick::One(s) => Ok(s),
            Pick::Many(m) => Err(ToolError(format!(
                "{given:?} could be {}; give the key",
                either(m.iter().map(|s| format!("{} ({})", s.key, s.name)))
            ))),
            Pick::None => {
                let known: Vec<String> = self
                    .spaces
                    .iter()
                    .map(|s| format!("{} ({})", s.key, s.name))
                    .collect();
                Err(ToolError(format!(
                    "no space {given:?}; spaces are {}",
                    known.join(", ")
                )))
            }
        }
    }

    /// The labels usable in `space` (its own and shared ones), or all.
    fn usable_labels(&self, space: Option<&str>) -> Vec<&Label> {
        self.labels
            .iter()
            .filter(|l| space.is_none() || l.space_id.is_none() || l.space_id.as_deref() == space)
            .collect()
    }

    /// A label by name or id, as [`crate::resolve::pick`] reads names. With
    /// a space, only labels usable there (its own and shared ones) count.
    pub fn label(&self, given: &str, space: Option<&str>) -> Result<&Label, ToolError> {
        let given = given.trim().trim_start_matches('#');
        let usable = self.usable_labels(space);
        match pick(given, &usable, |l| &l.id, |l| vec![&l.name]) {
            Pick::One(l) => Ok(l),
            Pick::Many(m) => Err(ToolError(format!(
                "{given:?} could be the label {}; give more of the name",
                either(m.iter().map(|l| &l.name))
            ))),
            Pick::None => Err(ToolError(format!(
                "no label {given:?}{}{}; call get_context for the labels, or pass it \
                 in new_labels to make it",
                if space.is_some() {
                    " in that space"
                } else {
                    ""
                },
                did_you_mean(given, usable.iter().map(|l| l.name.as_str()))
            ))),
        }
    }

    /// The label called `name` usable in `space`, if one is: the whole
    /// name, not a start of one.
    pub fn label_named(&self, name: &str, space: Option<&str>) -> Option<&Label> {
        let name = name.trim().trim_start_matches('#');
        match exact(
            name,
            &self.usable_labels(space),
            |l| &l.id,
            |l| vec![&l.name],
        ) {
            Pick::One(l) => Some(*l),
            Pick::Many(m) => m.first().map(|l| **l),
            Pick::None => None,
        }
    }

    /// The projects in `space`, or all.
    fn projects_in(&self, space: Option<&str>) -> Vec<&Project> {
        self.projects
            .iter()
            .filter(|p| space.is_none() || p.space_id.as_deref() == space)
            .collect()
    }

    /// A project by name or id, as [`crate::resolve::pick`] reads names;
    /// within a space when given.
    pub fn project(&self, given: &str, space: Option<&str>) -> Result<&Project, ToolError> {
        let given = given.trim();
        let in_space = self.projects_in(space);
        match pick(given, &in_space, |p| &p.id, |p| vec![&p.name]) {
            Pick::One(p) => Ok(p),
            Pick::Many(m) => Err(ToolError(format!(
                "{given:?} could be the project {}; give more of the name, its id or a space",
                either(m.iter().map(|p| &p.name))
            ))),
            Pick::None => Err(ToolError(format!(
                "no project {given:?}{}{}; call get_context for the projects",
                if space.is_some() {
                    " in that space"
                } else {
                    ""
                },
                did_you_mean(given, in_space.iter().map(|p| p.name.as_str()))
            ))),
        }
    }

    /// Whether `space` has a project called `name`: the whole name.
    pub fn has_project(&self, name: &str, space: Option<&str>) -> bool {
        !matches!(
            exact(name, &self.projects_in(space), |p| &p.id, |p| vec![&p.name]),
            Pick::None
        )
    }

    /// The spaces, each with its projects and the labels usable in it.
    pub fn overview(&self, progress: &HashMap<String, (i64, i64, String)>) -> Value {
        let spaces: Vec<Value> = self
            .spaces
            .iter()
            .map(|s| {
                let projects: Vec<Value> = self
                    .projects
                    .iter()
                    .filter(|p| p.space_id.as_deref() == Some(&s.id) && !p.archived)
                    .map(|p| {
                        let (done, total, status) =
                            progress.get(&p.id).cloned().unwrap_or_default();
                        json!({ "id": p.id, "name": p.name, "status": status,
                                "done": done, "total": total })
                    })
                    .collect();
                let labels: Vec<&str> = self
                    .labels
                    .iter()
                    .filter(|l| l.space_id.as_deref() == Some(&s.id))
                    .map(|l| l.name.as_str())
                    .collect();
                json!({ "key": s.key, "name": s.name, "week_minutes": s.weekly_min,
                        "day_minutes": s.day_min, "projects": projects, "labels": labels })
            })
            .collect();
        let shared: Vec<&str> = self
            .labels
            .iter()
            .filter(|l| l.space_id.is_none())
            .map(|l| l.name.as_str())
            .collect();
        json!({ "spaces": spaces, "shared_labels": shared })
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
pub const PRIORITIES: &[&str] = &["none", "urgent", "high", "medium", "low"];

pub fn priority_name(p: i64) -> &'static str {
    usize::try_from(p)
        .ok()
        .and_then(|p| PRIORITIES.get(p))
        .copied()
        .unwrap_or("none")
}

/// Reads a priority as the web app and the CLI do: its name, a short form
/// (u, h, med or m, l, no) or its number (1 urgent to 4 low, 0 none).
pub fn priority_number(given: &str) -> Result<i64, ToolError> {
    let p = match given
        .trim()
        .trim_start_matches('!')
        .to_ascii_lowercase()
        .as_str()
    {
        "urgent" | "u" | "1" => 1,
        "high" | "h" | "2" => 2,
        "medium" | "med" | "m" | "3" => 3,
        "low" | "l" | "4" => 4,
        "none" | "no" | "0" => 0,
        _ => {
            return Err(ToolError(format!(
                "priority must be one of {} (or u, h, m, l, 1-4)",
                PRIORITIES.join(", ")
            )));
        }
    };
    Ok(p)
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
            "id": i["identifier"].as_str().or(i["id"].as_str()),
            "title": i["title"],
            "status": i["status"],
            "priority": priority_name(i["priority"].as_i64().unwrap_or(0)),
            "space": i["space_id"].as_str().and_then(|s| self.space_key(s)),
        });
        let o = out.as_object_mut().expect("object");
        if i["kind"] == "note" {
            o.insert("kind".into(), json!("note"));
        }
        if i["archived"] == true {
            o.insert("archived".into(), json!(true));
        }
        if let Some(p) = i["project_id"].as_str() {
            o.insert("project".into(), json!(self.project_name(p).unwrap_or(p)));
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
        let running = i["time"]["running"].as_bool().unwrap_or(false);
        if total > 0 || running {
            let min = |ms: i64| (ms + 30_000) / 60_000;
            let own = i["time"]["own_ms"].as_i64().unwrap_or(0);
            let mut time = json!({ "minutes": min(own), "running": running });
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

    fn names() -> Names {
        let c = crate::db::Db::open_in_memory().unwrap().into_connection();
        c.execute_batch(
            "INSERT INTO spaces (id, key, name, position, created_at, updated_at) VALUES
                 ('w', 'WRK', 'Work', 'a', 0, 0), ('p', 'PER', 'Personal', 'b', 0, 0);
             INSERT INTO projects (id, space_id, name, position, created_at, updated_at) VALUES
                 ('l', 'w', 'Launch', 'a', 0, 0), ('lp', 'w', 'Launch party', 'b', 0, 0),
                 ('q', 'w', 'Q1 planning', 'c', 0, 0);
             INSERT INTO labels (id, space_id, name, created_at, updated_at) VALUES
                 ('lb', 'w', 'bug', 0, 0), ('lk', 'w', 'blocked', 0, 0);",
        )
        .unwrap();
        Names::load(&c, None).unwrap()
    }

    #[test]
    fn names_resolve_by_id_whole_name_then_start() {
        let n = names();
        assert_eq!(n.space("wo").unwrap().id, "w");
        assert_eq!(n.space("per").unwrap().id, "p");
        assert_eq!(n.project("launch", None).unwrap().id, "l");
        assert_eq!(n.project("q1-planning", None).unwrap().id, "q");
        assert_eq!(n.project("q1", Some("w")).unwrap().id, "q");
        let e = n.project("lau", None).unwrap_err().0;
        assert!(e.contains("\"Launch\" or \"Launch party\""), "{e}");
        assert!(n.project("launch", Some("p")).is_err());
        assert_eq!(n.label("#bu", Some("w")).unwrap().id, "lb");
        let e = n.label("b", Some("w")).unwrap_err().0;
        assert!(e.contains("\"blocked\" or \"bug\""), "{e}");
        // Whether a name is taken goes by whole names only.
        assert!(n.label_named("bu", Some("w")).is_none());
        assert!(n.label_named("Bug", Some("w")).is_some());
        assert!(!n.has_project("Laun", Some("w")));
        assert!(n.has_project("launch party", Some("w")));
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
