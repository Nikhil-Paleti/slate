# How slate works

The data model, the HTTP API and sync, for anyone building a client or
changing the server.

The app says card for a task or a note. Everywhere else it's a task, and a
note is a task with no status.

## Data

- **Spaces**: the parts of your life you keep coming back to (home, Rust,
  pickleball), with a `name`, a one-line `why`, `notes`, a `state`
  (`active`, `someday`, `archived`), `color` and `icon`. A space's own
  `notes` text is its description.
- **Topics**: in one space or more, with status and progress (done over
  live tasks), and an optional `color` like a space's; with none (`""`) it
  takes its main space's. `space_id` is the main one.
- **Tasks**: title, markdown description, `status` (`backlog`, `todo`,
  `in_progress`, `done`, `canceled`, or null for a note), priority (0 none,
  1 urgent, 2 high, 3 medium, 4 low), labels, due date and topic. There
  are no subtasks: links say what a task is related to and blocked by, and
  the `parent_id` an app or a command from before sends becomes one.
  `estimate` (minutes) is how long it should take, and `do_on`
  the day you mean to do it, apart from its due date. `do_at` (24-hour
  `HH:MM`) is the time on that day; with no `do_on` it means nothing and
  apps ignore it. A task that takes several days has its last one in
  `do_until`, from `do_on` on, weekends and all, and its `estimate` is for
  all of them. It shows on each of them for an even share of that, and is
  late only after the last. A `do_until` that isn't after `do_on` means nothing, and the
  API shows it as null. Moving `do_on` alone moves `do_until` along with it;
  the API refuses a last day before the first, and sync takes it.
  `repeats` is how a task comes back, or null: `{"every":"week","days":[2]}`
  (Monday = 1), `{"every":"month","day":31}` (the last day of a shorter
  month) or `{"every":"year","month":4,"day":15}`. Each turn is a task of its
  own and stands for one date, `repeat_day`, wherever its `do_on` is moved.
  Give the API `repeats` alone: it sets `repeat_day`, and moves `do_on` to the
  first of the rule's dates. `missed_on` is the turn it took the place of,
  when that was missed, and `next_on` (read only) the next turn's date. On a
  note a rule means nothing until it's a task.
  **Only the server makes the next turn** (`src/repeats.rs`), in the write
  that finishes one, so apps, agents and the command just set `status`. Its id
  comes from the finished one's (`stable_id("task", "repeat|<id>")`), so two
  devices that tick the same one get one next turn. It takes along everything
  but the time, the history and the links to other tasks, and the finished one
  is archived. Reopening that one takes the next away again; if the next was
  changed by then, both stay and the reopened one stops repeating. Canceling,
  archiving or deleting one makes no next.
  When the next date comes and a turn is still open, the server moves the
  same task on to it, with its checklist unticked and `missed_on` set, when
  it starts, every hour and when the day ends at 4 AM. A tick from before
  that, sent late by a device that was offline, finishes the turn of its own
  time. `{"skip": true}` in a PATCH leaves a turn out, and
  `?repeating=true` lists what repeats. In a review each turn
  is a plan of its own, so a missed one counts as missed.
  A task's home is a topic (`topic_id`), a space (`space_id`, only when it
  has no topic), or neither.
- **Notes**: a task with no status, for a link, idea or reference. It
  stays out of Today, a topic's progress and the calendar.
  Giving it a status makes it a task, and taking the status away makes it a
  note again; its estimate, days and time entries stay. The Notes page lists
  every note that isn't archived, from every space and topic, in its own
  order: `notes_position`, a key like `position` that leaves each topic's
  order alone. Notes never moved there have it empty and come first, newest
  first (`sort=notes`).
- **Plans**: a new task needs an `estimate` and a `do_on` day, and so does a
  note that gets a status. An open task that has both can't lose one. The API refuses
  with `needs_plan`; sync never does, so nothing made offline is lost. A task
  without a plan, from before this or from an old app, keeps its status and
  can be edited, and moving it to `todo` or `in_progress` asks for both.
- **Ids**: a task has a `short_id`, 8 random characters like `7k3m9x2q`: the
  digits and the letters but i, l, o and u, read in either case, with o as 0
  and i or l as 1 (`core/src/short_id.rs`). The device that makes the task
  makes it, and the server fills in one that's missing. It never changes,
  but for one case: when two devices made the same one, the task whose id
  came first keeps it, and the server writes the other a new one. A task
  from before random ids also has its `old_id`, like `PER-12`, which only the
  server writes. Every older one it had, from moving between the spaces of
  the time, still finds it.
- **Archive**: tasks (notes too) and topics have `archived_at`, the
  time they were archived (Unix ms), or null while live. It sits beside
  status, so a done task stays done. Archived work stays editable,
  searchable and counted; it only drops out of everyday views. Setting
  archived work back to an open status unarchives it, unless it was
  archived after that reopen.
  `closed_at` is when status became `done` or `canceled`, null while
  open; the server keeps it and devices work it out from the status
  change's clock.
- **Closed**: a topic he's finished with is `done` or `canceled` and
  archived, and a closed space is `archived`. What's in one keeps its
  own status, so reopening brings it back as it was. `PATCH` a topic
  with `closed` (true or false) sets both fields; reopening also makes its
  main space active if every one it's in is archived. Topics show
  `closed`, true for one that's only done or only archived too. A new open
  task in a closed topic or space reopens it, and so does a note there that
  gets an open status, and the answer names
  what it opened in `reopened`; a note doesn't, and nor does a task that
  comes in through sync (the web app does it before it syncs).
- **Labels**: shared by every space.
- **Habits**: in a space or none (`space_id`), with a schedule (`{"every":"day"}`,
  `{"days":[1,3,5]}` with Monday = 1, or `{"per_week":3}`), a daily
  `target` (1 for a plain tick), notes, an optional `starts` date,
  `archived` to pause one, and how it looks: a `color` from mica's label
  hues (`blue`, `orange`, `teal`, `amber`, `purple`, `pink`, `green`,
  `red`, `gray`) and an `icon` name from mica's icons (`book`). Both
  default to `""`. The web app shows every habit in its theme, whatever its
  `color`, and one with no icon by its first letter.
- **Space items**: more spaces for a topic, task or note than the one in its
  own `space_id`. Each joins a space (`space_id`) to one topic (`topic_id`)
  or one task or note (`task_id`), and is never edited, only added or
  deleted. Its id is `area_` and the same hash as a link's, of
  `<topic or task id>|<space id>`, so the same space added on two devices is
  one row. A task or note in a topic is in all of the topic's spaces, and
  its own space items add more. Lists, filters and counts take in every
  space; the **main space** alone gives the color and gets the time, so no
  hour counts twice. It's the first that isn't archived: the `space_id` of
  the topic (or of a task with no topic), then the others in the spaces'
  order.
- **Check-ins**: one per habit per day, with id `<habit id>_<yyyymmdd>` so
  every device names the same day the same way. `count` (0 is not done)
  and `skipped` (a day off that doesn't break a streak). Never removed;
  undo sets `count` back to 0.
- **Checklist items**: on a task (`task_id`), with `text`, `done` and a
  `position` for their order. Any task can hold a checklist, like a
  shopping list.
- **Links**: how two tasks (notes too) are connected: `from_id`, `to_id` and
  a `kind`, `blocks` (the first blocks the second) or `relates`. Two tasks
  have one connection: making one takes the place of the other, and where
  devices that were apart left both, `blocks` wins. `source` (the first led
  to the second) is a kind from before: its rows stay, and read as
  `relates`. A link belongs to its tasks, not to a view, and can't join a
  task to itself. Lists leave out a link whose task is deleted.
  A link's id is `link_` and a hash of `<from>|<to>|<kind>` (two 64-bit
  FNV-1a passes, bases `cbf29ce484222325` and `6c62272e07bb0142`, in hex;
  `relates` puts its two ids in sorted order), so the same link made on two
  devices is one row.
- **Canvases**: a topic's or a space's plane of tasks and notes. Each
  has one, with id `canvas_<its id>` and its `topic_id` or
  `space_id`, so every device names it the same way.
- **Placements**: where a task sits on a canvas: `canvas_id`, `task_id`
  and `rect`, `"x,y,w,h"` in whole numbers (a `w` or `h` of 0 lets the app
  choose). One task can sit on several canvases. Every task and note belongs
  on the canvas of its topic, or of the space it's in when it has none,
  and on the canvas of each space it was put in besides (its own space
  items), done ones too. One that's in a space only through its topic
  shows on the topic's canvas alone, the same one from every space. Work
  with no placement there yet gets one at a free spot when the app opens the canvas, and MCP's `create_task` places it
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
  the change shows and can be undone), skips topics with open tasks,
  and leaves alone anything unarchived after it closed. `open_in` (`page`
  or `side`): how the app opens a task or note, over the whole page or in
  the bar beside the list; the whole page until it's set. `topic_view`
  (`list`, `board` or `canvas`) and `space_view` (`tasks` or `canvas`): the
  view a topic's and a space's page open in; the canvas until it's
  set. One he switches keeps its own view, in that browser. `theme_color`
  (`blue`, `violet`, `magenta`, `red`, `orange`, `yellow`, `green` or
  `cyan`, mica's accents): the whole app's color, on every device; blue
  until it's set.
- **Time entries**: time spent on a task (`task_id`), from `started_at`
  to `ended_at` (Unix ms), with an optional `note`. They're added by hand,
  after the fact: slate has no timers, and an entry with no `ended_at` is
  refused. A device sends `ended_at` before `started_at`.

Rows' own ids are made by clients (UUIDv7) so they can create things offline. Deletes
are soft so they sync.

## API

Every path here starts with `/api/v2`, so `GET /tasks` is
`GET /api/v2/tasks`. The ones without it, from before areas became spaces
(`/api/tasks` and the rest), answer `426` with the code `old_client` and what
to do: reload the tab, or update the `slate` command.

All JSON. Errors look like `{"error": {"code": "...", "message": "..."}}`.

| Endpoint | |
| --- | --- |
| `GET /me` | who is calling: `user`, `via`, `token`, `scope` |
| `GET/POST /spaces`, `GET/PATCH/DELETE /spaces/{id}` | `?state=`; a delete takes `?move_to=<space id>` or `?delete_contents=true`, see below |
| `GET/POST /labels`, `GET/PATCH/DELETE /labels/{id}` | |
| `GET/POST /topics`, `GET/PATCH/DELETE /topics/{id}` | `?space=`, `?status=`, `?archived=`; a new one needs `spaces`, see below |
| `GET/POST /tasks`, `GET/PATCH/DELETE /tasks/{id}` | see below |
| `GET/POST /habits`, `GET/PATCH/DELETE /habits/{id}` | `?space=`, `?archived=true\|all`, `?today=`, `?history=` |
| `GET /search?q=` | full-text search; see below |
| `GET /review?from=YYYY-MM-DD[&to=][&before=]` (to is today when left
out) looks back over those days. The app, `slate review` and the `review`
tool all show its numbers (`src/review`). Archived work counts.

- `done` tasks, how many of them agents finished (`done_by_agents`) and how
  many have no time on them (`done_untimed`); `canceled`, `topics_finished`
  and `time_ms`.
- `previous`: the same for the days it's compared with, as many from
  `before` on, or the ones right before. Null when slate had no tasks yet.
- `spaces`, each with its `topics`: what was `done` there, what was
  `worked_on` but isn't done, and the time. Work counts in its main space.
- `estimates`: over the finished tasks with both, the minutes estimated and
  the time spent, and the five `furthest_off`. Null when there are none.
- `plans`: each day a task was planned for while that day ran is one plan
  (`planned`), `kept` when the task was done by its end. So one moved from
  Monday, on Monday, and done on Tuesday counts as one missed and one kept.
  A task of several days is one plan, for the last of them.
  Null when the period is from before slate kept changes; `from` is the
  first day it can say.
- `slipped`: tasks done, or still open, two days or more after the first
  day they were planned for, with `days_late` and how many `moves` to a
  later day.
- `hours`: a row for each day, or for each day of the week past 14 days,
  with its `done`, its time, and 24 counts from 4 AM on of what was
  `created`, `updated` and `finished`, tasks and notes alike, for `you` and
  for `agents`. `busiest` has the row and the three hours with the most
  changes, for each of those and for all, for `you`, `agents` and `both`
  together; null under 8 changes. Weekdays go
  by their average day.
- `agents`: what each one created, updated and finished.
- `changes_since` (Unix ms): updates and plans are known from then on.

A task is named by its row's id, its short id or an old one (`7k3m9x2q`,
`PER-12`), in paths and wherever a field takes a task.

Habits come with `stats`: `current` and `best` streak (in days, or weeks
for per-week habits), `rate` over the last 30 days, `week_done` and
`today` (`count`, `done`, `skipped`, `due`). Streaks depend on the caller's
day, so pass `?today=YYYY-MM-DD`; a day ends at 4 AM. `GET` one habit adds
a year of `checkins` (`?history=` days).

Tasks come with `checklist` (`total`, `done`) and `time` (`own_ms`, and
`total_ms`, now the same). `parent_id`, `subtasks` and `children` are always
empty, for a command from before. `GET` one task adds its `checklist_items` in order, its `time_entries`, newest first, and
its `links`, each with its `role` from this task's side (`blocks`,
`blocked_by` or `relates`) and the `task` at the other end.
They show their `short_id`, and `old_id` when there is one.
Topics, tasks and notes come with `spaces`, the ids of every space they're
in, the main one first, and take the same list in `POST` and `PATCH` (or
`space_id`, for the main one alone). A topic needs at least one; a task or
note can have none. On a task in a topic, the topic's spaces always stay, and
only the others in the list are its own.
Deleting a space leaves what's in another space too there. Topics, tasks and
notes in no other go to the space in `move_to`, or are deleted with
`delete_contents`; with neither, the answer is `422` with `space_in_use`.
Its habits go along, or stay in no space.
`PATCH` one with `{"deleted": false}` to undo that: it comes back with all of
it as it was, but for what was moved again since, which stays where it is.
Topics come with `time_ms`, all the time on their tasks. In `GET /time`,
each entry's `in_range_ms` is the part inside those days and `total_ms` adds
them up; a day runs 4 AM to 4 AM in `SLATE_TIMEZONE`, like habits.

Spaces come with `counts` (`open_tasks`, `done_tasks`, `topics`, `habits`,
`open_notes`; a topic in several spaces counts in each, and nothing archived
counts as open), `next_task` (the first open one, work in progress first),
`time` (`week_ms` over the last 7 days, `total_ms`) and `last_active_at`.

Task list filters: `space` (its own or its topic's, any of them), `status`
(comma separated, `none` for notes), `topic`, `label`,
`priority`, `related_to` (a task's id), `blocked` (`true` for open work with
an open task in its way, `false` for the rest), `due_before`,
`due_after`, `do_on_before`, `do_on_after` (each a YYYY-MM-DD bound; a task
of several days fits when any of them does), `q`
(words in the title or description, as search reads them), `no_space=true`
(no topic and no space at all), `needs_plan=true` (open, with no estimate or
no day), `notes` (`exclude`, the default, `only` or
`include`), `archived` (`exclude`, the default, `only` or
`include`), `sort` (`priority`, `manual`, `notes`, `updated`, `created`, `due`),
`limit`.

The server keeps a full-text index (SQLite FTS5) over task and note titles,
descriptions, checklist items and time-entry notes, and topic names and
descriptions, archived work included. Triggers keep it in step with every
write; it's never synced. `GET /search?q=` reads it: every word must
match, the start of a word counts and `"quoted words"` match as a phrase.
Filters: `space`, `topic`, `kind` (`task`, `note` or
`topic`), `status`, `from` and `to` (YYYY-MM-DD, on when work closed, or
was made if open), `archived` (`include`, the default, `only` or
`exclude`), `limit` (50, up to 500). Results come live first, then
archived, best match first, each with the item, `matched` (its fields that
matched) and a `snippet` with matches in `**`.

`GET /review?from=YYYY-MM-DD[&to=][&space=]` (to is today when left
out) reviews those days: tasks done and topics finished in them, by
space and then topic, with the time tracked in them and how many
tasks were canceled. Archived work counts; notes don't.

Work is archived when it is itself, or its topic is, or every
space it's in is (a topic: itself or every space it's in). Tasks and topics show this as
`archived`; `archived_at` is only their own. Lists leave archived work out
unless asked.

## Sync

Every write, from a device or the API, is a change to one field of one row,
stamped with a hybrid logical clock. The newest clock wins per field, so
offline edits to different fields on different devices both survive.

A device keeps an outbox. It pushes it:

```json
POST /api/v2/sync/push
{"client_id": "mac", "changes": [
  {"entity": "task", "id": "...", "field": "title", "value": "Ship it",
   "hlc": "0001796500000000-00000-mac"}
]}
```

and gets `accepted`, `stale` or `rejected` (with a code) for each. Push
and pull answers carry the server's clock as `now`; a device whose clock is
more than 30 seconds off stamps its changes by the server's time, and
stamps again any change refused as `clock_skew` (more than 5 minutes ahead). Then it
pulls `GET /api/v2/sync/pull?since=<cursor>` until `more` is false, applying
the same rule. `since=0` is a full snapshot.

Each time slate starts, the change log's seq jumps ahead to the clock, and
the jump is noted. A copy restored from a backup hands out its old seqs
again, so a device whose cursor is past the copy's end, or inside a jump,
gets `409 cursor_unknown`: it clears its copy, pulls from 0 and lays its
unsynced edits back on top. Edits that had synced after the backup are
gone everywhere, as they are on the server.

The sync paths from before (`/api/sync/...`) answer `426` too, before they
read anything, so a tab on an older app can neither send old names nor lose
work: it keeps its outbox and asks for a reload. The new app gives what's
waiting there today's names, then pushes it.

While it's open, a device listens on `GET /api/v2/sync/stream`. It's
server-sent events: a `changes` event with `{"cursor": N}` right away and
after every write, where `N` is the newest seq. When `N` differs from the
device's cursor, it pulls. The stream ends every 10 minutes and the browser
opens a new one, which checks the login again.

Each pulled change also says who made it: `author` is the person the login proxy
named, and `agent` the token or app they used (left out when they signed in
themselves), so a client can mark changes made by agents.

The log keeps only the newest write to each field, so what agents changed
on tasks and notes is kept apart, in `agent_changes`, from the day the
server first had that table (`since`). `GET /api/v2/tasks/{id}/agent-changes`
lists a task's, newest first: `field`, `old` and new `value`, `agent`, `at`,
and `settled`, null while it stands, `undone` once the owner or an agent put the old
value back, or `changed` once something else was written over it. A task an
agent made is one entry with the field `made`.

When tasks and notes changed, and whether he or an agent did it, is in
`task_activity`, for reviews. It only grows, from the day the server first
had it: a row for each field changed, one for a sitting (5 minutes), at the
time it was made even if it synced later. A task's planned days (`do_on`,
`do_until`) and its status keep every change, with the value before and
after. Devices don't get it: only a review reads it, and one is asked for
from the server (`src/activity.rs`).
