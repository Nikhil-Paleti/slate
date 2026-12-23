//! What `space` meant before areas were called spaces: one of the old
//! spaces that split everything, like Personal with the key PER. An agent
//! that remembers those still sends one, so a call that names one is read
//! by what became of it:
//!
//! - An old space that held everything says nothing about where work goes:
//!   a new task's is left out, and as a filter it means everything.
//! - One of several became a space of its own, and stands for that.
//!
//! A live space's whole name always means the space it is now.

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use crate::resolve::squash;

struct Old {
    key: String,
    name: String,
    /// The space it became; none for one that held everything.
    space: Option<String>,
}

/// The old spaces, and today's by name.
#[derive(Default)]
pub struct OldSpaces {
    old: Vec<Old>,
    /// Today's ids and squashed names.
    live: Vec<String>,
}

impl OldSpaces {
    pub fn load(c: &Connection) -> rusqlite::Result<Self> {
        let old = c
            .prepare_cached(
                // A key can be a deleted space's too: a live one's comes first.
                "SELECT r.key, r.name, r.space_id FROM retired_spaces r
                 LEFT JOIN spaces s ON s.id = r.space_id
                 ORDER BY coalesce(s.deleted, 0), r.id",
            )?
            .query_map([], |r| {
                Ok(Old {
                    key: r.get(0)?,
                    name: r.get(1)?,
                    space: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut live = Vec::new();
        for row in c
            .prepare_cached("SELECT id, name FROM spaces WHERE deleted = 0")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        {
            let (id, name) = row?;
            live.push(id);
            live.push(squash(&name));
        }
        Ok(OldSpaces { old, live })
    }

    /// The old space a `space` argument names, by its key or name, unless
    /// it's a space there is now.
    fn named(&self, given: &Value) -> Option<&Old> {
        let given = given.as_str()?.trim();
        let name = squash(given);
        if self.live.iter().any(|l| l == given || *l == name) {
            return None;
        }
        self.old
            .iter()
            .find(|o| o.key.eq_ignore_ascii_case(given))
            .or_else(|| self.old.iter().find(|o| squash(&o.name) == name))
    }

    /// Reads the old meaning of `space` in `tool`'s arguments. The error is
    /// for the model.
    pub fn read(&self, tool: &str, o: &mut Map<String, Value>) -> Result<(), String> {
        match tool {
            // Labels are everyone's.
            "create_label" => {
                o.remove("space");
            }
            // An old space had a key; one now goes by its name.
            "create_space" => {
                o.remove("key");
            }
            "update_space" | "remove_space" => {
                if let Some(old) = o.get("space").and_then(|s| self.named(s)) {
                    return Err(format!(
                        "{} was one of the old spaces, which are gone. Spaces are what areas \
                         were: see list_spaces, and give the one you mean by its name",
                        old.key
                    ));
                }
            }
            // These say where something goes in `spaces`; `space` was the
            // old one it was made in or moved to.
            "create_task" | "create_topic" | "update_task" | "update_topic" => {
                let Some(given) = o.get("space") else {
                    return Ok(());
                };
                let making = tool.starts_with("create");
                let placed = |o: &Map<String, Value>| {
                    ["spaces", "topic", "parent"]
                        .iter()
                        .any(|k| o.get(*k).is_some_and(|v| !v.is_null()))
                };
                let to = match self.named(given) {
                    _ if given.is_null() => None,
                    Some(Old { space: None, .. }) => None,
                    Some(Old {
                        space: Some(id), ..
                    }) if making => Some(id.clone()),
                    _ => {
                        return Err(format!(
                            "{tool} has no argument \"space\"; say which spaces with \
                             spaces, a list of names"
                        ));
                    }
                };
                if let Some(id) = to
                    && !placed(o)
                {
                    o.insert("spaces".into(), json!([id]));
                }
                o.remove("space");
            }
            _ => {
                let Some(old) = o.get("space").and_then(|s| self.named(s)) else {
                    return Ok(());
                };
                match old.space.clone() {
                    Some(id) => o.insert("space".into(), json!(id)),
                    None => o.remove("space"),
                };
            }
        }
        Ok(())
    }
}
