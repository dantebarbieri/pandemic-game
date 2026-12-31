# Homeserver handoff

Deployment contract for Pandemic at **`https://games.danteb.com/pandemic/`**. Deploying there is approved. The homeserver side (compose services, reverse proxy, Homepage tile, rollout) belongs to the homeserver deployment; this repository never changes the homeserver.

**Distribution is a source build**, the same pattern the homeserver uses for Sorry (`SORRY_PATH`) and Skyjo (`SKYJO_PATH`): check out a published commit of this repository on `main` and build both images from the repository root. No registry images are published. Release candidates are announced by full commit SHA; pin the checkout to that SHA rather than following a moving branch.

Hosted play is local pass-and-play plus private friend rooms joined by code or link. Shared accounts (sign-in, cross-device resume, and rated team-vs-game rooms) are optional and switch on only when `ACCOUNTS_INTERNAL_URL` is set; see [Accounts](#accounts). Without it the game behaves exactly as before.

## What this repository provides

| Item | Where | Notes |
|---|---|---|
| Frontend image | `docker/frontend.Dockerfile` | Three stages (wasm-pack, pnpm/SvelteKit static build, nginx). Serves the SPA with an `index.html` fallback so `/play/<CODE>` deep links work. |
| nginx config | `docker/nginx.conf` | `/api/` (REST and the WebSocket at `/api/rooms/<code>/ws`) is proxied to `backend:8080` with the upgrade headers and a 24 h read timeout. |
| Backend image | `docker/backend.Dockerfile` | Release build of `pandemic-server` on `debian:bookworm-slim`. `bash` is present for the `/dev/tcp` healthcheck. |
| Standalone compose | `docker-compose.yml`, `.env.example` | For local checks; publishes `PANDEMIC_FRONTEND_PORT` (default 8080). |
| Wire contract | `docs/protocol.md` | REST, WebSocket messages, error codes. |

### Runtime contract

| Variable | Default | Purpose |
|---|---|---|
| `PANDEMIC_PORT` | `8080` | Port the server listens on inside the backend container. |
| `PANDEMIC_CORS_ORIGIN` | empty in the image | Empty or `none` disables CORS (same-origin through nginx). `*` or an origin enables it. |
| `STATE_DIR` | `/data` in the image | Directory for `game.db`, the SQLite log of games in progress. Mount a named volume here. |
| `RUST_LOG` | `pandemic_server=info,tower_http=info` | Log filter. |
| `PANDEMIC_ADMIN_ADDR` | `127.0.0.1:9090` | Quiesce listener inside the container. Do not publish it. |

Endpoints: `GET /api/health` (returns `ok`), `GET /api/meta`, `POST /api/rooms`, `GET /api/rooms/{code}`, `POST /api/rooms/{code}/join`, `POST /api/rooms/{code}/spectate`, `GET /api/rooms/{code}/ws?token=`, `GET /api/replays/{ref}`, `GET|POST|DELETE /api/replays/{ref}/share`, `GET /api/shares`, `GET /api/shared/{token}`.

**Logs hold no private links.** The frontend's access log leaves out queries (seat tokens), Referers and what follows `/shared/` or `/party/`. Its nginx error log is off for requests, because those lines always quote the full address; look for 502 in the access log instead. The server logs no requests. `scripts/check-logs.sh` checks both containers in CI.

Health checks use `127.0.0.1` (not `localhost`) so they do not depend on IPv6 resolution.

Rooms are held in server memory, and every accepted action of a game in progress is also written to `STATE_DIR/game.db` (SQLite). On SIGTERM the server tells clients it is restarting; on start it replays the logged games and clients reconnect to the same room and seat. Lobbies and finished rooms are not kept. **Provision one named volume mounted at `/data` on the backend**; without it the log is lost when the container is recreated and an update ends live games as before.

### Build and network summary

| | Frontend | Backend |
|---|---|---|
| Build context | repository root (`${PANDEMIC_PATH}`) | repository root (`${PANDEMIC_PATH}`) |
| Dockerfile | `docker/frontend.Dockerfile` (final stage `runtime`, the default) | `docker/backend.Dockerfile` (final stage `runtime`, the default) |
| Build args | `VITE_SERVER_URL` empty (same-origin) | none |
| Listens on | `80` (nginx, IPv4 and IPv6) | `8080` (`PANDEMIC_PORT`) |
| Networks | dedicated internal network **and** `proxy` | dedicated internal network only, alias **`backend`** |
| Healthcheck (baked in) | `wget --spider http://127.0.0.1/` | bash `/dev/tcp/127.0.0.1/8080` |
| HTTP health | `GET /` returns the app shell | `GET /api/health` returns `ok` (also reachable through the frontend) |

The frontend's nginx hard-codes the upstream `backend:8080`, so the backend must carry the network alias `backend` on a network it shares with the frontend. Use a network dedicated to this pair so that alias does not collide with other games' backends. Publish no host ports; the reverse proxy reaches the frontend on the `proxy` network. A short proxy-network alias such as `pandemic` for the frontend is the suggested reverse-proxy upstream (`pandemic:80`); the exact service and alias names are the homeserver's choice.

### Accounts

To connect the game to the shared accounts service, set on the backend:

| Variable | Value |
|---|---|
| `ACCOUNTS_INTERNAL_URL` | the accounts service's internal API, e.g. `http://accounts:8081` |
| `ACCOUNTS_PUBLIC_URL` | `https://games.danteb.com` (the bare origin: it is the token issuer) |
| `ACCOUNTS_GAME_ID` | `pandemic` |
| `ACCOUNTS_CREDENTIAL_FILE` | `/run/secrets/pandemic_accounts_credential` |
| `STATE_DIR` | `/data` (already the image default; the volume is required with accounts) |
| `PANDEMIC_RATED_ROOMS` | leave unset until rated play is launched; `1` enables it |

- **Secret.** A Docker secret `pandemic_accounts_credential` holding this game's 256-bit hex credential. Register its hash in the accounts service's games file for game id `pandemic` at `https://games.danteb.com/pandemic`.
- **Network.** Also attach the backend to the accounts service's internal network (`accounts_internal`) so it can reach `ACCOUNTS_INTERNAL_URL`. Browsers reach accounts at `/accounts` on the shared host.
- **Bots and calibration (accounts service side).** Before rated play, set on the accounts service `ACCOUNTS_ENGINE_BUILD_PANDEMIC` to the `engine_build` in [`calibration/pandemic-coop.json`](../calibration/pandemic-coop.json) (it is also what `cargo run -p pandemic-calibrate -- engine-build` prints at the deployed SHA) and `ACCOUNTS_RULES_VERSION_PANDEMIC=2`, then run in the accounts container `accounts-admin bots sync --manifest bots.json` and `accounts-admin calibration import pandemic-coop.json` with this repo's [`bots.json`](../bots.json) and calibration file. The import refuses a calibration whose build does not match. See [ratings-and-bots.md](ratings-and-bots.md).
- A missing or unreadable setting makes the backend exit at startup rather than run without accounts. If the accounts service is down, unrated play continues; rated games cannot start until it is healthy again, and finished results are delivered from the outbox in `game.db` later.

### Deploy with quiesce

Before stopping the backend for an update, run `docker exec <backend> game-admin quiesce 120`. It returns once every write is flushed and holds new writes (clients see a short "updating" pause and retry) for up to 120 s. If the deploy is abandoned, run `docker exec <backend> game-admin release`. On SIGTERM the server still tells clients it is restarting and closes their sockets with 1012; on start it resumes every logged game.

### Deploy gate commands (design doc §8.5)

Run from the **candidate** images, with the live state volume mounted read-only (the tools copy `game.db` with `VACUUM INTO` and never write to it):

- `docker run --rm -v <pandemic-data>:/data:ro <backend:candidate> game-admin check-compat` exits 0 when this build can resume every active game: same `rules_rev`, and a step-by-step replay reproduces every logged `state_hash`. Otherwise it lists the games and exits 1 (`--json` for a machine-readable report; exit 3 means the store could not be read).
- `docker run --rm -v <pandemic-data>:/data:ro -v /tmp/pandemic-replays:/out <backend:candidate> game-admin export-replays /out` writes every replay bundle as `<game_id>.json`.
- `docker build -f docker/frontend.Dockerfile --target replay-check -t pandemic-replay-check .` then `docker run --rm -v /tmp/pandemic-replays:/replays:ro pandemic-replay-check /replays` decodes and server-renders every step of every exported bundle and of the committed fixtures (`frontend/fixtures/replays/<rules_rev>/`). It exits 1 on any failure. The fixtures are always included, so no `fixtures/` argument is needed. The fixtures are plain JSON, not `.json.zst`.
- `docker exec <backend> game-admin drain on|off` stops room creation and new games while games in progress finish. It answers with `games_in_progress`. The accounts side of a drain (`games.accepting_new`) is a database flag in the accounts service with no game-facing API, so set it there if needed. Pandemic has no matchmaking queue.

Run the first two again after `quiesce` for the final check.

## Homeserver-side work (owned by the homeserver deployment)

1. **Build context.** Expose a checkout of this repository, pinned to the announced release SHA, to the homeserver compose, for example `PANDEMIC_PATH=/path/to/pandemic-game` in `docker/sample.env`.
2. **`compose.websites.yml`.** Add two services modeled on the existing Sorry / Skyjo entries:
   - backend (for example `pandemic_server`): `build.context: ${PANDEMIC_PATH}`, `dockerfile: docker/backend.Dockerfile`, explicit `image: pandemic-server`, `restart: unless-stopped`, environment `PANDEMIC_PORT=8080`, `PANDEMIC_CORS_ORIGIN=` (empty), `RUST_LOG`; a named volume (for example `pandemic_state`) mounted at `/data`; attach to the internal game network with the network alias `backend`.
   - frontend (for example `pandemic`): `dockerfile: docker/frontend.Dockerfile`, explicit `image: pandemic-frontend`, attached to the internal network (to reach `backend`) **and** the `proxy` network; no published host port; `depends_on` the backend being healthy.
3. **Reverse proxy.** On the `games.danteb.com` host, forward `/pandemic/` to the frontend container on port 80 **with the prefix removed**, and redirect `/pandemic` to `/pandemic/`. **Turn WebSockets support on** (the game socket is `/api/rooms/<code>/ws`). Do not cache `/service-worker.js`, `/manifest.webmanifest` or HTML responses at the proxy. No Authelia, because this is a public, accountless game.
4. **Homepage.** Add a "Board Game" tile to `homepage/services.yaml` with a `siteMonitor` for the new address.
5. **Deploy** with the usual compose flow (`dcu` / `deploy-update.sh pandemic`), then smoke-test:
   - `https://games.danteb.com/pandemic/` loads and `/rules` renders;
   - `curl https://games.danteb.com/pandemic/api/health` returns `ok`;
   - `curl -sI https://games.danteb.com/pandemic/service-worker.js` and `/manifest.webmanifest` show `Cache-Control: no-cache`, and a `/_app/immutable/...` asset shows `public, immutable`;
   - create a room in one browser, join from another via the share link, start a game, and confirm both browsers (and a spectator) show every player's hand: hands are always public, at every difficulty;
   - take an action, then Undo it: both browsers follow; End turn commits;
   - refresh a player tab mid-game: it should reconnect to the same seat over `wss://`;
- close that tab, open the room link in a new tab on the same device: it should offer "Rejoin as <name>" and connect only when pressed; opening the seat in a second tab should stop the first with "Open somewhere else" (no back-and-forth reconnects);
   - on a phone, install the app (Add to Home Screen), launch it standalone, start a local game, go offline and reload: the local game continues and says it is offline;
   - in an online room, stopping the backend shows the disconnected banner and disables actions; after a restart the game resumes in the same room with the same seats (the page reconnects by itself);
   - seat a bot in a lobby and play a game with it; after the game, open its replay.
6. **Optional.** List the game on the portfolio site.

## Things to be aware of

- **Images built and smoke-tested locally; production rollout belongs to the homeserver deployment.** Both images (`pandemic-frontend`, `pandemic-server`) were built with Docker (via WSL) from the release tree and run with `docker-compose.yml` on a spare host port. Through nginx on plain HTTP this was checked: the SPA shell, `/api/health`, the WASM bundle (`application/wasm`, gzip, immutable), the manifest, icons and `/service-worker.js` headers; a WebSocket room with two seats, `rev`-checked actions, Undo and a stale-revision resend; and, in headless Chromium at desktop and phone sizes, local play, offline reload, an online game, the disconnected banner (no actions are sent while down) and the "room no longer exists" message after a backend restart. Not covered: TLS/`wss://`, the real reverse proxy and its WebSocket setting, a physical phone, and Lighthouse. CI (`.github/workflows/ci.yml`) runs the Rust, frontend and `docker` image-build jobs on every push to `main`.
- **Single instance.** Rooms are in process memory and the game log is a single SQLite file, so run exactly one backend replica and keep it sticky behind the proxy.
- **Memory-only rooms, bounded.** At most 100 rooms (`MAX_ROOMS`), 2-6 seats and 32 spectators each. Cleanup runs every minute: any room with nobody connected and no activity for 10 minutes is closed; an unstarted lobby also closes after 30 idle minutes, and a finished game 30 minutes after its last activity. A game in progress keeps a disconnected player's seat so they can reconnect; in the lobby a disconnected seat is released after 60 s. WebSocket heartbeats run every 30 s with a 90 s timeout, well under the 24 h proxy read timeout.
- **Updates keep live games.** With the `/data` volume, redeploying or restarting the backend pauses games in progress; they resume when the new container starts and the clients reconnect. Lobbies and finished rooms are dropped. Normal automatic updates stay enabled and need no occupancy check. Local pass-and-play games live in the browser and are unaffected.
- **No turn timer.** A per-room timer was deferred; an idle game is cleaned up after the server's stale-room timeout (see `docs/protocol.md`).
- **Rules provenance.** See `docs/rules-trace.md` for the player-count house rule (`initial_hand = 6 - N`, 2-6 players).
- **Installable PWA.** The frontend ships a web manifest and a service worker (`/service-worker.js`). Installing and service workers need HTTPS; the homeserver's TLS proxy already provides it. `docker/nginx.conf` serves `/service-worker.js`, `/manifest.webmanifest` and the HTML shell with `Cache-Control: no-cache`; any outer proxy or CDN must not cache them (or updates will not be noticed); the worker is limited to `/pandemic/`, so no `Service-Worker-Allowed` header may be added. `/_app/` stays immutable. `/api/` and the WebSocket proxying are unchanged, and the worker never caches or intercepts them. No new homeserver configuration is required.
