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
| `pnpm dev` | Dev server on http://localhost:5173/pandemic/ (builds WASM first if needed). |
| `pnpm build` | Static build into `build/` (builds WASM first if needed). |
| `pnpm preview` | Serve `build/` locally; `/api` is proxied like in dev. |
| `pnpm check` | `svelte-check` over the whole project. |
| `pnpm test` | Vitest unit tests, including a smoke test of the real WASM module under Node. |
| `pnpm check:browser` | Drives `build/` and a real server at `/pandemic/` behind a stand-in for the public proxy; `--browser webkit` for Safari's engine. |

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

The app is served under `/pandemic/` (`BASE` in `src/lib/paths.ts`), and everything it links to or
requests starts with that; `src/lib/__tests__/paths.test.ts` fails on a path that does not. It calls
same-origin `/pandemic/api/...` (REST) and `/pandemic/api/rooms/<code>/ws` (WebSocket); the server
never sees the prefix. Accounts are on the same host at `/accounts`.

- Dev and preview: `vite.config.ts` proxies `/pandemic/api` (WebSocket included) to
  `PANDEMIC_API_URL`, default `http://localhost:8080`.
- Production: the public proxy removes `/pandemic`, and nginx proxies `/api` to the server.
- `VITE_SERVER_URL` (see `.env.example`) overrides the base URL if the backend lives elsewhere.

## Routes

All below `/pandemic`.

- `/` landing page.
- `/play` entry: create a room, join or watch by code, or start local pass-and-play
  (`/play?mode=local`).
- `/play/<CODE>` deep link to a room (the static build falls back to `index.html`, so the server
  must serve it for unknown paths).
- `/party/<uuid>` party link: joins the group's room, or opens one for the first person
  (`PartyApp.svelte`, `src/lib/play/party.ts`; see "Party links" in `docs/protocol.md`). `#name=Mom`
  suggests a player name.
- `/rooms/<CODE>` is what turn alerts and the accounts site link to. It puts a signed-in player straight
  back in their seat, and offers a sign-in otherwise (`RoomLinkApp.svelte`).
- `/rules` plain-language rules for this implementation.
- `/lab` hidden, unlinked, `noindex` visual lab (see below).

## Visual lab & e2e

`/lab?scene=<name>` renders the real game UI in a fixed state, without playing a game. Scenes are
built from real WASM views (fixed seeds, real legal actions, a few edited counters) by
`src/lib/lab/scenes.ts` and served through a `ScriptedController`.

| Scene | Shows |
| --- | --- |
| `lobby`, `local-setup` | The online room lobby (a few seats taken) and the local game setup form. |
| `board` | Mid-game, four players, cubes, stations and pawns spread out. |
| `hand` | A viewer holding seven cards, including an event card. |
| `discard` | A hand-limit discard prompt (extra scene). |
| `outbreak` | An outbreak chain, outbreak track at 6. |
| `epidemic` | Draw, increase, infect, intensify. |
| `cure`, `eradicated` | A cure discovered / a disease eradicated. |
| `won`, `lost-outbreaks`, `lost-cubes`, `lost-deck` | The four end-of-game outcomes. |
| `planning`, `forecast-barrier`, `victory-pending` | Turn planning: two steps with undo history (playable); a Forecast barrier (playable); all four cures found and the win waiting to be claimed (scripted: Undo and Claim victory switch between prepared views). |

Query parameters: `autoplay=1` shows the "before" state and feeds the event batch in after
about half a second, so effects play live; `clean=1` hides the lab toolbar. Event scenes have a
`Replay scene` button (also `window.__lab.replay()`); the root element exposes `data-lab-scene`,
`data-lab-ready`, `data-lab-phase` and `data-lab-plays` for tests. `/lab` without a scene lists them.

Playwright (Chromium only; projects `desktop` 1440x900 and `mobile` 412x915 touch):

```sh
pnpm e2e:install   # once: downloads Chromium
pnpm e2e           # smoke, local game, every lab scene, reduced motion, keyboard, map projections
pnpm capture       # screenshots + one video per device, into .captures/ (or $VISUALS_DIR)
```

The config starts `vite dev` on `127.0.0.1:5183` (with `--bypass-lock`, so it can run next to
another dev server) and reuses a server that is already listening there; nothing needs a build.
`pnpm capture` writes `<device>-<NN>-<name>.png` (01 lobby through 12 lost-deck, 13
board-light, 14 board-reduced-motion, 15 landing) and `<device>-turn.webm`, a scripted real local turn. A fixed
game seed is injected by stubbing the two-word `crypto.getRandomValues` draw that `randomSeed()` makes.
`.captures/` and `test-results/` are git-ignored. Playwright's output must stay in `test-results/`: Vite's
watcher skips that folder, while trace snapshots (`.html`) anywhere else under the project would
trigger full page reloads in every open page.

## Turn planning: Undo, Reset, End turn

Steps in the action phase can be undone until the player ends the turn, unless a Forecast locks
them first (see **Reset** below). After the fourth action the board stays in the planning step
(0 actions left) and **End turn** is the only way on; it is the commit, and the draw, epidemic and
infection steps run only then. When all four cures are found the button reads **Claim victory** and
ends the game with no further draws.

- **Undo** (`Ctrl/Cmd+Z`, ignored while typing in a field or while a dialog is open) takes back the
  newest step; its label names that step. The active player, or whoever made the newest step
  (a teammate's event), may use it.
- **Reset** (no shortcut) goes back to the start of the turn after an inline "Reset turn? Confirm /
  Keep plan" step. A Forecast reveals hidden cards, so it locks everything before it: Undo stops
  there and Reset reads "Reset to after Forecast".
- Both buttons are always shown while planning, disabled with a visible reason when unavailable
  (nothing to undo, locked by a reveal, pending request, Forecast being ordered, committed, not
  your step/turn). Availability comes only from the authoritative `legal` list.
- Pressing End turn sets a local commit lock (`src/lib/game/plan.ts`) that disables Undo, Reset and
  the shortcut at once and keeps them disabled through the draw/infection animations; it lifts
  when the new state has settled, or when the commit was refused.
- `PlanUndone`/`PlanReset` events mean "state restored": the animation director snaps to the new
  state (no replay of movement or draws) with a brief rewind flash, static under reduced motion.

Online, every `Action` frame carries the `rev` of the latest `GameState`/`GameStarted`/
`ActionApplied`. A stale `rev` is answered with `Error{StaleState}` plus a fresh `GameState`: the
client shows "The board changed: check it and try again" and the new view replaces the old one;
nothing is queued while disconnected. A local save made under older turn rules (`GameHistory.rules`
is now 2) fails to replay; it is cleared and the setup screen explains why.

## Map projections

The board map can be drawn four ways; the choice is display-only (rules, wasm bridge and protocol
never see it) and is remembered per browser.

| Id | Label | Notes |
| --- | --- | --- |
| `classic` | Classic | The original cropped equirectangular map. Pacific wrap routes leave one edge and re-enter the other (dashed purple). |
| `mercator` | Mercator | Latitudes 66 N to 40 S, seam in the Pacific. |
| `equal-earth` | Equal Earth | Equal-area, with the sphere outline drawn. |
| `globe` | Globe | Orthographic. Drag or swipe to rotate, arrow keys turn it (Shift = 30 degrees), `+`/`-` zoom, `Home` turns to your pawn. Routes are great circles; only the near side is drawn. |

- `DEFAULT_PROJECTION` (`src/lib/map/ids.ts`) is the default; it is never `globe`. The choice is
  stored in `localStorage['pandemic:map-projection']` and validated against the id list: an unknown
  or unreadable value falls back to the default, and a failing storage keeps working in memory.
  `src/lib/map/projection.svelte.ts` is the store (it also follows other tabs through `storage`).
- `src/lib/map/` holds the projection code (`flat.ts` frames, `globe.ts` layout and fly-to,
  `versor.ts` drag rotation, `land-data.ts` generated land outlines); `src/lib/game/map.ts` lays out
  the cities for any frame. Land comes from Natural Earth 110m via `scripts/build-land.py`
  (`uv run --no-project python scripts/build-land.py`). `d3-geo` is imported by name and lives in
  the game chunk only.
- UI contract used by tests and captures: a `role="radiogroup"` named "Map projection" with radios
  named "Classic", "Mercator", "Equal Earth", "Globe"; the map stage carries `data-projection`
  and, on the globe, `data-rotation="lon,lat"` and `data-zoom`.
- Reduced motion: turning the globe (Find pawn, keys, the camera following an effect) snaps in one
  step; there is no inertia and never an idle spin. The "Skip animation" pill sits in the map
  toolbar, outside the map, in a reserved slot, and is never shown under reduced motion.
- In e2e, preselect a map with `page.addInitScript(() => localStorage.setItem('pandemic:map-projection', 'globe'))`.

## Installable app, offline and phones

- **Manifest and icons.** `static/manifest.webmanifest` plus `static/icons/` (generated by
  `node scripts/build-icons.mjs`, which rasterizes `static/logo.svg` with Playwright's Chromium; pass
  `--sheet <png>` for a contact sheet). `app.html` links them, sets the Apple meta tags and uses
  `viewport-fit=cover`; the layout pads for `env(safe-area-inset-*)`.
- **Service worker.** `src/service-worker/index.ts` (emitted as `/service-worker.js`) precaches the build,
  static files, the wasm and the shell. Hashed assets are cache-first, navigations network-first with the
  cached shell as fallback. It never handles `/api`, WebSockets, non-GET or cross-origin requests. Routing
  rules live in `src/lib/pwa/sw-routing.ts` (unit tested).
- **Registration** happens in the root layout in production on a secure origin only. In dev it is off;
  opt in with `localStorage['pandemic:sw'] = 'dev'`.
- **Updates.** A new worker waits; the "Update available" toast posts `SKIP_WAITING` and reloads once on
  `controllerchange`. Nothing takes over mid-game on its own.
- **Install.** `InstallCard` uses `beforeinstallprompt` where it exists, shows an iOS "Add to Home Screen"
  hint elsewhere, remembers dismissal, and hides in standalone mode.
- **Offline.** Local games work offline and resume from localStorage. Online rooms show a "Disconnected"
  alert, mark the board as last known state, disable every action and refuse sends (nothing is queued);
  the next server view replaces the stale one after reconnect.
- **Testing.** `pnpm e2e` includes the `phones` project (`e2e/mobile.spec.ts`: 360x740, 390x844, 412x915 and
  844x390 with touch: no sideways scroll, 40px+ targets, dialogs fit) and `e2e/online-disconnect.spec.ts`.
  `pnpm e2e:share` builds and runs `e2e/share.spec.ts` in Chromium and WebKit against a real game server
  with made-up accounts (`pandemic-server/examples/share-server.rs`, ports 5185 and 3185).
  `pnpm e2e:pwa` builds, serves `build/` with `scripts/serve-build.mjs` on port 5184 and runs
  `e2e/pwa.spec.ts` (manifest and icons, control, offline reload, offline local game, no `/api` caching,
  update prompt). Not covered: real iOS/Android installs.
- **Phone guidance.** Keep targets at 44px (`pointer: coarse` rules in `app.css`), inputs at 16px, use
  `touch-action: manipulation`, and leave a scroll strip beside the globe (it captures drags).

## Layout

- `src/lib/play/`: protocol types (`types.ts`), REST client, WebSocket client with backoff
  reconnect, session storage, seating helpers, and the online and local controllers.
- `src/lib/game/`: pure game logic (city layout for each map projection, legal-action grouping, event log
  wording). `src/lib/map/`: map projections, globe and land data.
- `src/lib/components/`: the UI (`PlayApp` orchestrates, `GameScreen` is the board).
- Tests live in `__tests__` folders next to the code they cover.
