#!/usr/bin/env bash
# Build slate's x86_64 Linux release binary (web app embedded) inside Docker
# and copy it to ./slate in the checkout. The host needs only Docker with
# BuildKit (docker buildx).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT

DOCKER_BUILDKIT=1 docker build \
    --platform linux/amd64 \
    -f deploy/Dockerfile \
    --target out \
    --output "type=local,dest=$out" \
    "$@" \
    .

install -m 0755 "$out/slate" "$root/slate"
ls -l "$root/slate"
file "$root/slate" 2>/dev/null || true
