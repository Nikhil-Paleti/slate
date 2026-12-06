# slate

A personal, Linear-style task tracker for work and personal tasks.

slate is one small Rust binary backed by SQLite. It runs on a home server
(a Jetson Nano over Tailscale) and is used from a terminal CLI and a web app.
Clients are local-first: they keep their own copy of the data and sync
changes with the server.

## Run it

```sh
cargo run
```

| Setting | Flag | Default |
| --- | --- | --- |
| `SLATE_ADDR` | `--addr` | `127.0.0.1:7878` |
| `SLATE_DB` | `--db` | `slate.db` |
| `SLATE_TOKEN` | `--token` | none: API open to anyone who can connect |

`GET /healthz` answers without a token.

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

## Data

- **Spaces**: Work, Personal. Leave the space out of a query for the All view.
- **Projects**: in a space, with status and progress (done over live issues).
- **Issues**: title, markdown description, status (`backlog`, `todo`,
  `in_progress`, `done`, `canceled`), priority (0 none, 1 urgent, 2 high,
  3 medium, 4 low), labels, due date, project, and one level of sub-issues.
  Each gets a short id counted per space, like `WRK-12` or `PER-3`. Moving
  an issue to another space gives it the next number there.
- **Labels**: per space or shared.

Ids are made by clients (UUIDv7) so they can create things offline. Deletes
are soft so they sync.

## API

All JSON. Errors look like `{"error": {"code": "...", "message": "..."}}`.

| Endpoint | |
| --- | --- |
| `GET/POST /api/spaces`, `GET/PATCH/DELETE /api/spaces/{id}` | |
| `GET/POST /api/labels`, `GET/PATCH/DELETE /api/labels/{id}` | `?space=` |
| `GET/POST /api/projects`, `GET/PATCH/DELETE /api/projects/{id}` | `?space=`, `?status=` |
| `GET/POST /api/issues`, `GET/PATCH/DELETE /api/issues/{id or WRK-12}` | see below |
| `POST /api/sync/push`, `GET /api/sync/pull?since=` | sync |

Issue list filters: `space`, `status` (comma separated), `project`, `label`,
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
  {"entity": "issue", "id": "...", "field": "title", "value": "Ship it",
   "hlc": "0001796500000000-00000-mac"}
]}
```

and gets `accepted`, `stale` or `rejected` (with a code) for each. Then it
pulls `GET /api/sync/pull?since=<cursor>` until `more` is false, applying
the same rule. `since=0` is a full snapshot.
