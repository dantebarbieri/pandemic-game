# pandemic-game

A web version of the cooperative board game Pandemic (base game, 2013 rules): a Rust rules engine compiled to WebAssembly, a SvelteKit frontend, and an axum WebSocket server for online rooms. It follows the same architecture as `sorry-game`.

- 2-6 players with a house rule for the opening hands: **starting hand = 6 - players** (see [docs/rules-trace.md](docs/rules-trace.md)). With six players every hand starts empty and the first player is random.
- Optional role-choice house rule for casual games (local or unrated online rooms): each player marks the roles they would accept and the deal gives everyone a different role from their marks whenever possible. Rated rooms always deal random roles.
- Introductory / Standard / Heroic difficulty (4 / 5 / 6 epidemics), all seven roles, all five event cards.
- Online play with room codes, spectators, host controls, reconnect after a refresh, and per-player filtered state (hands are always public; deck order, the seed and Forecast cards stay hidden).
- Local pass-and-play in the browser with no server. Any seat, local or online, can be played by a bot (Heuristic, Rollout or Planner); bots get friendly names such as Mia or Leo. In local games bots think in a web worker, so the page stays responsive.
- Replays: every finished game can be watched step by step at `/replay` (bot moves show the options they weighed), and `/simulate` runs bot-only games in the browser for statistics. Any simulated game can be watched again in the replay viewer (`/replay?seed=…&difficulty=…&lineup=heuristic,rollout`): bots are seeded from the game seed, so the same seed and lineup replay the same game.
- Anyone who played a finished game with an account can share its replay as a link, `/pandemic/shared/<token>`. It shows every card (the draw piles stay hidden if the game ended early) but only the sharer's and the bots' names, and works until they stop sharing it (see [docs/protocol.md](docs/protocol.md#shared-replays)).
- Games in progress survive a server restart when `STATE_DIR` is set (every action is logged to SQLite and replayed on start).
- Original map drawing and wording. No official art, card text or rulebook text is used.

## Layout

| Path | What it is |
|---|---|
| `pandemic-core/` | Pure Rust rules engine: state machine, setup, roles, events, legal-action generation, filtered views, bots (`bot/`) and replay bundles (`replay.rs`). Seeded and deterministic; no I/O. |
| `pandemic-wasm/` | `wasm-bindgen` JSON bridge used by the frontend (`WasmGame`, `map_json`, bots, `simulate`). |
| `pandemic-server/` | axum server: rooms, lobby, WebSocket game loop, server-side bots, and the optional SQLite game log (`store.rs`). |
| `pandemic-calibrate/` | Bot and virtual-opponent rating calibration for `pandemic:coop`; output committed in `calibration/` (see [ratings-and-bots.md](docs/ratings-and-bots.md)). |
| `frontend/` | SvelteKit + pnpm static app (lobby, board, rules page, local mode). |
| `docker/`, `docker-compose.yml` | Production images and a standalone compose file. |
| `docs/` | [protocol.md](docs/protocol.md) (wire contract), [rules-trace.md](docs/rules-trace.md), [homeserver-handoff.md](docs/homeserver-handoff.md), [ratings-and-bots.md](docs/ratings-and-bots.md) (how ratings, calibration and the bots work). |

## Develop

Requirements: Rust stable with the `wasm32-unknown-unknown` target, [wasm-pack](https://rustwasm.github.io/wasm-pack/), Node 22 and pnpm.

```sh
cargo test --workspace            # rules, WASM bridge and server tests
cargo run -p pandemic-server      # API on http://localhost:8080

cd frontend
pnpm install
pnpm dev                          # http://localhost:5173/pandemic/, proxies /pandemic/api to :8080
```

`pnpm dev` and `pnpm build` rebuild the WASM package into `frontend/src/lib/pkg/` (git-ignored). See [frontend/README.md](frontend/README.md).

## Run with Docker

```sh
cp .env.example .env
docker compose up -d --build
# http://localhost:8080/pandemic/
```

## Server configuration

| Variable | Default | Meaning |
|---|---|---|
| `PANDEMIC_PORT` | `8080` | Listen port. |
| `PANDEMIC_CORS_ORIGIN` | `http://localhost:5173` (empty in the Docker image) | Allowed CORS origin; empty or `none` disables CORS. |
| `STATE_DIR` | unset (`/data` in the Docker image) | Directory for `game.db`, the durable action log. Unset keeps games in memory only. |
| `RUST_LOG` | `pandemic_server=info,tower_http=info` | Log filter. |
| `PANDEMIC_ADMIN_ADDR` | `127.0.0.1:9090` | Admin listener for `game-admin quiesce [TTL]` / `release` / `drain on\|off`; empty or `none` disables it. The offline deploy checks `game-admin check-compat` and `export-replays` read `STATE_DIR` directly (see [the handoff](docs/homeserver-handoff.md)). |
| `ACCOUNTS_INTERNAL_URL` | unset | Shared accounts service. Unset turns every accounts feature off. When set, the next four are required. |
| `ACCOUNTS_PUBLIC_URL` | – | Browser-facing accounts origin (token issuer), `https://games.danteb.com`. |
| `ACCOUNTS_GAME_ID` | – | `pandemic`. |
| `ACCOUNTS_CREDENTIAL_FILE` | – | File holding this game's accounts credential (a Docker secret). |
| `STATE_DIR` | – | Required with accounts: it also holds the match ledger and outbox. |
| `PANDEMIC_RATED_ROOMS` | off | `1` lets full accounts create rated (team-vs-game) rooms. |

The frontend's accounts package (`@danteb/accounts-client`, including the `<accounts-header>`
widget every page shows at the top) is not on npm. It is built from a pinned commit of `dantebarbieri/game-accounts` and committed as a tarball in
`frontend/vendor/`. The pin is the `rev` in the root `Cargo.toml`, which the Rust crates use too; after
moving it, run `node frontend/scripts/vendor-accounts.mjs`, then `pnpm install`, and commit.

## Known limits

- Only games in progress resume after a restart (and only with `STATE_DIR`); lobbies and finished rooms are dropped.
- Accounts are optional; ratings record team-vs-game results only for rooms created as rated. No chat or turn timer.
- The Rollout bot is set for speed (under 1 s per decision on one core, median about 9 ms) and so plays about as well as the Heuristic bot.
- The Planner bot is the strongest (about 1.5 to 3.7 times Rollout's two-player win rate) but still loses most games at four players, mostly by running out of player cards. See [docs/ratings-and-bots.md](docs/ratings-and-bots.md).
- Deployment to the website is a separate, coordinated step: see [docs/homeserver-handoff.md](docs/homeserver-handoff.md).
