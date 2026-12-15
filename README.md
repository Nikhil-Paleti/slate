# slate

slate is a personal task tracker: tasks in spaces you make, with projects,
labels, one level of subtasks, checklists, habits, interests and time
tracking. One small Rust binary on SQLite serves a web app, a command-line
client and an MCP server for agents.

Clients are local-first. Each keeps its own copy of the data, works
offline and syncs field by field with the server, so edits on two devices
both survive.

## Try it

```sh
(cd web && npm ci && npm run build)
cargo run -- --dev me        # http://127.0.0.1:7878
```

`--dev` skips login and treats every request as `me`. Only debug builds
have it; a release build refuses to start with `SLATE_DEV` set. To work on
the web app, also run `(cd web && npm run dev)` and open
http://127.0.0.1:5173.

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

[`deploy/`](deploy) has a full example: a systemd unit, a Caddyfile and
Litestream backups.

## Settings

| Setting | Default |
| --- | --- |
| `SLATE_ADDR` | `127.0.0.1:7878` (loopback only) |
| `SLATE_DB` | `slate.db` |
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

## The slate command

```sh
cargo install --path cli
slate login --url https://slate.example.com   # paste a token from your proxy
slate add 'Renew registration !high #errand fri'
slate ls
slate t PER-12                                # start or stop its timer
```

Add `--json` to any command for output scripts can read. `slate --help`
shows the rest: spaces, projects, labels, checklists, habits, interests,
time and `slate apply` for many changes at once.

## Agents (MCP)

slate is an MCP server at `/mcp`, so Claude and other agents can read and
change tasks. `/mcp` sits behind the same proxy, which signs the agent in
(OAuth for Claude's custom connectors, a bearer token for scripts) and
names it in `SLATE_AGENT_HEADER`. Every change an agent makes is marked
with its name, and you can undo it in the web app.

To keep an agent to some spaces, set `SLATE_AGENT_SPACES`, like
`Claude=PER,HOME;n8n=PER;mac-cli=*`. Once it's set, an agent no entry
covers sees no spaces, and `*=PER` gives unlisted agents a default.

## Removing a space for good

Deleting a space in the app hides it and everything in it, and keeps them
in the database so devices can sync the delete. To remove it for good, stop
slate, back up the database and run:

```sh
sudo -u slate slate --db /var/lib/slate/slate.db purge-space KEY         # says what would go
sudo -u slate slate --db /var/lib/slate/slate.db purge-space KEY --yes
```

Devices that synced before keep their copy until you sign out on them.

## More

[docs/internals.md](docs/internals.md) has the data model, the HTTP API and
how sync works.

## License

[AGPL-3.0](LICENSE). If you run a changed slate for others, you must offer
them its source. To report a security problem, see
[SECURITY.md](SECURITY.md).
