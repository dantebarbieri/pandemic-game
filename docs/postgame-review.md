# Reading a Pandemic review

Each comparison starts just before an accepted action, with the bot sampler
replacing both deck orders and the engine RNG. The scorer sees public hands,
locations, cards remaining by type, epidemic pile sizes and the board. It uses
neither upcoming deals nor private Forecast orders. It does not reconstruct
remembered infection piles. City card luck compares actual hits with the sum
of conditional hit probabilities among remaining city cards at each city draw.
A hit builds a set of at least two toward an outstanding cure. This captures
one source of luck and omits setup, epidemic timing and infection chains.

The played move and competing legal starts each get a separate search through
the remaining actions (six positions per depth, six levels, best stopping point).
The Heuristic bot proposes candidates. The Planner handles consent and overflow
discards and scores each board before draws. The largest change when removing
a group of weights explains the comparison; groups can interact. A difference
within 20 points (the value of a supporting city card) is a close call. Only
the first move is historical. Plans may miss event timing, longer strategies
and teammate intentions. Event plays, responses, mandatory commits, discarded
plans and forced discards are ungraded. Early voluntary stops are graded.

Outside the 20-point Close band, a projected lead earns Best or Great from
60 points. Brilliant requires a setup: its first action trails another by over
20 points, yet its projected continuation leads by at least 150 before draws.
Shortfalls earn Inaccuracy, Mistake from 60 or Blunder from 150. These labels
leave the seat estimate unchanged. Navigation visits the step immediately
before each matching decision for the selected seat.

## Single-game seat Elo · planner-seat-v1

Run `cargo run -j2 --release -p pandemic-core --example review_calibration`.
For each bot, 60 homogeneous games use seeds 0–59, four per combination of
player count and difficulty. Each seat needs 12 graded decisions over at least
four turns. Average positive missed points per seat-game, capping each at 150
(one early outbreak). Ratings come from [the 200,000-game fit](../calibration/report.md).

| Bot | Elo | Qualifying seats | Mean missed points | Sample SD |
|---|---:|---:|---:|---:|
| Planner | 1566 | 206 | 6.511 | 5.623 |
| Heuristic | 1500 | 162 | 8.734 | 7.483 |
| Rollout | 1456 | 153 | 15.588 | 9.033 |

Equal-weight least squares on these three means gives `1618.042 − 10.77175 × mean`.
Clamp to 1456–1566; abstain beyond Rollout's mean plus two SDs. The rough range
uses twice the pooled root mean square error of the unclamped fit, rounded up
(163 Elo each way; weight each bot's squared bias plus squared slope times
sample variance by seat count). This is descriptive in-sample spread. The
model shares the Planner's preferences, pools roles and difficulty, and lacks
human validation. Treat small differences cautiously. A seat may include
substitutions. Team victory, luck and official ratings are separate.
