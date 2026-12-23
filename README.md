# slate

**A task tracker for one person, on your own server.**<br />
One Rust binary and a SQLite file serve a web app, a command line and an
MCP server for agents.

## Why slate

- **Spaces you make.** Keep home, side projects and anything else apart,
  each with its own topics and canvas.
- **Tasks and notes together.** A card with a status is a task, one
  without is a note. Subtasks, checklists, habits and pictures too.
- **Plans you can keep.** Each task has an estimate and a day, and Today
  adds them up.
- **Works offline.** Every device keeps its own copy and syncs field by
  field, so edits on two devices both survive.
- **Fast.** List and board views, Cmd-K, and quick-add like
  `Renew registration 30m fri !high #errand`.
- **A command line.** `slate add`, `slate ls`, `slate today`, and
  `--json` for scripts.
- **Agents on your terms.** Claude and other MCP clients can read and
  change tasks in the spaces you allow, and you can undo anything they do.
- **Bring your own login.** slate sits behind any forward-auth proxy and
  won't start without one.

## Try it locally

You need Rust 1.85 or newer and Node.

```sh
git clone https://github.com/Nikhil-Paleti/slate.git && cd slate
(cd web && npm ci && npm run build)
cargo run -- --dev me
```

Open http://127.0.0.1:7878. `--dev` skips login, and only debug builds
have it.

## Put it on a server

```sh
deploy/build.sh   # a static Linux binary with the web app inside, built in Docker
```

Run it behind a proxy that signs you in, such as Caddy with forward auth
(Authelia, Authentik, oauth2-proxy and the like). The minimum settings:

```sh
SLATE_DB=/var/lib/slate/slate.db
SLATE_OWNER=you
SLATE_PROXY_SECRET_FILE=/etc/slate/proxy-secret
```

The proxy passes who you are in `Remote-User` and the secret in
`X-Slate-Proxy-Secret`. [`deploy/`](deploy) has a systemd unit, a
Caddyfile and Litestream backups. Then, on each computer:

```sh
cargo install --path cli
slate login --url https://slate.example.com
```

## Docs

- [Setup](docs/setup.md): every setting, login, the command line, agents
  and removing a space for good.
- [Internals](docs/internals.md): the data model, the HTTP API and sync.

## Contributing

Run `cargo test` and `(cd web && npm run check && npm test)` before a pull
request. Report security problems through [SECURITY.md](SECURITY.md),
never in a public issue.

## Licence

[AGPL-3.0](LICENSE). Run, change and share slate freely. If you run a
changed version that other people use over a network, share your changes
with them.
