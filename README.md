# slate

A personal, Linear-style task tracker for work and personal tasks.

slate is one small Rust binary backed by SQLite. It runs on a VPS behind
Caddy, with [tessera](https://github.com/Nikhil-Paleti/tessera) doing the
login, and is used from the `slate` CLI, a web app and agents.
Clients are local-first: they keep their own copy of the data and sync
changes with the server.

## Run it

```sh
cargo run
```

| Setting | Flag | Default |
| --- | --- | --- |
| `SLATE_ADDR` | `--addr` | `127.0.0.1:7878` |
| `SLATE_SOCKET` | `--socket` | unset |
| `SLATE_ALLOW_NON_LOOPBACK` | `--allow-non-loopback` | `false` |
| `SLATE_DB` | `--db` | `slate.db` |
| `SLATE_DEV` | `--dev <user>` | unset; debug builds only |
| `SLATE_PROXY_SECRET_FILE` | `--proxy-secret-file` | unset; required outside `--dev` |
| `SLATE_OWNER` | `--owner` | unset; required outside `--dev` |
| `SLATE_USER_HEADER` | `--user-header` | `Remote-User` |
| `SLATE_AGENT_HEADER` | `--agent-header` | unset |
| `SLATE_SCOPE_HEADER` | `--scope-header` | unset |
| `SLATE_SIGN_OUT_URL` | `--sign-out-url` | unset |
| `SLATE_TIMEZONE` | | the system's |

`SLATE_TIMEZONE` (like `America/Los_Angeles`) is the day habits use when a
caller doesn't say what day it is, such as an agent over MCP.

`SLATE_SIGN_OUT_URL` is your login service's sign-out page, like
`https://login.example.com/logout`. The web app's Sign out wipes the
device's copy and then goes there. Unset, the app shows no Sign out, since
slate itself can't sign anyone out.

For local work, `cargo run -- --dev me` skips login and treats every request
as `me`. Only debug builds have `--dev`: a release build refuses to start
with `SLATE_DEV` set, so the server can't be left open by mistake.

## Login

slate has no login of its own. Put any login proxy in front of it that can
pass on who is calling in a header: Caddy or nginx with `forward_auth`
(tessera, Authelia, Authentik, oauth2-proxy and the like). The proxy must
drop those headers from the client's request before it sets its own; slate
refuses a request that has one twice.

- `SLATE_USER_HEADER` (default `Remote-User`): the signed-in person.
- `SLATE_AGENT_HEADER` (optional): an agent's token or app name. Absent,
  empty or `-` means a person. slate marks agents' changes with this name.
- `SLATE_SCOPE_HEADER` (optional): `read` or `read-write`. When it's set,
  a request without `read-write` may only read. When it isn't, everyone the
  proxy lets in may write.

[`deploy/`](deploy) shows Caddy with
[tessera](https://github.com/Nikhil-Paleti/tessera), which sends
`X-Tessera-User`, `X-Tessera-Token` and `X-Tessera-Scope`.

Those headers only mean something if they came from the proxy, so it also
sends a shared secret in `X-Slate-Proxy-Secret`, read from
`SLATE_PROXY_SECRET_FILE` (one line, or two while you rotate; at least 32
bytes; `chmod 600`). slate won't start without it, and refuses every request
that lacks it, the web app's files included, so no other program on the
machine and no web page can pose as you. slate also listens only where
programs on its own machine can reach it: a loopback address, or a Unix
socket (`SLATE_SOCKET`, mode 660, so put the proxy's user in slate's group).
If the proxy runs on another machine, `SLATE_ALLOW_NON_LOOPBACK=true` lets
slate listen wider, with a warning; then send the secret only over TLS or a
private network.

A browser sends the login cookie along with a form or script on any site,
so slate refuses a write (anything but GET, and all of `/mcp`) when the
browser says it came from another site: `Sec-Fetch-Site` other than
`same-origin` or `none`, or an `Origin` that isn't the `Host` it was sent
to. The CLI and agents send neither and aren't affected. The proxy must
pass `Host` on as the browser sent it: Caddy does, nginx needs
`proxy_set_header Host $host`. slate is for one person: `SLATE_OWNER`
names them as the proxy does, and anyone else the proxy lets through gets
403. `GET /healthz` needs none of this.

## Web app

The web app lives in [`web/`](web): Svelte 5 and TypeScript, built with
Vite into `web/dist`, which is embedded in the slate binary. Release builds
need it built first:

```sh
(cd web && npm ci && npm run build)
cargo build --release
```

The look comes from [mica](https://github.com/Nikhil-Paleti/mica), the shared
styles for all my apps, pinned in `web/package.json`. It's public, so
`npm ci` fetches it with no login.

To work on it, run the server in dev mode and Vite next to it; Vite passes
`/api` through to slate:

```sh
cargo run -- --dev me          # http://127.0.0.1:7878
(cd web && npm run dev)        # http://127.0.0.1:5173
```

The whole look comes from mica's CSS variables; slate only names what its
things are coloured with, in
[`web/src/styles/theme.css`](web/src/styles/theme.css). Pages are served
with a strict Content-Security-Policy: only slate's own scripts and styles,
no inline ones, and the page can only talk to slate. In components that
means `style:` directives or classes, never a `style="..."` attribute.

The app keeps a copy of everything in IndexedDB and works from that copy
(`web/src/lib`): edits apply at once, queue in an outbox and are pushed;
new changes come in by pull, prompted by the change stream. If slate
refuses a change, the app drops it and rebuilds its copy from the server.
When tessera stops knowing the browser (a 401 or a redirect to sign-in),
or on sign-out, the copy is wiped. In the first case, changes that haven't
synced stay and go up after signing in again. Each tab stamps its changes
with its own name (the browser's `web-` id plus four letters), so two tabs
sharing the copy never clash. Online-only mode keeps nothing on the
device. A new account gets two spaces, Work (WRK) and Personal (PER), with
fixed ids so two devices opening it at once don't make four.

It installs as an app (Add to Home Screen on the iPhone, Add to Dock on the
Mac). A service worker, [`web/public/sw.js`](web/public/sw.js), keeps only
the app's own files so it opens offline; it never touches `/api`, and pages
come from the network first, so a signed-out browser still goes to tessera.
Online-only mode and sign-out remove it along with the copy. Settings (the
gear in the sidebar, or ⋮ on the phone) has the online-only switch and
Sign out.

## The slate command

`slate` is the command-line client, in [`cli/`](cli). It talks to the
server's API with a token from the login system in front of slate, so it
needs no login code of its own.

```sh
cargo install --path cli                        # puts `slate` in ~/.cargo/bin
slate login --url https://slate.example.com     # paste a token (see below)
slate whoami
```

It has no built-in server: give `--url` the first time and it's saved. To
point a saved token at a new address, `slate login --keep-token --url …`.

Or download a binary: the **slate command** workflow builds `slate` for
Mac (arm64, x86_64), Linux (x86_64, arm64; static, so WSL too) and Windows.
Pushing a tag like `cli-v0.1.0` puts them on a GitHub release:

```sh
gh release download cli-v0.1.0 -R Nikhil-Paleti/slate -p 'slate-mac-arm64.tar.gz'
tar xzf slate-mac-arm64.tar.gz && mv slate-mac-arm64/slate ~/.local/bin/
```

Without a release, take them from a run: `gh run download <run id> -R
Nikhil-Paleti/slate -n slate-mac-arm64`. Files fetched with `gh` or `curl`
aren't quarantined on macOS; one saved from a browser needs
`xattr -d com.apple.quarantine slate` first.

Make the token in your login system; with tessera, that's its admin site,
as a read-write token for slate's address. A read-only token
works for `ls` and `show`; slate says so when you log in with one.
`slate login --with-token < file` reads the token from stdin instead.

Settings live in `~/.config/slate/config.json` (readable by you alone);
`SLATE_URL`, `SLATE_TOKEN` and `SLATE_SPACE` override it. Add `--json` to
any command for output scripts and agents can read. Exit codes: 0 worked,
1 failed, 2 bad arguments, 3 sign in again.

```sh
slate use PER                          # default space; --space overrides it
slate ls                               # open tasks, by priority
slate ls -a -p high -l errand --due fri
slate add 'Renew registration !high #errand fri @home'
slate add                              # asks for the line: no quoting needed
slate show PER-12
slate edit PER-12 --due none -l car --unlabel errand
slate edit PER-12 -e                   # description in $EDITOR
slate start PER-12; slate done PER-12 PER-13
slate add "Call the bank" -e 15m --on fri  # estimate and the day to do it
slate est PER-12 1h30                  # or edit --est none to clear it
slate today                            # set for today or earlier, or due
slate ls --unestimated
slate hours WRK --week 40h --day 8h    # your hours; none until you set them
slate week                             # planned and tracked against them
slate habit minutes kernel 1h30; slate interest budget rl WRK 4h
slate rm PER-12                        # asks first; --yes to skip
slate projects; slate project add 'Kitchen redo'
slate labels; slate label add bills --shared
slate checklist PER-12                 # its checklist, numbered
slate check add PER-12 eggs 'oat milk' # one item per argument
slate check done PER-12 1 milk         # by number or text; undo unticks
slate check mv PER-12 4 1; slate check rm PER-12 2
slate habits                           # today: ✓ done, ○ to do, – skipped
slate habit add Run --days mon,wed,fri # or --per-week 3, --target 8
slate habit done run; slate habit done water --count 8
slate habit done read --date yesterday; slate habit skip gym
slate habit log read                   # the last 12 weeks, with streaks
slate interests                        # active and someday, with next steps
slate interest add RL -w 'Better policies at work'  # starts as someday
slate interest start rl; slate interest park bazel
slate add 'Read the PPO paper' -i rl   # -i on add, edit, project, habit add
slate interest show rl; slate interest week  # time on each, last 7 days
slate t PER-12                         # start its timer; again to stop it
slate t PER-12 -s                      # time only PER-12, stopping the others
slate t                                # stop every timer
slate timer start PER-12 -m receipts   # runs beside the others
slate timer; slate timer stop [PER-12] # what's running, or stop one or all
slate time add PER-12 1h30m            # after the fact, ending now
slate time add PER-12 --start 9 --end 10:30 --on yesterday
slate time ls PER-12                   # its entries, numbered (1 is newest)
slate time edit PER-12 1 --start 9:15; slate time rm PER-12 2
slate time ls --week                   # where the week went, by task
slate context                          # each space at a glance; --json for all
slate apply plan.json --dry-run        # many changes, all or nothing
```

`slate apply` takes the same steps as the MCP `batch` tool, from a file or
stdin: a list of `{"tool": "create_task", "args": {...}, "as": "t"}`, where
a later step's `"@t"` means what step `t` made. `--key` makes a retry safe:
the same steps with the same key don't run twice. `GET /api/context` and
`POST /api/batch` do the same over HTTP.

A habit's day runs until 4 AM, so a tick after midnight counts for the
evening before. `slate habit undo` clears a day; `archive` puts a habit
away with its history.

Several tasks can be timed at once, one timer each, on any device. Each
task gets its full time, so on a day with overlapping timers the total
can be more than the hours that passed; `slate time ls` then gives the
clock time too. Moving a task to in progress
(`slate start`, the web app or an agent) starts its timer beside the
others, and done or canceled stops just that task's. In the web app, T starts
or stops the selected task's timer beside the others, Shift+T times only
that task, and rows and cards have a play button.
`slate show` gives a task's time, with its subtasks' time added in.
Days in `slate time ls` end at 4 AM too.

The quick-add line is the web app's: `!high` (or `!1`..`!4`) sets the
priority, `#label` adds a label (made if new), `@project` sets the project,
and `today`, `fri`, `next mon`, `dec 24` or `2026-12-24` set the due date.
Quote it in single quotes, since `!` and `#` mean something to the shell.

Tab completion: `slate completions zsh > ~/.zfunc/_slate` (or `bash`,
`fish`, `powershell`); `slate completions --help` says where each goes.

## Agents (MCP)

slate is an MCP server at `https://slate.nikhilpaleti.com/mcp`, so Claude
and other agents can read and change tasks. Tools:

| Tool | |
| --- | --- |
| `get_context` | each space on its own: projects, labels, habits, interests, work in progress, running timers; agents call it first |
| `list_tasks` | open tasks by default; filter by space, status, title words, project, label, priority, due, parent |
| `get_task` | one task by short id, with description, subtasks, checklist and time |
| `create_task`, `update_task` | by names and short ids (`WRK`, `bug`, `Launch`, `WRK-12`); a checklist and new labels in the same call |
| `batch` | up to 50 changes in one call, all or nothing; steps name what they make (`as`) for later ones (`@name`); `dry_run` saves nothing |
| `create_project`, `update_project`, `create_label` | |
| `add_checklist_items` | add items to the end of a task's checklist |
| `update_checklist_item` | tick, untick, rename or remove one, by number or text |
| `get_timer`, `start_timer`, `stop_timer` | the one running timer; starting one stops the last |
| `log_time` | time after the fact: minutes, ending now or at a given time |
| `time_report` | time over some days (today by default): total, by task, each entry |
| `list_habits` | habits with streaks and where each stands today |
| `check_in` | tick, skip or undo a habit's day (by name) |
| `create_habit` | every day, set weekdays or N a week, with a daily target |
| `list_interests` | interests with why, state, spaces, next step and minutes this week |
| `create_interest`, `update_interest` | any number active, each budget counted in its spaces' weeks; `interest` also on task, project and habit tools |

Everything an agent changes is recorded with its name, so the web app marks
it and you can undo it. `read` tokens can use the read tools only.

**Connect Claude:** in Claude, Settings > Connectors > Add custom connector,
URL `https://slate.nikhilpaleti.com/mcp`. Claude sends you to tessera: sign
in with your passkey and click Allow (only right after you clicked Connect
yourself). Remove it from tessera's admin site to cut it off.

**Other agents** (n8n, scripts) send a tessera token for
slate.nikhilpaleti.com as `Authorization: Bearer tsr_…` to the same URL.

**Limit an agent to some spaces** with `SLATE_AGENT_SPACES` in slate's
environment, by token or app name: `n8n=PER;Claude=WRK,PER`. A listed agent
sees only those spaces over MCP and is refused on `/api`. Agents not listed
keep every space.

**Server setup**, once: add `https://slate.nikhilpaleti.com` to tessera's
`TESSERA_MCP_RESOURCES` and restart tessera, and use the slate site in
[`deploy/Caddyfile`](deploy/Caddyfile), which sends `/mcp` to tessera's
`/verify/mcp` (bearer tokens only, with the OAuth discovery answer) and
tessera's OAuth metadata path to tessera.

## Build for the server

CI builds a static `x86_64-unknown-linux-musl` binary (artifact
`slate-x86_64-linux`), with the web app in it, that runs on the VPS with no
dependencies. To build it yourself:

```sh
(cd web && npm ci && npm run build)
rustup target add x86_64-unknown-linux-musl
pip install ziglang cargo-zigbuild
cargo zigbuild --release --target x86_64-unknown-linux-musl
```

## Login

slate has no login of its own. Put any login proxy in front of it that can
pass on who is calling in a header: Caddy or nginx with `forward_auth`
(tessera, Authelia, Authentik, oauth2-proxy and the like). The proxy must
drop those headers from the client's request before it sets its own; slate
refuses a request that has one twice.

- `SLATE_USER_HEADER` (default `Remote-User`): the signed-in person.
- `SLATE_AGENT_HEADER` (optional): an agent's token or app name. Absent,
  empty or `-` means a person. slate marks agents' changes with this name.
- `SLATE_SCOPE_HEADER` (optional): `read` or `read-write`. When it's set,
  a request without `read-write` may only read. When it isn't, everyone the
  proxy lets in may write.

[`deploy/`](deploy) shows Caddy with
[tessera](https://github.com/Nikhil-Paleti/tessera), which sends
`X-Tessera-User`, `X-Tessera-Token` and `X-Tessera-Scope`.

Those headers only mean something if they came from the proxy, so it also
sends a shared secret in `X-Slate-Proxy-Secret`, read from
`SLATE_PROXY_SECRET_FILE` (one line, or two while you rotate; at least 32
bytes; `chmod 600`). slate won't start without it, and refuses every request
that lacks it, the web app's files included, so no other program on the
machine and no web page can pose as you. slate also listens only where
programs on its own machine can reach it: a loopback address, or a Unix
socket (`SLATE_SOCKET`, mode 660, so put the proxy's user in slate's group).
If the proxy runs on another machine, `SLATE_ALLOW_NON_LOOPBACK=true` lets
slate listen wider, with a warning; then send the secret only over TLS or a
private network.

A browser sends the login cookie along with a form or script on any site,
so slate refuses a write (anything but GET, and all of `/mcp`) when the
browser says it came from another site: `Sec-Fetch-Site` other than
`same-origin` or `none`, or an `Origin` that isn't the `Host` it was sent
to. The CLI and agents send neither and aren't affected. The proxy must
pass `Host` on as the browser sent it: Caddy does, nginx needs
`proxy_set_header Host $host`. slate is for one person: `SLATE_OWNER`
names them as the proxy does, and anyone else the proxy lets through gets
403. `GET /healthz` needs none of this.

## The Jetson

CI builds a static `aarch64-unknown-linux-musl` binary (artifact
`slate-aarch64-linux`), so it runs on the Nano's Ubuntu 18.04 with no
dependencies. To build it yourself:

```sh
rustup target add aarch64-unknown-linux-musl
pip install ziglang cargo-zigbuild
cargo zigbuild --release --target aarch64-unknown-linux-musl
```

Run it with systemd using [`deploy/slate.service`](deploy/slate.service).
Bind `SLATE_ADDR` to the Jetson's Tailscale IP so it's reachable only on
your tailnet, and set `SLATE_TOKEN`. Keep the database on an SSD rather
than the SD card if you can, and back it up off the box.

## Deploy on the VPS

slate runs as its own systemd service, like tessera, listening on
`127.0.0.1:8001` with its data in `/var/lib/slate` (owned by `slate`,
mode 700).

1. Copy the `slate-x86_64-linux` binary and the unit over, make the proxy
   secret (the comments in [`deploy/slate.service`](deploy/slate.service)
   say how), then:

   ```sh
   sudo install -m 755 slate /usr/local/bin/slate
   sudo useradd --system --no-create-home --shell /usr/sbin/nologin slate
   sudo install -m 644 deploy/slate.service /etc/systemd/system/slate.service
   sudo systemctl daemon-reload && sudo systemctl enable --now slate
   curl -s 127.0.0.1:8001/healthz
   ```

2. Add [`deploy/Caddyfile`](deploy/Caddyfile) to Caddy's config (skip the
   `(tessera)` snippet if it's already there), give Caddy the same secret as
   `SLATE_PROXY_SECRET` (the Caddyfile's comments say how), point
   `slate.nikhilpaleti.com` at the VPS, and restart Caddy.
3. Check: `https://slate.nikhilpaleti.com/api/spaces` sends a browser to
   tessera's login and answers `401` to `curl`. After you sign in it answers
   `[]`. `journalctl -u slate` shows what slate saw.

To update, install the new binary and `sudo systemctl restart slate`.
Migrations run on start.

## Backups

[Litestream](https://litestream.io) streams the database to an
S3-compatible bucket as it changes. The config is set up for Cloudflare R2,
but any S3-compatible store works by changing the endpoint.

1. Install Litestream (a single binary at `/usr/local/bin/litestream`).
2. Make the bucket and a key that can only reach it, then:

   ```sh
   sudo install -d -m 755 /etc/slate
   sudo install -m 644 deploy/litestream.yml /etc/slate/litestream.yml
   sudo install -m 600 deploy/litestream.env.example /etc/slate/litestream.env
   sudoedit /etc/slate/litestream.env   # bucket, endpoint, key
   sudo install -m 644 deploy/litestream.service /etc/systemd/system/slate-backup.service
   sudo systemctl daemon-reload && sudo systemctl enable --now slate-backup
   ```

3. Check: `journalctl -u slate-backup` shows it writing, and the bucket has
   a `slate/` folder.

To restore onto a fresh server, do steps 1 and 2 first (without enabling
`slate-backup`), then before starting slate:

```sh
sudo install -d -o slate -g slate -m 700 /var/lib/slate
sudo systemd-run --wait --pipe -p User=slate -p EnvironmentFile=/etc/slate/litestream.env \
  /usr/local/bin/litestream restore -config /etc/slate/litestream.yml /var/lib/slate/slate.db
sudo systemctl enable --now slate slate-backup
```

## Data

- **Spaces**: Work, Personal. Leave the space out of a query for the All view.
- **Projects**: in a space, with status and progress (done over live tasks).
- **Tasks**: title, markdown description, status (`backlog`, `todo`,
  `in_progress`, `done`, `canceled`), priority (0 none, 1 urgent, 2 high,
  3 medium, 4 low), labels, due date, project, and one level of subtasks.
  Each gets a short id counted per space, like `WRK-12` or `PER-3`. Moving
  a task to another space gives it the next number there.
- **Labels**: per space or shared.
- **Habits**: in a space, with a schedule (`{"every":"day"}`,
  `{"days":[1,3,5]}` with Monday = 1, or `{"per_week":3}`), a daily
  `target` (1 for a plain tick), notes, an optional `starts` date,
  `archived` to pause one, and how it looks: a `color` from mica's label
  hues (`blue`, `orange`, `teal`, `amber`, `purple`, `pink`, `green`,
  `red`, `gray`) and an `icon` name from mica's icons (`book`). Both
  default to `""`, which lets the app choose.
- **Interests**: things you keep coming back to (RL, pickleball), with a
  `name`, a one-line `why`, `notes`, a `state` (`active`, `someday`,
  `archived`), `color` and `icon`. An interest has no space: projects,
  tasks and habits carry an `interest_id`, so one interest can have work
  and personal sides. A task in a project follows its project's interest.
  At most 4 are active at once; the API and agent tools check that, sync
  doesn't, so an offline device is never turned away.
- **Check-ins**: one per habit per day, with id `<habit id>_<yyyymmdd>` so
  every device names the same day the same way. `count` (0 is not done)
  and `skipped` (a day off that doesn't break a streak). Never removed;
  undo sets `count` back to 0.
- **Checklist items**: on a task (`task_id`), with `text`, `done` and a
  `position` for their order. Any task can hold a checklist, like a
  shopping list.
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
| `GET/POST /api/projects`, `GET/PATCH/DELETE /api/projects/{id}` | `?space=`, `?status=` |
| `GET/POST /api/tasks`, `GET/PATCH/DELETE /api/tasks/{id or WRK-12}` | see below |
| `GET/POST /api/habits`, `GET/PATCH/DELETE /api/habits/{id}` | `?space=`, `?archived=true\|all`, `?today=`, `?history=` |
| `GET/POST /api/interests`, `GET/PATCH/DELETE /api/interests/{id}` | `?state=`; a fifth active one answers 409 |
| `PUT /api/habits/{id}/checkins/{date}` | `{"count": 1}`, `{"count": 0}`, `{"skipped": true}` |
| `POST /api/tasks/{id or WRK-12}/checklist` | `{"text": "Eggs"}`; goes at the end unless `position` is given |
| `PATCH/DELETE /api/checklist/{id}` | `text`, `done`, `position` |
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
its `checklist_items` in order and its `time_entries`, newest first.
Projects come with `time_ms`, all the time on their tasks. A running
timer counts up to now. In `GET /api/time`, each entry's `in_range_ms` is
the part inside those days and `total_ms` adds them up; a day runs 4 AM to
4 AM in `SLATE_TIMEZONE`, like habits.

Interests come with the `spaces` they reach (keys), `counts` (`open_tasks`,
`done_tasks`, `projects`, `habits`), `next_task` (the first open one, work
in progress first), `time` (`week_ms` over the last 7 days, `total_ms`)
and `last_active_at`. Tasks, projects and habits show their `interest_id`.

Task list filters: `space`, `status` (comma separated), `project`, `label`,
`priority`, `parent` (an id, or `none` for top level), `due_before`, `q`
(title words), `sort` (`priority`, `manual`, `updated`, `created`, `due`),
`limit`.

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

Each pulled change also says who made it: `author` is the person tessera
named, and `agent` the token or app they used (left out when they signed in
themselves), so a client can mark changes made by agents.
