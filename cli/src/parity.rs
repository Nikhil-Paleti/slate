//! The terminal can set whatever the app can, as src/mcp/parity.rs checks
//! for agents. Every field the app saves is in web/src/lib/test/schema.json,
//! and each needs a line in [`SETS`]: the command and flag that set it, or
//! `-` and why there's none. A new field with no line fails, and so does a
//! line whose field, command or flag is gone.

use clap::CommandFactory;
use serde_json::Value;
use slate_server::model::{Entity, Writer, check};

/// `field | command --flag`, or `field | - why not`. A command may end in a
/// `<value>` it takes, or in nothing when running it is enough.
const SETS: &str = "
spaceitem.topic_id | topic edit --space
spaceitem.task_id | edit --space
spaceitem.space_id | edit --space
spaceitem.deleted | edit --remove-space
canvas.topic_id | canvas put --topic
canvas.space_id | canvas put --space
canvas.deleted | - goes with its topic or space
checkin.habit_id | habit done <habit>
checkin.date | habit done --date
checkin.count | habit done --count
checkin.skipped | habit skip
checkin.deleted | habit undo
checkitem.task_id | check add <task>
checkitem.text | check edit <text>
checkitem.done | check done
checkitem.position | check mv
checkitem.deleted | check rm
frame.canvas_id | canvas frame add --topic
frame.name | canvas frame edit --name
frame.color | canvas frame edit --color
frame.lane | canvas frame edit --lane
frame.rect | - needs a screen; it grows to hold its cards
frame.deleted | canvas frame rm
habit.name | habit edit --name
habit.notes | habit edit --notes
habit.schedule | habit edit --days
habit.target | habit edit --target
habit.starts | habit edit --starts
habit.color | habit edit --color
habit.icon | habit edit --icon
habit.space_id | habit edit --space
habit.archived | habit archive
habit.position | - the app has no way to move one
habit.deleted | habit rm
space.name | space edit --name
space.why | space edit --why
space.notes | space edit --description
space.state | space close
space.color | space edit --color
space.icon | space edit --icon
space.position | - the app has no way to move one
space.deleted | space rm
space.removed | - kept by the delete itself, to undo it
label.name | label rename <name>
label.color | label add --color
label.deleted | label rm
link.from_id | link <from>
link.to_id | link <to>
link.kind | link <kind>
link.deleted | unlink
placement.canvas_id | canvas put --topic
placement.task_id | canvas put <task>
placement.rect | canvas put --near
placement.deleted | canvas off
topic.name | topic edit --name
topic.description | topic edit --description
topic.status | topic edit --status
topic.color | topic edit --color
topic.position | topic edit --before
topic.space_id | topic edit --space
topic.archived_at | topic close
topic.deleted | topic rm
setting.archive_after_days | settings --archive-after
setting.space_view | settings --space-view
setting.file_max_mb | settings --file-max-mb
setting.remove_files_after_days | settings --remove-files-after
setting.evening_at | settings --evening
setting.open_in | - nothing reads it: a task or note always opens as a full page
setting.theme_color | settings --theme
setting.topic_view | settings --topic-view
setting.week_start | settings --week-start
setting.deleted | - settings are never deleted
task.topic_id | edit --topic
task.parent_id | - subtasks are related tasks now: edit --related
task.title | edit --title
task.description | edit --description
task.status | edit --status
task.priority | edit --priority
task.labels | edit --label
task.due | edit --due
task.estimate | edit --estimate
task.do_on | edit --on
task.do_until | edit --until
task.do_at | edit --at
task.repeats | edit --repeat
task.repeat_day | - slate works out which turn it is
task.missed_on | - slate notes the turn that was missed
task.space_id | edit --space
task.archived_at | archive
task.position | move --before
task.notes_position | move --notes
task.deleted | rm
timeentry.task_id | time add <task>
timeentry.started_at | time add --from
timeentry.ended_at | time add --to
timeentry.note | time add --message
timeentry.deleted | time rm
task.short_id | - slate gives each task its id
file.deleted | - slate removes a picture nothing shows
";

fn schema() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../web/src/lib/test/schema.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `entity.field` for each field a client may write.
fn fields() -> Vec<String> {
    let mut out = Vec::new();
    for (entity, fields) in schema().as_object().unwrap() {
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

/// What's wrong with a command in the table, if anything.
fn problem(way: &str) -> Option<String> {
    let mut at = crate::Cli::command();
    for word in way.split_whitespace() {
        let value = word.strip_prefix('<').and_then(|w| w.strip_suffix('>'));
        let found = match (word.strip_prefix("--"), value) {
            (Some(flag), _) => at.get_arguments().any(|a| a.get_long() == Some(flag)),
            (_, Some(id)) => at.get_positionals().any(|a| a.get_id() == id),
            _ => match at.find_subcommand(word) {
                Some(next) => {
                    at = next.clone();
                    true
                }
                None => false,
            },
        };
        if !found {
            return Some(format!("slate {way}: there's no {word}"));
        }
    }
    None
}

#[test]
fn the_terminal_can_set_what_the_app_can() {
    let mut problems = Vec::new();
    let mut listed = Vec::new();
    for line in SETS.lines().filter(|l| !l.trim().is_empty()) {
        let (field, way) = line.split_once('|').unwrap();
        let (field, way) = (field.trim(), way.trim());
        listed.push(field);
        match way.strip_prefix('-') {
            Some(why) if why.trim().is_empty() => {
                problems.push(format!("{field}: say why there's no way to set it"));
            }
            Some(_) => {}
            None => problems.extend(problem(way).map(|p| format!("{field}: {p}"))),
        }
    }
    let fields = fields();
    for f in fields.iter().filter(|f| !listed.contains(&f.as_str())) {
        problems.push(format!(
            "{f}: the app saves this and no line says how the terminal sets it"
        ));
    }
    for f in listed.iter().filter(|f| !fields.iter().any(|x| x == *f)) {
        problems.push(format!("{f}: the app no longer saves this"));
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
