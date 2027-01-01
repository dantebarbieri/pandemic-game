# Pandemic online protocol

Contract between `pandemic-server` (axum) and the SvelteKit frontend. It mirrors the
shape of `sorry-game`'s protocol (REST to create/join, WebSocket for everything
else) and is deliberately small. The rules vocabulary (`PlayerAction`, `GameEvent`,
`PlayerView`, `Waiting`, `GameConfig` …) is the JSON serialization of the types in
`pandemic-core/src/{action,view,config,types}.rs`; this file only describes the
room layer around it.

The server is authoritative. The seed and the deck orders never leave it.
Pandemic is cooperative, so player hands are always public: every seat and every
spectator sees every hand and every drawn player card. Everything else hidden stays
hidden, and every game message is still built per recipient with
`GameState::view(viewer)` (the Forecast cards and order, the legal list and the
viewer field differ by recipient).

## Rooms and seats

- A room has a 4-character code (uppercase consonants/digits, no ambiguous characters).
  Lookups trim whitespace and ignore case.
- There are 6 stable **slots** (0–5) in the lobby. A human takes one slot. Spectators
  are listed separately and have no slot.
- When the host starts the game, occupied slots are sorted ascending and become the
  engine's `PlayerId`s `0..N` (N = 2–6 seated humans). That mapping is reported as
  `player_id` on each `LobbyPlayer` once a game exists. The engine's `PlayerView.viewer`
  is the receiver's `PlayerId`.
- The host may seat bots in the lobby (`AddBot`); a bot fills a slot like a person and
  counts toward the 2–6 players. The server gives it a friendly `name` ("Mia"), unique in the
  room and kept for the whole game; its strategy is in `bot`. During a game the host may also hand an away player's
  seat to a bot (`HandToBot`); the bot plays under that player's name, only until they reconnect. Bots act
  on the server about 0.6 s apart and only ever ask other bots for consent; a request
  aimed at a person waits for that person. A disconnected player keeps their seat; the game waits for them (the host
  may `ReturnToLobby`). Reconnecting is done by opening the WebSocket again with the
  same session token; that replaces any older socket for the seat (the old one is
  sent `Replaced` and closed, and should not reconnect by itself). In the lobby a seat disconnected for 60 s is released; spectators are
  dropped after 5 minutes away. If the host stays away for 30 s, host passes to the
  next connected player (in any phase).
- Phases: `lobby` → `playing` → `finished`. `PlayAgain` / `ReturnToLobby` go back to
  `lobby` with the same people seated.
- Roles are dealt at random from the seed. The only lobby option is
  `difficulty` (`Introductory` | `Standard` | `Heroic`, default `Standard`). There is
  no hand-privacy option.

## REST (all under `/api`, JSON)

Paths here are what the server sees. In the browser they start with `/pandemic`, which the public
proxy removes: `https://games.danteb.com/pandemic/api/...`.

| Method / path | Request | Response |
| --- | --- | --- |
| `POST /rooms` | `{ "player_name": str, "rated"?: bool }` | `{ "room_code", "session_token"?, "player_index" }` (`player_index` = slot) |
| `GET /rooms/{code}` | – | `{ "room_code", "players_joined", "max_players", "difficulty", "phase", "rated"? }` or 404 |
| `POST /rooms/{code}/join` | `{ "player_name" }` | `{ "session_token"?, "player_index" }` (400 when full, started, or name empty) |
| `POST /rooms/{code}/spectate` | `{ "player_name" }` | `{ "session_token"?, "spectator_index" }` |
| `POST /party/{party_id}` | `{ "player_name" }` | `{ "room_code", "session_token"?, "player_index", "created": bool }` (see Party links) |
| `GET /meta` | – | `{ "min_players": 2, "max_players": 6, "difficulties": [..], "bots": [ { "strategy", "version", "label", "account", "description", "default" } ], "accounts"?: { "public_url", "rated_rooms" } }` |
| `GET /me/rooms` | `Authorization: Bearer` (accounts only) | `[ { "room_code", "phase", "spectator", "rated" } ]`, the seats held by the signed-in account |
| `GET /replays/{ref}` | – | replay bundle JSON of a finished game (404 otherwise; see Replays) |
| `GET`, `POST`, `DELETE /replays/{ref}/share` | – | `{ "url": "/shared/<token>" | null }`: this player's public link (see Shared replays) |
| `GET /shares` | – | `{ "shares": { "<ref>": "/shared/<token>" } }`: all of the account's links |
| `GET /shared/{token}` | – | the public copy of a shared replay, for anyone |
| `GET /health` | – | `200 "ok"` |
| `GET /rooms/{code}/ws?token=…` | WebSocket upgrade | see below (401 bad token, 403 wrong room, 404 no room) |
| `GET /rooms/{code}/ws` | WebSocket upgrade, accounts only | the first frame must be `Hello` (see Accounts) |

`session_token` is missing when the seat belongs to an account (see Accounts).

Errors are plain text bodies with a 4xx status. Names are trimmed and capped at 24
characters; a name already in the room is rejected, unless a bot has it in the lobby: then the
bot takes another name.

### Party links

`/party/{party_id}` on the site is a link a group shares. The first person to open it gets a new
casual room with the default settings and is its host; everyone after that joins the same room.
`party_id` is a lowercase, hyphenated UUID made elsewhere and opaque here; anything else is 400.
Names, accounts, pausing and draining work as in `POST /rooms` (no live room for the party) and
`/join` (there is one). A refused join is the normal join error plus an `X-Room-Code` header, so
the page can offer to watch. The party belongs to the room: it is stored with a game in progress,
and once the room is gone the same link opens a new one.

In the lobby of such a room a disconnected seat is kept for 10 minutes instead of 60 s, since
people wait with their phone locked; the host can still remove it or start. A client whose player
presses Leave closes the socket with code **4000**, which frees that seat at once (other rooms
ignore the code). When the web client finds its party seat gone (`GET /rooms/{code}/ws?token=…`
without an upgrade answers 401, 403 or 404), it goes through the party link again with the same
name.

### Accounts (only when the server has `ACCOUNTS_INTERNAL_URL`)

Without accounts configured, none of this exists: `meta` has no `accounts`, `/me/rooms` is
401, `Authorization` headers are ignored and `rated` is refused, so play is exactly as before.

- `POST /rooms`, `/join` and `/spectate` accept `Authorization: Bearer <game token>` from the
  shared accounts service (audience `pandemic`). The seat is then bound to that account: a
  repeat join by the same account returns the same seat, and an empty `player_name` uses the
  account's name. An invalid or expired token is 401 "Sign in again", never an anonymous seat.
  Without the header a name is enough to create, join, watch or use a party link.
- Only the account opens its seat. The responses carry no `session_token` for it, and
  `GET /rooms/{code}/ws?token=…` answers 401 "Sign in to open this seat"; connect with `Hello`.
- `rated: true` needs `accounts.rated_rooms` and a full (not guest) account; otherwise 400.
  A rated room is a team-vs-game match of humans only: every seat shares one result.
  `AddBot` makes the room casual for good (`RoomState.state.rated` turns `false`, and
  removing the bot does not restore it); a room with a bot seated at `StartGame` starts
  casual. A bot taking over an away player's seat mid-game (`HandToBot`) leaves a rated
  game rated, and the result is reported for that seat's account as before. Rated games refuse `Undo` and `Reset` with `Error{RatedNoUndo}`, and `StartGame`
  is refused with `Error{RatedUnavailable}` while the accounts service is not healthy.
- A WebSocket opened without `?token=` must send `{"type":"Hello","token":"<game token>"}`
  within five seconds. The server answers `Welcome { player_index?, spectator_index? }` and
  then behaves as a token socket for the account's seat, or sends `Kicked` when the account
  holds no seat in the room. A bad `Hello`, or the account's session being revoked later,
  sends `Error{Unauthorized}` (on a bad `Hello`) and closes with code **4401**; sign in again.
- While the server has lost touch with accounts it cannot check a token, which says nothing about
  the player. REST then answers **503** with `Retry-After: 2`, and a `Hello` closes with code
  **1013**. The seat is kept; try again.
- During a deploy the server may hold writes for at most 120 s (see Operational behavior):
  REST writes get **503** with `Retry-After`, and socket messages get
  `Error{ code: "paused", retry_after_ms }`. Nothing was applied; resend after the delay.

## WebSocket: client → server

Tagged by `"type"`, unknown fields rejected.

```
{ "type": "SetDifficulty", "difficulty": "Heroic" }       host, lobby only
{ "type": "SetRoleChoice", "enabled": true }              host, lobby only; refused (BadRequest) in rated rooms
{ "type": "SetRolePreferences", "roles": ["Medic"] }      seated player, lobby only; [] = any role (see Role choice)
{ "type": "SetOpenHands", "open_hands": true }            legacy; accepted as a no-op (see below)
{ "type": "TakeSlot", "slot": 3 }                         lobby; move to an empty slot (players and spectators)
{ "type": "BecomeSpectator" }                             lobby; give up the seat
{ "type": "KickPlayer", "slot": 2 }                       host, lobby only
{ "type": "KickSpectator", "idx": 0 }                     host, any phase
{ "type": "PromoteHost", "slot": 2 }                      host, any phase; the slot must be occupied
{ "type": "AddBot", "slot"?: 3, "strategy"?: "rollout" }   host, lobby; defaults: lowest free slot, the default bot
{ "type": "HandToBot", "slot": 2 }                       host, playing; the seat's player must be away
{ "type": "StartGame" }                                   host; needs 2–6 seated players (bots count)
{ "type": "Action", "rev": <u64>, "action": <PlayerAction> } playing; `rev` required (see Turn planning); the actor is the connection's seat, never client supplied
{ "type": "PlayAgain" }                                   host; finished → lobby (same seats)
{ "type": "ReturnToLobby" }                               host; playing/finished → lobby
{ "type": "Ping" }
```

## WebSocket: server → client

Tagged by `"type"`.

```
{ "type": "RoomState", "state": <RoomLobbyState> }        on connect and after every lobby change
{ "type": "GameState", "rev": <u64>, "state": <PlayerView> } on connect/reconnect during a game (and finished), and as the resend after StaleState
{ "type": "GameStarted", "rev": <u64>, "events": [<GameEvent>], "state": <PlayerView> }
{ "type": "ActionApplied", "rev": <u64>, "player": <PlayerId>, "action": <PlayerAction>, "events": [<GameEvent>], "state": <PlayerView> }
{ "type": "PlayerJoined", "player_index": slot, "name": str }
{ "type": "PlayerLeft", "player_index": slot }
{ "type": "PlayerReconnected", "player_index": slot }
{ "type": "Kicked", "reason": str }
{ "type": "Restarting", "reason": str }                    the server is shutting down for an update; the socket closes with code 1012 next
{ "type": "Replaced" }                                     this socket was replaced by a newer one with the same token; it is closed next
{ "type": "Error", "code": str, "message": str, "retry_after_ms"?: u64 } only to the sender; state is unchanged
{ "type": "Welcome", "player_index"?: slot, "spectator_index"?: idx } reply to `Hello` (accounts only)
{ "type": "Pong" }
```

`events` are the same for every recipient; `CardDrawn.card` is always the card.
`state` is the recipient's own `PlayerView` (spectators get `viewer: null`); every
`players[].hand` in it is the full list of cards.

`SetOpenHands` is kept only so that a stale client gets a clear answer: `true` changes
nothing, while `false` or `null` (asking for private hands) is refused with
`Error{BadRequest}` "Hands are always public. Reload the page to update the app."
Hands stay public either way.

Ordering and extras:

- `RoomState` is also sent on connect (before `GameState`) and re-broadcast whenever
  a member connects, disconnects, or is released.
- `StartGame`: `RoomState` (phase `playing`, `player_id`s set), then `GameStarted`.
- A finishing action: `ActionApplied` (its `state.outcome` is set), then `RoomState`
  (phase `finished`, `last_outcome` set).
- `PlayerReconnected` is also sent when a member connects for the first time.
- `Replaced` goes only to the older socket of a seat that just reconnected elsewhere (another
  tab or device holding the token). Clients stop on it rather than reconnecting, so two tabs do
  not take the seat from each other in a loop; the web client offers an explicit "Use it here".
- The server sends WebSocket ping frames every 30 s and drops a socket that is
  silent for 90 s; `Ping` / `Pong` messages are optional.
- Invalid JSON and unknown fields yield `Error{BadRequest}` and keep the socket open.
  Unit variants are objects too: `{"type":"StartGame"}`, with no extra fields.

Error `code`s: `StorageError` (the game log could not be written; the action was not applied), `BadRequest` (unparseable, including an `Action` without `rev`), `NotHost`,
`WrongPhase`, `NotSeated` (spectator tried to act), `RoomFull`, `NeedPlayers`, `StaleState`,
`paused`, `Draining` (`StartGame` while the server is draining before an update), `Unauthorized`, `RatedNoUndo`, `RatedUnavailable` (accounts only),
and every `pandemic_core::ErrorKind`
name for rejected actions (`NotYourTurn`, `WrongPhase`, `MissingCard`, `IllegalAction`, …).

## Turn planning (Undo / Reset / commit)

Within the Actions step a turn is a plan that stays open until the active player
commits it. These rules are part of the contract.

**Commit.** `EndActions` is the only way out of the Actions step, and it is legal even
with 0 actions left. Spending the last action no longer draws cards by itself. Committing
clears the whole plan; after that `Undo` and `Reset` fail with `WrongPhase`, as they do
during the draw, epidemic, window, hand-limit discard and infect phases.

**Winning.** `DiscoverCure` for the fourth cure leaves `outcome` unset and sets
`PlayerView.victory_pending = true`; play may continue and the cure can be undone
(which clears the flag). Committing with the victory pending sets `outcome` to `Won`,
emits `GameEvent::Won`, and never draws or infects.

**Actions.**

```
{ "type": "Undo" }    revert the newest plan step
{ "type": "Reset" }   revert every step back to the plan start (or to just after a barrier)
```

Undo: allowed for the active player, or for the seat that performed the newest step
(e.g. a teammate's Airlift or Government Grant). Reset: active player only. Anyone
else gets `NotYourTurn`. Both fail with `IllegalAction` when there is nothing to revert,
and with `WrongPhase` when committed, outside the Actions step, while a request is
pending, or while a Forecast is being ordered. They are allowed while an action-phase
hand-limit discard is open (a forced discard after Share Knowledge). Undo and Reset
consume no randomness. Consent flows (Share Knowledge, Dispatcher moves, Airlift of
another pawn) become a single step when approved; Decline/Cancel leave no step. A
restored state never carries a pending request.

**Events.**

```
{ "type": "PlanUndone", "by": <PlayerId>, "actor": <PlayerId>, "action": <PlayerAction> }
{ "type": "PlanReset", "by": <PlayerId>, "steps": <n>, "barrier": null | <PlanBarrier> }
```

`actor`/`action` describe the step that was reverted.

**Barrier.** The only information barrier is Forecast: playing it reveals the top of
the infection deck, so it clears the history and sets a barrier; earlier steps can no
longer be undone, Reset goes back only to right after the Forecast, and the Forecast
itself is never undone. `ForecastOrder` is not a step. Other teammate events
(Airlift, Government Grant, One Quiet Night, Resilient Population) are ordinary steps.
Spending, giving, discarding or playing a card is never a barrier (hands are public);
the user confirmed this policy (see `docs/rules-trace.md`, "Turn planning").
Only the Forecast player sees `view.forecast`, and `ActionApplied.action` for a
`ForecastOrder` has its `order` emptied for every recipient except the actor. Every
other path that sends a state (a `StaleState` resend, a reconnect, a spectator joining
mid-Forecast, the broadcasts after Undo or Reset) builds it with the same per-viewer
`view()`, so the revealed cards never reach anyone else and are never put back into a
state that Undo or Reset could restore (`forecast_cards_stay_private_through_undo_reset_stale_and_reconnect_paths`
in `pandemic-server/tests/ws.rs`).

**PlayerView additions.**

```
"plan": { "undoable": <n>, "barrier": null | { "actor": <PlayerId>, "kind": "Forecast" },
          "next_undo": null | { "actor": <PlayerId>, "action": <PlayerAction> } },
"victory_pending": <bool>
```

`legal` lists `Undo`/`Reset` only for seats that may use them. Snapshots, the seed and
deck order are never serialized into a view.

**Share Knowledge.** Hands are public, so a Share Knowledge request is always checked
against the giver's actual hand, whoever asks for it (the legal list keeps its
compact form). The other player must still
approve; seeing a hand never lets anyone play it.

**Revisions.** `rev` is a room-wide monotonic counter: the number of accepted actions of
the current game plus a base that jumps forward on each new game in the same room, so a
value is never reused. `GameStarted`, `GameState` and `ActionApplied` carry it. A client
must send the `rev` of the newest state it has seen. If it differs from the room's
current value (checked under the same lock as the apply), nothing is applied: the sender
receives `Error{code:"StaleState"}` followed by a fresh `GameState`. Undo and Reset
advance `rev` like any other accepted action.

**Saved games.** `GameHistory` carries `rules` (currently `2`). A history without it (or
with another value) fails to replay with `ReplayError::Version`, message
"this saved game was made with older turn rules (rules revision N, expected 2)".
`pandemic-wasm` exports `rules_rev()` and `WasmGame.revision()`.
A legacy `open_hands` field in a saved config is ignored, so older saves load with
public hands. One edge case is refused instead: a history from a private-hands game
that contains a Share Knowledge request for a card the giver did not hold (which
private hands used to allow, to be declined) no longer replays, and the app clears
that save with its usual "could not be resumed" notice.

**Role choice (house rule, casual rooms only).** With `role_choice` on, every seated
player marks the roles they would accept (`SetRolePreferences`; none marked = any), and
everyone in the room sees the marks. At `StartGame` the marks go into the game config as
`role_preferences` (one list per engine seat) and the engine picks the roles from the seed:
no two seats share a role; among the assignments that give every seat a marked role, one is
drawn uniformly; if none exists, as many seats as possible get a marked role and the rest get
random unused roles. `PlayerView.players[].role_preferences` repeats each seat's marks so a
client can show who missed their preference (non-empty list without the dealt role); it is
absent when the rule was off. Rated rooms refuse the rule and always deal random roles.

### RoomLobbyState

```
{
  "room_code": "ABCD",
  "phase": "lobby" | "playing" | "finished",
  "players": [ { "slot": 0, "player_id": null | 0, "name": "...", "connected": true, "disconnect_secs": null | 12,
                 "bot": null | "heuristic", "bot_takeover": false,
                 "role_preferences": [] | ["Medic", ...] } ],  // in Role order; [] = any
  "spectators": [ { "idx": 0, "name": "...", "connected": true, "disconnect_secs": null } ],
  "min_players": 2, "max_players": 6,
  "difficulty": "Standard",
  "open_hands": true,               // legacy; always true
  "creator": 0,                     // slot of the host
  "idle_timeout_secs": null | 600,  // seconds until an idle lobby is dropped; null outside the lobby
  "last_outcome": null | { "Won": ... } as pandemic_core::Outcome,
  "replay_ref": null | "...",       // replay of the last finished game: GET /api/replays/{replay_ref}
  "replay_accounts_only": bool,     // while finished: an account had a seat, so only those accounts get that replay
  "rated": false,                   // rated room (humans only); turns false for good when a bot is added
  "role_choice": false              // role-preference house rule; never true in a rated room
}
```

`player_id` is `null` until a game exists. `last_outcome` stays set in the lobby after
`PlayAgain` / `ReturnToLobby`, and is cleared when the next game starts.

## Operational behavior

- With `STATE_DIR` set, every accepted action is written to `STATE_DIR/game.db` (SQLite,
  WAL) before it is broadcast, together with a hash of the resulting state. On start the
  server replays every live game from that log with `Game::replay`, checks the hash and
  puts the room back in the `playing` phase with the same code, seats and tokens, so
  clients simply reconnect. A game whose replay does not match is marked broken and not
  resumed. Lobbies and finished rooms are not restored. On SIGTERM the server sends
  `Restarting` to every socket and closes them with 1012; the web client then retries
  quietly instead of reporting the room as gone. Without `STATE_DIR` nothing is written
  and a restart ends every game, as before.
- Rooms otherwise live in memory. A sweep runs every 60 s and drops a room when nobody
  (player or spectator) has been connected and nothing has happened in it for 10 min,
  in any phase. A lobby or a finished room is also dropped after 30 min without activity,
  even with people connected. A game in progress is never dropped
  while anyone is connected, and its seats are never released, however long a player
  is away.
- `STATE_DIR` (unset: memory only), `PANDEMIC_PORT` (default 8080), `PANDEMIC_CORS_ORIGIN` (default
  `http://localhost:5173`; `""`/`none` disables CORS), `RUST_LOG`.
- Quiesce: an admin listener on `PANDEMIC_ADMIN_ADDR` (default `127.0.0.1:9090`; empty or
  `none` disables it) takes `POST /admin/quiesce {"ttl_secs"?}` and `POST /admin/release`.
  Quiesce holds every write (see Accounts for what clients see) until release or the TTL
  (default and maximum 120 s) and returns once the log is flushed. The image ships the CLI
  `game-admin quiesce [TTL] | release`. Paused time is credited to deadlines.
- Drain: `POST /admin/drain {"on": bool}` (`game-admin drain on|off`) answers
  `{draining, games_in_progress}`. While on, `POST /rooms` is 503 with `Retry-After: 60` and
  `StartGame` is refused with `Draining`; games in progress carry on. It is in memory only.
- Deploy checks, run from a candidate image against the live `STATE_DIR` (only read; a
  `VACUUM INTO` snapshot is checked): `game-admin check-compat [--state-dir DIR] [--json]`
  replays every active game and compares every logged state hash (exit 1 if any game
  cannot be resumed), and `game-admin export-replays OUT_DIR [--state-dir DIR]` writes every
  stored bundle, plus one built now for each finished game without one, for the frontend's
  `replay-check`.
- With accounts, rated matches and their results go through a durable outbox in `game.db`
  and are delivered after a restart; a rated room is not reaped while its result is pending.
- The only seed source is the server's OS RNG when a game starts (`StartGame` /
  `PlayAgain`); clients never choose it.

## Replays

A replay bundle (`pandemic-core/src/replay.rs`, `replay_format: 1`) is the whole game as a
list of steps: setup, then one step per accepted action with the acting seat, the action,
its events, and the spectator view after it. Bot steps carry an `annotation` (the scored
candidates). `header` holds the seats (name, bot strategy and version), the config and the
outcome. Deck orders and the seed are only filled in once the game is over (`revealed`);
the server serves a bundle only for a finished game. A game ended early (the host returned
to the lobby or the room closed) after at least one action also keeps a partial bundle,
with the decks hidden. The web app's `/replay` page plays a bundle from the server, from a
local game, or from an exported file; `/replay/{ref}` (and `/replay?ref=`) opens a server
replay directly.

`GET /api/replays/{ref}` answers 404 for a game in progress. When any person's seat (not a
bot) had an account, it also needs `Authorization: Bearer <game token>` whose account held
one of those seats; anyone else gets the same 404. Games with only anonymous people are
open to anyone with the reference. The page gets the token from the accounts client
(`getToken('game')`) and asks to sign in when it has none. In a finished room
`replay_accounts_only` says that the replay needs such an account, so the page does not offer it
to anyone else: signing in afterwards would not help them.

### Postgame review

The result screen and replay viewer run reviews on demand in a Web Worker. Current
rules, house policy, a win or loss, and up to 5,000 accepted actions are required.
The worker receives only the config and action history. The seed reconstructs the
game; comparisons use a fresh fixed sampling stream and unordered card contents.
The result, deck order, bot annotations and identities never enter the decision score.

For private server games with a history UUID, the browser may best-effort PUT
`{seat, version: "planner-seat-v1", decisions, rating, lower, upper}` (integer
seat, count and Elo values) to the accounts client's `/v1/me/reviews/pandemic/{ref}`.
Only the signed-in account's seat qualifies. The client skips known stand-ins,
unavailable estimates, file imports, shared links and anonymous games. Local saves
must first round-trip through the attributed private history. No rating is updated.

### Shared replays

A person who played a game with an account (guests too) can turn it into a link
anyone can open, `/pandemic/shared/<token>`. The rules, answers and headers are the contract in
[`replay-links.md`](https://github.com/dantebarbieri/game-accounts/blob/main/docs/replay-links.md)
of `game-accounts`. The links are in the `replay_shares` table of `game.db`, which
`game_accounts::Store::connect` creates and older versions ignore.

Every game that is over and has a stored replay can be shared; anything else answers 404 like a
missing game. Two kinds publish less:

- A game ended early (`revealed: false`) keeps its draw piles hidden, as stored. Its copy also
  leaves out both `seed`s and the order chosen for a Forecast, which would give them away.
- A game played on a single device (code `LOCAL`) was sent by a browser. No name of a person in it
  was checked, so even the sharer is "Player 1", and a bot keeps its name only if it is one of ours
  (`bot_names.rs`). The rest of its text was written by the engine when it replayed the game.

`pandemic-server/src/shared.rs` builds the public copy each time the link is opened. It has the
shape of a replay bundle plus `shared_by`, the seat of whoever made the link. The stored bundle is
read into types and taken apart field by field, so a new field does not compile there until
someone decides whether to publish it. Who sat where comes from the stored room, not from the
bundle. Otherwise the sharer and the bots keep their names, everyone else is "Player 2" and so on
(also when a bot stood in for them), and the seats' `account_id` is dropped. The rest of a bundle never holds
a name: the engine knows seats by number and role.

`POST` and `DELETE` are limited to 120 and the public `GET` to 300 per client address in ten
minutes, and answer 429. The address is the last public one in `X-Forwarded-For`.

## Game history

With accounts configured, the server stages a history report (`game-accounts`
`HistoryReport`, see that repo's `docs/history.md`) in the same transaction that ends a
game: finished, forfeited (host returned to the lobby or the room closed mid-game: a team
loss, every seat `forfeit`) or unrecoverable at startup (`abandoned`, no result). Only
games with a person's move and at least one full account are reported, rated or casual.
Every seat gets the team result; the seat score is cures discovered, with outbreaks,
epidemics, cards left and more under `scores`.

### Browser-played games (`POST /api/history/local`)

Games played entirely in the browser (`/play?mode=local`) are submitted when they end, per
"Browser-played games" in `game-accounts` `docs/history.md`. Pandemic's `record` is
`{ "history": GameHistory, "seats": [{ "name": string, "bot": strategy | null }] }`; the
history carries the config (seed as a decimal string) and every accepted action.

The local mode is pass-and-play: each seat is a person at the device or a computer
teammate. Pandemic is cooperative and every seat shares the team result, so any finished game
with at least one person-controlled seat is recorded, including one person playing several
roles. The signed-in account is credited on `human_seat` (`kind: full`), which must be
person-controlled (a bot `human_seat` is `invalid_record`). The other person-controlled seats
are `kind: anonymous` with their role as `display_name`, and computer teammates are `kind: bot`
with the bot account and strategy. The browser sends as `human_seat` the person-controlled
seat that moved last in that tab, else the first person-controlled seat. The server replays the
history (rules revision `GameHistory::RULES_REV`, the house-rule player-count policy only),
requires a Won/Lost outcome with no action after it and at least one move by a
person-controlled seat, then stores the game as a finished room (code `LOCAL`) with its actions
and replay bundle and stages the history report (`rated: false`, `pandemic:casual`, facets
`"mode": "local"` and `"humans_on_device"`, the number of person-controlled seats) in one
transaction. The replay is served only to the submitter.

The browser queues the submission in `localStorage` (`pandemic:local-history`, at most 50)
before sending, tied to the account that played it, and retries on load, `online` and
`visibilitychange` with backoff.
