# slate

A personal, Linear-style task tracker for work and personal tasks.

slate is one small Rust binary backed by SQLite. It runs on a home server
(a Jetson Nano over Tailscale) and is used from a terminal CLI and a web app.
Clients are local-first: they keep their own copy of the data and sync
changes with the server.
