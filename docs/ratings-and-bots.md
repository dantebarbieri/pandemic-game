# How Pandemic ratings and bots work

This explains, without formulas where possible, how a Pandemic rating is earned, where the numbers for "the game" come from, and how the computer players decide what to do. The shared accounts design doc (§7.6, §7.7) is the specification; this page is the plain-language tour. The current fitted numbers are in [`calibration/report.md`](../calibration/report.md).

## 1. Ratings: your team against the game

Pandemic is cooperative, so there is no opposing player. A rated game is instead treated as **your team playing a match against the game itself**. The "game" is a *virtual opponent* with its own rating, and there is a different one for every difficulty and player count. A 4-player Heroic game is a much tougher opponent than a 2-player Introductory game, so each of the 15 setups (3 difficulties x 2–6 players) gets its own number. Their ids are `introductory:2` … `heroic:6`, and together they form the rating pool `pandemic:coop`.

Ratings use Glicko-2, the system behind many chess and online-game ladders. Each account has:

- a **rating**, which starts at 1500 and is what the leaderboard shows;
- a **rating deviation (RD)**, which says how unsure the system still is. It starts high, shrinks as you play, and grows slowly while you are away.

After a rated game:

1. The team's strength is the **average** of its members' ratings.
2. The system works out how likely that team was to beat this setup's virtual opponent. A 400-point gap means about 10:1 odds.
3. Win or lose, each human's rating moves by how surprising the result was: a win against long odds moves you a lot, and a loss you were expected to suffer moves you little. Each player is compared against the opponent shifted by the gap between them and their team average, so a strong player carried by a weak team is not over-rewarded, and the reverse.
4. A high RD means a bigger move. Newcomers settle quickly and veterans move slowly.

Some things never move in a live game:

- **Virtual opponents are fixed.** Their ratings come from calibration (below), not from player results, so the game cannot be "farmed" into getting easier.
- **Bot accounts are fixed.** Their ratings come from calibration and never change in live play.

**Rated games are humans only.** Bots never play in a rated game: adding a bot teammate turns the room casual, so a human-plus-bot team never earns or loses rating points. The bots' ratings are there for comparison, shown on their profiles and seat badges, so you can see how you measure up to them. The one exception is a bot taking over the seat of a player who dropped out mid-game; that seat still belongs to its human, and the game stays rated. The accounts service enforces the same rule on its side: a rated result reported with a bot seat is recorded as casual (reason `bot_present`).

Rated rooms also turn off Undo and Reset, because taking back a move after seeing a card flip would make the result meaningless. Unrated rooms keep them.

## 2. Calibration: where the opponent ratings come from

The virtual opponents need ratings before any human plays. We get them by having the bots play thousands of games at every setup and fitting all the ratings at once. This is the `pandemic-calibrate` crate.

### The fit

Every game is one observation: "this team of bots, against this setup, won or lost." All the unknowns (each bot's rating and each setup's opponent rating) are fitted together by maximum likelihood with the same win-probability curve that live play uses. One anchor fixes the scale: the default bot, **Heuristic**, is pinned at exactly 1500. Everything else is measured relative to it. In the current fit, for example, "Introductory, 2 players" rates 1586 and two Heuristic bots beat it about 38 % of the time, while "Standard, 4 players" rates 2101 and four Heuristic bots beat it only about 3 % of the time.

The fit only uses bots that can actually win sometimes. A strategy whose win rate is below 1% (the Random bot, which never wins) is listed as excluded instead of being given a meaningless rating.

### How games are scheduled

Each run plays games in *pairs* on the same setup and the same shuffled decks. In each pair:

- one game is played by an all-Heuristic team;
- the other has Rollout on every seat (two pairs in three), or on a random mix of seats (one in three).

Playing both on identical decks makes luck mostly cancel when the two bots are compared, which is what makes the fit affordable. Heuristic games cost almost nothing, while Rollout games are the expensive part.

The default run is 10,000 games per seed for five independent seeds, plus 2,000 held-out games. If the five per-seed fits disagree by more than 25 points, the run doubles and tries again, at most three passes in all.

### The acceptance tests

The output file is accepted (by `pandemic-calibrate run` itself and again by `accounts-admin calibration import`) only if all of these pass:

| Test | What it checks |
|---|---|
| Seed spread | The five per-seed fits of each bot agree within 25 points. |
| Held-out games | A separate set of games, not used in the fit, are predicted well: overall log-loss beats a coin flip, and each (setup, team mix) cell's win rate is within 3 standard errors (or 3 points) of the prediction. |
| Live-path probe | A fresh account, playing 400 games alongside the anchor bot through the *live* rating update, ends near the bot's fitted rating (within 2 RD). This checks that the fit and the live updates agree. |
| Synthetic recovery | Games simulated from the fitted ratings are fitted again, and each rating comes back within 3 standard errors. |
| Golden replay | The same 500 games, played twice, produce byte-identical results (same hash). |
| Exclusions | Every listed bot has a win rate; excluded strategies are exactly those below 1%. |

### Staleness

A calibration is tied to the code it measured. Its `engine_build` is `pandemic-core-src:<git tree hash of pandemic-core/src>` (`cargo run -p pandemic-calibrate -- engine-build` prints it), and its `rules_version` is the engine's `GameHistory::RULES_REV`. Any change under `pandemic-core/src`, such as a rules fix or a bot tweak, makes the committed calibration stale: CI warns, and the accounts service refuses to import a file whose build doesn't match `ACCOUNTS_ENGINE_BUILD_PANDEMIC`. Changes to tests or docs don't invalidate it.

To recalibrate after an engine change:

```sh
git commit ...                       # pandemic-core/src must be clean
cargo run --profile calibrate -p pandemic-calibrate -- run --out calibration
cargo run -p pandemic-calibrate -- check calibration/pandemic-coop.json
```

Then commit `calibration/`. On deploy, set `ACCOUNTS_ENGINE_BUILD_PANDEMIC` to the printed build and `ACCOUNTS_RULES_VERSION_PANDEMIC` to the rules version, and run `accounts-admin bots sync --manifest bots.json` and `accounts-admin calibration import pandemic-coop.json` in the accounts container. The full run takes on the order of an hour or two on a 16-core machine; the Rollout games dominate.

## 3. The bots

All bots follow the same contract (design doc §8.6):

- **They can't cheat.** A bot never sees the real draw piles. Before each decision it is handed a copy of the game where every hidden deck has been reshuffled into an order consistent with what is public (which cards have been seen, and where the epidemics can be). This is called *determinizing*.
- **Their randomness is their own.** Each decision is seeded from the game seed, the move number and the seat (the Planner seeds its own action phase from the turn number instead, so a whole turn is planned on the same samples). A bot never touches the game's own random number generator, so seating a bot never changes which cards are dealt, and the same decision is always reproducible.
- **Replays never call a bot.** The moves are in the action log.

There are four strategies. Only the three that can win have accounts. From easiest to hardest to play with: Random, Rollout, Heuristic, Planner (Rollout and Heuristic are close; see the fitted ratings).

### Random (no account)

Picks a uniformly random legal move, never Undo or Reset. It exists for tests and as a "does anything work at all" baseline. It essentially never wins.

### Heuristic: `Heuristic-PA` (the default, anchored at 1500)

The Heuristic bot judges a position with a hand-tuned **score of the whole board** and plans its turn to make that score as high as possible.

The score rewards:

- each cure (large), and an eradicated disease (larger);
- for each color, how close the team is to curing it: cards held, a bonus when someone holds enough to cure, and a smaller one the closer they are to a research station;
- cards of a color concentrated in one hand, and the chance to pass them on by sharing;
- research stations, unplayed event cards, and pawns standing near the cities in most danger.

It penalizes:

- cubes on the board, weighted steeply by how close each city is to an outbreak (one cube is minor, three cubes is serious). Cubes of a cured color count half, and cities whose cards are already in the infection discard count a bit less, since they are less likely to come up soon;
- outbreaks, more steeply near the losing limit;
- running low on cubes of any color;
- being over the hand limit.

On its turn it runs a small **beam search** over the rest of its actions: it tries every sensible first action, keeps the 8 best partial turns at each step, and extends them until the turn's actions run out. It then plays the first action of the best plan. It never looks past the end of its own actions, so it never "peeks" at the card draw. Discards, Forecast orderings, event-card timing and consent requests are handled by scoring each option one step ahead. A tiny random jitter breaks ties. A decision takes well under a millisecond.

### Rollout: `Rollout-PA`

The Rollout bot is a Monte Carlo search on top of the Heuristic. On its own turn it:

1. Takes the Heuristic's **top 4** candidate actions.
2. For each candidate, imagines **8 possible futures**. Each future is a separately determinized copy of the game, and every candidate is tested against the same 8 futures for fairness.
3. In each future it applies the candidate, then plays every seat greedily with the Heuristic's evaluation to the end of the next turn, through card draws, epidemics and infections.
4. It averages the board score at the end of the 8 futures and plays the candidate with the best average.

Outside its action phase it decides like the Heuristic.

**Time budget.** The budget (4 candidates x 8 futures, one extra turn, greedy simulated turns) was chosen so a decision takes about 9 ms median and under 150 ms worst case on one core, comfortably under the 1 s target. Version 1 used 16 futures with the full 8-wide planner in every simulated turn. It was about 2.5 to 5 times slower, and in matched tests it was no stronger. Version 2, the current one, is the cheaper setting. In the current calibration Rollout fits at 1456 (95 % interval 1447–1465), slightly below Heuristic: sampling only 8 futures of a game this random sometimes prefers a move that just got lucky in the samples. It stays offered because it plays differently and its rating is measured, not assumed. A larger budget is a one-line change (`RolloutBudget::DEFAULT`), but it requires a `strategy_version` bump and a recalibration.

### Planner: `Planner-PA` (the strongest)

The Planner thinks in **whole turns** instead of single actions, and judges a turn by what tends to happen *after* it: the cards drawn, the infections and the next player's turn.

On its own turn it:

1. **Builds whole-turn plans.** A beam search over its remaining actions keeps the 8 best partial turns at each step, ranked by its own board score, until the turn's actions run out. This finds plans that set up a combination, such as walking to a station and then curing, or meeting a teammate and then sharing a card, that a one-action-at-a-time search would miss. Each step of the search is a single action, **ending the turn early**, or a whole **shortest route** (drives and shuttle flights) to a city that matters: one with cubes, a research station, a teammate, or a city whose card it holds.
2. **Never wastes moves.** A partial plan that reaches the same position as another plan but with fewer actions to spare is dropped, so the spare actions go to treating, sharing or building along the way (for example *move, treat, move, move*), or the turn simply ends. A plan that spends every action is judged after the card draw and infections, exactly like one that ends early, so walking around for nothing never looks better than stopping. Because it replans after every action, it also reads the moves it already made this turn, and a drive or shuttle that continues that route must keep the whole route a shortest one: it never doubles back or takes a detour across decisions.
3. **Tests the 6 best distinct plans on 12 sampled decks.** Each sample is a determinized copy of the game, as above, and every plan faces the same 12 samples so they are compared fairly. In each sample the plan is played out, followed by the card draw and the infection step, and then **one more full turn** by the next player, played by a fast greedy policy. A plan that leaves a city one cube from an outbreak is punished in every sample where that city is drawn.
4. **Plays the first action** of the plan with the best average score, then plans again for its next action, so it adapts as soon as anything changes. All the decisions of one turn use the same sampled decks (the seed is fixed per turn), so it rarely changes its mind halfway.

Its board score builds on the Heuristic's, with additions that matter for longer plans:

- **Infection risk.** It weighs each infected city by how likely its card is to be drawn soon. Cards in the infection discard come back to the top after an epidemic, so it also folds in the chance of an epidemic in the next draw, which it computes from the deck size and how many epidemics have already been drawn (the deck is built from equal piles with one epidemic in each).
- **Cure progress.** It rewards one player collecting a full set of a color and getting it to a research station, and it rewards passing cards toward that player, so the team coordinates around one cure at a time.
- **Role abilities.** Roles are used through the normal rules, so the plan search finds role moves (the Dispatcher moving a teammate, the Operations Expert building, the Medic's free cleanup) whenever they score best.

The score's weights were tuned by coordinate descent on win rate over thousands of seeded games, then checked on a separate set of seeds.

Outside its action phase it decides like the Heuristic.

**Strength.** Win rates over 100 games per cell, with every seat played by the same bot on the same seeds:

| Players | Difficulty | Heuristic | Rollout | Planner |
|---:|---|---:|---:|---:|
| 2 | Introductory | 31 % | 29 % | 45 % |
| 2 | Standard | 13 % | 9 % | 21 % |
| 2 | Heroic | 9 % | 3 % | 11 % |
| 3 | Introductory | 17 % | 12 % | 17 % |
| 3 | Standard | 3 % | 5 % | 9 % |
| 3 | Heroic | 2 % | 2 % | 6 % |
| 4 | Introductory | 10 % | 7 % | 12 % |
| 4 | Standard | 4 % | 3 % | 5 % |
| 4 | Heroic | 0 % | 1 % | 0 % |
| 5 | Introductory | 4 % | 3 % | 4 % |
| 5 | Standard | 0 % | 0 % | 1 % |
| 5 | Heroic | 0 % | 1 % | 1 % |
| 6 | Introductory | 2 % | 0 % | 0 % |
| 6 | Standard | 1 % | 1 % | 1 % |
| 6 | Heroic | 0 % | 0 % | 0 % |

**Where the sweet spot is.** Two players is by far the best setup for every bot, and two extra players cost about as much as going from Introductory to Heroic: two players on Heroic win about as often as four players on Introductory. The easiest combination is two players on Introductory (the Planner wins almost half its games); the hardest are four or more players on Heroic, and five or six players at any difficulty, where every bot wins at most a few games in 100. More players means smaller starting hands (this game deals 6 minus the player count) and fewer turns per player before the deck runs out, so cure sets take longer to collect: the Planner's losses shift from outbreaks to an empty player deck as the table grows. With 100 games per cell, differences of a few points are noise.

With two players the Planner wins about 1.5 to 3.7 times as often as Rollout, and it is the strongest bot in most cells with any real chance of winning. With four or more players every bot mostly loses, and the extra search helps little. In the current calibration the Planner fits at **1566** (95 % interval 1559–1574), against 1500 for the Heuristic and 1456 for Rollout; [`calibration/report.md`](../calibration/report.md) is the authoritative comparison. To rerun the table (it takes a few minutes on all cores; the times it prints are under full load, so they are higher than single-core times):

```sh
cargo run -q --release -p pandemic-core --example bot_bench -- heuristic,rollout,planner 2,3,4,5,6 100 introductory,standard,heroic 1000000
```

**Time budget.** A decision takes about 8 ms median and under 100 ms worst case on one core in a native release build (`cargo test --release -p pandemic-core --test bots -- --ignored planner_time`), and about 10 ms median and under 60 ms worst case in WebAssembly under Node. In the browser, bot moves in a local game are chosen in a web worker from the game's history and applied on the page, so a slow decision never freezes the board. The budget lives in `PlannerBudget::DEFAULT`; changing it needs a `strategy_version` bump and a recalibration.

### Bot versions and accounts

`bots.json` lists the rated bots with their strategy id, version, account name and description. `accounts-admin bots sync` reads it. Any behavior change bumps that bot's `Strategy::version()`, which is checked against `bots.json` by a test, and needs a new calibration.
