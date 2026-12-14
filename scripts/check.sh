#!/usr/bin/env bash
# Everything CI checked, run here: server, CLI and web app.
# Run before opening or merging a PR: scripts/check.sh
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== web"
(cd web && npm ci && npm run check && npm test && npm run build)

echo "== server"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

echo "== cli"
(cd cli && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)

echo "All checks passed."
