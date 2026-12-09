# pandemic-game

A web version of the cooperative board game Pandemic (base game, 2013 rules): a Rust rules engine compiled to WebAssembly, a SvelteKit frontend, and an axum WebSocket server for online rooms. It follows the same architecture as `sorry-game`.

- 2-6 players with a house rule for the opening hands: **starting hand = 6 - players** (see [docs/rules-trace.md](docs/rules-trace.md)). With six players every hand starts empty and the first player is random.
- Introductory / Standard / Heroic difficulty (4 / 5 / 6 epidemics), all seven roles, all five event cards.
- Online play with room codes, spectators, host controls, reconnect after a refresh, and per-player filtered state (hands are private in Standard and Heroic unless the room opts into open hands).
- Local pass-and-play in the browser with no server.
- Original map drawing and wording. No official art, card text or rulebook text is used.

## Layout

| Path | What it is |
|---|---|
| `pandemic-core/` | Pure Rust rules engine: state machine, setup, roles, events, legal-action generation, filtered views. Seeded and deterministic; no I/O. |
| `pandemic-wasm/` | `wasm-bindgen` JSON bridge used by the frontend (`WasmGame`, `map_json`). |
| `pandemic-server/` | axum server: rooms, lobby, WebSocket game loop. In-memory state. |
| `frontend/` | SvelteKit + pnpm static app (lobby, board, rules page, local mode). |
| `docker/`, `docker-compose.yml` | Production images and a standalone compose file. |
| `docs/` | [protocol.md](docs/protocol.md) (wire contract), [rules-trace.md](docs/rules-trace.md), [homeserver-handoff.md](docs/homeserver-handoff.md). |

## Develop

Requirements: Rust stable with the `wasm32-unknown-unknown` target, [wasm-pack](https://rustwasm.github.io/wasm-pack/), Node 22 and pnpm.

```sh
cargo test --workspace            # rules, WASM bridge and server tests
cargo run -p pandemic-server      # API on http://localhost:8080

cd frontend
pnpm install
pnpm dev                          # http://localhost:5173, proxies /api to :8080
```

`pnpm dev` and `pnpm build` rebuild the WASM package into `frontend/src/lib/pkg/` (git-ignored). See [frontend/README.md](frontend/README.md).

## Run with Docker

```sh
cp .env.example .env
docker compose up -d --build
# http://localhost:8080
```

## Server configuration

| Variable | Default | Meaning |
|---|---|---|
| `PANDEMIC_PORT` | `8080` | Listen port. |
| `PANDEMIC_CORS_ORIGIN` | `http://localhost:5173` (empty in the Docker image) | Allowed CORS origin; empty or `none` disables CORS. |
| `RUST_LOG` | `pandemic_server=info,tower_http=info` | Log filter. |

## Known limits

- Rooms live in server memory; a restart ends all games.
- No accounts, bots, chat, or turn timer (a timer was considered and deferred).
- Deployment to the website is a separate, coordinated step: see [docs/homeserver-handoff.md](docs/homeserver-handoff.md).
