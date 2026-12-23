//! Agents and the terminal can set whatever the app can. The server lists
//! every field the app saves in web/src/lib/test/schema.json (its own tests
//! keep that file current), and each needs a line in [`SETS`]: the tool
//! argument and the command flag that set it, or `-` and why there's none.
//! A new field with no line fails, and so does a line whose field, tool,
//! argument, command or flag is gone.

use clap::CommandFactory;
use serde_json::Value;
use slate_server::mcp::tools::TOOLS;
use slate_server::model::{Entity, Writer, check};

/// `field | tool.argument | command --flag`. A command may end in a
/// `<value>` it takes, or in nothing when running it is enough.
const SETS: &str = "
spaceitem.topic_id | update_topic.spaces | topic edit --space
spaceitem.task_id | update_task.spaces | edit --space
spaceitem.space_id | update_task.spaces | edit --space
spaceitem.deleted | update_task.remove_spaces | edit --remove-space
canvas.topic_id | place_on_canvas.topic | canvas put --topic
canvas.space_id | place_on_canvas.space | canvas put --space
canvas.deleted | - goes with its topic or space | - goes with its topic or space
checkin.habit_id | check_in.habit | habit done <habit>
checkin.date | check_in.date | habit done --date
checkin.count | check_in.count | habit done --count
checkin.skipped | check_in.action | habit skip
checkin.deleted | check_in.action | habit undo
checkitem.task_id | add_checklist_items.id | check add <task>
checkitem.text | update_checklist_item.text | check edit <text>
checkitem.done | update_checklist_item.done | check done
checkitem.position | update_checklist_item.to | check mv
checkitem.deleted | update_checklist_item.remove | check rm
frame.canvas_id | create_frame.topic | canvas frame add --topic
frame.name | update_frame.name | canvas frame edit --name
frame.color | update_frame.color | canvas frame edit --color
frame.lane | update_frame.lane | canvas frame edit --lane
frame.rect | - needs a screen; it grows to hold its cards | - needs a screen; it grows to hold its cards
frame.deleted | delete_frame | canvas frame rm
habit.name | update_habit.name | habit edit --name
habit.notes | update_habit.notes | habit edit --notes
habit.schedule | update_habit.days | habit edit --days
habit.target | update_habit.target | habit edit --target
habit.starts | update_habit.starts | habit edit --starts
habit.color | update_habit.color | habit edit --color
habit.icon | update_habit.icon | habit edit --icon
habit.space_id | update_habit.space | habit edit --space
habit.archived | update_habit.archived | habit archive
habit.position | - the app has no way to move one | - the app has no way to move one
habit.deleted | delete_habit | habit rm
space.name | update_space.name | space edit --name
space.why | update_space.why | space edit --why
space.notes | update_space.notes | space edit --description
space.state | update_space.state | space close
space.color | update_space.color | space edit --color
space.icon | update_space.icon | space edit --icon
space.position | - the app has no way to move one | - the app has no way to move one
space.deleted | remove_space.space | space rm
label.name | create_label.name | label add <name>
label.color | create_label.color | label add --color
label.deleted | - the app has no way to delete one | - the app has no way to delete one
link.from_id | link_tasks.from | link <from>
link.to_id | link_tasks.to | link <to>
link.kind | link_tasks.kind | link <kind>
link.deleted | unlink_tasks | unlink
placement.canvas_id | place_on_canvas.topic | canvas put --topic
placement.task_id | place_on_canvas.task | canvas put <task>
placement.rect | place_on_canvas.near | canvas put --near
placement.deleted | remove_from_canvas | canvas off
topic.name | update_topic.name | topic edit --name
topic.description | update_topic.description | topic edit --description
topic.status | update_topic.status | topic edit --status
topic.color | update_topic.color | topic edit --color
topic.position | update_topic.before | topic edit --before
topic.space_id | update_topic.spaces | topic edit --space
topic.archived_at | update_topic.closed | topic close
topic.deleted | delete_topic | topic rm
setting.archive_after_days | update_settings.archive_after_days | settings --archive-after
setting.space_view | update_settings.space_view | settings --space-view
setting.expand_subtasks | update_settings.expand_subtasks | settings --expand-subtasks
setting.file_max_mb | update_settings.file_max_mb | settings --file-max-mb
setting.remove_files_after_days | update_settings.remove_files_after_days | settings --remove-files-after
setting.evening_at | update_settings.evening_at | settings --evening
setting.open_in | update_settings.open_in | settings --open-in
setting.theme_color | update_settings.theme_color | settings --theme
setting.topic_view | update_settings.topic_view | settings --topic-view
setting.week_start | update_settings.week_start | settings --week-start
setting.deleted | - settings are never deleted | - settings are never deleted
task.topic_id | update_task.topic | edit --topic
task.parent_id | update_task.parent | edit --parent
task.title | update_task.title | edit --title
task.description | update_task.description | edit --description
task.status | update_task.status | edit --status
task.priority | update_task.priority | edit --priority
task.labels | update_task.labels | edit --label
task.due | update_task.due | edit --due
task.estimate | update_task.estimate | edit --estimate
task.do_on | update_task.do_on | edit --on
task.do_at | update_task.do_at | edit --at
task.space_id | update_task.spaces | edit --space
task.archived_at | update_task.archived | archive
task.position | update_task.before | move --before
task.deleted | delete_task | rm
timeentry.task_id | log_time.id | time add <task>
timeentry.started_at | log_time.started | time add --from
timeentry.ended_at | log_time.ended | time add --to
timeentry.note | log_time.note | time add --message
timeentry.deleted | delete_time | time rm
task.short_id | - slate gives each task its id | - slate gives each task its id
file.deleted | - slate removes a picture nothing shows | - slate removes a picture nothing shows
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

/// What's wrong with a tool in the table, if anything.
fn tool_problem(way: &str) -> Option<String> {
    let (name, arg) = way.split_once('.').unwrap_or((way, ""));
    let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
        return Some(format!("there's no tool {name}"));
    };
    let known = arg.is_empty() || (tool.schema)()["properties"].get(arg).is_some();
    (!known).then(|| format!("{name} has no argument {arg}"))
}

/// What's wrong with a command in the table, if anything.
fn command_problem(way: &str) -> Option<String> {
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
fn agents_and_the_terminal_can_set_what_the_app_can() {
    let mut problems = Vec::new();
    let mut listed = Vec::new();
    for line in SETS.lines().filter(|l| !l.trim().is_empty()) {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let [field, tool, command] = parts[..] else {
            panic!("not `field | tool | command`: {line}");
        };
        listed.push(field.to_owned());
        for (way, problem) in [
            (tool, tool_problem as fn(&str) -> Option<String>),
            (command, command_problem),
        ] {
            match way.strip_prefix('-') {
                Some(why) if why.trim().is_empty() => {
                    problems.push(format!("{field}: say why there's no way to set it"));
                }
                Some(_) => {}
                None => problems.extend(problem(way).map(|p| format!("{field}: {p}"))),
            }
        }
    }
    let fields = fields();
    for f in fields.iter().filter(|f| !listed.contains(f)) {
        problems.push(format!(
            "{f}: the app saves this and nothing here says how an agent and the terminal set it"
        ));
    }
    for f in listed.iter().filter(|f| !fields.contains(f)) {
        problems.push(format!("{f}: the app no longer saves this"));
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
