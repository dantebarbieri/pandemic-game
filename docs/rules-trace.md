# Rules trace

How this implementation's rules were derived, with the evidence behind the player-count house rule, the optional role-choice house rule, the defects in the archived code that were deliberately **not** reproduced.

The rules are the base-game 2013 rules (48 cities, 7 roles, 5 events, 4 diseases) implemented in original wording. No rulebook text, card text or art is copied. The deviations from the printed rules are the player-count logic below and the optional role-choice house rule.

## Player-count house rule

`initial_hand(N) = 6 - N`, supported for **2-6 players** (hands of 4, 3, 2, 1, 0 cards).

Evidence from the archived repositories (read-only; none of them were modified):

| Repo / file | Finding |
|---|---|
| `pandemic-cli` `src/main.rs` (HEAD `a7bb1a4`, lines 25, 34, 58-60) | `for _ in 0..6 - player_count { board.player_deck.deal(&mut players); }`; `deal` (`player_card.rs:125-132`) gives each player one card per pass, so the starting hand is `6 - N`. The same code is present since commit `54d745d`. |
| `pandemic-svelte` `src/lib/util.ts:12`, `:53` | `MaxPlayerCount = 6`; `createPlayers` takes `MaxPlayerCount - playerNames.length` cards per player, again `6 - N`. |
| `pandemic` (Bevy) | Stub with city data only; no player-count logic. |

Nothing else scales with the player count: epidemics (4 / 5 / 6) depend only on the difficulty, a turn has 4 actions, the hand limit is 7, infection rates are `[2,2,2,3,3,4,4]` and setup infects 3 + 3 + 3 cards with 3 / 2 / 1 cubes.

For N = 2, 3 and 4 the formula equals the printed table. N = 5 and N = 6 extend it (1 and 0 cards). Solo play is not supported.

**First player.** The standard rule (highest-population city card in hand; equal populations are broken by seat order) is used for N = 2-5. At N = 6 every hand is empty, so the first player is chosen at random from the game seed and recorded as part of the game's deterministic setup.

The policy lives in `pandemic-core/src/config.rs` (`PlayerCountPolicy`) and is covered by golden tests in `pandemic-core/tests/setup.rs`.

## Role-choice house rule (optional, casual only)

The printed rules deal roles at random. With this optional rule each player marks the roles they would accept (none marked means any). `pandemic-core/src/role_choice.rs` resolves the marks from the game seed: every way of giving each seat a different role is scored by how many seats get a marked role, and one of the best-scoring ways is drawn uniformly. So overlapping marks are settled fairly, a player who marks a single role gets it whenever that is possible, and when not everyone can be satisfied as many players as possible are, with the rest getting random unused roles. The marks are part of `GameConfig.role_preferences`, so replays deal the same roles. Online, only casual rooms offer the rule; rated rooms always deal random roles.

## Rules resolved from the official 2013 rulebook

- **Setup.** One research station in Atlanta, all pawns start there. Nine infection cards are drawn (3 with 3 cubes, 3 with 2, 3 with 1). The infection rate marker starts at the first space. The player deck (less the epidemics) is split into as-equal-as-possible piles, one per epidemic, with the **smaller piles at the bottom**; each pile gets one epidemic shuffled in.
- **Turn.** 4 actions, then draw cards, then the hand-limit check, then infect. Hand limit is 7 and applies after epidemics resolve.
- **Draw.** Implemented **one card at a time**. An epidemic is resolved completely (increase, infect, intensify, including the Resilient Population window) before the second card is drawn. If the player deck has fewer than 2 cards at the start of the draw step, the team loses.
- **Epidemic.** Increase the rate marker; infect the bottom infection card with 3 cubes (an outbreak tops it up); intensify by reshuffling **only** the infection discard pile onto the infection deck. Epidemic cards leave the game.
- **Outbreaks.** Chain reactions; a city outbreaks at most once per resolution. The team loses on the **8th** outbreak, on a cube shortage (also mid-outbreak), or on a player-deck shortage. The 4th cure wins immediately.
- **Cures and eradication.** A cure needs 5 cards of one color (4 for the Scientist) at a station. A cured color is eradicated once no cubes remain, including right after the cure is discovered. Infection cards of an eradicated color place nothing. Treating a cured color removes every cube of that color at once.
- **Share Knowledge.** Same city, the card must match that city, either direction, both players agree.
- **Build a station.** At 6 stations the player must name one to move.
- **Events.** Playable at any time except in the middle of resolving a card, not an action, any player; the event card is discarded after use. Resilient Population is playable between the infect and intensify steps of an epidemic.
- **Roles.** Contingency Planner, Dispatcher, Medic, Operations Expert, Quarantine Specialist, Researcher, Scientist.
- **Hands.** Always public at every difficulty, online and locally, for players and spectators (the user's decision: the game is cooperative). There is no private-hands option; a legacy `open_hands` setting is ignored. Deck order, the seed and an unrevealed Forecast stay secret.
- **Event texts** that are not in the rulebook's text layer (Forecast: look at and rearrange the top 6 infection cards; Government Grant: free station in any city) follow the public rule descriptions. They should be double-checked against the physical card faces before release.

## Defects in the archived code that are not reproduced

- Outbreak loss off by one: `pandemic-svelte` `map.ts:229-232` and `pandemic-cli` `board.rs:345` end the game on the 9th outbreak.
- `pandemic-svelte` `initialInfection` (`map.ts:240-251`) uses `3 - j` (index within a round) instead of 3 / 2 / 1 per round.
- `pandemic-cli` `add_epidemic_cards` (`player_card.rs:107-123`) uses a rounded chunk size.
- 35 of 48 populations differ between the two archived city tables. The CLI table matches the card sample (Atlanta 4,715,000) and is the base here. It has two ties (Chicago / Lima 9,121,000 and Shanghai / Taipei 13,482,000), which are broken by seat order.

## Turn planning (policy confirmed by the user)

During the action phase the team can Undo the newest step or Reset the turn. Steps stay undoable until the active player presses End turn, unless a Forecast locks them first (below). Only after End turn are cards drawn, epidemics resolved and cities infected. The user chose the disclosure rules explicitly:

- **Playing or sharing a card can be undone.** This covers the card discarded for a flight, a station or a cure, a card given by Share Knowledge, the card the receiver discards if that puts them over the hand limit, and an event play, including a teammate's. Player hands are always public, so undoing such a step puts the card back where it was, so the table may have learned it was held. Nothing else is exposed: no deck contents or order, no seed and no other card in that hand.
- **Deck reveals lock earlier steps.** Forecast shows the top infection cards, so it clears the undo history. Earlier steps can no longer be undone, Reset goes back only to just after the Forecast, and the Forecast stays spent: a card played from a hand stays in the discard, and a Contingency Planner's stored copy stays out of the game.
- **End turn commits.** That turn's steps can no longer be undone or reset, and draws, epidemics and infections are never taken back.

The optional hand-visibility setting is unchanged. The model is in `pandemic-core/src/plan.rs`, and the wire format is in `docs/protocol.md`.

## Online-play decisions (proposals, easy to change)

- **Event windows.** A manual "play event" is always available except mid-resolution. Automatic prompts go to players holding a playable event (including the Contingency Planner's stored card) before the infect step and during an epidemic's intensify step; if nobody holds one the window is skipped.
- **Consent.** Share Knowledge, Dispatcher moves and an Airlift of another pawn use a request / approve / decline flow. A decline or cancel costs nothing.
- **Hidden information.** The server is authoritative and sends each client a filtered `PlayerView`. Deck order and the seed are never sent. Forecast's revealed cards are sent only to the player who played it.
- **Known minor information leak.** While an event window is open, the "waiting for" list names the players who hold an event card. This is intentional in the window prompt but does reveal that fact in private-hand games.
- **No accounts, no bots, no chat, no turn timer.** Rooms live in server memory and are reachable again through reconnect tokens. A per-room turn timer was considered and deferred.
