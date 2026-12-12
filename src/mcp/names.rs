//! Names for ids. Agents talk in names (the Work space, the "bug" label, the
//! Launch project, WRK-12); the database keeps ids. This loads the small
//! tables once per call so both directions are a lookup.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{Value, json};

use super::tools::ToolError;

pub struct Space {
    pub id: String,
    pub key: String,
    pub name: String,
}

pub struct Label {
    pub id: String,
    pub name: String,
    /// None: shared by every space.
    pub space_id: Option<String>,
}

pub struct Project {
    pub id: String,
    pub name: String,
    pub space_id: Option<String>,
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
                "SELECT id, key, name FROM spaces WHERE deleted = 0 ORDER BY position, created_at",
            )?
            .query_map([], |r| {
                Ok(Space {
                    id: r.get(0)?,
                    key: r.get(1)?,
                    name: r.get(2)?,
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
            .prepare_cached(
                "SELECT id, name, space_id FROM projects WHERE deleted = 0
                 ORDER BY position, created_at",
            )?
            .query_map([], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    space_id: r.get(2)?,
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

    /// A space by key ("WRK"), name ("Work") or id, ignoring case.
    pub fn space(&self, given: &str) -> Result<&Space, ToolError> {
        let given = given.trim();
        self.spaces
            .iter()
            .find(|s| s.key.eq_ignore_ascii_case(given) || s.id == given)
            .or_else(|| {
                self.spaces
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(given))
            })
            .ok_or_else(|| {
                let known: Vec<String> = self
                    .spaces
                    .iter()
                    .map(|s| format!("{} ({})", s.key, s.name))
                    .collect();
                ToolError(format!(
                    "no space {given:?}; spaces are {}",
                    known.join(", ")
                ))
            })
    }

    /// A label by name or id, ignoring case. With a space, only labels usable
    /// there (its own and shared ones) count.
    pub fn label(&self, given: &str, space: Option<&str>) -> Result<&Label, ToolError> {
        let given = given.trim().trim_start_matches('#');
        let usable =
            |l: &&Label| space.is_none() || l.space_id.is_none() || l.space_id.as_deref() == space;
        self.labels
            .iter()
            .filter(usable)
            .find(|l| l.id == given)
            .or_else(|| {
                self.labels
                    .iter()
                    .filter(usable)
                    .find(|l| l.name.eq_ignore_ascii_case(given))
            })
            .ok_or_else(|| {
                ToolError(format!(
                    "no label {given:?}{}; call get_context for the labels, or create_label",
                    if space.is_some() {
                        " in that space"
                    } else {
                        ""
                    }
                ))
            })
    }

    /// A project by name or id, ignoring case; within a space when given.
    pub fn project(&self, given: &str, space: Option<&str>) -> Result<&Project, ToolError> {
        let given = given.trim();
        let in_space = |p: &&Project| space.is_none() || p.space_id.as_deref() == space;
        if let Some(p) = self
            .projects
            .iter()
            .filter(in_space)
            .find(|p| p.id == given)
        {
            return Ok(p);
        }
        let matches: Vec<&Project> = self
            .projects
            .iter()
            .filter(in_space)
            .filter(|p| p.name.eq_ignore_ascii_case(given))
            .collect();
        match matches.as_slice() {
            [one] => Ok(one),
            [] => Err(ToolError(format!(
                "no project {given:?}{}; call get_context for the projects",
                if space.is_some() {
                    " in that space"
                } else {
                    ""
                }
            ))),
            _ => Err(ToolError(format!(
                "more than one project is called {given:?}; give its id or a space"
            ))),
        }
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
                    .filter(|p| p.space_id.as_deref() == Some(&s.id))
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
                json!({ "key": s.key, "name": s.name, "projects": projects, "labels": labels })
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

/// Priority as people say it. 0 means none.
pub const PRIORITIES: &[&str] = &["none", "urgent", "high", "medium", "low"];

pub fn priority_name(p: i64) -> &'static str {
    usize::try_from(p)
        .ok()
        .and_then(|p| PRIORITIES.get(p))
        .copied()
        .unwrap_or("none")
}

pub fn priority_number(given: &str) -> Result<i64, ToolError> {
    let given = given.trim().to_ascii_lowercase();
    PRIORITIES
        .iter()
        .position(|p| *p == given)
        .map(|p| p as i64)
        .ok_or_else(|| ToolError(format!("priority must be one of {}", PRIORITIES.join(", "))))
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
