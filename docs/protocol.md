# Pandemic online protocol

Contract between `pandemic-server` (axum) and the SvelteKit frontend. It mirrors the
shape of `sorry-game`'s protocol (REST to create/join, WebSocket for everything
else) and is deliberately small. The rules vocabulary (`PlayerAction`, `GameEvent`,
`PlayerView`, `Waiting`, `GameConfig` …) is the JSON serialization of the types in
`pandemic-core/src/{action,view,config,types}.rs`; this file only describes the
room layer around it.

The server is authoritative. The seed and the deck orders never leave it.
Every game message is filtered per recipient with `GameState::view(viewer)` and
`GameState::redact_events(viewer, …)`.

## Rooms and seats

- A room has a 4-character code (uppercase consonants/digits, no ambiguous characters).
  Lookups trim whitespace and ignore case.
- There are 6 stable **slots** (0–5) in the lobby. A human takes one slot. Spectators
  are listed separately and have no slot.
- When the host starts the game, occupied slots are sorted ascending and become the
  engine's `PlayerId`s `0..N` (N = 2–6 seated humans). That mapping is reported as
  `player_id` on each `LobbyPlayer` once a game exists. The engine's `PlayerView.viewer`
  is the receiver's `PlayerId`.
- No bots. A disconnected player keeps their seat; the game waits for them (the host
  may `ReturnToLobby`). Reconnecting is done by opening the WebSocket again with the
  same session token; that replaces any older socket for the seat (the old one is
  closed). In the lobby a seat disconnected for 60 s is released; spectators are
  dropped after 5 minutes away. If the host stays away for 30 s, host passes to the
  next connected player (in any phase).
- Phases: `lobby` → `playing` → `finished`. `PlayAgain` / `ReturnToLobby` go back to
  `lobby` with the same people seated.
- Roles are dealt at random from the seed. The only lobby options are
  `difficulty` (`Introductory` | `Standard` | `Heroic`, default `Standard`) and
  `open_hands` (`null` = follow the difficulty default, `true`, `false`).

## REST (all under `/api`, JSON)

| Method / path | Request | Response |
| --- | --- | --- |
| `POST /rooms` | `{ "player_name": str }` | `{ "room_code", "session_token", "player_index" }` (`player_index` = slot) |
| `GET /rooms/{code}` | – | `{ "room_code", "players_joined", "max_players", "difficulty", "phase" }` or 404 |
| `POST /rooms/{code}/join` | `{ "player_name" }` | `{ "session_token", "player_index" }` (400 when full, started, or name empty) |
| `POST /rooms/{code}/spectate` | `{ "player_name" }` | `{ "session_token", "spectator_index" }` |
| `GET /meta` | – | `{ "min_players": 2, "max_players": 6, "difficulties": [..] }` |
| `GET /health` | – | `200 "ok"` |
| `GET /rooms/{code}/ws?token=…` | WebSocket upgrade | see below (401 bad token, 403 wrong room, 404 no room) |

Errors are plain text bodies with a 4xx status. Names are trimmed and capped at 24
characters; a name already in the room is rejected.

## WebSocket: client → server

Tagged by `"type"`, unknown fields rejected.

```
{ "type": "SetDifficulty", "difficulty": "Heroic" }       host, lobby only
{ "type": "SetOpenHands", "open_hands": null | true | false } host, lobby only
{ "type": "TakeSlot", "slot": 3 }                         lobby; move to an empty slot (players and spectators)
{ "type": "BecomeSpectator" }                             lobby; give up the seat
{ "type": "KickPlayer", "slot": 2 }                       host, lobby only
{ "type": "KickSpectator", "idx": 0 }                     host, any phase
{ "type": "PromoteHost", "slot": 2 }                      host, any phase; the slot must be occupied
{ "type": "StartGame" }                                   host; needs 2–6 seated players
{ "type": "Action", "action": <PlayerAction> }            playing; the actor is the connection's seat, never client supplied
{ "type": "PlayAgain" }                                   host; finished → lobby (same seats)
{ "type": "ReturnToLobby" }                               host; playing/finished → lobby
{ "type": "Ping" }
```

## WebSocket: server → client

Tagged by `"type"`.

```
{ "type": "RoomState", "state": <RoomLobbyState> }        on connect and after every lobby change
{ "type": "GameState", "state": <PlayerView> }            on connect/reconnect during a game (and finished)
{ "type": "GameStarted", "events": [<GameEvent>], "state": <PlayerView> }
{ "type": "ActionApplied", "player": <PlayerId>, "action": <PlayerAction>, "events": [<GameEvent>], "state": <PlayerView> }
{ "type": "PlayerJoined", "player_index": slot, "name": str }
{ "type": "PlayerLeft", "player_index": slot }
{ "type": "PlayerReconnected", "player_index": slot }
{ "type": "Kicked", "reason": str }
{ "type": "Error", "code": str, "message": str }          only to the sender; state is unchanged
{ "type": "Pong" }
```

`events` are already redacted for the recipient (private draws show `card: null` to
everyone but the drawer unless hands are open). `state` is the recipient's own
`PlayerView` (spectators get `viewer: null`).

Ordering and extras:

- `RoomState` is also sent on connect (before `GameState`) and re-broadcast whenever
  a member connects, disconnects, or is released.
- `StartGame`: `RoomState` (phase `playing`, `player_id`s set), then `GameStarted`.
- A finishing action: `ActionApplied` (its `state.outcome` is set), then `RoomState`
  (phase `finished`, `last_outcome` set).
- `PlayerReconnected` is also sent when a member connects for the first time.
- The server sends WebSocket ping frames every 30 s and drops a socket that is
  silent for 90 s; `Ping` / `Pong` messages are optional.
- Invalid JSON and unknown fields yield `Error{BadRequest}` and keep the socket open.
  Unit variants are objects too: `{"type":"StartGame"}`, with no extra fields.

Error `code`s: `BadRequest` (unparseable), `NotHost`, `WrongPhase`, `NotSeated`
(spectator tried to act), `RoomFull`, `NeedPlayers`, and every `pandemic_core::ErrorKind`
name for rejected actions (`NotYourTurn`, `WrongPhase`, `MissingCard`, `IllegalAction`, …).

### RoomLobbyState

```
{
  "room_code": "ABCD",
  "phase": "lobby" | "playing" | "finished",
  "players": [ { "slot": 0, "player_id": null | 0, "name": "...", "connected": true, "disconnect_secs": null | 12 } ],
  "spectators": [ { "idx": 0, "name": "...", "connected": true, "disconnect_secs": null } ],
  "min_players": 2, "max_players": 6,
  "difficulty": "Standard",
  "open_hands": null,
  "creator": 0,                     // slot of the host
  "idle_timeout_secs": null | 600,  // seconds until an idle lobby is dropped; null outside the lobby
  "last_outcome": null | { "Won": ... } as pandemic_core::Outcome
}
```

`player_id` is `null` until a game exists. `last_outcome` stays set in the lobby after
`PlayAgain` / `ReturnToLobby`, and is cleared when the next game starts.

## Operational behaviour

- Rooms live in memory only. Stale rooms are dropped (lobby/idle and finished rooms
  after different timeouts, as in `sorry-game`); a restart loses all rooms. Say so in
  the UI copy and in the homeserver notes.
- `PANDEMIC_PORT` (default 8080), `PANDEMIC_CORS_ORIGIN` (default
  `http://localhost:5173`; `""`/`none` disables CORS), `RUST_LOG`.
- The only seed source is the server's OS RNG when a game starts (`StartGame` /
  `PlayAgain`); clients never choose it.
