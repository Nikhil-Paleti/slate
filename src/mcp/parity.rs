//! Agents can do whatever the owner can in the app, and this fails when
//! that stops being so. web/src/lib/test/schema.json lists every field the
//! app saves (a test in src/model.rs keeps it current), and each needs a
//! line in [`SETS`] with the tool argument that sets it, or `-` and why
//! there's none. What the app does past setting a field is in [`DOES`]. A
//! new field with no line fails, and so does a line whose field, tool or
//! argument is gone.

use serde_json::Value;

use super::tools::TOOLS;
use crate::model::{Entity, Writer, check};

/// `field | tool.argument`, or `field | - why not`.
const SETS: &str = "
canvas.topic_id | place_on_canvas.topic
canvas.space_id | place_on_canvas.space
canvas.deleted | - goes with its topic or space
checkin.habit_id | check_in.habit
checkin.date | check_in.date
checkin.count | check_in.count
checkin.skipped | check_in.action
checkin.deleted | - undone is a count of 0, in the app too
checkitem.task_id | add_checklist_items.id
checkitem.text | update_checklist_item.text
checkitem.done | update_checklist_item.done
checkitem.position | update_checklist_item.to
checkitem.deleted | update_checklist_item.remove
file.deleted | - it goes when nothing shows it, in the app too
frame.canvas_id | create_frame.topic
frame.name | update_frame.name
frame.color | update_frame.color
frame.lane | update_frame.lane
frame.rect | - needs a screen; it grows to hold its cards
frame.deleted | delete_frame
habit.name | update_habit.name
habit.notes | update_habit.notes
habit.schedule | update_habit.days
habit.target | update_habit.target
habit.starts | update_habit.starts
habit.color | update_habit.color
habit.icon | update_habit.icon
habit.space_id | update_habit.space
habit.archived | update_habit.archived
habit.position | - the app has no way to move one
habit.deleted | delete_habit
label.name | update_label.name
label.color | create_label.color
label.deleted | delete_label
link.from_id | link_tasks.from
link.to_id | link_tasks.to
link.kind | link_tasks.kind
link.deleted | unlink_tasks
placement.canvas_id | place_on_canvas.topic
placement.task_id | place_on_canvas.task
placement.rect | place_on_canvas.near
placement.deleted | remove_from_canvas
setting.archive_after_days | update_settings.archive_after_days
setting.deleted | - settings are never deleted
setting.evening_at | update_settings.evening_at
setting.file_max_mb | update_settings.file_max_mb
setting.open_in | - nothing reads it: a task or note always opens as a full page
setting.remove_files_after_days | update_settings.remove_files_after_days
setting.space_view | update_settings.space_view
setting.theme_color | update_settings.theme_color
setting.topic_view | update_settings.topic_view
setting.week_start | update_settings.week_start
space.name | update_space.name
space.why | update_space.why
space.notes | update_space.notes
space.state | update_space.state
space.color | update_space.color
space.icon | update_space.icon
space.position | - the app has no way to move one
space.deleted | remove_space
space.removed | - kept by the delete itself, for remove_space.restore
spaceitem.topic_id | update_topic.add_spaces
spaceitem.task_id | update_task.add_spaces
spaceitem.space_id | update_task.spaces
spaceitem.deleted | update_task.remove_spaces
task.title | update_task.title
task.description | update_task.description
task.status | update_task.status
task.priority | update_task.priority
task.labels | update_task.labels
task.due | update_task.due
task.estimate | update_task.estimate
task.do_on | update_task.do_on
task.do_until | update_task.do_until
task.do_at | update_task.do_at
task.repeats | update_task.repeats
task.repeat_day | - slate works out which turn it is
task.missed_on | - slate notes the turn that was missed
task.topic_id | update_task.topic
task.space_id | update_task.spaces
task.parent_id | - subtasks are related tasks now: update_task.related_to
task.position | update_task.before
task.notes_position | update_task.notes_before
task.archived_at | update_task.archived
task.short_id | - made with the task, and never changed
task.deleted | delete_task
timeentry.task_id | update_time.task
timeentry.started_at | log_time.started
timeentry.ended_at | log_time.ended
timeentry.note | update_time.note
timeentry.deleted | delete_time
topic.name | update_topic.name
topic.description | update_topic.description
topic.status | update_topic.status
topic.color | update_topic.color
topic.space_id | update_topic.spaces
topic.position | update_topic.before
topic.archived_at | update_topic.closed
topic.deleted | delete_topic
";

/// `what the app does | tool.argument`.
const DOES: &str = "
Make a card, as a task or a note | create_task.status
Relate a card to others | update_task.related_to
Say what blocks a card | update_task.blocked_by
See what is blocked | list_tasks.blocked
See what is related to a card | list_tasks.related_to
Change many cards at once | update_tasks.set
Bring back a deleted card | delete_task.restore
Bring back a deleted topic | delete_topic.restore
Bring back a deleted space | remove_space.restore
Bring back a deleted label | delete_label.restore
Bring back a deleted habit | delete_habit.restore
Bring back a deleted time entry | delete_time.restore
Bring back a removed frame | delete_frame.restore
Make a space | create_space.name
Delete a space and move its work | remove_space.move_to
Delete a space and its work | remove_space.delete_contents
Make a topic | create_topic.spaces
Make a topic a space | make_space_from_topic.topic
Make a habit | create_habit.name
Take a card out of its frame | place_on_canvas.out_of_frame
Put a picture in a description | add_file.task
See Today, and another day | today.day
See what needs a plan | list_tasks.needs_plan
See a card with its time and links | get_task.id
See what agents changed | get_task_history.id
Undo what an agent changed | undo_change.change
See a canvas | get_canvas.topic
See every space, closed ones too | list_spaces.state
See a topic's description | list_topics.space
See a habit's past days | list_habits.history
Search, archived work too | search.query
Review a period | review.from
See where time went | time_report.from
See a picture | get_file
";

/// `entity.field` for each field a client may write.
fn fields() -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path.join("web/src/lib/test/schema.json")).unwrap();
    let schema: Value = serde_json::from_str(&text).unwrap();
    let mut out = Vec::new();
    for (entity, fields) in schema.as_object().unwrap() {
        let e = Entity::parse(entity).unwrap();
        for field in fields.as_object().unwrap().keys() {
            let servers =
                check(e, field, &Value::Null, Writer::Client).is_err_and(|r| r.code == "read_only");
            if !servers {
                out.push(format!("{entity}.{field}"));
            }
        }
    }
    out
}

/// What's wrong with `tool.argument`, if anything.
fn problem(way: &str) -> Option<String> {
    let (name, arg) = way.split_once('.').unwrap_or((way, ""));
    let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
        return Some(format!("there's no tool {name}"));
    };
    let known = arg.is_empty() || (tool.schema)()["properties"].get(arg).is_some();
    (!known).then(|| format!("{name} has no argument {arg}"))
}

/// The lines of a table, each as its two parts.
fn lines(table: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    table.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let (what, way) = l.split_once('|').unwrap_or_else(|| panic!("no | in: {l}"));
        (what.trim(), way.trim())
    })
}

#[test]
fn agents_can_do_what_the_app_can() {
    let mut problems = Vec::new();
    for (what, way) in lines(SETS).chain(lines(DOES)) {
        match way.strip_prefix('-') {
            Some(why) if why.trim().is_empty() => {
                problems.push(format!("{what}: say why there's no way to do it"));
            }
            Some(_) => {}
            None => problems.extend(problem(way).map(|p| format!("{what}: {p}"))),
        }
    }
    let (fields, listed) = (fields(), lines(SETS).map(|(f, _)| f).collect::<Vec<_>>());
    for f in fields.iter().filter(|f| !listed.contains(&f.as_str())) {
        problems.push(format!(
            "{f}: the app saves this and no line says how an agent sets it"
        ));
    }
    for f in listed.iter().filter(|f| !fields.iter().any(|x| x == *f)) {
        problems.push(format!("{f}: the app no longer saves this"));
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
