#!/usr/bin/env bash
# The server binary for the VPS (x86_64 Linux, static musl), built on a Mac
# or any Linux box, with the web app embedded. Prints where it put it.
#
# One-time setup:
#   rustup target add x86_64-unknown-linux-musl
#   cargo install cargo-zigbuild --locked
#   brew install zig        (on Linux: pip install ziglang)
set -euo pipefail
cd "$(dirname "$0")/.."

# The web app is embedded in the binary, so build it first.
(cd web && npm ci && npm run build)
cargo zigbuild --release --target x86_64-unknown-linux-musl

out=target/x86_64-unknown-linux-musl/release/slate
file "$out" 2>/dev/null || true
echo "Built $out"
