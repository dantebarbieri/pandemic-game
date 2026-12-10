# syntax=docker/dockerfile:1.7
# Rust build -> slim Debian runtime for `pandemic-server`.
# Only `pandemic-core` and `pandemic-server` are compiled here; `pandemic-wasm`
# is stubbed so the workspace resolves without building wasm-bindgen.

FROM rust:1-bookworm AS build
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY pandemic-core/ pandemic-core/
COPY pandemic-server/ pandemic-server/
COPY pandemic-wasm/Cargo.toml pandemic-wasm/Cargo.toml
RUN mkdir -p pandemic-wasm/src && : > pandemic-wasm/src/lib.rs
COPY pandemic-calibrate/Cargo.toml pandemic-calibrate/Cargo.toml
RUN mkdir -p pandemic-calibrate/src && : > pandemic-calibrate/src/lib.rs \
    && echo "fn main() {}" > pandemic-calibrate/src/main.rs

# game-accounts is a pinned git dependency, so the build fetches it from GitHub.
RUN --mount=type=cache,id=pandemic-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=pandemic-cargo-git,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=pandemic-server-target,target=/app/target,sharing=locked \
    cargo build --release --package pandemic-server \
    && cp /app/target/release/pandemic-server /usr/local/bin/pandemic-server \
    && cp /app/target/release/game-admin /usr/local/bin/game-admin

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=build /usr/local/bin/pandemic-server /usr/local/bin/pandemic-server
# `docker exec <container> game-admin quiesce 120` before a deploy stops this container.
COPY --from=build /usr/local/bin/game-admin /usr/local/bin/game-admin

# Durable game log (SQLite). Mount a named volume here so games survive a redeploy;
# without one the log lives in the container and is lost when it is recreated.
RUN mkdir -p /data

ENV PANDEMIC_PORT=8080 \
    STATE_DIR=/data \
    PANDEMIC_CORS_ORIGIN="" \
    RUST_LOG="pandemic_server=info,tower_http=info"

EXPOSE 8080

# bash's /dev/tcp avoids shipping curl; 127.0.0.1 avoids IPv6 localhost surprises.
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD timeout 3 bash -c 'cat < /dev/null > /dev/tcp/127.0.0.1/${PANDEMIC_PORT:-8080}' || exit 1

CMD ["pandemic-server"]
