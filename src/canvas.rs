//! Canvases: reading one as an outline, and finding a free place on it.
//! Used by the MCP tools, and later by the REST API and the CLI.
//!
//! A topic or a space has one canvas, `canvas_<its id>`. A task sits
//! on it through a placement holding its rect. A frame groups the cards
//! that sit inside its rect, so a card's frame is worked out, not stored.
//! Agents never give coordinates: [`free_spot`] picks them.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::engine::{LocalWriter, canvas_id, placement_id};
use crate::model::Entity;

/// A card's size when nothing has sized it: the app draws a rect with a
/// width or height of 0 at this size.
pub const CARD: (i64, i64) = (232, 128);
/// The space left between cards.
pub const GAP: i64 = 24;
/// Room for a frame's title above its cards.
pub const FRAME_HEADER: i64 = 48;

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

    /// As stored: a card's own height (the room kept for one) is saved as
    /// 0, so the card fits its content.
    pub fn text(&self) -> String {
        let h = if self.h == CARD.1 { 0 } else { self.h };
        format!("{},{},{},{}", self.x, self.y, self.w, h)
    }

    /// Whether the two come closer than `margin` to each other.
    fn near(&self, o: &Rect, margin: i64) -> bool {
        self.x < o.x + o.w + margin
            && o.x < self.x + self.w + margin
            && self.y < o.y + o.h + margin
            && o.y < self.y + self.h + margin
    }

    /// Whether `inner`'s middle lies inside this rect: how a card belongs
    /// to a frame.
    pub fn holds(&self, inner: &Rect) -> bool {
        let (cx, cy) = (inner.x + inner.w / 2, inner.y + inner.h / 2);
        cx >= self.x && cx < self.x + self.w && cy >= self.y && cy < self.y + self.h
    }

    fn fits_in(&self, outer: &Rect) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.x + self.w <= outer.x + outer.w
            && self.y + self.h <= outer.y + outer.h
    }
}

/// What a canvas belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Home {
    Topic(String),
    Space(String),
}

impl Home {
    pub fn id(&self) -> &str {
        match self {
            Home::Topic(id) | Home::Space(id) => id,
        }
    }

    pub fn canvas_id(&self) -> String {
        canvas_id(self.id())
    }
}

/// The home a canvas belongs to, from its row.
pub fn home_of(c: &Connection, canvas: &str) -> rusqlite::Result<Option<Home>> {
    c.query_row(
        "SELECT topic_id, space_id FROM canvases WHERE id = ?1 AND deleted = 0",
        [canvas],
        |r| {
            Ok(
                match (
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                ) {
                    (Some(p), _) => Some(Home::Topic(p)),
                    (None, Some(i)) => Some(Home::Space(i)),
                    _ => None,
                },
            )
        },
    )
    .optional()
    .map(Option::flatten)
}

/// The homes whose canvases a task or note always shows on, its main one
/// first: its topic, or else the space it's in; then each space it
/// was put in besides (its own space items, src/space_items.rs). Spaces it's in
/// through its topic alone aren't among them: that work shows on the
/// topic's canvas, the same one from every space.
pub fn homes_of_task(c: &Connection, task: &str) -> rusqlite::Result<Vec<Home>> {
    let own = c
        .query_row(
            "SELECT topic_id, space_id FROM tasks WHERE id = ?1",
            [task],
            |r| {
                Ok(
                    match (
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                    ) {
                        (Some(p), _) => Some(Home::Topic(p)),
                        (None, Some(i)) => Some(Home::Space(i)),
                        _ => None,
                    },
                )
            },
        )
        .optional()?
        .flatten();
    let more: Vec<Home> = c
        .prepare_cached(
            "SELECT i.id FROM spaceitems a JOIN spaces i ON i.id = a.space_id
             WHERE a.task_id = ?1 AND a.deleted = 0 AND i.deleted = 0
             ORDER BY i.state = 'archived', i.position, i.id",
        )?
        .query_map([task], |r| r.get(0).map(Home::Space))?
        .collect::<rusqlite::Result<_>>()?;
    let mut homes: Vec<Home> = own.into_iter().collect();
    for h in more {
        if !homes.contains(&h) {
            homes.push(h);
        }
    }
    Ok(homes)
}

/// Makes the home's canvas if it isn't there yet, or brings it back, and
/// returns its id. Its id comes from the home's, so a device that made it
/// offline made the same row.
pub fn ensure_in(w: &mut LocalWriter<'_>, home: &Home) -> anyhow::Result<String> {
    let id = home.canvas_id();
    let live: Option<bool> = w
        .tx()
        .query_row(
            "SELECT deleted = 0 FROM canvases WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )
        .optional()?;
    if live == Some(true) {
        return Ok(id);
    }
    if live.is_none() {
        let field = match home {
            Home::Topic(_) => "topic_id",
            Home::Space(_) => "space_id",
        };
        w.set(Entity::Canvas, &id, field, json!(home.id()))?;
    }
    w.set(Entity::Canvas, &id, "deleted", json!(false))?;
    Ok(id)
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

/// The canvases a task sits on, oldest first.
pub fn of_task(c: &Connection, task: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = c.prepare_cached(
        "SELECT p.canvas_id FROM placements p
         JOIN canvases v ON v.id = p.canvas_id AND v.deleted = 0
         WHERE p.task_id = ?1 AND p.deleted = 0 AND p.rect IS NOT NULL
         ORDER BY p.created_at, p.canvas_id",
    )?;
    stmt.query_map([task], |r| r.get(0))?.collect()
}

/// The frame a rect sits in, if any: the last one drawn wins, as on screen.
pub fn frame_holding<'a>(frames: &'a [Frame], r: &Rect) -> Option<&'a Frame> {
    frames.iter().rev().find(|f| f.rect.holds(r))
}

/// A free place for a card of `size`.
///
/// Beside `near` when given: to its right first, then below, left and
/// above, then further out. Inside `within` (a frame) when given, top left
/// first; if the frame is full it goes under the frame's last row, and the
/// caller grows the frame to hold it. Otherwise below and beside what's on
/// the canvas, never inside a frame. `taken` holds every card and frame.
pub fn free_spot(
    taken: &[Rect],
    size: (i64, i64),
    near: Option<Rect>,
    within: Option<Rect>,
) -> Rect {
    let (w, h) = size;
    let clear = |r: &Rect, ignore: Option<Rect>| {
        taken
            .iter()
            .filter(|t| Some(**t) != ignore)
            .all(|t| !r.near(t, GAP / 2))
    };
    if let Some(n) = near {
        // A frame the card is beside is no obstacle when the card stays in
        // it; any other frame is.
        let mut steps: Vec<(i64, i64)> = (-12..=12)
            .flat_map(|dx| (-12..=12).map(move |dy| (dx, dy)))
            .filter(|&(dx, dy)| (dx, dy) != (0, 0))
            .collect();
        steps.sort_by_key(|&(dx, dy)| {
            let side = match (dx.signum(), dy.signum()) {
                (1, 0) => 0,
                (0, 1) => 1,
                (-1, 0) => 2,
                (0, -1) => 3,
                _ => 4,
            };
            (dx.abs().max(dy.abs()), dx.abs() + dy.abs(), side)
        });
        let along = |d: i64, start: i64, own: i64, step: i64| -> i64 {
            match d.signum() {
                1 => start + own + GAP + (d - 1) * (step + GAP),
                -1 => start - d.abs() * (step + GAP),
                _ => start,
            }
        };
        for (dx, dy) in steps {
            let r = Rect {
                x: along(dx, n.x, n.w, w),
                y: along(dy, n.y, n.h, h),
                w,
                h,
            };
            let inside = within.is_none_or(|f| r.fits_in(&f));
            if inside && clear(&r, within) {
                return r;
            }
        }
    }
    if let Some(f) = within {
        let mut lowest = f.y + FRAME_HEADER;
        for row in 0.. {
            let y = f.y + FRAME_HEADER + row * (h + GAP);
            if y + h > f.y + f.h - GAP {
                break;
            }
            for col in 0.. {
                let x = f.x + GAP + col * (w + GAP);
                if x + w > f.x + f.w - GAP {
                    break;
                }
                let r = Rect { x, y, w, h };
                if clear(&r, Some(f)) {
                    return r;
                }
            }
        }
        for t in taken.iter().filter(|t| **t != f && f.holds(t)) {
            lowest = lowest.max(t.y + t.h + GAP);
        }
        return Rect {
            x: f.x + GAP,
            y: lowest,
            w,
            h,
        };
    }
    // Under and beside what's there: rows as wide as the content, at least
    // four cards, scanned from the top left.
    let (left, top, right) = if taken.is_empty() {
        (0, 0, 4 * (w + GAP))
    } else {
        (
            taken.iter().map(|t| t.x).min().unwrap_or(0),
            taken.iter().map(|t| t.y).min().unwrap_or(0),
            taken.iter().map(|t| t.x + t.w).max().unwrap_or(0),
        )
    };
    let cols = ((right - left + GAP) / (w + GAP)).max(4);
    for row in 0.. {
        for col in 0..cols {
            let r = Rect {
                x: left + col * (w + GAP),
                y: top + row * (h + GAP),
                w,
                h,
            };
            if clear(&r, None) {
                return r;
            }
        }
    }
    unreachable!("a canvas always has room further down")
}

/// A free place for a subtask's card: in a column under its parent's card,
/// the first gap going down; inside `within` (the parent's frame) when given.
/// Beside the parent, as `free_spot` finds, when the column is blocked.
pub fn under_spot(taken: &[Rect], size: (i64, i64), parent: Rect, within: Option<Rect>) -> Rect {
    let (w, h) = size;
    for k in 0..24 {
        let r = Rect {
            x: parent.x,
            y: parent.y + parent.h + GAP + k * (h + GAP),
            w,
            h,
        };
        if within.is_some_and(|f| !r.fits_in(&f)) {
            break;
        }
        if taken
            .iter()
            .filter(|t| Some(**t) != within)
            .all(|t| !r.near(t, GAP / 2))
        {
            return r;
        }
    }
    free_spot(taken, size, Some(parent), within)
}

/// Where a card goes, as the caller asked.
#[derive(Clone, Debug, Default)]
pub struct Spot {
    /// Beside this task, which must be on the canvas.
    pub near: Option<String>,
    /// Inside this frame.
    pub frame: Option<String>,
    /// Out of any frame: one already in none stays where it is.
    pub loose: bool,
}

/// Puts a task on a canvas, or moves it there when `spot` asks for a place,
/// and returns its rect. A task already on the canvas with no place asked
/// for stays where it is. A frame too full for it grows to hold it.
pub fn place_in(
    w: &mut LocalWriter<'_>,
    canvas: &str,
    task: &str,
    spot: &Spot,
) -> anyhow::Result<Rect> {
    let cards = placed(w.tx(), canvas)?;
    let mine = cards.iter().find(|(t, _)| t == task).map(|(_, r)| *r);
    let frames = frames(w.tx(), canvas)?;
    if let (Some(r), None, None) = (mine, &spot.near, &spot.frame)
        && !(spot.loose && frame_holding(&frames, &r).is_some())
    {
        return Ok(r);
    }
    // A subtask with no place asked for goes under its parent's card, when
    // that's on this canvas.
    let parent = match (&spot.near, &spot.frame) {
        (None, None) if !spot.loose => {
            let p: Option<String> = w
                .tx()
                .query_row("SELECT parent_id FROM tasks WHERE id = ?1", [task], |r| {
                    r.get(0)
                })
                .optional()?
                .flatten();
            p.and_then(|p| cards.iter().find(|(t, _)| *t == p).map(|(_, r)| *r))
        }
        _ => None,
    };
    let size = mine.map_or(CARD, |r| (r.w, r.h));
    let near = match &spot.near {
        Some(n) => Some(
            cards
                .iter()
                .find(|(t, _)| t == n)
                .map(|(_, r)| *r)
                .ok_or_else(|| anyhow::anyhow!("that task isn't on this canvas"))?,
        ),
        None => None,
    };
    let frame = match &spot.frame {
        Some(id) => Some(
            frames
                .iter()
                .find(|f| &f.id == id)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("no frame {id:?} on this canvas"))?,
        ),
        // Beside a card in a frame, or under a parent in one, stays in that frame.
        None => near
            .or(parent)
            .and_then(|n| frame_holding(&frames, &n).cloned()),
    };
    let taken: Vec<Rect> = cards
        .iter()
        .filter(|(t, _)| t != task)
        .map(|(_, r)| *r)
        .chain(frames.iter().map(|f| f.rect))
        .collect();
    let within = frame.as_ref().map(|f| f.rect);
    let r = match parent {
        Some(p) => under_spot(&taken, size, p, within),
        None => free_spot(&taken, size, near, within),
    };
    if let Some(f) = &frame
        && !r.fits_in(&f.rect)
    {
        let grown = Rect {
            h: (r.y + r.h + GAP - f.rect.y).max(f.rect.h),
            w: (r.x + r.w + GAP - f.rect.x).max(f.rect.w),
            ..f.rect
        };
        w.set(Entity::Frame, &f.id, "rect", json!(grown.text()))?;
    }
    let id = placement_id(canvas, task);
    w.set(Entity::Placement, &id, "canvas_id", json!(canvas))?;
    w.set(Entity::Placement, &id, "task_id", json!(task))?;
    w.set(Entity::Placement, &id, "rect", json!(r.text()))?;
    w.set(Entity::Placement, &id, "deleted", json!(false))?;
    Ok(r)
}

/// Puts a task on the canvas of each of its homes, where all the work homed
/// there sits, if it isn't there yet: a subtask under its parent, placing
/// the parent first when that's homed there too.
pub fn place_at_home_in(w: &mut LocalWriter<'_>, task: &str) -> anyhow::Result<()> {
    let parent: Option<String> = w
        .tx()
        .query_row("SELECT parent_id FROM tasks WHERE id = ?1", [task], |r| {
            r.get(0)
        })
        .optional()?
        .flatten();
    let theirs = match &parent {
        Some(p) => homes_of_task(w.tx(), p)?,
        None => Vec::new(),
    };
    for home in homes_of_task(w.tx(), task)? {
        let canvas = ensure_in(w, &home)?;
        if let Some(p) = parent.as_deref().filter(|_| theirs.contains(&home)) {
            place_in(w, &canvas, p, &Spot::default())?;
        }
        place_in(w, &canvas, task, &Spot::default())?;
    }
    Ok(())
}

/// Takes a task off a canvas. The task itself stays as it is. False if it
/// wasn't on it.
pub fn unplace_in(w: &mut LocalWriter<'_>, canvas: &str, task: &str) -> anyhow::Result<bool> {
    let id = placement_id(canvas, task);
    let live: Option<bool> = w
        .tx()
        .query_row(
            "SELECT deleted = 0 FROM placements WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )
        .optional()?;
    if live != Some(true) {
        return Ok(false);
    }
    w.set(Entity::Placement, &id, "deleted", json!(true))?;
    Ok(true)
}

/// A task as a card in an outline.
struct Card {
    /// Its short id.
    key: Option<String>,
    /// The parent's short id and spaces, for a subtask.
    parent: Option<(String, Value)>,
    /// Whether each of its subtasks is done, and its spaces, leaving out
    /// canceled ones.
    subtasks: Vec<(bool, Value)>,
    title: String,
    /// None for a note.
    status: Option<String>,
    spaces: Value,
    homes: Vec<Home>,
}

fn cards(c: &Connection, ids: &[String]) -> rusqlite::Result<HashMap<String, Card>> {
    let mut stmt = c.prepare_cached(&format!(
        "SELECT t.id, t.short_id, t.title, t.status, {}, p.short_id, {}
         FROM tasks t LEFT JOIN tasks p ON p.id = t.parent_id AND p.deleted = 0
         WHERE t.id = ?1 AND t.deleted = 0",
        crate::space_items::task_all("t"),
        crate::space_items::task_all("p")
    ))?;
    let mut kids = c.prepare_cached(&format!(
        "SELECT k.status = 'done', {} FROM tasks k
         WHERE k.parent_id = ?1 AND k.deleted = 0 AND k.status != 'canceled'",
        crate::space_items::task_all("k")
    ))?;
    let list = |r: &rusqlite::Row<'_>, n: usize| -> rusqlite::Result<Value> {
        Ok(serde_json::from_str(&r.get::<_, String>(n)?).unwrap_or_default())
    };
    let mut out = HashMap::new();
    for id in ids {
        let card = stmt
            .query_row([id], |r| {
                let parent: Option<String> = r.get(5)?;
                Ok(Card {
                    key: r.get(1)?,
                    parent: match parent {
                        Some(key) => Some((key, list(r, 6)?)),
                        None => None,
                    },
                    subtasks: Vec::new(),
                    title: r.get(2)?,
                    status: r.get(3)?,
                    spaces: list(r, 4)?,
                    homes: Vec::new(),
                })
            })
            .optional()?;
        if let Some(mut card) = card {
            card.homes = homes_of_task(c, id)?;
            card.subtasks = kids
                .query_map([id], |r| Ok((r.get(0)?, list(r, 1)?)))?
                .collect::<Result<_, _>>()?;
            out.insert(id.clone(), card);
        }
    }
    Ok(out)
}

/// Tasks and notes homed here that aren't on the canvas yet (none, once the
/// app has opened it), in their order, each subtask right after its parent.
fn unplaced(c: &Connection, home: &Home, on: &HashSet<String>) -> rusqlite::Result<Vec<String>> {
    let here = match home {
        Home::Topic(_) => "t.topic_id = ?1".to_owned(),
        Home::Space(_) => crate::space_items::task_own("t", "?1"),
    };
    let mut stmt = c.prepare_cached(&format!(
        "SELECT t.id, t.parent_id FROM tasks t WHERE t.deleted = 0 AND {here}
         ORDER BY t.position, t.created_at"
    ))?;
    let rows: Vec<(String, Option<String>)> = stmt
        .query_map([home.id()], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let ids: HashSet<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
    let mut kids: HashMap<&str, Vec<&str>> = HashMap::new();
    for (id, parent) in &rows {
        if let Some(p) = parent.as_deref().filter(|p| ids.contains(p)) {
            kids.entry(p).or_default().push(id);
        }
    }
    let mut out = Vec::new();
    // Top level first; a subtask whose parent isn't listed (done, or homed
    // elsewhere) stands on its own.
    for (id, parent) in &rows {
        if parent.as_deref().is_some_and(|p| ids.contains(p)) {
            continue;
        }
        out.push(id.clone());
        for k in kids.get(id.as_str()).into_iter().flatten() {
            out.push((*k).to_owned());
        }
    }
    Ok(out.into_iter().filter(|id| !on.contains(id)).collect())
}

/// Those of these tasks that are archived, or whose parent is. Work archived
/// only with its home stays: a canvas of an archived topic shows it all.
fn put_away<'a>(
    c: &Connection,
    tasks: impl Iterator<Item = &'a String>,
) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = c.prepare_cached(
        "SELECT 1 FROM tasks t LEFT JOIN tasks p ON p.id = t.parent_id
         WHERE t.id = ?1 AND (t.archived_at IS NOT NULL OR p.archived_at IS NOT NULL)",
    )?;
    let mut out = HashSet::new();
    for id in tasks {
        if stmt.exists([id])? {
            out.insert(id.clone());
        }
    }
    Ok(out)
}

/// A canvas as an outline, for agents and the phone: its frames in reading
/// order with the cards inside each, the cards in no frame, the links
/// between cards (and to tasks off the canvas), and the open tasks and notes
/// homed here that aren't on it yet. `visible` says of a task's spaces whether
/// the caller may see it; others are left out. `home_name` names another home.
pub fn outline(
    c: &Connection,
    home: &Home,
    visible: &dyn Fn(&Value) -> bool,
    home_name: &dyn Fn(&Home) -> Option<String>,
) -> rusqlite::Result<Value> {
    let canvas = home.canvas_id();
    let frames = frames(c, &canvas)?;
    let mut placed = placed(c, &canvas)?;
    let mut on: HashSet<String> = placed.iter().map(|(t, _)| t.clone()).collect();
    let mut waiting = unplaced(c, home, &on)?;
    // Archived work is off the canvas, but keeps its place for when it's back.
    let away = put_away(c, on.iter().chain(&waiting))?;
    placed.retain(|(t, _)| !away.contains(t));
    on.retain(|t| !away.contains(t));
    waiting.retain(|t| !away.contains(t));
    let ids: Vec<String> = placed
        .iter()
        .map(|(t, _)| t.clone())
        .chain(waiting.iter().cloned())
        .collect();
    let cards = cards(c, &ids)?;
    let seen = |id: &str| cards.get(id).is_some_and(|k| visible(&k.spaces));
    let show = |id: &str| -> Value {
        let k = &cards[id];
        let mut v = json!({ "task": k.key, "title": k.title });
        match &k.status {
            Some(status) => v["status"] = json!(status),
            None => v["kind"] = json!("note"),
        }
        if let Some((p, _)) = k.parent.as_ref().filter(|(_, spaces)| visible(spaces)) {
            v["parent"] = json!(p);
        }
        let kids: Vec<bool> = k
            .subtasks
            .iter()
            .filter(|(_, spaces)| visible(spaces))
            .map(|(done, _)| *done)
            .collect();
        if !kids.is_empty() {
            let done = kids.iter().filter(|done| **done).count();
            v["subtasks"] = json!(format!("{done}/{}", kids.len()));
        }
        if !k.homes.contains(home)
            && let Some(h) = k.homes.first()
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
            if !visible(&l["task"]["spaces"]) || !seen_links.insert(id) {
                continue;
            }
            let outgoing = l["role"] != "blocked_by" && l["role"] != "came_from";
            let (from, to) = if outgoing {
                (json!(cards[task].key), l["task"]["short_id"].clone())
            } else {
                (l["task"]["short_id"].clone(), json!(cards[task].key))
            };
            let mut v = json!({ "from": from, "kind": l["kind"], "to": to });
            // Work waiting for a place shows here too.
            if !on.contains(other) && !waiting.iter().any(|w| w == other) {
                v["off_canvas"] = json!(true);
            }
            links.push(v);
        }
    }
    // Everything homed here is on the canvas; work the app hasn't laid out
    // yet counts as cards in no frame.
    loose.extend(waiting.iter().filter(|t| seen(t)).map(|t| show(t)));
    Ok(json!({
        "frames": frames_out,
        "cards": loose,
        "links": links,
    }))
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
    fn a_new_card_goes_right_of_the_one_its_near() {
        let near = r(0, 0);
        let spot = free_spot(&[near], CARD, Some(near), None);
        assert_eq!(spot, r(CARD.0 + GAP, 0));
        // Taken on the right: it goes below.
        let right = r(CARD.0 + GAP, 0);
        let spot = free_spot(&[near, right], CARD, Some(near), None);
        assert_eq!(spot, r(0, CARD.1 + GAP));
    }

    #[test]
    fn a_new_card_beside_one_keeps_out_of_other_frames() {
        let near = r(0, 0);
        let frame = Rect {
            x: CARD.0 + GAP,
            y: -50,
            w: 600,
            h: 400,
        };
        let spot = free_spot(&[near, frame], CARD, Some(near), None);
        assert!(!spot.near(&frame, 0), "{spot:?}");
        assert!(!spot.near(&near, 0), "{spot:?}");
    }

    #[test]
    fn a_card_fills_a_frame_from_the_top_left_and_then_goes_under_it() {
        let f = Rect {
            x: 100,
            y: 100,
            w: GAP + 2 * (CARD.0 + GAP),
            h: FRAME_HEADER + CARD.1 + GAP,
        };
        let first = free_spot(&[f], CARD, None, Some(f));
        assert_eq!(first, r(100 + GAP, 100 + FRAME_HEADER));
        let second = free_spot(&[f, first], CARD, None, Some(f));
        assert_eq!(second, r(100 + GAP + CARD.0 + GAP, 100 + FRAME_HEADER));
        let third = free_spot(&[f, first, second], CARD, None, Some(f));
        assert_eq!(third, r(100 + GAP, 100 + FRAME_HEADER + CARD.1 + GAP));
        assert!(!third.fits_in(&f));
    }

    #[test]
    fn with_nothing_asked_a_card_takes_the_first_free_place() {
        assert_eq!(free_spot(&[], CARD, None, None), r(0, 0));
        let a = r(0, 0);
        assert_eq!(free_spot(&[a], CARD, None, None), r(CARD.0 + GAP, 0));
        // Never inside a frame.
        let f = Rect {
            x: CARD.0 + GAP,
            y: 0,
            w: 3 * (CARD.0 + GAP),
            h: 300,
        };
        let spot = free_spot(&[a, f], CARD, None, None);
        assert!(!spot.near(&f, 0), "{spot:?}");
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
