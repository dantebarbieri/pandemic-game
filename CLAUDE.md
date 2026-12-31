# CLAUDE.md

Guidance for AI assistants working in this repository.

## What this is

Pandemic (base game, 2013 rules) for the web: `pandemic-core` (Rust rules) -> `pandemic-wasm` (JSON bridge) -> `frontend` (SvelteKit), plus `pandemic-server` (axum rooms and WebSocket). Architecture mirrors `dantebarbieri/sorry-game`.

## Hard rules

- Re-implement rules in original wording. Never paste rulebook text, card text or official art.
- Do not modify or unarchive the archived repos `pandemic`, `pandemic-cli`, `pandemic-svelte`.
- Do not change the homeserver repo from here. Deployment is a coordinated follow-up (`docs/homeserver-handoff.md`).
- The always-on house rule is `initial_hand = 6 - players` for 2-6 players. Keep it data-driven (`PlayerCountPolicy`) and covered by `pandemic-core/tests/setup.rs`.
- The optional role-choice house rule (`GameConfig.role_preferences`, `pandemic-core/src/role_choice.rs`) is for casual games only; rated rooms must always deal random roles.

## Where things live

- `pandemic-core/src/data.rs` is generated static city data; do not hand-edit it.
- `Game::apply(actor, PlayerAction)` is the single entry point; illegal input returns `RuleError`, never panics, and leaves the state unchanged.
- `GameState::view(viewer)` is the only thing that may be sent to a client. Hands are always public, but it never contains the seed, deck order or another seat's Forecast.
- `pandemic-server/src/shared.rs` is what the public sees of a shared replay. Never publish a stored value there without checking it for names and account IDs; `pandemic-server/tests/history.rs` searches the raw answer.
- `docs/protocol.md` is the contract between `pandemic-server` and `frontend`. Change it together with both sides.
- WASM output goes to `frontend/src/lib/pkg/` (git-ignored); the frontend scripts rebuild it.

## Commands

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd pandemic-wasm && wasm-pack build --release --target web --out-dir ../frontend/src/lib/pkg
cd frontend && pnpm install && pnpm check && pnpm test && pnpm build
```

## Conventions

- Rust edition 2024, workspace resolver 3.
- American English everywhere (UI, docs, comments, identifiers); `scripts/check-american-english.sh` runs in CI.
- Seeds are `u64`, serialized as decimal strings in JSON; the server picks them from the OS RNG and never sends them to clients.
- Tests that need "the player whose turn it is" must read `view["turn"]`, not assume seat 0.
- Rooms are in memory only. Do not add persistence without discussing the homeserver implications.
