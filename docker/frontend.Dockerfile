# syntax=docker/dockerfile:1.7
# Three stages:
#   1. wasm-build  - Rust -> wasm32 via wasm-pack, output the glue JS + .wasm
#                    into `frontend/src/lib/pkg/` so Vite can resolve it.
#   2. frontend    - pnpm install + SvelteKit static build.
#   (replay-check  - `--target replay-check` only: the deploy gate's replay
#                    check, run against `game-admin export-replays` output.)
#   3. runtime     - nginx:alpine serving the static bundle and proxying
#                    `/api/*` (REST + WebSocket) to the `backend` service.

FROM rust:1-bookworm AS wasm-build
RUN curl -fsSL https://rustwasm.github.io/wasm-pack/installer/init.sh | sh
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY pandemic-core/ pandemic-core/
COPY pandemic-wasm/ pandemic-wasm/
# Stub pandemic-server so the workspace resolves without building axum here.
COPY pandemic-server/Cargo.toml pandemic-server/Cargo.toml
RUN mkdir -p pandemic-server/src \
    && : > pandemic-server/src/lib.rs \
    && echo "fn main() {}" > pandemic-server/src/main.rs
COPY pandemic-calibrate/Cargo.toml pandemic-calibrate/Cargo.toml
RUN mkdir -p pandemic-calibrate/src && : > pandemic-calibrate/src/lib.rs \
    && echo "fn main() {}" > pandemic-calibrate/src/main.rs

RUN --mount=type=cache,id=pandemic-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=pandemic-wasm-target,target=/app/target,sharing=locked \
    cd pandemic-wasm \
    && wasm-pack build --release --target web --out-dir ../frontend/src/lib/pkg

FROM node:22-alpine AS frontend
ENV PNPM_HOME=/pnpm
ENV PATH=$PNPM_HOME:$PATH
RUN corepack enable
WORKDIR /app

# vendor/ holds the shared-accounts packages built from a pinned commit (scripts/vendor-accounts.mjs).
COPY frontend/package.json frontend/pnpm-lock.yaml frontend/pnpm-workspace.yaml ./
COPY frontend/vendor/ vendor/
RUN --mount=type=cache,target=/pnpm/store \
    pnpm install --frozen-lockfile

COPY frontend/ .
COPY --from=wasm-build /app/frontend/src/lib/pkg/ ./src/lib/pkg/

# Leave unset for same-origin deploys (the bundle uses window.location.origin
# and nginx proxies /api/* to the backend). Set to bake in another origin.
ARG VITE_SERVER_URL=""
ENV VITE_SERVER_URL=${VITE_SERVER_URL}

# The wasm package was built in the previous stage, so skip the wasm step.
RUN pnpm exec vite build

# Deploy gate (design doc §8.6): decode and render every exported replay with this
# build. `docker build --target replay-check -t pandemic-replay-check .` then
# `docker run --rm -v /tmp/replays:/replays:ro pandemic-replay-check /replays`.
FROM frontend AS replay-check
RUN pnpm exec vite build --config vite.replay-check.config.ts --logLevel warn
ENTRYPOINT ["node", "build-replay-check/main.js"]

# Track nginx's maintained *stable* branch; bump when a new stable line ships.
FROM nginx:1.30-alpine AS runtime
RUN rm -rf /usr/share/nginx/html/* \
    && apk add --no-cache wget
COPY --from=frontend /app/build/ /usr/share/nginx/html/
COPY docker/nginx.conf /etc/nginx/conf.d/default.conf

EXPOSE 80

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD wget --quiet --spider http://127.0.0.1/ || exit 1

CMD ["nginx", "-g", "daemon off;"]
