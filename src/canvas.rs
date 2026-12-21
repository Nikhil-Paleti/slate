//! Canvases: reading one as an outline, and finding a free place on it.
//! Used by the MCP tools, and later by the REST API and the CLI.
//!
//! A project or an interest has one canvas, `canvas_<its id>`. A task sits
//! on it through a placement holding its rect. A frame groups the cards
//! that sit inside its rect, so a card's frame is worked out, not stored.
//! Agents never give coordinates.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::engine::canvas_id;

/// A card's size when nothing has sized it: the app draws a rect with a
/// width or height of 0 at this size.
pub const CARD: (i64, i64) = (232, 96);
/// A rect on a canvas: x and y of its top left corner, width and height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Rect {
    /// Reads "x,y,w,h". A width or height of 0 means a card's own size.
    pub fn parse(s: &str) -> Option<Rect> {
        let p: Vec<i64> = s
            .split(',')
            .map(|p| p.trim().parse().ok())
            .collect::<Option<_>>()?;
        let [x, y, w, h] = p.as_slice() else {
            return None;
        };
        Some(Rect {
            x: *x,
            y: *y,
            w: if *w == 0 { CARD.0 } else { *w },
            h: if *h == 0 { CARD.1 } else { *h },
        })
    }

    pub fn text(&self) -> String {
        format!("{},{},{},{}", self.x, self.y, self.w, self.h)
    }

    /// Whether `inner`'s middle lies inside this rect: how a card belongs
    /// to a frame.
    pub fn holds(&self, inner: &Rect) -> bool {
        let (cx, cy) = (inner.x + inner.w / 2, inner.y + inner.h / 2);
        cx >= self.x && cx < self.x + self.w && cy >= self.y && cy < self.y + self.h
    }
}

/// What a canvas belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Home {
    Project(String),
    Interest(String),
}

impl Home {
    pub fn id(&self) -> &str {
        match self {
            Home::Project(id) | Home::Interest(id) => id,
        }
    }

    pub fn canvas_id(&self) -> String {
        canvas_id(self.id())
    }
}

/// A frame as read from its row.
#[derive(Clone, Debug)]
pub struct Frame {
    pub id: String,
    pub name: String,
    pub color: String,
    pub rect: Rect,
    pub lane: Option<String>,
}

/// The live frames on a canvas, in reading order.
pub fn frames(c: &Connection, canvas: &str) -> rusqlite::Result<Vec<Frame>> {
    let mut stmt = c.prepare_cached(
        "SELECT id, name, color, rect, lane FROM frames
         WHERE canvas_id = ?1 AND deleted = 0 AND rect IS NOT NULL",
    )?;
    let mut out: Vec<Frame> = stmt
        .query_map([canvas], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?
        .filter_map(|row| match row {
            Ok((id, name, color, rect, lane)) => Rect::parse(&rect).map(|rect| {
                Ok(Frame {
                    id,
                    name,
                    color,
                    rect,
                    lane,
                })
            }),
            Err(e) => Some(Err(e)),
        })
        .collect::<rusqlite::Result<_>>()?;
    out.sort_by_key(|f| reading_order(&f.rect));
    Ok(out)
}

/// Where each live task sits on a canvas: task id and rect.
pub fn placed(c: &Connection, canvas: &str) -> rusqlite::Result<Vec<(String, Rect)>> {
    let mut stmt = c.prepare_cached(
        "SELECT p.task_id, p.rect FROM placements p
         JOIN tasks t ON t.id = p.task_id AND t.deleted = 0
         WHERE p.canvas_id = ?1 AND p.deleted = 0 AND p.rect IS NOT NULL",
    )?;
    let rows: Vec<(String, String)> = stmt
        .query_map([canvas], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out: Vec<(String, Rect)> = rows
        .into_iter()
        .filter_map(|(t, r)| Rect::parse(&r).map(|r| (t, r)))
        .collect();
    out.sort_by_key(|(_, r)| reading_order(r));
    Ok(out)
}

/// Top to bottom in bands a card high, then left to right, so cards side by
/// side read as one row even when they're a little out of line.
fn reading_order(r: &Rect) -> (i64, i64) {
    (r.y.div_euclid(CARD.1 / 2), r.x)
}

/// A task as a card in an outline.
struct Card {
    key: Option<String>,
    title: String,
    kind: String,
    status: String,
    space_id: Option<String>,
    home: Option<Home>,
}

fn cards(c: &Connection, ids: &[String]) -> rusqlite::Result<HashMap<String, Card>> {
    let mut stmt = c.prepare_cached(
        "SELECT t.id, s.key, t.number, t.title, t.kind, t.status, t.space_id, t.project_id,
                t.interest_id
         FROM tasks t LEFT JOIN spaces s ON s.id = t.space_id
         WHERE t.id = ?1 AND t.deleted = 0",
    )?;
    let mut out = HashMap::new();
    for id in ids {
        let card = stmt
            .query_row([id], |r| {
                let key: Option<String> = r.get(1)?;
                let number: Option<i64> = r.get(2)?;
                let project: Option<String> = r.get(7)?;
                let interest: Option<String> = r.get(8)?;
                Ok(Card {
                    key: key.zip(number).map(|(k, n)| format!("{k}-{n}")),
                    title: r.get(3)?,
                    kind: r.get(4)?,
                    status: r.get(5)?,
                    space_id: r.get(6)?,
                    home: match (project, interest) {
                        (Some(p), _) => Some(Home::Project(p)),
                        (None, Some(i)) => Some(Home::Interest(i)),
                        _ => None,
                    },
                })
            })
            .optional()?;
        if let Some(card) = card {
            out.insert(id.clone(), card);
        }
    }
    Ok(out)
}

/// Open tasks and notes homed here that aren't on the canvas yet, oldest
/// first. Subtasks ride inside their parent's card, so they're left out.
fn unplaced(c: &Connection, home: &Home, on: &HashSet<String>) -> rusqlite::Result<Vec<String>> {
    let sql = match home {
        Home::Project(_) => {
            "SELECT id FROM tasks WHERE project_id = ?1 AND deleted = 0 AND parent_id IS NULL
               AND (kind = 'note' OR status NOT IN ('done', 'canceled'))
             ORDER BY position, created_at"
        }
        Home::Interest(_) => {
            "SELECT id FROM tasks WHERE interest_id = ?1 AND project_id IS NULL AND deleted = 0
               AND parent_id IS NULL AND (kind = 'note' OR status NOT IN ('done', 'canceled'))
             ORDER BY position, created_at"
        }
    };
    let mut stmt = c.prepare_cached(sql)?;
    let ids: Vec<String> = stmt
        .query_map([home.id()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids.into_iter().filter(|id| !on.contains(id)).collect())
}

/// The most unplaced tasks an outline lists.
pub const UNPLACED_SHOWN: usize = 50;

/// A canvas as an outline, for agents and the phone: its frames in reading
/// order with the cards inside each, the cards in no frame, the links
/// between cards (and to tasks off the canvas), and the open tasks and notes
/// homed here that aren't on it yet. `visible` says which spaces' tasks the
/// caller may see; others are left out. `home_name` names another home.
pub fn outline(
    c: &Connection,
    home: &Home,
    visible: &dyn Fn(&str) -> bool,
    home_name: &dyn Fn(&Home) -> Option<String>,
) -> rusqlite::Result<Value> {
    let canvas = home.canvas_id();
    let frames = frames(c, &canvas)?;
    let placed = placed(c, &canvas)?;
    let on: HashSet<String> = placed.iter().map(|(t, _)| t.clone()).collect();
    let waiting = unplaced(c, home, &on)?;
    let ids: Vec<String> = placed
        .iter()
        .map(|(t, _)| t.clone())
        .chain(waiting.iter().cloned())
        .collect();
    let cards = cards(c, &ids)?;
    let seen = |id: &str| {
        cards
            .get(id)
            .is_some_and(|k| k.space_id.as_deref().is_some_and(visible))
    };
    let show = |id: &str| -> Value {
        let k = &cards[id];
        let mut v = json!({ "task": k.key, "title": k.title });
        if k.kind == "note" {
            v["kind"] = json!("note");
        } else {
            v["status"] = json!(k.status);
        }
        if let Some(h) = &k.home
            && h != home
            && let Some(name) = home_name(h)
        {
            v["lives_in"] = json!(name);
        }
        v
    };
    let mut in_frame: Vec<Vec<Value>> = vec![Vec::new(); frames.len()];
    let mut loose = Vec::new();
    for (task, r) in placed.iter().filter(|(t, _)| seen(t)) {
        match frames.iter().rposition(|f| f.rect.holds(r)) {
            Some(i) => in_frame[i].push(show(task)),
            None => loose.push(show(task)),
        }
    }
    let frames_out: Vec<Value> = frames
        .iter()
        .zip(in_frame)
        .map(|(f, cards)| {
            let mut v = json!({ "frame": f.id, "name": f.name, "cards": cards });
            if !f.color.is_empty() {
                v["color"] = json!(f.color);
            }
            if let Some(l) = &f.lane {
                v["lane"] = json!(l);
            }
            v
        })
        .collect();
    let mut links = Vec::new();
    let mut seen_links = HashSet::new();
    for (task, _) in placed.iter().filter(|(t, _)| seen(t)) {
        for l in crate::links::of_task(c, task)? {
            let id = l["id"].as_str().unwrap_or_default().to_owned();
            let other = l["task"]["id"].as_str().unwrap_or_default();
            if !l["task"]["space_id"].as_str().is_some_and(visible) || !seen_links.insert(id) {
                continue;
            }
            let outgoing = l["role"] != "blocked_by" && l["role"] != "came_from";
            let (from, to) = if outgoing {
                (json!(cards[task].key), l["task"]["identifier"].clone())
            } else {
                (l["task"]["identifier"].clone(), json!(cards[task].key))
            };
            let mut v = json!({ "from": from, "kind": l["kind"], "to": to });
            if !on.contains(other) {
                v["off_canvas"] = json!(true);
            }
            links.push(v);
        }
    }
    let unplaced: Vec<Value> = waiting
        .iter()
        .filter(|t| seen(t))
        .take(UNPLACED_SHOWN)
        .map(|t| show(t))
        .collect();
    let mut out = json!({
        "frames": frames_out,
        "cards": loose,
        "links": links,
        "unplaced": unplaced,
    });
    let more = waiting.iter().filter(|t| seen(t)).count();
    if more > UNPLACED_SHOWN {
        out["unplaced_more"] = json!(more - UNPLACED_SHOWN);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i64, y: i64) -> Rect {
        Rect {
            x,
            y,
            w: CARD.0,
            h: CARD.1,
        }
    }

    #[test]
    fn rects_read_and_write() {
        let a = Rect::parse("10,-20,300,120").unwrap();
        assert_eq!(
            a,
            Rect {
                x: 10,
                y: -20,
                w: 300,
                h: 120
            }
        );
        assert_eq!(a.text(), "10,-20,300,120");
        assert_eq!(Rect::parse("5,6,0,0").unwrap(), r(5, 6));
        assert!(Rect::parse("1,2,3").is_none());
        assert!(Rect::parse("a,2,3,4").is_none());
    }

    #[test]
    fn a_card_is_in_the_frame_that_holds_its_middle() {
        let f = Rect {
            x: 0,
            y: 0,
            w: 400,
            h: 300,
        };
        assert!(f.holds(&r(10, 10)));
        assert!(f.holds(&r(250, 10)), "its middle is inside");
        assert!(!f.holds(&r(390, 10)));
    }
}
