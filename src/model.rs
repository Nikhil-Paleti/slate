//! What can be synced: the entities, their fields, and the rules for each
//! field's value. Every write, from sync or from the REST API, passes
//! through [`check`] before it touches the database.

use rusqlite::types::Value as Sql;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entity {
    Space,
    Label,
    Project,
    Task,
    Habit,
    Checkin,
    CheckItem,
    TimeEntry,
    Interest,
    Setting,
    Link,
    Canvas,
    Placement,
    Frame,
    /// A further area of a topic, task or note (see src/areas.rs).
    AreaItem,
    /// A file he added; only the server writes these (src/files).
    File,
}

impl Entity {
    pub fn table(self) -> &'static str {
        match self {
            Entity::Space => "spaces",
            Entity::Label => "labels",
            Entity::Project => "projects",
            Entity::Task => "tasks",
            Entity::Habit => "habits",
            Entity::Checkin => "checkins",
            Entity::CheckItem => "checkitems",
            Entity::TimeEntry => "timeentries",
            Entity::Interest => "interests",
            Entity::Setting => "settings",
            Entity::Link => "links",
            Entity::Canvas => "canvases",
            Entity::Placement => "placements",
            Entity::Frame => "frames",
            Entity::AreaItem => "areaitems",
            Entity::File => "files",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Entity::Space => "space",
            Entity::Label => "label",
            Entity::Project => "project",
            Entity::Task => "task",
            Entity::Habit => "habit",
            Entity::Checkin => "checkin",
            Entity::CheckItem => "checkitem",
            Entity::TimeEntry => "timeentry",
            Entity::Interest => "interest",
            Entity::Setting => "setting",
            Entity::Link => "link",
            Entity::Canvas => "canvas",
            Entity::Placement => "placement",
            Entity::Frame => "frame",
            Entity::AreaItem => "areaitem",
            Entity::File => "file",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "space" => Entity::Space,
            "label" => Entity::Label,
            "project" => Entity::Project,
            "task" => Entity::Task,
            "habit" => Entity::Habit,
            "checkin" => Entity::Checkin,
            "checkitem" => Entity::CheckItem,
            "timeentry" => Entity::TimeEntry,
            "interest" => Entity::Interest,
            "setting" => Entity::Setting,
            "link" => Entity::Link,
            "canvas" => Entity::Canvas,
            "placement" => Entity::Placement,
            "frame" => Entity::Frame,
            "areaitem" => Entity::AreaItem,
            "file" => Entity::File,
            _ => return None,
        })
    }
}

/// Why a change was turned away. The code is stable API for clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reject {
    pub code: &'static str,
    pub message: String,
}

impl Reject {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::error::Error for Reject {}

impl std::fmt::Display for Reject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

pub const PROJECT_STATUSES: &[&str] = &["planned", "active", "paused", "done", "canceled"];
/// Active interests are being worked on now; someday ones are parked.
pub const INTEREST_STATES: &[&str] = &["active", "someday", "archived"];
/// The longest estimate slate takes, in minutes: a month of days.
pub const MAX_ESTIMATE: i64 = slate_core::duration::MAX_MINUTES;
/// Minutes in a week: the most any weekly budget can be.
pub const WEEK_MIN: i64 = 60 * 24 * 7;
/// Minutes in a day.
pub const DAY_MIN: i64 = 60 * 24;

/// The longest auto-archive delay: ten years of days.
pub const MAX_ARCHIVE_DAYS: i64 = 3653;

/// The highest limit he can put on a picture's size, in MB.
pub const MAX_FILE_MB: i64 = 10_000;

/// How a task or note opens: over the whole page, or in the bar beside the list.
pub const OPEN_IN: &[&str] = &["page", "side"];

/// The views a project's page and an interest's page can open in.
pub const TOPIC_VIEWS: &[&str] = &["list", "board", "canvas"];
pub const AREA_VIEWS: &[&str] = &["tasks", "canvas"];

/// The colors the app's theme comes in: mica's accents.
pub const THEME_COLORS: &[&str] = &[
    "blue", "violet", "magenta", "red", "orange", "yellow", "green", "cyan",
];

/// The one settings row's id: settings are his, not per device.
pub const SETTINGS_ID: &str = "me";

pub const TASK_STATUSES: &[&str] = &["backlog", "todo", "in_progress", "done", "canceled"];
/// What a task is: work to do, or a note to keep.
pub const TASK_KINDS: &[&str] = &["task", "note"];
/// How two tasks are linked: the first blocks the second, the two relate,
/// or the first is the source of the second (a note that a task came from).
pub const LINK_KINDS: &[&str] = &["blocks", "relates", "source"];
/// A habit's color: one of mica's label hues, or "" for none.
pub const HABIT_COLORS: &[&str] = &[
    "", "gray", "red", "orange", "amber", "green", "teal", "blue", "purple", "pink",
];

/// Who may write a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer {
    Client,
    Server,
}

/// The kind of value a field holds.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Text(usize),
    Key,
    Color,
    /// The id of a row of this entity.
    Ref(Entity),
    /// The id of a row of this entity, or null.
    OptRef(Entity),
    Bool,
    Enum(&'static [&'static str]),
    OptEnum(&'static [&'static str]),
    Priority,
    Labels,
    OptDate,
    Date,
    Int(i64, i64),
    OptInt(i64, i64),
    Budget,
    Schedule,
    Icon,
    /// A task's short id, as `slate_core::short_id` writes one.
    ShortId,
    ServerInt,
    /// Text of at most this many characters that only the server writes.
    ServerText(usize),
    Time,
    /// A moment in Unix milliseconds, or null.
    OptAt,
    OptClock,
    Rect,
}

fn kind(entity: Entity, field: &str) -> Option<Kind> {
    use Kind::*;
    const NAME: usize = 200;
    const POSITION: usize = 64;
    const MARKDOWN: usize = 100_000;
    Some(match (entity, field) {
        (_, "deleted") => Bool,
        (Entity::Space, "name") => Text(NAME),
        (Entity::Space, "key") => Key,
        (Entity::Space, "position") => Text(POSITION),
        (Entity::Space, "weekly_min") => OptInt(0, WEEK_MIN),
        (Entity::Space, "day_min") => OptInt(1, DAY_MIN),
        (Entity::Label, "space_id") => OptRef(Entity::Space),
        (Entity::Label, "name") => Text(NAME),
        (Entity::Label, "color") => Color,
        (Entity::Project, "space_id") => Ref(Entity::Space),
        (Entity::Project, "name") => Text(NAME),
        (Entity::Project, "description") => Text(MARKDOWN),
        (Entity::Project, "status") => Enum(PROJECT_STATUSES),
        (Entity::Project, "color") => Enum(HABIT_COLORS),
        (Entity::Project, "position") => Text(POSITION),
        (Entity::Project, "interest_id") => OptRef(Entity::Interest),
        (Entity::Project, "archived_at") => OptAt,
        (Entity::Task, "space_id") => Ref(Entity::Space),
        (Entity::Task, "project_id") => OptRef(Entity::Project),
        (Entity::Task, "parent_id") => OptRef(Entity::Task),
        (Entity::Task, "title") => Text(500),
        (Entity::Task, "description") => Text(MARKDOWN),
        (Entity::Task, "status") => Enum(TASK_STATUSES),
        (Entity::Task, "priority") => Priority,
        (Entity::Task, "labels") => Labels,
        (Entity::Task, "due") => OptDate,
        (Entity::Task, "position") => Text(POSITION),
        (Entity::Task, "short_id") => ShortId,
        (Entity::Task, "old_id") => ServerText(NAME),
        (Entity::Task, "interest_id") => OptRef(Entity::Interest),
        (Entity::Task, "estimate") => OptInt(1, MAX_ESTIMATE),
        (Entity::Task, "do_on") => OptDate,
        (Entity::Task, "do_at") => OptClock,
        (Entity::Task, "kind") => Enum(TASK_KINDS),
        (Entity::Task, "archived_at") => OptAt,
        (Entity::Habit, "space_id") => Ref(Entity::Space),
        (Entity::Habit, "name") => Text(NAME),
        (Entity::Habit, "notes") => Text(MARKDOWN),
        (Entity::Habit, "schedule") => Schedule,
        (Entity::Habit, "target") => Int(1, 99),
        (Entity::Habit, "starts") => OptDate,
        (Entity::Habit, "archived") => Bool,
        (Entity::Habit, "position") => Text(POSITION),
        (Entity::Habit, "color") => Enum(HABIT_COLORS),
        (Entity::Habit, "icon") => Icon,
        (Entity::Habit, "interest_id") => OptRef(Entity::Interest),
        (Entity::Habit, "minutes") => OptInt(1, DAY_MIN),
        (Entity::Checkin, "habit_id") => Ref(Entity::Habit),
        (Entity::Checkin, "date") => Date,
        (Entity::Checkin, "count") => Int(0, 999),
        (Entity::Checkin, "skipped") => Bool,
        (Entity::CheckItem, "task_id") => Ref(Entity::Task),
        (Entity::CheckItem, "text") => Text(500),
        (Entity::CheckItem, "done") => Bool,
        (Entity::CheckItem, "position") => Text(POSITION),
        (Entity::TimeEntry, "task_id") => Ref(Entity::Task),
        (Entity::TimeEntry, "started_at") => Time,
        (Entity::TimeEntry, "ended_at") => Time,
        (Entity::TimeEntry, "note") => Text(500),
        // The agent whose tool call made the entry; set by the server.
        (Entity::TimeEntry, "agent") => ServerText(NAME),
        (Entity::Interest, "name") => Text(NAME),
        (Entity::Interest, "why") => Text(500),
        (Entity::Interest, "notes") => Text(MARKDOWN),
        (Entity::Interest, "state") => Enum(INTEREST_STATES),
        (Entity::Interest, "color") => Enum(HABIT_COLORS),
        (Entity::Interest, "icon") => Icon,
        (Entity::Interest, "position") => Text(POSITION),
        (Entity::Interest, "budget") => Budget,
        (Entity::Setting, "evening_at") => OptClock,
        (Entity::Setting, "week_start") => OptInt(0, 6),
        (Entity::Setting, "archive_after_days") => OptInt(1, MAX_ARCHIVE_DAYS),
        (Entity::Setting, "open_in") => OptEnum(OPEN_IN),
        (Entity::Setting, "topic_view") => OptEnum(TOPIC_VIEWS),
        (Entity::Setting, "area_view") => OptEnum(AREA_VIEWS),
        (Entity::Setting, "theme_color") => OptEnum(THEME_COLORS),
        (Entity::Setting, "expand_subtasks") => Bool,
        (Entity::Setting, "file_max_mb") => OptInt(1, MAX_FILE_MB),
        (Entity::Setting, "remove_files_after_days") => OptInt(1, MAX_ARCHIVE_DAYS),
        (Entity::Link, "from_id") => Ref(Entity::Task),
        (Entity::Link, "to_id") => Ref(Entity::Task),
        (Entity::Link, "kind") => Enum(LINK_KINDS),
        (Entity::Canvas, "project_id") => OptRef(Entity::Project),
        (Entity::Canvas, "interest_id") => OptRef(Entity::Interest),
        (Entity::Placement, "canvas_id") => Ref(Entity::Canvas),
        (Entity::Placement, "task_id") => Ref(Entity::Task),
        (Entity::Placement, "rect") => Rect,
        (Entity::Frame, "canvas_id") => Ref(Entity::Canvas),
        (Entity::Frame, "name") => Text(NAME),
        (Entity::Frame, "color") => Enum(HABIT_COLORS),
        (Entity::Frame, "rect") => Rect,
        (Entity::Frame, "lane") => OptEnum(TASK_STATUSES),
        (Entity::AreaItem, "project_id") => Ref(Entity::Project),
        (Entity::AreaItem, "interest_id") => Ref(Entity::Interest),
        (Entity::AreaItem, "task_id") => Ref(Entity::Task),
        (Entity::File, "name" | "mime") => ServerText(NAME),
        (Entity::File, "size" | "width" | "height") => ServerInt,
        _ => return None,
    })
}

/// The entity a field's id points at, for a field that holds one.
pub fn reference(entity: Entity, field: &str) -> Option<Entity> {
    match kind(entity, field)? {
        Kind::Ref(to) | Kind::OptRef(to) => Some(to),
        _ => None,
    }
}

/// Checks one field's value and returns what to store in its column.
pub fn check(entity: Entity, field: &str, value: &Value, who: Writer) -> Result<Sql, Reject> {
    let Some(kind) = kind(entity, field) else {
        return Err(Reject::new(
            "unknown_field",
            format!("{} has no field {field:?}", entity.as_str()),
        ));
    };
    let bad = |what: &str| Reject::new("invalid_value", format!("{field} must be {what}"));
    match kind {
        Kind::ServerInt | Kind::ServerText(_) if who == Writer::Client => Err(Reject::new(
            "read_only",
            format!("{field} is set by the server"),
        )),
        Kind::ServerInt => value
            .as_i64()
            .map(Sql::Integer)
            .ok_or_else(|| bad("an integer")),
        Kind::ServerText(max) => match value.as_str() {
            Some(s) if s.chars().count() <= max => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad(&format!("a string of at most {max} characters"))),
        },
        Kind::ShortId => match value.as_str() {
            Some(s) if slate_core::short_id::read(s).as_deref() == Some(s) => {
                Ok(Sql::Text(s.to_owned()))
            }
            _ => Err(bad(
                "8 of the digits and the small letters but i, l, o and u",
            )),
        },
        Kind::Text(max) => match value.as_str() {
            Some(s) if s.chars().count() <= max => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad(&format!("a string of at most {max} characters"))),
        },
        Kind::Key => match value.as_str() {
            Some(s) if valid_key(s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad("1-5 capital letters or digits, starting with a letter")),
        },
        Kind::Color => match value.as_str() {
            Some(s) if valid_color(s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad("a #rrggbb color")),
        },
        Kind::Ref(_) => match value.as_str() {
            Some(s) if valid_id(s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad("an id")),
        },
        Kind::OptRef(_) => match value {
            Value::Null => Ok(Sql::Null),
            Value::String(s) if valid_id(s) => Ok(Sql::Text(s.clone())),
            _ => Err(bad("an id or null")),
        },
        Kind::Bool => value
            .as_bool()
            .map(|b| Sql::Integer(b.into()))
            .ok_or_else(|| bad("true or false")),
        Kind::Enum(allowed) => match value.as_str() {
            Some(s) if allowed.contains(&s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad(&format!("one of {}", allowed.join(", ")))),
        },
        Kind::OptEnum(allowed) => match value {
            Value::Null => Ok(Sql::Null),
            Value::String(s) if allowed.contains(&s.as_str()) => Ok(Sql::Text(s.clone())),
            _ => Err(bad(&format!("one of {}, or null", allowed.join(", ")))),
        },
        Kind::Priority => match value.as_i64() {
            Some(p @ 0..=4) => Ok(Sql::Integer(p)),
            _ => Err(bad("0 (none), 1 (urgent), 2 (high), 3 (medium) or 4 (low)")),
        },
        Kind::Labels => {
            let ids: Vec<&str> = value
                .as_array()
                .and_then(|a| a.iter().map(Value::as_str).collect())
                .ok_or_else(|| bad("an array of label ids"))?;
            let mut seen = std::collections::HashSet::new();
            if ids.len() > 50 || !ids.iter().all(|id| valid_id(id) && seen.insert(*id)) {
                return Err(bad("at most 50 distinct label ids"));
            }
            Ok(Sql::Text(value.to_string()))
        }
        Kind::OptDate => match value {
            Value::Null => Ok(Sql::Null),
            Value::String(s) if valid_date(s) => Ok(Sql::Text(s.clone())),
            _ => Err(bad("a YYYY-MM-DD date or null")),
        },
        Kind::Date => match value.as_str() {
            Some(s) if valid_date(s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad("a YYYY-MM-DD date")),
        },
        Kind::Int(lo, hi) => match value.as_i64() {
            Some(n) if (lo..=hi).contains(&n) => Ok(Sql::Integer(n)),
            _ => Err(bad(&format!("a whole number from {lo} to {hi}"))),
        },
        Kind::OptInt(lo, hi) => match value {
            Value::Null => Ok(Sql::Null),
            v => match v.as_i64() {
                Some(n) if (lo..=hi).contains(&n) => Ok(Sql::Integer(n)),
                _ => Err(bad(&format!("a whole number from {lo} to {hi}, or null"))),
            },
        },
        Kind::Budget => match valid_budget(value) {
            Some(Value::Null) => Ok(Sql::Null),
            Some(canonical) => Ok(Sql::Text(canonical.to_string())),
            None => Err(bad(
                r#"minutes a week per space, like {"<space id>": 240}, or null"#,
            )),
        },
        Kind::Time => match value.as_i64() {
            Some(ms) if valid_time(ms) => Ok(Sql::Integer(ms)),
            _ => Err(bad("a time in Unix milliseconds")),
        },
        Kind::OptAt => match value {
            Value::Null => Ok(Sql::Null),
            v => match v.as_i64() {
                Some(ms) if valid_time(ms) => Ok(Sql::Integer(ms)),
                _ => Err(bad("a time in Unix milliseconds, or null")),
            },
        },
        Kind::Rect => match value.as_str() {
            Some(s) if valid_rect(s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad(&format!(
                "\"x,y,w,h\": whole numbers, x and y within {MAX_PLANE}, w and h from 0 to {MAX_SIDE}"
            ))),
        },
        Kind::OptClock => match value {
            Value::Null => Ok(Sql::Null),
            Value::String(s) if valid_clock(s) => Ok(Sql::Text(s.clone())),
            _ => Err(bad("a 24-hour HH:MM time or null")),
        },
        Kind::Icon => match value.as_str() {
            Some(s) if valid_icon(s) => Ok(Sql::Text(s.to_owned())),
            _ => Err(bad(
                "an icon name (lowercase letters, digits and -, at most 32), or \"\"",
            )),
        },
        Kind::Schedule => match valid_schedule(value) {
            Some(canonical) => Ok(Sql::Text(canonical.to_string())),
            None => Err(bad(
                r#"{"every":"day"}, {"days":[1,3,5]} (Monday = 1) or {"per_week":3}"#,
            )),
        },
    }
}

/// A habit's schedule, in the one form slate stores: every day, set
/// weekdays (Monday = 1 ... Sunday = 7, sorted, no repeats) or a number of
/// days a week.
pub fn valid_schedule(value: &Value) -> Option<Value> {
    let obj = value.as_object().filter(|o| o.len() == 1)?;
    let (key, v) = obj.iter().next()?;
    match key.as_str() {
        "every" if v == "day" => Some(serde_json::json!({ "every": "day" })),
        "days" => {
            let mut days: Vec<i64> = v
                .as_array()?
                .iter()
                .map(Value::as_i64)
                .collect::<Option<_>>()?;
            days.sort_unstable();
            days.dedup();
            let ok = !days.is_empty()
                && days.len() == v.as_array()?.len()
                && days.iter().all(|d| (1..=7).contains(d));
            ok.then(|| serde_json::json!({ "days": days }))
        }
        "per_week" => v
            .as_i64()
            .filter(|n| (1..=7).contains(n))
            .map(|n| serde_json::json!({ "per_week": n })),
        _ => None,
    }
}

/// Earliest and latest times slate takes: 2000-01-01 and 2100-01-01 (UTC),
/// so a time sent in seconds instead of milliseconds is turned away.
pub const TIME_RANGE: std::ops::RangeInclusive<i64> = 946_684_800_000..=4_102_444_800_000;

pub fn valid_time(ms: i64) -> bool {
    TIME_RANGE.contains(&ms)
}

/// Ids are made by clients: 1-64 ASCII letters, digits, `_` or `-`.
pub fn valid_id(s: &str) -> bool {
    crate::hlc::valid_node(s)
}

fn valid_key(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=5).contains(&b.len())
        && b[0].is_ascii_uppercase()
        && b.iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// An icon name like `book` or `arrow-up`, or "" for none. The app draws
/// a plain dot for a name its icon set doesn't have.
fn valid_icon(s: &str) -> bool {
    s.is_empty()
        || (s.len() <= 32
            && s.as_bytes()[0].is_ascii_lowercase()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// A time of day in 24-hour HH:MM form, 00:00 to 23:59.
/// How far from the middle a canvas reaches, either way, in its own units.
pub const MAX_PLANE: i64 = 10_000_000;
/// The widest or tallest anything on a canvas can be.
pub const MAX_SIDE: i64 = 100_000;

/// A place on a canvas: "x,y,w,h", whole numbers. A width or height of 0
/// lets the app choose.
pub fn valid_rect(s: &str) -> bool {
    let parts: Vec<Option<i64>> = s.split(',').map(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [Some(x), Some(y), Some(w), Some(h)] => {
            x.abs() <= MAX_PLANE
                && y.abs() <= MAX_PLANE
                && (0..=MAX_SIDE).contains(w)
                && (0..=MAX_SIDE).contains(h)
                && !s.contains(['+', ' '])
        }
        _ => false,
    }
}

pub fn valid_clock(s: &str) -> bool {
    slate_core::clock::is_hhmm(s)
}

/// A real calendar date in YYYY-MM-DD form.
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let p = &s[r];
        p.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| p.parse().ok())?
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// An interest's budget: space id to minutes a week. Spaces with 0 are
/// dropped, and an empty budget is stored as null.
fn valid_budget(value: &Value) -> Option<Value> {
    let map = match value {
        Value::Null => return Some(Value::Null),
        Value::Object(m) => m,
        _ => return None,
    };
    let mut out = serde_json::Map::new();
    for (space, minutes) in map {
        let m = minutes.as_i64().filter(|m| (0..=WEEK_MIN).contains(m))?;
        if space.is_empty() || space.len() > 64 {
            return None;
        }
        if m > 0 {
            out.insert(space.clone(), Value::from(m));
        }
    }
    Some(if out.is_empty() {
        Value::Null
    } else {
        Value::Object(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok(e: Entity, f: &str, v: Value) -> Sql {
        check(e, f, &v, Writer::Client).unwrap()
    }

    fn code(e: Entity, f: &str, v: Value) -> &'static str {
        check(e, f, &v, Writer::Client).unwrap_err().code
    }

    #[test]
    fn accepts_good_values() {
        assert_eq!(
            ok(Entity::Task, "title", json!("Ship it")),
            Sql::Text("Ship it".into())
        );
        assert_eq!(ok(Entity::Task, "priority", json!(2)), Sql::Integer(2));
        assert_eq!(ok(Entity::Task, "deleted", json!(true)), Sql::Integer(1));
        assert_eq!(ok(Entity::Task, "parent_id", json!(null)), Sql::Null);
        assert_eq!(
            ok(Entity::Task, "due", json!("2028-02-29")),
            Sql::Text("2028-02-29".into())
        );
        assert_eq!(
            ok(Entity::Task, "labels", json!(["a", "b"])),
            Sql::Text(r#"["a","b"]"#.into())
        );
        assert_eq!(
            ok(Entity::Space, "key", json!("WRK")),
            Sql::Text("WRK".into())
        );
        assert_eq!(
            ok(Entity::Label, "color", json!("#ff8800")),
            Sql::Text("#ff8800".into())
        );
    }

    #[test]
    fn rejects_bad_values() {
        assert_eq!(code(Entity::Task, "nope", json!(1)), "unknown_field");
        assert_eq!(
            code(Entity::Space, "status", json!("todo")),
            "unknown_field"
        );
        assert_eq!(
            code(Entity::Task, "status", json!("doing")),
            "invalid_value"
        );
        assert_eq!(code(Entity::Task, "priority", json!(5)), "invalid_value");
        assert_eq!(
            code(Entity::Task, "due", json!("2027-02-29")),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::Task, "labels", json!(["a", "a"])),
            "invalid_value"
        );
        assert_eq!(code(Entity::Task, "space_id", json!(null)), "invalid_value");
        assert_eq!(
            code(Entity::Task, "title", json!("x".repeat(501))),
            "invalid_value"
        );
        assert_eq!(code(Entity::Space, "key", json!("wrk")), "invalid_value");
        assert_eq!(code(Entity::Label, "color", json!("red")), "invalid_value");
    }

    #[test]
    fn clock_fields() {
        assert_eq!(
            ok(Entity::Setting, "evening_at", json!("21:30")),
            Sql::Text("21:30".into())
        );
        assert_eq!(
            ok(Entity::Setting, "evening_at", json!("00:00")),
            Sql::Text("00:00".into())
        );
        assert_eq!(ok(Entity::Setting, "evening_at", json!(null)), Sql::Null);
        for bad in ["24:00", "9:30", "09:60", "0930", "ab:cd", "09:30:00", ""] {
            assert_eq!(
                code(Entity::Setting, "evening_at", json!(bad)),
                "invalid_value",
                "{bad}"
            );
        }
        assert_eq!(
            code(Entity::Setting, "evening_at", json!(930)),
            "invalid_value"
        );
    }

    #[test]
    fn a_week_starts_on_a_day_from_sunday_to_saturday() {
        assert_eq!(ok(Entity::Setting, "week_start", json!(0)), Sql::Integer(0));
        assert_eq!(ok(Entity::Setting, "week_start", json!(6)), Sql::Integer(6));
        assert_eq!(ok(Entity::Setting, "week_start", json!(null)), Sql::Null);
        for bad in [json!(7), json!(-1), json!("monday"), json!(1.5)] {
            assert_eq!(
                code(Entity::Setting, "week_start", bad.clone()),
                "invalid_value",
                "{bad}"
            );
        }
    }

    #[test]
    fn topics_and_areas_open_in_a_view_they_have() {
        for (field, good, bad) in [
            ("topic_view", TOPIC_VIEWS, "tasks"),
            ("area_view", AREA_VIEWS, "board"),
        ] {
            for view in good {
                assert_eq!(
                    ok(Entity::Setting, field, json!(view)),
                    Sql::Text((*view).into())
                );
            }
            assert_eq!(ok(Entity::Setting, field, json!(null)), Sql::Null);
            assert_eq!(code(Entity::Setting, field, json!(bad)), "invalid_value");
        }
    }

    #[test]
    fn the_theme_takes_a_color_it_has() {
        for good in THEME_COLORS {
            assert_eq!(
                ok(Entity::Setting, "theme_color", json!(good)),
                Sql::Text((*good).into())
            );
        }
        assert_eq!(ok(Entity::Setting, "theme_color", json!(null)), Sql::Null);
        for bad in [json!("teal"), json!("#0b57d0"), json!("")] {
            assert_eq!(
                code(Entity::Setting, "theme_color", bad.clone()),
                "invalid_value",
                "{bad}"
            );
        }
    }

    #[test]
    fn tasks_open_as_a_page_or_in_the_side_bar() {
        for good in ["page", "side"] {
            assert_eq!(
                ok(Entity::Setting, "open_in", json!(good)),
                Sql::Text(good.into())
            );
        }
        assert_eq!(ok(Entity::Setting, "open_in", json!(null)), Sql::Null);
        for bad in [json!("popup"), json!(""), json!(1)] {
            assert_eq!(
                code(Entity::Setting, "open_in", bad.clone()),
                "invalid_value",
                "{bad}"
            );
        }
    }

    #[test]
    fn a_task_takes_a_time_of_day() {
        assert_eq!(
            ok(Entity::Task, "do_at", json!("09:30")),
            Sql::Text("09:30".into())
        );
        assert_eq!(ok(Entity::Task, "do_at", json!(null)), Sql::Null);
        assert_eq!(
            code(Entity::Task, "do_at", json!("9:30am")),
            "invalid_value"
        );
    }

    #[test]
    fn estimate_fields() {
        assert_eq!(ok(Entity::Task, "estimate", json!(90)), Sql::Integer(90));
        assert_eq!(ok(Entity::Task, "estimate", json!(null)), Sql::Null);
        assert_eq!(code(Entity::Task, "estimate", json!(0)), "invalid_value");
        assert_eq!(code(Entity::Task, "estimate", json!(1.5)), "invalid_value");
        assert_eq!(
            code(Entity::Task, "estimate", json!(MAX_ESTIMATE + 1)),
            "invalid_value"
        );
        assert_eq!(code(Entity::Task, "estimate", json!("1h")), "invalid_value");
        assert_eq!(
            ok(Entity::Task, "do_on", json!("2026-12-18")),
            Sql::Text("2026-12-18".into())
        );
        assert_eq!(ok(Entity::Task, "do_on", json!(null)), Sql::Null);
        assert_eq!(code(Entity::Task, "do_on", json!("fri")), "invalid_value");
    }

    #[test]
    fn task_kinds() {
        assert_eq!(
            ok(Entity::Task, "kind", json!("note")),
            Sql::Text("note".into())
        );
        assert_eq!(
            ok(Entity::Task, "kind", json!("task")),
            Sql::Text("task".into())
        );
        assert_eq!(code(Entity::Task, "kind", json!("idea")), "invalid_value");
        assert_eq!(code(Entity::Task, "kind", json!(null)), "invalid_value");
        assert_eq!(
            code(Entity::Project, "kind", json!("note")),
            "unknown_field"
        );
    }

    #[test]
    fn references_name_their_entity() {
        for (entity, field, to) in [
            (Entity::Label, "space_id", Entity::Space),
            (Entity::Task, "parent_id", Entity::Task),
            (Entity::Task, "interest_id", Entity::Interest),
            (Entity::Checkin, "habit_id", Entity::Habit),
            (Entity::Link, "to_id", Entity::Task),
            (Entity::Placement, "canvas_id", Entity::Canvas),
        ] {
            assert_eq!(reference(entity, field), Some(to), "{field}");
        }
        assert_eq!(reference(Entity::Task, "title"), None);
        assert_eq!(reference(Entity::Task, "nope"), None);
    }

    #[test]
    fn budget_fields() {
        assert_eq!(
            ok(Entity::Space, "weekly_min", json!(2400)),
            Sql::Integer(2400)
        );
        assert_eq!(ok(Entity::Space, "weekly_min", json!(0)), Sql::Integer(0));
        assert_eq!(ok(Entity::Space, "weekly_min", json!(null)), Sql::Null);
        assert_eq!(
            code(Entity::Space, "weekly_min", json!(WEEK_MIN + 1)),
            "invalid_value"
        );
        assert_eq!(code(Entity::Space, "day_min", json!(0)), "invalid_value");
        assert_eq!(ok(Entity::Habit, "minutes", json!(30)), Sql::Integer(30));
        assert_eq!(
            code(Entity::Habit, "minutes", json!(DAY_MIN + 1)),
            "invalid_value"
        );
        assert_eq!(
            ok(
                Entity::Interest,
                "budget",
                json!({"w": 240, "p": 0, "a": 60})
            ),
            Sql::Text(r#"{"a":60,"w":240}"#.into())
        );
        assert_eq!(ok(Entity::Interest, "budget", json!({"p": 0})), Sql::Null);
        assert_eq!(ok(Entity::Interest, "budget", json!(null)), Sql::Null);
        assert_eq!(
            code(Entity::Interest, "budget", json!(240)),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::Interest, "budget", json!({"w": "4h"})),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::Interest, "budget", json!({"w": -1})),
            "invalid_value"
        );
        assert_eq!(code(Entity::Habit, "estimate", json!(30)), "unknown_field");
    }

    #[test]
    fn habit_fields() {
        assert_eq!(ok(Entity::Habit, "target", json!(3)), Sql::Integer(3));
        assert_eq!(code(Entity::Habit, "target", json!(0)), "invalid_value");
        assert_eq!(
            ok(Entity::Habit, "color", json!("teal")),
            Sql::Text("teal".into())
        );
        assert_eq!(ok(Entity::Habit, "color", json!("")), Sql::Text("".into()));
        assert_eq!(
            code(Entity::Habit, "color", json!("#12a594")),
            "invalid_value"
        );
        assert_eq!(code(Entity::Habit, "color", json!(null)), "invalid_value");
        assert_eq!(
            ok(Entity::Habit, "icon", json!("arrow-up")),
            Sql::Text("arrow-up".into())
        );
        assert_eq!(ok(Entity::Habit, "icon", json!("")), Sql::Text("".into()));
        for bad in [
            json!("Book"),
            json!("-x"),
            json!("a b"),
            json!("x".repeat(33)),
            json!(1),
        ] {
            assert_eq!(code(Entity::Habit, "icon", bad), "invalid_value");
        }
        assert_eq!(ok(Entity::Checkin, "count", json!(0)), Sql::Integer(0));
        assert_eq!(code(Entity::Checkin, "count", json!(-1)), "invalid_value");
        assert_eq!(code(Entity::Checkin, "date", json!(null)), "invalid_value");
        assert_eq!(code(Entity::Checkin, "title", json!("x")), "unknown_field");
        assert_eq!(
            code(Entity::Habit, "status", json!("todo")),
            "unknown_field"
        );
    }

    #[test]
    fn interest_fields() {
        assert_eq!(
            ok(Entity::Interest, "state", json!("someday")),
            Sql::Text("someday".into())
        );
        assert_eq!(
            code(Entity::Interest, "state", json!("paused")),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::Interest, "state", json!(null)),
            "invalid_value"
        );
        assert_eq!(
            ok(Entity::Interest, "why", json!("Faster training at work")),
            Sql::Text("Faster training at work".into())
        );
        assert_eq!(
            code(Entity::Interest, "why", json!("x".repeat(501))),
            "invalid_value"
        );
        assert_eq!(
            ok(Entity::Interest, "color", json!("teal")),
            Sql::Text("teal".into())
        );
        assert_eq!(
            ok(Entity::Interest, "icon", json!("cpu")),
            Sql::Text("cpu".into())
        );
        assert_eq!(
            code(Entity::Interest, "space_id", json!("w")),
            "unknown_field"
        );
        for entity in [Entity::Project, Entity::Task, Entity::Habit] {
            assert_eq!(ok(entity, "interest_id", json!(null)), Sql::Null);
            assert_eq!(
                ok(entity, "interest_id", json!("rl")),
                Sql::Text("rl".into())
            );
        }
        assert_eq!(
            code(Entity::Checkin, "interest_id", json!("rl")),
            "unknown_field"
        );
    }

    #[test]
    fn link_fields() {
        assert_eq!(
            ok(Entity::Link, "from_id", json!("a")),
            Sql::Text("a".into())
        );
        assert_eq!(ok(Entity::Link, "to_id", json!("b")), Sql::Text("b".into()));
        for kind in LINK_KINDS {
            assert_eq!(
                ok(Entity::Link, "kind", json!(kind)),
                Sql::Text((*kind).into())
            );
        }
        assert_eq!(code(Entity::Link, "kind", json!("parent")), "invalid_value");
        assert_eq!(code(Entity::Link, "from_id", json!(null)), "invalid_value");
        assert_eq!(code(Entity::Link, "label", json!("x")), "unknown_field");
        assert_eq!(Entity::parse("link"), Some(Entity::Link));
        assert_eq!(Entity::Link.table(), "links");
    }

    #[test]
    fn canvas_fields() {
        assert_eq!(
            ok(Entity::Canvas, "project_id", json!("pr")),
            Sql::Text("pr".into())
        );
        assert_eq!(ok(Entity::Canvas, "interest_id", json!(null)), Sql::Null);
        assert_eq!(
            code(Entity::Canvas, "space_id", json!("w")),
            "unknown_field"
        );
        assert_eq!(Entity::parse("canvas"), Some(Entity::Canvas));
        assert_eq!(Entity::Canvas.table(), "canvases");
    }

    #[test]
    fn placement_fields() {
        for rect in ["0,0,0,0", "-120,48,240,96", "10000000,-10000000,100000,0"] {
            assert_eq!(
                ok(Entity::Placement, "rect", json!(rect)),
                Sql::Text(rect.into())
            );
        }
        for rect in [
            "1,2,3",
            "1,2,3,4,5",
            "a,2,3,4",
            "1.5,2,3,4",
            "1,2,-3,4",
            "1,2,3,100001",
            "10000001,0,1,1",
            "+1,2,3,4",
            " 1,2,3,4",
            "",
            "1,,3,4",
        ] {
            assert_eq!(
                code(Entity::Placement, "rect", json!(rect)),
                "invalid_value",
                "{rect}"
            );
        }
        assert_eq!(
            code(Entity::Placement, "rect", json!([1, 2, 3, 4])),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::Placement, "task_id", json!(null)),
            "invalid_value"
        );
        assert_eq!(Entity::parse("placement"), Some(Entity::Placement));
    }

    #[test]
    fn frame_fields() {
        assert_eq!(
            ok(Entity::Frame, "name", json!("Cabinets")),
            Sql::Text("Cabinets".into())
        );
        assert_eq!(
            ok(Entity::Frame, "color", json!("amber")),
            Sql::Text("amber".into())
        );
        assert_eq!(ok(Entity::Frame, "color", json!("")), Sql::Text("".into()));
        assert_eq!(
            ok(Entity::Frame, "rect", json!("0,0,568,372")),
            Sql::Text("0,0,568,372".into())
        );
        assert_eq!(
            ok(Entity::Frame, "lane", json!("done")),
            Sql::Text("done".into())
        );
        assert_eq!(ok(Entity::Frame, "lane", json!(null)), Sql::Null);
        assert_eq!(code(Entity::Frame, "lane", json!("later")), "invalid_value");
        assert_eq!(
            code(Entity::Frame, "color", json!("#ff0000")),
            "invalid_value"
        );
        assert_eq!(code(Entity::Frame, "rect", json!("0,0")), "invalid_value");
        assert_eq!(Entity::parse("frame"), Some(Entity::Frame));
    }

    #[test]
    fn archive_fields() {
        let t = 1_800_000_000_000_i64;
        for entity in [Entity::Task, Entity::Project] {
            assert_eq!(ok(entity, "archived_at", json!(t)), Sql::Integer(t));
            assert_eq!(ok(entity, "archived_at", json!(null)), Sql::Null);
            assert_eq!(code(entity, "archived_at", json!(true)), "invalid_value");
            assert_eq!(
                code(entity, "archived_at", json!(1_800_000_000)),
                "invalid_value",
                "seconds, not ms"
            );
        }
    }

    #[test]
    fn checkitem_fields() {
        assert_eq!(ok(Entity::CheckItem, "done", json!(true)), Sql::Integer(1));
        assert_eq!(
            ok(Entity::CheckItem, "text", json!("Eggs")),
            Sql::Text("Eggs".into())
        );
        assert_eq!(
            code(Entity::CheckItem, "text", json!("x".repeat(501))),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::CheckItem, "task_id", json!(null)),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::CheckItem, "status", json!("done")),
            "unknown_field"
        );
        assert_eq!(Entity::parse("checkitem"), Some(Entity::CheckItem));
    }

    #[test]
    fn timeentry_fields() {
        let t = 1_800_000_000_000_i64;
        assert_eq!(
            ok(Entity::TimeEntry, "started_at", json!(t)),
            Sql::Integer(t)
        );
        assert_eq!(ok(Entity::TimeEntry, "ended_at", json!(t)), Sql::Integer(t));
        assert_eq!(
            code(Entity::TimeEntry, "started_at", json!(null)),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::TimeEntry, "started_at", json!(1_800_000_000)),
            "invalid_value",
            "seconds, not ms"
        );
        assert_eq!(
            code(Entity::TimeEntry, "ended_at", json!("10:00")),
            "invalid_value"
        );
        assert_eq!(
            code(Entity::TimeEntry, "ended_at", json!(null)),
            "invalid_value",
            "an entry always has its end"
        );
        assert_eq!(
            code(Entity::TimeEntry, "minutes", json!(5)),
            "unknown_field"
        );
        assert_eq!(Entity::parse("timeentry"), Some(Entity::TimeEntry));
    }

    #[test]
    fn schedules() {
        let sched = |v: Value| ok(Entity::Habit, "schedule", v);
        assert_eq!(
            sched(json!({"every": "day"})),
            Sql::Text(r#"{"every":"day"}"#.into())
        );
        assert_eq!(
            sched(json!({"days": [5, 1, 3]})),
            Sql::Text(r#"{"days":[1,3,5]}"#.into())
        );
        assert_eq!(
            sched(json!({"per_week": 3})),
            Sql::Text(r#"{"per_week":3}"#.into())
        );
        for bad in [
            json!({"every": "week"}),
            json!({"days": []}),
            json!({"days": [0]}),
            json!({"days": [8]}),
            json!({"days": [1, 1]}),
            json!({"per_week": 0}),
            json!({"per_week": 8}),
            json!({"every": "day", "per_week": 2}),
            json!("daily"),
        ] {
            assert_eq!(
                code(Entity::Habit, "schedule", bad.clone()),
                "invalid_value",
                "{bad}"
            );
        }
    }

    #[test]
    fn task_ids() {
        assert_eq!(
            ok(Entity::Task, "short_id", json!("7k3m9x2q")),
            Sql::Text("7k3m9x2q".into())
        );
        for bad in [
            json!("7K3M9X2Q"),
            json!("7k3m9x2"),
            json!("7k3m9x2l"),
            json!(null),
        ] {
            assert_eq!(code(Entity::Task, "short_id", bad), "invalid_value");
        }
        assert_eq!(code(Entity::Task, "old_id", json!("PER-1")), "read_only");
    }

    #[test]
    fn dates() {
        for good in ["2026-12-06", "2000-02-29", "1999-12-31"] {
            assert!(valid_date(good), "{good}");
        }
        for bad in [
            "2026-13-01",
            "2026-00-10",
            "1900-02-29",
            "2026-1-01",
            "2026-12-6x",
            "+026-12-06",
        ] {
            assert!(!valid_date(bad), "{bad}");
        }
    }
}

/// Writes what the server syncs (each kind of row, its fields and a fresh
/// row's defaults) to `web/src/lib/test/schema.json`, which the web app's
/// tests check `blank()` and `ENTITIES` against. Fails when the committed
/// file is stale, after writing the new one: commit it.
#[cfg(test)]
mod schema_fixture {
    use super::*;
    use serde_json::{Map, json};

    /// Every entity. The match fails to compile when one is added.
    fn all() -> Vec<Entity> {
        use Entity::*;
        let all = vec![
            Space, Label, Interest, Project, Task, Habit, Checkin, CheckItem, TimeEntry, Setting,
            Link, Canvas, Placement, Frame, AreaItem, File,
        ];
        for e in &all {
            match e {
                Space | Label | Interest | Project | Task | Habit | Checkin | CheckItem
                | TimeEntry | Setting | Link | Canvas | Placement | Frame | AreaItem | File => {}
            }
        }
        all
    }

    /// A column's SQL default as the value a client sees.
    fn default_of(kind: Kind, sql: Option<String>) -> Value {
        let Some(sql) = sql else { return Value::Null };
        if sql.eq_ignore_ascii_case("null") {
            return Value::Null;
        }
        let v = match sql.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
            Some(text) => Value::String(text.replace("''", "'")),
            None => sql
                .parse::<i64>()
                .map(Value::from)
                .unwrap_or_else(|_| panic!("default {sql}")),
        };
        match (kind, &v) {
            (Kind::Bool, Value::Number(n)) => Value::Bool(n.as_i64() != Some(0)),
            (Kind::Labels | Kind::Schedule | Kind::Budget, Value::String(s)) => {
                serde_json::from_str(s).unwrap_or(v)
            }
            _ => v,
        }
    }

    fn schema() -> Value {
        let conn = crate::db::Db::open_in_memory().unwrap().into_connection();
        let mut out = Map::new();
        for e in all() {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT name, dflt_value FROM pragma_table_info('{}') ORDER BY cid",
                    e.table()
                ))
                .unwrap();
            let cols = stmt
                .query_map([], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                })
                .unwrap()
                .map(Result::unwrap);
            let mut fields = Map::new();
            for (name, dflt) in cols {
                // Columns clients don't sync (times, ids, server bookkeeping).
                let Some(kind) = kind(e, &name) else { continue };
                fields.insert(name, default_of(kind, dflt));
            }
            assert!(!fields.is_empty(), "{} has no synced fields", e.as_str());
            out.insert(e.as_str().into(), Value::Object(fields));
        }
        json!(out)
    }

    #[test]
    fn web_schema_fixture_is_current() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src/lib/test/schema.json");
        let fresh = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
        let saved = std::fs::read_to_string(&path).unwrap_or_default();
        if saved != fresh {
            std::fs::write(&path, &fresh).unwrap();
            panic!("{} was stale and is rewritten: commit it", path.display());
        }
    }
}
