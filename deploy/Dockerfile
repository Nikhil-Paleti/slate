# syntax=docker/dockerfile:1
# Builds slate's x86_64 Linux release binary with the web app embedded.
# The binary is statically linked against musl, so it runs on any x86_64
# Linux regardless of the host's glibc. Use deploy/build.sh, which
# copies the result to ./slate.

# 1. The web app (web/dist), which src/web.rs embeds at compile time.
FROM node:24-alpine AS web
# mica is a git dependency.
RUN apk add --no-cache git
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

# 2. The server, built for x86_64-unknown-linux-musl (Alpine's native target).
FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY core/ core/
COPY src/ src/
COPY migrations/ migrations/
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    test -f web/dist/index.html \
    && cargo build --release --locked --target x86_64-unknown-linux-musl \
    && cp target/x86_64-unknown-linux-musl/release/slate /slate

# 3. Only the binary, for `docker build --output`.
FROM scratch AS out
COPY --from=server /slate /slate
