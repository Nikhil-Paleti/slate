//! The tools slate offers agents, and how a call reaches them.
//!
//! A tool that fails (a bad value, a task that isn't there) answers with
//! `isError` and a message the model can act on; only a call to a tool that
//! doesn't exist, or with arguments that aren't an object, is a JSON-RPC error.

use serde_json::{Value, json};

use super::old_space::OldSpaces;
use super::{
    INVALID_PARAMS, batch, bulk, canvas, changes, checklist, context, delete, files, habits,
    history, links, read, renamed, settings, spaces, time, today, topics, write,
};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::ApiError;

/// One tool, as `tools/list` shows it.
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// JSON Schema for the arguments.
    pub schema: fn() -> Value,
    /// Changes data: refused for read-only tokens.
    pub writes: bool,
    /// Can remove or undo something, not only add or update.
    pub destructive: bool,
}

/// Every tool, in the order models see them.
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "get_context",
        title: "Get context",
        description: "Call this first. Returns the active spaces (each with its next step), topics \
        (status, done/total tasks, and the spaces each is in), labels, habits with today's state, \
        tasks in progress, and counts: open_tasks, open_notes, no_space (open tasks in no topic \
        and no space) and needs_plan (open tasks with no estimate or no day). Other tools take these names.",
        schema: context::get_context_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "today",
        title: "Show today",
        description: "What today holds, as the owner's Today screen lists it: late (planned for an \
        earlier day and still open), planned for today in the order of their times, due by now \
        but not planned, in_progress, and up_next (a few urgent or high ones). minutes_planned is \
        what late and planned add up to, and needs_plan counts open tasks with no estimate or day. \
        Each task shows once. day shows another day. Use it for \
        \"what should I do today\" and before planning more onto a day.",
        schema: today::today_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "list_tasks",
        title: "Find tasks",
        description: "Searches tasks. By default returns open tasks (backlog, todo, in progress) \
        most urgent first, 50 at most; `more` says if there were more. \
        Filter by status, title words, topic, space, label, priority, due date, planned day or what it's related to, \
        or ask for no_space (tasks in no topic and no space), needs_plan (no estimate or no day) blocked \
        (another open task is in the way; blocked_by on a task names those) or repeating. \
        Notes stay out unless kind asks for them, and notes_left_out says how many would fit. \
        Use it to answer \"what's on my plate\" and to check a task doesn't already exist \
        before creating one. Results are short; call get_task for the description.",
        schema: read::list_tasks_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "get_task",
        title: "Show a task",
        description: "Shows one task in full by its short id (e.g. 7k3m9x2q): description (markdown), \
        labels, topic, spaces (the main one first), due date, checklist (numbered from 1), links \
        to other tasks and notes (blocks, blocked_by, relates) with the status of each, its time entries, and the canvases \
        it sits on, with the frame it's in on each.",
        schema: read::get_task_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "get_task_history",
        title: "Show what agents changed",
        description: "What agents changed on a task or note, newest first: the field, the value before and after, \
        which agent, when, and its state: stands, undone, or changed once something newer was \
        written over it. The owner's own changes aren't listed.",
        schema: changes::task_history_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "undo_change",
        title: "Undo an agent's change",
        description: "Puts one change from get_task_history back to the value before it, if it still stands. \
        Use it when the owner wants a change by an agent undone. Returns the task in full.",
        schema: changes::undo_change_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "create_task",
        title: "Create a task",
        description: "Creates a task and returns it in full with its new short id. A \
        task needs a title, an estimate (how long it should take, like 45m or 1h30) and do_on \
        (the day to do it); ask the owner for the last two when you don't know them. One that takes \
        several days has do_until too, the last of them, and one to do over and over has repeats. Something that \
        isn't to be done yet is a note: status none, which needs neither. Put it in a topic or in spaces when you know where it \
        belongs. Status defaults to todo, priority to none. If an open \
        task has nearly the same title it refuses and names that task (pass \
        allow_duplicate to make another anyway). labels and the topic must already \
        exist (see get_context); new_labels are made if missing. A new task \
        in a closed topic or space reopens it, and reopened names what it opened. A \
        checklist can come with it in the same call. For work \
        that takes several tasks, make each one and connect them with related_to, or with blocked_by when one has to \
        be done first; slate has no subtasks. To grow a canvas, give near (a card on it) and the new one sits beside it, \
        linked from it when link names a kind. If any part is wrong nothing is made, and the \
        error says what to fix.",
        schema: write::create_task_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_task",
        title: "Update a task",
        description: "Changes a task by its short id: title, description, kind (task or note), \
        status, priority, estimate, due date, do_on (the day to work on it), do_until (the last day, when it takes several) and do_at (its time \
        that day), repeats (how it comes back) and skip (leaves this turn of it out), topic, spaces (replace with spaces, or add_spaces / remove_spaces), what it's related_to and blocked_by, labels (replace with labels, or add_labels / \
        remove_labels; new_labels makes missing ones), and its checklist \
        (checklist_edits, add_checklist), and its place in the owner's order (before or after another task), all in one call. Send only what changes; null clears \
        estimate, due, do_on, do_until, do_at, repeats, topic or spaces. Mark work \
        finished with status done, dropped with canceled: a repeating task that's done is archived and \
        comes back as a new one on its next_on, and one that's canceled doesn't come back. A task that moves to todo or in_progress, and a note that gets a status, need an \
        estimate and a do_on day, already there or sent in the same call; an open task that has \
        both keeps both. Status none makes it a note, and keeps them for later. archived true archives it (it leaves lists \
        but stays searchable), false brings it back. Returns the task in full as it now is, so no get_task is needed.",
        schema: write::update_task_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "delete_task",
        title: "Delete or restore a task",
        description: "Deletes a task or note by its short id; restore true brings a deleted one \
        back as it was. Only when the owner asks to delete it: work that's finished is done, \
        work that's dropped is canceled, and archived true on update_task only hides it.",
        schema: delete::delete_task_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "update_tasks",
        title: "Update many tasks at once",
        description: "Makes one change to every task a filter matches, all or nothing: `where` \
        takes list_tasks' filters, `set` takes update_task's fields (no id), and `expect` is how \
        many tasks you counted with list_tasks first. If the filter matches another number, \
        nothing changes and the error says how many it matches. At most 100 tasks. Use it for \
        things like moving every open task with a label to a topic, or closing a topic's \
        backlog when the owner asks. dry_run shows the result without saving.",
        schema: bulk::update_tasks_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "batch",
        title: "Make many changes at once",
        description: "Runs up to 50 changes in one call, in order, all or nothing: create_task, \
        update_task, add_checklist_items, update_checklist_item, link_tasks, unlink_tasks, \
        place_on_canvas, remove_from_canvas, create_frame, update_frame, create_topic, \
        update_topic, create_label, update_label, create_habit, update_habit, check_in, create_space, \
        update_space, log_time, update_time, each with its own arguments. Name a step with `as` and use @name in \
        a later step's arguments for what it made, e.g. a topic then tasks in it, or a task \
        then one related to it. If a step fails nothing is saved and the error names the step. \
        dry_run checks it all and shows the result without saving. Answers with every item \
        in full and the tasks touched.",
        schema: batch::batch_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "add_checklist_items",
        title: "Add to a checklist",
        description: "Adds items to the end of a task's checklist (any task can hold one, \
        like a shopping list or packing list). Returns the task in full, checklist numbered from 1.",
        schema: checklist::add_checklist_items_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_checklist_item",
        title: "Tick a checklist item",
        description: "Ticks or unticks, renames, moves or removes one item on a task's checklist, \
        named by its number (1 is the first) or its text. Returns the task in full.",
        schema: checklist::update_checklist_item_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "get_canvas",
        title: "Show a canvas",
        description: "Shows a topic's or a space's canvas as an outline: its frames \
        (titled boxes that group cards by theme, or lanes tied to a status) in reading order, \
        each with the cards inside it, then cards in no frame, the links between cards \
        (off_canvas when the other task isn't on this canvas). Every task and note homed on \
        the topic or space is on its canvas, done ones too. \
        A card is a task or a note, named by its short id; lives_in names a card's home when \
        that's another topic or space. Positions aren't shown and agents never set them.",
        schema: canvas::get_canvas_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "place_on_canvas",
        title: "Put a card on a canvas",
        description: "Puts a task or note on a canvas as a card, or moves it there: its own \
        topic's or space's by default (where it already is), or any topic's or \
        space's, where it shows that it lives elsewhere. It goes to a free place, or beside the card named in near (and into that \
        card's frame), or into the frame named in frame. A card already on the canvas stays \
        put unless near or frame moves it, or out_of_frame takes it out of the one it's in. Use it to lay out related notes and tasks, like a \
        paper's notes beside each other. Returns the canvas outline.",
        schema: canvas::place_on_canvas_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "remove_from_canvas",
        title: "Take a card off a canvas",
        description: "Takes a task or note of another topic or space off a canvas. The \
        task itself, its links and its places on other canvases stay. Work homed on the \
        canvas's own topic or space always shows there, so it can't come off. Returns \
        the canvas outline.",
        schema: canvas::remove_from_canvas_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "create_frame",
        title: "Draw a frame on a canvas",
        description: "Draws a frame on a topic's or a space's canvas: a titled, \
        tinted box that groups cards by theme, like a paper's notes or a part of a topic. \
        It goes to a free place, sized for the tasks given, and they go in it (ones already \
        on the canvas move in). A frame with a lane is tied to a status, like a board column. \
        Put more cards in later with place_on_canvas and frame. Returns the canvas outline.",
        schema: canvas::create_frame_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_frame",
        title: "Rename or recolor a frame",
        description: "Renames a frame on a canvas, changes its tint, or ties it to a status \
        (lane) or unties it. Its cards stay where they are. Returns the canvas outline.",
        schema: canvas::update_frame_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "delete_frame",
        title: "Remove a frame",
        description: "Takes a frame off a canvas by name; restore true draws it again. The cards in it stay where \
        they are, in no frame. Returns the canvas.",
        schema: delete::delete_frame_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "link_tasks",
        title: "Link two tasks",
        description: "Connects two tasks or notes by short id: blocks (from blocks to) or relates. \
        Two tasks have one connection, so this takes the place of the one they had. \
        get_task shows what a task is connected to.",
        schema: links::link_tasks_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "unlink_tasks",
        title: "Unlink two tasks",
        description: "Removes the connection between two tasks, either way round, or only if \
        it's of one kind.",
        schema: links::unlink_tasks_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "log_time",
        title: "Log time",
        description: "Adds time spent on a task after the fact: from started to ended (like 10:00 \
        to 16:00 today), or minutes with either one, or minutes alone for work that ended just \
        now. Times are YYYY-MM-DDTHH:MM in the owner's time zone. Returns the entry with its id.",
        schema: time::log_time_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_time",
        title: "Fix logged time",
        description: "Changes a time entry that's wrong, by its id from get_task or time_report: when it \
        started or ended, how many minutes it took, its note, or which task it's on. Send only \
        what changes.",
        schema: time::update_time_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "delete_time",
        title: "Delete or restore logged time",
        description: "Removes a time entry by its id from get_task or time_report; restore true brings a \
        removed one back. Only when the owner says it shouldn't be there.",
        schema: time::delete_time_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "time_report",
        title: "Where time went",
        description: "Time spent over some days (today by default), in minutes: the total, by \
        space with each one's tasks (a task's time counts in its main space), and each entry. Days end \
        at 4 AM. Can be limited to one task. When entries overlap, each task \
        counts in full and clock_minutes gives the hours that passed. your_minutes is the \
        owner's own time and agent_minutes the time agents logged; an \
        agent's entry names the agent.",
        schema: time::time_report_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "list_topics",
        title: "List topics",
        description: "Every topic in full, in the owner's order: description, status, spaces, color and \
        done/total tasks. get_context names the open ones more briefly; use this for their \
        descriptions, or with closed true for the finished ones.",
        schema: topics::list_topics_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "create_topic",
        title: "Create a topic",
        description: "Creates a topic (a group of tasks with progress) in one space or more. Status \
        is planned, active, paused, done or canceled; default planned.",
        schema: topics::create_topic_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_topic",
        title: "Update a topic",
        description: "Renames a topic or changes its description, spaces, color, status or place in the owner's order (before or after another), found by name \
        or id, or closes it (closed true) with everything in it when it's finished, or reopens it. Send only what changes.",
        schema: topics::update_topic_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "delete_topic",
        title: "Delete or restore a topic",
        description: "Deletes a topic by name; restore true brings a deleted one back. Its tasks and notes stay, in no \
        topic while it's gone. Only when the owner asks to delete it: a topic that's finished \
        is closed with update_topic.",
        schema: delete::delete_topic_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "search",
        title: "Search past work",
        description: "Finds tasks, notes and topics by words in their titles, descriptions, \
        checklists and time notes, archived ones too (listed last and marked archived). Use it \
        to find something done long ago, or anything list_tasks' filters don't reach. Filters: \
        topic, space, kind, status, and from/to on when work closed.",
        schema: history::search_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "review",
        title: "Review a period",
        description: "How some days went, the past 7 unless you say, beside the ones before: \
        tasks done and time spent, by space and then topic; how finished work compared with its \
        estimates; which plans were kept on their day and what kept slipping; and when the owner \
        works (hours.busiest, and each hour on a 24-hour clock), apart from what each agent did. \
        Archived work counts. Updates and plans are only known from changes_since on, so don't \
        read earlier days as idle.",
        schema: history::review_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "update_settings",
        title: "Update settings",
        description: "Changes the owner's settings: when finished work is archived, when the \
        evening starts, the day weeks start on, how tasks, topics and spaces open, how \
        large a picture may be and when an unused \
        one is removed, and the app's color. \
        Send only what changes; null goes back to the app's own choice. get_context shows them \
        as they are. Change them only when the owner asks.",
        schema: settings::update_settings_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "create_label",
        title: "Create a label",
        description: "Creates a label. Only make one when the owner asks or no existing label fits.",
        schema: topics::create_label_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_label",
        title: "Rename a label",
        description: "Renames a label, on every task and note that has it. Only when the owner asks.",
        schema: topics::update_label_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "delete_label",
        title: "Delete or restore a label",
        description: "Deletes a label by name; restore true brings a deleted one back, on the same tasks and notes. \
        They stay, without the label, while it's gone. Only when the owner asks.",
        schema: delete::delete_label_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "list_habits",
        title: "List habits",
        description: "Lists the owner's habits with their streaks and where each stands for a day \
        (default today): whether it's due, done, skipped, and how many times so far for \
        habits with a daily target. Use it for \"how are my habits \
        going\" and to learn the \
        names check_in takes.",
        schema: habits::list_habits_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "check_in",
        title: "Tick a habit",
        description: "Marks a habit done for a day (default today), skips the day (a planned day \
        off that keeps the streak) or undoes it. Only tick a habit when the owner says it's done. \
        Returns the habit's streak after the change.",
        schema: habits::check_in_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "create_habit",
        title: "Create a habit",
        description: "Adds a habit: every day by default, or set weekdays (days), or \
        any number of days a week (per_week), with a daily target for things done several times \
        a day. Check list_habits first that it isn't already there.",
        schema: habits::create_habit_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_habit",
        title: "Update a habit",
        description: "Changes a habit, found by name or id: its name, days, daily target, notes, icon, color, \
        space or the day it counts from, or pauses it (archived true). Send only what changes.",
        schema: habits::update_habit_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "delete_habit",
        title: "Delete or restore a habit",
        description: "Deletes a habit with its check-ins; restore true brings a deleted one back. Only when \
        the owner asks to delete it: update_habit with archived true pauses one and keeps \
        its history.",
        schema: delete::delete_habit_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "list_spaces",
        title: "List spaces",
        description: "Lists the owner's spaces: the things they keep coming back to (like \
        cooking or a language), each with why it matters, its notes, color and icon, its state (active, someday or \
        closed), its next step (the first open task), open tasks, \
        and minutes this week and in all. Closed ones only when asked for.",
        schema: spaces::list_spaces_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "create_space",
        title: "Create a space",
        description: "Adds a space. It starts as someday unless state says active. Check list_spaces \
        first that it isn't already there.",
        schema: spaces::create_space_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "update_space",
        title: "Update a space",
        description: "Changes a space found by name or id: name, why, notes, color, \
        icon, or state (active, someday to park it, closed when it's finished with). Send only what changes.",
        schema: spaces::update_space_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "add_file",
        title: "Add a picture",
        description: "Keeps a picture in slate and answers with the markdown that shows it in \
        any description or notes. With task, it also puts it at the end of that task's description.",
        schema: files::add_file_schema,
        writes: true,
        destructive: false,
    },
    Tool {
        name: "get_file",
        title: "Look at a picture",
        description: "Shows a picture from a description or notes, where it's written as \
        ![words](slate-file:ID), with its name and size.",
        schema: files::get_file_schema,
        writes: false,
        destructive: false,
    },
    Tool {
        name: "remove_space",
        title: "Delete a space",
        description: "Deletes a space. What's in another space too stays there. For the topics, tasks and \
        notes that are only in this one, say where they go: move_to another space, or \
        delete_contents true to delete them too. With neither it deletes nothing and says what \
        would be left with no space. restore true undoes it in one step. Only when the owner asks to delete it: a space that's \
        finished with is closed with update_space, which keeps everything.",
        schema: spaces::remove_space_schema,
        writes: true,
        destructive: true,
    },
    Tool {
        name: "make_space_from_topic",
        title: "Make a topic a space",
        description: "Turns a topic into a space of its own, for one that has outgrown its space: its tasks, \
        notes and canvas go right into the new space, and the topic goes. Only when the owner \
        asks. Returns the space.",
        schema: spaces::make_space_from_topic_schema,
        writes: true,
        destructive: true,
    },
];

/// What a tool gets to work with.
pub struct Ctx<'a> {
    pub engine: &'a Engine,
    pub caller: &'a Caller,
    /// Called over MCP, by an agent; false for the same tools over REST,
    /// from the CLI and scripts.
    pub mcp: bool,
    /// Where pictures are kept, for the tools that add or show one.
    pub files: Option<crate::files::Files>,
}

impl Ctx<'_> {
    /// Who a tool's changes are by: the caller, and whether through MCP.
    pub fn author(&self) -> crate::engine::Author {
        crate::engine::Author {
            mcp: self.mcp,
            ..self.caller.author()
        }
    }
}

/// Why a tool call failed, in words for the model. It can travel through
/// an `anyhow` error out of a write, which then rolls back.
#[derive(Debug)]
pub struct ToolError(pub String);

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ToolError {}

impl From<ApiError> for ToolError {
    fn from(e: ApiError) -> Self {
        ToolError(match e {
            ApiError::BadRequest(m)
            | ApiError::Forbidden(m)
            | ApiError::NotFound(m)
            | ApiError::Conflict(m) => m,
            // Said to an app, which can ask. An agent has to be told to.
            ApiError::Rejected(r) if r.code == "needs_plan" => r.message.replace(
                ", or make it a note with status null",
                ". Ask the owner if you don't know. If it isn't something to do yet, \
                 save it as a note: status none",
            ),
            ApiError::Refused(_, r) | ApiError::Rejected(r) => r.message,
            ApiError::Unauthorized => "not signed in".into(),
            ApiError::CursorUnknown => "the server's data was restored; try again".into(),
            ApiError::OldClient(m) => m.into(),
            ApiError::Internal(e) => {
                tracing::error!(error = format!("{e:#}"), "mcp tool failed");
                "slate hit an internal error; try again".into()
            }
        })
    }
}

impl From<anyhow::Error> for ToolError {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast::<ToolError>() {
            Ok(t) => t,
            Err(e) => ApiError::from(e).into(),
        }
    }
}

impl From<rusqlite::Error> for ToolError {
    fn from(e: rusqlite::Error) -> Self {
        anyhow::Error::from(e).into()
    }
}

pub type ToolResult = Result<Value, ToolError>;

pub fn list() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": (t.schema)(),
                "annotations": {
                    "title": t.title,
                    "readOnlyHint": !t.writes,
                    "destructiveHint": t.destructive,
                    "openWorldHint": false,
                },
            })
        })
        .collect()
}

/// `tools/call`: finds the tool, checks the caller may use it, runs it.
pub async fn call(
    engine: &Engine,
    caller: &Caller,
    files: Option<crate::files::Files>,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let name = renamed::tool(params["name"].as_str().unwrap_or_default());
    if let Some(why) = renamed::gone(name) {
        return Ok(failed(why));
    }
    let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
        return Err((INVALID_PARAMS, format!("slate has no tool {name:?}")));
    };
    let mut args = match &params["arguments"] {
        Value::Null => json!({}),
        Value::Object(_) => params["arguments"].clone(),
        _ => return Err((INVALID_PARAMS, "arguments must be an object".into())),
    };
    if let Err(why) = old_names(engine, tool.name, &mut args).await {
        return Ok(failed(&why.0));
    }
    let unknown = unknown_argument(tool, &args);
    let ctx = Ctx {
        engine,
        caller,
        mcp: true,
        files,
    };
    let outcome = if let Some(e) = unknown {
        Err(e)
    } else if tool.writes && !caller.can_write() {
        Err(ToolError(
            "this token is read-only; ask the owner for a read-write one".into(),
        ))
    } else {
        run(&ctx, tool.name, args).await
    };
    Ok(match outcome {
        Ok(mut value) => {
            // A picture goes beside the words, as one the model can see.
            let image = value.as_object_mut().and_then(|v| v.remove("image"));
            let words = json!({ "type": "text", "text": value.to_string() });
            let content: Vec<Value> = std::iter::once(words).chain(image).collect();
            json!({ "content": content, "isError": false })
        }
        Err(ToolError(message)) => failed(&message),
    })
}

/// Puts `args` for `tool` in today's names (see [`renamed`]).
pub async fn old_names(engine: &Engine, tool: &str, args: &mut Value) -> Result<(), ToolError> {
    let old = engine.db.call(|c| Ok(OldSpaces::load(c)?)).await?;
    renamed::args(tool, args, &old).map_err(ToolError)
}

/// A failed call's answer, with words the model can act on.
fn failed(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true,
    })
}

/// An argument the tool's schema doesn't name, so a misspelled one isn't
/// quietly ignored.
pub fn unknown_argument(tool: &Tool, args: &Value) -> Option<ToolError> {
    let schema = (tool.schema)();
    if schema["additionalProperties"] != false {
        return None;
    }
    let known = schema["properties"].as_object()?;
    let given = args
        .as_object()?
        .keys()
        .find(|k| !known.contains_key(*k) && !old_argument(tool.name, k))?;
    let names: Vec<&str> = known.keys().map(String::as_str).collect();
    let takes = match names.as_slice() {
        [] => "none".to_owned(),
        _ => names.join(", "),
    };
    Some(ToolError(format!(
        "{} has no argument {given:?}; it takes {takes}",
        tool.name
    )))
}

/// An argument from before that still works, though no schema names it: a
/// subtask's `parent` now relates the two.
pub fn old_argument(tool: &str, name: &str) -> bool {
    matches!(tool, "create_task" | "update_task" | "list_tasks") && name == "parent"
}

async fn run(ctx: &Ctx<'_>, name: &str, args: Value) -> ToolResult {
    match name {
        "get_context" => context::get_context(ctx).await,
        "batch" => batch::batch(ctx, args).await,
        "today" => today::today(ctx, args).await,
        "list_tasks" => read::list_tasks(ctx, args).await,
        "get_task" => read::get_task(ctx, args).await,
        "get_task_history" => changes::task_history(ctx, args).await,
        "undo_change" => changes::undo_change(ctx, args).await,
        "create_task" => write::create_task(ctx, args).await,
        "update_task" => write::update_task(ctx, args).await,
        "delete_task" => delete::delete_task(ctx, args).await,
        "update_tasks" => bulk::update_tasks(ctx, args).await,
        "add_checklist_items" => checklist::add_checklist_items(ctx, args).await,
        "update_checklist_item" => checklist::update_checklist_item(ctx, args).await,
        "get_canvas" => canvas::get_canvas(ctx, args).await,
        "place_on_canvas" => canvas::place_on_canvas(ctx, args).await,
        "remove_from_canvas" => canvas::remove_from_canvas(ctx, args).await,
        "create_frame" => canvas::create_frame(ctx, args).await,
        "update_frame" => canvas::update_frame(ctx, args).await,
        "delete_frame" => delete::delete_frame(ctx, args).await,
        "link_tasks" => links::link_tasks(ctx, args).await,
        "unlink_tasks" => links::unlink_tasks(ctx, args).await,
        "log_time" => time::log_time(ctx, args).await,
        "update_time" => time::update_time(ctx, args).await,
        "delete_time" => time::delete_time(ctx, args).await,
        "time_report" => time::time_report(ctx, args).await,
        "list_topics" => topics::list_topics(ctx, args).await,
        "create_topic" => topics::create_topic(ctx, args).await,
        "update_topic" => topics::update_topic(ctx, args).await,
        "delete_topic" => delete::delete_topic(ctx, args).await,
        "update_settings" => settings::update_settings(ctx, args).await,
        "search" => history::search(ctx, args).await,
        "review" => history::review(ctx, args).await,
        "create_label" => topics::create_label(ctx, args).await,
        "update_label" => topics::update_label(ctx, args).await,
        "delete_label" => delete::delete_label(ctx, args).await,
        "list_habits" => habits::list_habits(ctx, args).await,
        "check_in" => habits::check_in(ctx, args).await,
        "create_habit" => habits::create_habit(ctx, args).await,
        "update_habit" => habits::update_habit(ctx, args).await,
        "delete_habit" => delete::delete_habit(ctx, args).await,
        "list_spaces" => spaces::list_spaces(ctx, args).await,
        "create_space" => spaces::create_space(ctx, args).await,
        "update_space" => spaces::update_space(ctx, args).await,
        "add_file" => files::add_file(ctx, args).await,
        "get_file" => files::get_file(ctx, args).await,
        "remove_space" => spaces::remove_space(ctx, args).await,
        "make_space_from_topic" => spaces::make_space_from_topic(ctx, args).await,
        _ => Err(ToolError(format!("{name} isn't built yet"))),
    }
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{call, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn unknown_tools_are_an_error() {
        let app = TestApp::new().await;
        let (_, body) = app
            .post(
                "/mcp",
                json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": {"name": "launch_rockets", "arguments": {}}}),
            )
            .await;
        assert_eq!(body["error"]["code"], -32602);
    }

    #[tokio::test]
    async fn misspelled_arguments_are_an_error() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000001", "priority": "low", "titel": "Fix the login bug"}),
        )
        .await;
        assert!(msg.contains("\"titel\""), "{msg}");
        assert!(msg.contains("title") && msg.contains("add_labels"), "{msg}");
        let task = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(task["title"], "Fix login bug", "nothing changed");
        assert_eq!(task["priority"], "urgent", "nothing changed");
        let msg = tool_error(&app, "get_context", json!({"id": "00000001"})).await;
        assert!(msg.ends_with("it takes none"), "{msg}");
    }

    #[tokio::test]
    async fn only_tools_that_remove_things_are_destructive() {
        let app = TestApp::new().await;
        let r = call(&app, "tools/list", json!({})).await;
        let destructive: Vec<&str> = r["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["annotations"]["destructiveHint"] == true)
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            destructive,
            [
                "delete_task",
                "update_tasks",
                "batch",
                "update_checklist_item",
                "remove_from_canvas",
                "delete_frame",
                "unlink_tasks",
                "delete_time",
                "delete_topic",
                "delete_label",
                "delete_habit",
                "remove_space",
                "make_space_from_topic"
            ]
        );
    }

    #[test]
    fn tool_errors_survive_a_trip_through_anyhow() {
        let e = anyhow::Error::new(super::ToolError("no label \"bugz\"".into()));
        assert_eq!(super::ToolError::from(e).0, "no label \"bugz\"");
        let other = anyhow::anyhow!("disk on fire");
        assert_eq!(
            super::ToolError::from(other).0,
            "slate hit an internal error; try again"
        );
    }
}
