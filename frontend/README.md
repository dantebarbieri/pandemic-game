# Pandemic frontend

SvelteKit (Svelte 5 runes, TypeScript, `adapter-static` SPA) client for the Pandemic game.
It talks to `pandemic-server` over REST + WebSocket for online rooms and runs the Rust rules
engine (`pandemic-core`, compiled to WebAssembly by `pandemic-wasm`) in the browser for local
pass-and-play and for the static city table.

## Scripts

Run from `frontend/` (pnpm 12, Node 22+):

| Script | What it does |
| --- | --- |
| `pnpm install` | Install dependencies. |
| `pnpm wasm` | Force a `wasm-pack` rebuild of `../pandemic-wasm` into `src/lib/pkg/`. |
| `pnpm dev` | Dev server on http://localhost:5173 (builds WASM first if needed). |
| `pnpm build` | Static build into `build/` (builds WASM first if needed). |
| `pnpm preview` | Serve `build/` locally; `/api` is proxied like in dev. |
| `pnpm check` | `svelte-check` over the whole project. |
| `pnpm test` | Vitest unit tests, including a smoke test of the real WASM module under Node. |

`pnpm exec vite build` also works on its own when `src/lib/pkg/` already exists (the Dockerfile
builds the WASM in an earlier stage and then runs exactly that).

## WASM

`src/lib/pkg/` is generated and git-ignored. `scripts/ensure-wasm.mjs` runs before `dev`,
`build`, `check` and `test`: it builds the bundle when it is missing or older than the Rust
sources, and does nothing when the sources are absent but a bundle is present. Requirements for a
fresh checkout: a Rust toolchain with the `wasm32-unknown-unknown` target and `wasm-pack`.

`src/lib/wasm.ts` is the typed wrapper (`loadWasm`, `loadMap`, `LocalEngine`); every call crosses
the boundary as JSON.

## API proxy

The app always calls same-origin `/api/...` (REST) and `/api/rooms/<code>/ws` (WebSocket).

- Dev and preview: `vite.config.ts` proxies `/api` (WebSocket included) to
  `PANDEMIC_API_URL`, default `http://localhost:8080`.
- Production: nginx proxies `/api` to the server; the site is served from the root of its own
  host, so there is no base path.
- `VITE_SERVER_URL` (see `.env.example`) overrides the base URL if the backend lives elsewhere.

## Routes

- `/` landing page.
- `/play` entry: create a room, join or watch by code, or start local pass-and-play
  (`/play?mode=local`).
- `/play/<CODE>` deep link to a room (the static build falls back to `index.html`, so the server
  must serve it for unknown paths).
- `/rules` plain-language rules for this implementation.

## Layout

- `src/lib/play/`: protocol types (`types.ts`), REST client, WebSocket client with backoff
  reconnect, session storage, seating helpers, and the online and local controllers.
- `src/lib/game/`: pure game logic (map projection and layout, legal-action grouping, event log
  wording).
- `src/lib/components/`: the UI (`PlayApp` orchestrates, `GameScreen` is the board).
- Tests live in `__tests__` folders next to the code they cover.
