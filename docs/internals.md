# How slate works

The data model, the HTTP API and sync, for anyone building a client or
changing the server.

The app, the command line and the agent tools say area and topic. The
database, the HTTP API and sync keep the names they started with: an area
is an interest, a topic is a project.

## Data

- **Spaces**: the ones you make, each with a name and a key (`GDN`). The
  key stays put once the space has tasks, since their ids use it. Deleting
  a space deletes its tasks, projects, habits and labels. Leave the space
  out of a query for the All view.
- **Projects**: in a space, with status and progress (done over live tasks),
  and an optional `color` like an interest's; with none (`""`) it takes its
  main interest's.
- **Tasks**: title, markdown description, status (`backlog`, `todo`,
  `in_progress`, `done`, `canceled`), priority (0 none, 1 urgent, 2 high,
  3 medium, 4 low), labels, due date, project, and one level of subtasks.
  A task's `do_on` is the day you mean to work on it, apart from its due
  date, and `do_at` (24-hour `HH:MM`) the time on that day; its
  `estimate` (minutes) is how long that takes. A `do_at` with no `do_on`
  means nothing and apps ignore it.
  A task has one home: a project, an interest (`interest_id`, only when it
  has no project), or neither, which puts it in its space's Inbox. Its
  `kind` is `task`, or `note` for a link, idea or reference kept on a
  project or interest. Notes are made and edited like tasks, but stay out
  of task lists, the board and the hours; changing `kind` turns one into
  the other.
  Each gets a short id counted per space, like `WRK-12` or `PER-3`. Moving
  a task to another space gives it the next number there, and its old id
  still finds it; its project and the old space's labels come off, and its
  subtasks go along.
- **Archive**: tasks (notes too) and projects have `archived_at`, the
  time they were archived (Unix ms), or null while live. It sits beside
  status, so a done task stays done. Archived work stays editable,
  searchable and counted; it only drops out of everyday views. Setting
  archived work back to an open status unarchives it, unless it was
  archived after that reopen.
  `closed_at` is when status became `done` or `canceled`, null while
  open; the server keeps it and devices work it out from the status
  change's clock.
- **Closed**: a project he's finished with is `done` or `canceled` and
  archived, and a closed interest is `archived`. What's in one keeps its
  own status, so reopening brings it back as it was. `PATCH` a project
  with `closed` (true or false) sets both fields; reopening also makes its
  main interest active if every one it's in is archived. Projects show
  `closed`, true for one that's only done or only archived too. A new open
  task in a closed project or interest reopens it, and the answer names
  what it opened in `reopened`; a note doesn't, and nor does a task that
  comes in through sync (the web app does it before it syncs).
- **Labels**: per space or shared.
- **Habits**: in a space, with a schedule (`{"every":"day"}`,
  `{"days":[1,3,5]}` with Monday = 1, or `{"per_week":3}`), a daily
  `target` (1 for a plain tick), notes, an optional `starts` date,
  `archived` to pause one, and how it looks: a `color` from mica's label
  hues (`blue`, `orange`, `teal`, `amber`, `purple`, `pink`, `green`,
  `red`, `gray`) and an `icon` name from mica's icons (`book`). Both
  default to `""`. The web app shows every habit in its theme, whatever its
  `color`, and one with no icon by its first letter.
- **Interests**: things you keep coming back to (RL, pickleball), with a
  `name`, a one-line `why`, `notes`, a `state` (`active`, `someday`,
  `archived`), `color` and `icon`. An interest has no space: projects,
  tasks and habits carry an `interest_id`, so one interest can have work
  and personal sides. A task in a project follows its project's interest
  and can't name its own. An interest's own `notes` text is its
  description.
- **Area items**: more areas for a topic, task or note than the one in its
  own `interest_id`. Each joins an area (`interest_id`) to one topic
  (`project_id`) or one task or note (`task_id`), and is never edited, only
  added or deleted. Its id is `area_` and the same hash as a link's, of
  `<topic or task id>|<area id>`, so the same area added on two devices is
  one row. A task or note in a topic is in all of the topic's areas, and
  its own area items add more. Lists, filters and counts take in every area;
  the **main area** alone gives the color and gets the time, so no hour
  counts twice. It's the first that isn't archived: the `interest_id` of
  the topic (or of a task with no topic), then the others in the areas'
  order.
- **Check-ins**: one per habit per day, with id `<habit id>_<yyyymmdd>` so
  every device names the same day the same way. `count` (0 is not done)
  and `skipped` (a day off that doesn't break a streak). Never removed;
  undo sets `count` back to 0.
- **Checklist items**: on a task (`task_id`), with `text`, `done` and a
  `position` for their order. Any task can hold a checklist, like a
  shopping list.
- **Links**: between two tasks (notes too): `from_id`, `to_id` and a
  `kind`: `blocks` (the first blocks the second), `relates`, or `source`
  (the first is where the second came from, like a paper's note and the
  task it led to). A link belongs to its tasks, not to a view, and a link
  can't join a task to itself. Lists leave out a link whose task is deleted.
  A link's id is `link_` and a hash of `<from>|<to>|<kind>` (two 64-bit
  FNV-1a passes, bases `cbf29ce484222325` and `6c62272e07bb0142`, in hex;
  `relates` puts its two ids in sorted order), so the same link made on two
  devices is one row.
- **Canvases**: a project's or an interest's plane of tasks and notes. Each
  has one, with id `canvas_<its id>` and its `project_id` or
  `interest_id`, so every device names it the same way.
- **Placements**: where a task sits on a canvas: `canvas_id`, `task_id`
  and `rect`, `"x,y,w,h"` in whole numbers (a `w` or `h` of 0 lets the app
  choose). One task can sit on several canvases. Every task and note belongs
  on the canvas of its project, or of the interest it's in when it has none,
  and on the canvas of each interest it was put in besides (its own area
  items), done ones too. One that's in an interest only through its project
  shows on the project's canvas alone, the same one from every interest. Work
  with no placement there yet gets one at a free spot (a subtask under its
  parent) when the app opens the canvas, and MCP's `create_task` places it
  at once. A placement's id is `place_` and the same
  hash as a link's, of `<canvas id>|<task id>`, so one task has one place on
  a canvas.
- **Frames**: titled areas on a canvas (`canvas_id`), with a `name`, a
  `color` from mica's label hues (or `""`) and a `rect` like a placement's.
  A card belongs to a frame by sitting inside it. A frame with a `lane`
  (a task status) stacks its tasks in their own order, and a task dropped
  in takes that status, so a canvas can be laid out as a board.
- **Settings**: one row, id `me`, for how slate plans a day. Every field
  is empty until you set it, and slate has no default for any of them.
  `evening_at` (24-hour `HH:MM`): from then on Today offers to move what's
  left to tomorrow. `week_start` (0 Sunday, 1 Monday, up to 6 Saturday):
  the day the calendar's weeks and the day strips start on; Monday until
  it's set. `archive_after_days` (1 to 3653): done or canceled work is
  archived once it has been closed that long; nothing is until it's set.
  The server looks when it starts and every hour, archives as slate (so
  the change shows and can be undone), skips projects with open tasks,
  and leaves alone anything unarchived after it closed. `open_in` (`page`
  or `side`): how the app opens a task or note, over the whole page or in
  the bar beside the list; the whole page until it's set. `topic_view`
  (`list`, `board` or `canvas`) and `area_view` (`tasks` or `canvas`): the
  view a project's and an interest's page open in; the canvas until it's
  set. One he switches keeps its own view, in that browser. `theme_color`
  (`blue`, `violet`, `magenta`, `red`, `orange`, `yellow`, `green` or
  `cyan`, mica's accents): the whole app's color, on every device; blue
  until it's set. `expand_subtasks` (`true` or `false`): whether a list and
  a board show subtasks without opening their task first; `false` until
  it's set.
- **Time entries**: time spent on a task (`task_id`), from `started_at`
  to `ended_at` (Unix ms), with an optional `note`. A running timer is an
  entry with no `ended_at` yet. Several tasks can each have a running
  timer, one per task: if two devices start one on the same task while
  apart, the one started first keeps running and the server deletes the
  other. Entries added by hand send `ended_at` before `started_at`.

Ids are made by clients (UUIDv7) so they can create things offline. Deletes
are soft so they sync.

## API

All JSON. Errors look like `{"error": {"code": "...", "message": "..."}}`.

| Endpoint | |
| --- | --- |
| `GET /api/me` | who is calling: `user`, `via`, `token`, `scope` |
| `GET/POST /api/spaces`, `GET/PATCH/DELETE /api/spaces/{id}` | |
| `GET/POST /api/labels`, `GET/PATCH/DELETE /api/labels/{id}` | `?space=` |
| `GET/POST /api/projects`, `GET/PATCH/DELETE /api/projects/{id}` | `?space=`, `?status=`, `?archived=`; a new one needs `areas`, see below |
| `GET/POST /api/tasks`, `GET/PATCH/DELETE /api/tasks/{id or WRK-12}` | see below |
| `GET/POST /api/habits`, `GET/PATCH/DELETE /api/habits/{id}` | `?space=`, `?archived=true\|all`, `?today=`, `?history=` |
| `GET /api/search?q=` | full-text search; see below |
| `GET /api/review?from=` | a period's finished work; see below |
| `GET/POST /api/interests`, `GET/PATCH/DELETE /api/interests/{id}` | `?state=` |
| `GET/PATCH /api/settings` | `{"evening_at": "21:00", "week_start": 0}`; null clears; empty until set |
| `PUT /api/habits/{id}/checkins/{date}` | `{"count": 1}`, `{"count": 0}`, `{"skipped": true}` |
| `POST /api/tasks/{id or WRK-12}/checklist` | `{"text": "Eggs"}`; goes at the end unless `position` is given |
| `PATCH/DELETE /api/checklist/{id}` | `text`, `done`, `position` |
| `POST /api/links` | `{"from": "PER-9", "to": "PER-17", "kind": "blocks"}` (ids or short ids); the same link again answers 200 with the first |
| `DELETE /api/links/{id}` | |
| `GET /api/timer` | every running timer as `timers`, and the newest as `running` |
| `POST /api/tasks/{id or WRK-12}/timer` | starts a timer beside the others (optional `note`; `"switch": true` stops the others) |
| `POST /api/tasks/{id or WRK-12}/timer/stop` | stops that task's timer |
| `POST /api/timer/stop` | stops every timer |
| `POST /api/tasks/{id or WRK-12}/time` | time added by hand: `started_at`, `ended_at` (Unix ms), `note` |
| `PATCH/DELETE /api/time/{id}` | `started_at`, `ended_at`, `note`, `task_id` |
| `GET /api/time` | entries on some days: `?from=`, `?to=` (YYYY-MM-DD, default today), `?task=` |
| `POST /api/sync/push`, `GET /api/sync/pull?since=` | sync |
| `GET /api/sync/stream` | server-sent events: when to pull |
| `POST /mcp` | MCP (Streamable HTTP); see Agents |

Habits come with `stats`: `current` and `best` streak (in days, or weeks
for per-week habits), `rate` over the last 30 days, `week_done` and
`today` (`count`, `done`, `skipped`, `due`). Streaks depend on the caller's
day, so pass `?today=YYYY-MM-DD`; a day ends at 4 AM. `GET` one habit adds
a year of `checkins` (`?history=` days).

Tasks come with `checklist` (`total`, `done`) and `subtasks` counts,
and `time`: `own_ms` on the task itself, `total_ms` with its subtasks,
and whether a timer `running` on it. `GET` one task adds its `children`,
its `checklist_items` in order, its `time_entries`, newest first, and
its `links`, each with its `role` from this task's side (`blocks`,
`blocked_by`, `relates`, `source_of`, `came_from`) and the `task` at the
other end.
Projects, tasks and notes come with `areas`, the ids of every area they're
in, the main one first, and take the same list in `POST` and `PATCH` (or
`interest_id`, for the main one alone). A project needs at least one; a
task can have none. On a task in a project, the project's areas always
stay, and only the others in the list are its own.
Projects come with `time_ms`, all the time on their tasks. A running
timer counts up to now. In `GET /api/time`, each entry's `in_range_ms` is
the part inside those days and `total_ms` adds them up; a day runs 4 AM to
4 AM in `SLATE_TIMEZONE`, like habits.

Interests come with the `spaces` they reach (keys), `counts` (`open_tasks`,
`done_tasks`, `projects`, `habits`, `open_notes`; a project in several
interests counts in each, and nothing archived counts as open),
`next_task` (the first open one, work in progress first), `time` (`week_ms` over the last 7 days, `total_ms`)
and `last_active_at`. Tasks, projects and habits show their `interest_id`.

Task list filters: `space`, `status` (comma separated), `project`, `label`,
`priority`, `parent` (an id, or `none` for top level), `due_before`,
`due_after`, `do_on_before`, `do_on_after` (each a YYYY-MM-DD bound), `q`
(words in the title or description, as search reads them), `interest`
(its own or its project's, any of them), `inbox=true` (no project and no interest at all), `kind` (`task`, the
default, `note` or `all`), `archived` (`exclude`, the default, `only` or
`include`), `sort` (`priority`, `manual`, `updated`, `created`, `due`),
`limit`.

The server keeps a full-text index (SQLite FTS5) over task and note titles,
descriptions, checklist items and time-entry notes, and project names and
descriptions, archived work included. Triggers keep it in step with every
write; it's never synced. `GET /api/search?q=` reads it: every word must
match, the start of a word counts and `"quoted words"` match as a phrase.
Filters: `space`, `project`, `interest`, `kind` (`task`, `note` or
`project`), `status`, `from` and `to` (YYYY-MM-DD, on when work closed, or
was made if open), `archived` (`include`, the default, `only` or
`exclude`), `limit` (50, up to 500). Results come live first, then
archived, best match first, each with the item, `matched` (its fields that
matched) and a `snippet` with matches in `**`.

`GET /api/review?from=YYYY-MM-DD[&to=][&space=]` (to is today when left
out) reviews those days: tasks done and projects finished in them, by
interest and then project, with the time tracked in them and how many
tasks were canceled. Archived work counts; notes don't.

Work is archived when it is itself, or its project or parent task is, or
every area it's in is (a project: itself or every area it's in). Tasks and projects show this as
`archived`; `archived_at` is only their own. Lists leave archived work out
unless asked.

## Sync

Every write, from a device or the API, is a change to one field of one row,
stamped with a hybrid logical clock. The newest clock wins per field, so
offline edits to different fields on different devices both survive.

A device keeps an outbox. It pushes it:

```json
POST /api/sync/push
{"client_id": "mac", "changes": [
  {"entity": "task", "id": "...", "field": "title", "value": "Ship it",
   "hlc": "0001796500000000-00000-mac"}
]}
```

and gets `accepted`, `stale` or `rejected` (with a code) for each. Push
and pull answers carry the server's clock as `now`; a device whose clock is
more than 30 seconds off stamps its changes by the server's time, and
stamps again any change refused as `clock_skew` (more than 5 minutes ahead). Then it
pulls `GET /api/sync/pull?since=<cursor>` until `more` is false, applying
the same rule. `since=0` is a full snapshot.

Each time slate starts, the change log's seq jumps ahead to the clock, and
the jump is noted. A copy restored from a backup hands out its old seqs
again, so a device whose cursor is past the copy's end, or inside a jump,
gets `409 cursor_unknown`: it clears its copy, pulls from 0 and lays its
unsynced edits back on top. Edits that had synced after the backup are
gone everywhere, as they are on the server.

While it's open, a device listens on `GET /api/sync/stream`. It's
server-sent events: a `changes` event with `{"cursor": N}` right away and
after every write, where `N` is the newest seq. When `N` differs from the
device's cursor, it pulls. The stream ends every 10 minutes and the browser
opens a new one, which checks the login again.

Each pulled change also says who made it: `author` is the person the login proxy
named, and `agent` the token or app they used (left out when they signed in
themselves), so a client can mark changes made by agents.

The log keeps only the newest write to each field, so what agents changed
on tasks and notes is kept apart, in `agent_changes`, from the day the
server first had that table (`since`). `GET /api/tasks/{id}/agent-changes`
lists a task's, newest first: `field`, `old` and new `value`, `agent`, `at`,
and `settled`, null while it stands, `undone` once the owner put the old
value back, or `changed` once something else was written over it. A task an
agent made is one entry with the field `made`.
