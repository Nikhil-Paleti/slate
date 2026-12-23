# Setting up slate

Everything you need to run slate on a server. The [README](../README.md)
has the short version.

## Login

slate has no login of its own, and won't start without one in front of it.
Use any proxy that can pass on who is calling in a header, such as Caddy or
nginx with forward auth (Authelia, Authentik, oauth2-proxy and the like).

- The proxy drops the client's own identity headers, signs the user in and
  sets `SLATE_USER_HEADER` (default `Remote-User`).
- Every request also carries a shared secret in `X-Slate-Proxy-Secret`,
  read from `SLATE_PROXY_SECRET_FILE` (`openssl rand -hex 32`, `chmod 600`).
  Without it slate refuses the request.
- `SLATE_OWNER` names the one person slate serves; anyone else gets 403.

[`deploy/`](../deploy) has a full example: a systemd unit, a Caddyfile and
Litestream backups.

## Settings

| Setting | Default |
| --- | --- |
| `SLATE_ADDR` | `127.0.0.1:7878` (loopback only) |
| `SLATE_DB` | `slate.db` |
| `SLATE_FILES` | `files`, beside the database: pictures |
| `SLATE_PROXY_SECRET_FILE` | required |
| `SLATE_OWNER` | required |
| `SLATE_USER_HEADER` | `Remote-User` |
| `SLATE_AGENT_HEADER` | unset: the header naming an agent's token or app |
| `SLATE_SCOPE_HEADER` | unset: `read` or `read-write`; unset lets everyone write |
| `SLATE_AGENT_SPACES` | unset: limits agents to some spaces |
| `SLATE_SIGN_OUT_URL` | unset: the login service's sign-out page |
| `SLATE_TIMEZONE` | the system's: the day habits use for agents |

`slate --help` lists every flag, including a Unix socket and listening
beyond loopback.

## Build for a server

```sh
deploy/build.sh       # a static x86_64 Linux binary, in Docker
```

It builds the web app into the binary, so the server needs nothing else.
Migrations run on start.

## Backups

Two things to keep: the database and the pictures' folder. Copy the
database first, then the folder:

```sh
sqlite3 /var/lib/slate/slate.db ".backup backup/slate.db"
rsync -a /var/lib/slate/files/ backup/files/
```

To restore, stop slate and put both back. Litestream copies only the
database.

## The slate command

```sh
cargo install --path cli
slate login --url https://slate.example.com   # paste a token from your proxy
slate add 'Renew registration !high #errand fri'
slate ls
slate t PER-12                                # start or stop its timer
```

Add `--json` to any command for output scripts can read. `slate --help`
shows the rest: spaces, areas, topics, labels, checklists, habits,
notes (`slate notes`, `slate note add`), tasks in no area yet
(`slate ls --no-area`), closing a finished topic (`slate topic close shed`,
`slate topic reopen shed`), the archive (`slate archive PER-12`,
`slate ls --archived`), search (`slate search 'tiled matmul'`), reviews
(`slate review 2026`), time and `slate apply` for many changes at once.

## Agents (MCP)

slate is an MCP server at `/mcp`, so Claude and other agents can read and
change tasks. `/mcp` sits behind the same proxy, which signs the agent in
(OAuth for Claude's custom connectors, a bearer token for scripts) and
names it in `SLATE_AGENT_HEADER`. A task's history in the web app names
the agent behind a change, and you can undo it there.

To keep an agent to some spaces, set `SLATE_AGENT_SPACES`, like
`Claude=Personal,Home;n8n=Personal;mac-cli=*`. Once it's set, an agent no
entry covers sees nothing, and `*=Personal` gives unlisted agents a default.
The key a space had in older versions, like `PER`, still works.

## Removing a space for good

Deleting a space in the app hides it and what you delete with it, and keeps
them in the database so devices can sync the delete. To remove it for good, stop
slate, back up the database and run:

```sh
sudo -u slate slate --db /var/lib/slate/slate.db purge-space NAME         # says what would go
sudo -u slate slate --db /var/lib/slate/slate.db purge-space NAME --yes
```

Devices that synced before keep their copy until you sign out on them.
