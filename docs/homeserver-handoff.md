# Homeserver handoff

Checklist for putting Pandemic on the website later. **Nothing in this document has been applied.** The homeserver repository was not changed by this work, and no deployment has been done. It is a coordinated follow-up for whoever owns the homeserver.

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
| `RUST_LOG` | `pandemic_server=info,tower_http=info` | Log filter. |

Endpoints: `GET /api/health` (returns `ok`), `GET /api/meta`, `POST /api/rooms`, `GET /api/rooms/{code}`, `POST /api/rooms/{code}/join`, `POST /api/rooms/{code}/spectate`, `GET /api/rooms/{code}/ws?token=`.

Health checks use `127.0.0.1` (not `localhost`) so they do not depend on IPv6 resolution.

State is held in server memory only. Restarting the backend drops every room; clients get a "room not found" and return to the landing page. There is no database or volume to provision.

## Homeserver-side work (to do later)

1. **Build context.** Expose this repo to the homeserver compose, for example `PANDEMIC_PATH=/path/to/pandemic-game` in `docker/sample.env`.
2. **`compose.websites.yml`.** Add two services modelled on the existing Sorry / Skyjo entries:
   - `pandemic-server`: `build.context: ${PANDEMIC_PATH}`, `dockerfile: docker/backend.Dockerfile`, explicit `image: pandemic-server`, `restart: unless-stopped`, environment `PANDEMIC_PORT=8080`, `PANDEMIC_CORS_ORIGIN=` (empty), `RUST_LOG`; attach to the internal game network with the network alias `backend`.
   - `pandemic-frontend`: `dockerfile: docker/frontend.Dockerfile`, explicit `image: pandemic-frontend`, attached to the internal network (to reach `backend`) **and** the `proxy` network; no published host port; `depends_on` the backend being healthy.
   - Use a dedicated internal network for this pair so the `backend` alias does not collide with other games' backends.
3. **Reverse proxy.** Add a proxy host `pandemic.danteb.com` to the frontend container on port 80. **Turn WebSockets support on.** The existing wildcard DNS means no new DNS record; no Authelia, because this is a public, accountless game.
4. **Homepage.** Add a "Board Game" tile to `homepage/services.yaml` with a `siteMonitor` for the new hostname.
5. **Deploy** with the usual compose flow (`dcu` / `deploy-update.sh pandemic`), then smoke-test:
   - `https://pandemic.danteb.com/` loads and `/rules` renders;
   - `curl https://pandemic.danteb.com/api/health` returns `ok`;
   - create a room in one browser, join from another via the share link, start a game, and confirm each browser only shows its own hand (Standard or Heroic);
   - refresh a player tab mid-game: it should reconnect to the same seat.
6. **Optional.** List the game on the portfolio site.

## Things to be aware of

- **Images built and smoke-tested locally; not yet behind the homeserver.** Both images (`pandemic-frontend`, `pandemic-server`) were built with Docker (via WSL) and run with `docker-compose.yml` on a spare host port. Through nginx on plain HTTP this was checked: the SPA shell, `/api/health`, the WASM bundle (`application/wasm`, gzip, immutable), the manifest, icons and `/service-worker.js` headers; a WebSocket room with two seats, `rev`-checked actions, Undo and a stale-revision resend; and, in headless Chromium at desktop and phone sizes, local play, offline reload, an online game, the disconnected banner (no actions are sent while down) and the "room no longer exists" message after a backend restart. Not covered: TLS/`wss://`, the real reverse proxy and its WebSocket setting, a physical phone, and Lighthouse. CI (`.github/workflows/ci.yml`, `docker` job) still builds the images too.
- **Single instance.** Rooms are in process memory, so run exactly one backend replica and keep it sticky behind the proxy.
- **Updates drop live games.** Redeploying the backend ends in-progress games; pick a quiet moment.
- **No turn timer.** A per-room timer was deferred; an idle game is cleaned up after the server's stale-room timeout (see `docs/protocol.md`).
- **Rules provenance.** See `docs/rules-trace.md` for the player-count house rule (`initial_hand = 6 - N`, 2-6 players).
- **Installable PWA.** The frontend ships a web manifest and a service worker (`/service-worker.js`). Installing and service workers need HTTPS; the homeserver's TLS proxy already provides it. `docker/nginx.conf` serves `/service-worker.js`, `/manifest.webmanifest` and the HTML shell with `Cache-Control: no-cache`; any outer proxy or CDN must not cache them (or updates will not be noticed) and must keep passing `Service-Worker-Allowed` through. `/_app/` stays immutable. `/api/` and the WebSocket proxying are unchanged, and the worker never caches or intercepts them. No new homeserver configuration is required.
