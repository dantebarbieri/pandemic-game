//! Computer players.
//!
//! Every strategy follows the same contract (design doc §8.6):
//!
//! * It sees only what its seat may see. The engine state it is handed is
//!   passed through [`determinize`] first, which resamples both deck orders,
//!   so a strategy can never read the real draw piles.
//! * Its randomness comes from its own generator, seeded per decision by
//!   [`strategy_seed`] from the game seed, the action index and the seat (the
//!   Planner uses the turn number instead of the action index during its own
//!   action phase, to keep to one plan per turn). It
//!   never touches the engine RNG, so adding or swapping a bot never changes
//!   the cards a game deals, and a decision is reproducible.
//! * A replay never calls a bot: the chosen actions are in the action log.

mod determinize;
mod heuristic;
mod planner;
pub mod planner_eval;
pub mod review;

use serde::{Deserialize, Serialize};

pub use determinize::determinize;
pub use planner::PlannerBudget;

use crate::action::{EventPlay, MoveKind, PlayerAction, Waiting};
use crate::config::GameConfig;
use crate::game::Game;
use crate::rng::GameRng;
use crate::state::GameState;
use crate::types::PlayerId;

/// A bot strategy. The ids are stable and appear in replays and in the
/// `bots.json` manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strategy {
    /// Uniformly random legal moves. For tests only; it has no account.
    Random,
    /// One-step greedy search over a weighted board evaluation.
    Heuristic,
    /// Monte Carlo rollouts of the Heuristic over sampled hidden decks.
    Rollout,
    /// Whole-turn plans tested on sampled decks, with a greedy look at the
    /// next turn.
    Planner,
}

impl Strategy {
    pub const ALL: [Strategy; 4] = [
        Strategy::Random,
        Strategy::Heuristic,
        Strategy::Rollout,
        Strategy::Planner,
    ];
    /// Strategies offered to players (Random is a test baseline).
    pub const OFFERED: [Strategy; 3] = [Strategy::Heuristic, Strategy::Rollout, Strategy::Planner];
    pub const DEFAULT: Strategy = Strategy::Heuristic;

    pub fn id(self) -> &'static str {
        match self {
            Strategy::Random => "random",
            Strategy::Heuristic => "heuristic",
            Strategy::Rollout => "rollout",
            Strategy::Planner => "planner",
        }
    }

    pub fn from_id(id: &str) -> Option<Strategy> {
        Strategy::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Bumped whenever the strategy's behavior changes.
    pub fn version(self) -> u32 {
        match self {
            Strategy::Random | Strategy::Heuristic | Strategy::Planner => 1,
            // 2: cheaper rollouts (8 samples, greedy simulated turns).
            Strategy::Rollout => 2,
        }
    }

    /// The account the strategy plays as, if it is rated (design doc §12).
    pub fn account_name(self) -> Option<&'static str> {
        match self {
            Strategy::Random => None,
            Strategy::Heuristic => Some("Heuristic-PA"),
            Strategy::Rollout => Some("Rollout-PA"),
            Strategy::Planner => Some("Planner-PA"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Strategy::Random => "Random",
            Strategy::Heuristic => "Heuristic",
            Strategy::Rollout => "Rollout",
            Strategy::Planner => "Planner",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Strategy::Random => "Plays a random legal move. A baseline for tests.",
            Strategy::Heuristic => {
                "Looks one action ahead and picks the move that most improves a weighted \
                 score of cures, cubes, outbreaks and positioning. Instant."
            }
            Strategy::Rollout => {
                "Plays the Heuristic's best few moves forward on many sampled decks and \
                 keeps the one that turns out best. Slower; about as strong as the Heuristic."
            }
            Strategy::Planner => {
                "Plans its whole turn, then tests its best plans against many sampled decks \
                 and the next turn before choosing. The strongest; takes a moment per move."
            }
        }
    }
}

/// How the bot scored one option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scored {
    pub action: PlayerAction,
    pub score: f64,
}

/// Why the bot chose what it did, for the replay viewer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    /// The options it compared, best first.
    pub candidates: Vec<Scored>,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub action: PlayerAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<Annotation>,
}

/// Who is deciding, and which seats are bots (bots only ask other bots for
/// consent, because a human may be away).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotContext {
    pub seat: PlayerId,
    pub strategy: Strategy,
    /// Index of the action about to be logged (the game's revision).
    pub action_idx: u64,
    pub bot_seats: Vec<bool>,
}

/// Seed for one decision. Independent of the engine RNG stream.
pub fn strategy_seed(game_seed: u64, action_idx: u64, seat: PlayerId) -> u64 {
    const STRATEGY: u64 = 0x5354_5241_5445_4759; // "STRATEGY"
    let mut rng = GameRng::new(game_seed ^ STRATEGY);
    let a = rng.next_u64();
    let mut rng = GameRng::new(a ^ action_idx.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let b = rng.next_u64();
    GameRng::new(b ^ (seat as u64 + 1)).next_u64()
}

/// The Planner's seed. In its own action phase it is fixed for the whole turn
/// (game seed, turn number and seat), so every action of the turn is planned
/// on the same sampled decks and the bot rarely changes its mind on fresh
/// samples halfway through. (Routes are kept shortest by the search itself.)
/// Otherwise it is the usual per-decision seed.
fn planner_seed(state: &GameState, ctx: &BotContext) -> u64 {
    const TURN: u64 = 1 << 63;
    let own_turn = matches!(state.waiting_for(), Waiting::Actions { player } if player == ctx.seat);
    if own_turn {
        strategy_seed(
            state.config.seed,
            TURN | u64::from(state.turn_number),
            ctx.seat,
        )
    } else {
        strategy_seed(state.config.seed, ctx.action_idx, ctx.seat)
    }
}

/// The bot seat the game is waiting on, if any. When several bots may act
/// (an event window) the lowest seat goes first.
pub fn seat_to_act(state: &GameState, is_bot: &[bool]) -> Option<PlayerId> {
    let bot = |p: PlayerId| is_bot.get(p).copied().unwrap_or(false);
    match state.waiting_for() {
        Waiting::Finished { .. } => None,
        Waiting::Actions { player }
        | Waiting::Respond { player, .. }
        | Waiting::Discard { player }
        | Waiting::Forecast { player } => bot(player).then_some(player),
        Waiting::Window { players, .. } => players.into_iter().find(|p| bot(*p)),
    }
}

/// What the bot in `ctx.seat` plays now, or `None` if the game is not waiting
/// on that seat.
pub fn decide(state: &GameState, ctx: &BotContext) -> Option<Decision> {
    let mut rng = GameRng::new(strategy_seed(state.config.seed, ctx.action_idx, ctx.seat));
    let consent_ok = |p: PlayerId| ctx.bot_seats.get(p).copied().unwrap_or(false);
    match ctx.strategy {
        Strategy::Random => random(state, ctx.seat, &consent_ok, &mut rng),
        Strategy::Heuristic => {
            let world = determinize(state, &mut rng);
            let ranked = heuristic::ranked(&world, ctx.seat, &consent_ok, &mut rng);
            let action = ranked.first()?.action.clone();
            let annotation = (ranked.len() > 1).then(|| Annotation {
                candidates: ranked.into_iter().take(5).collect(),
                note: "one-step evaluation".into(),
            });
            Some(Decision { action, annotation })
        }
        Strategy::Rollout => rollout(state, ctx.seat, &consent_ok, &mut rng),
        Strategy::Planner => planner::decide(
            state,
            ctx.seat,
            &consent_ok,
            &mut GameRng::new(planner_seed(state, ctx)),
            PlannerBudget::DEFAULT,
            &planner_eval::Weights::DEFAULT,
        ),
    }
}

fn random(
    state: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
) -> Option<Decision> {
    let options: Vec<PlayerAction> = state
        .compact_legal_actions(seat)
        .into_iter()
        .filter(|a| match a {
            PlayerAction::Undo | PlayerAction::Reset | PlayerAction::CancelRequest => false,
            PlayerAction::ShareKnowledge {
                giver, receiver, ..
            } => consent_ok(if *giver == seat { *receiver } else { *giver }),
            PlayerAction::Move { target, mv } => {
                *target == seat || (consent_ok(*target) && !matches!(mv, MoveKind::Join { .. }))
            }
            PlayerAction::PlayEvent {
                play: EventPlay::Airlift { target, .. },
                ..
            } => *target == seat || consent_ok(*target),
            _ => true,
        })
        .collect();
    if options.is_empty() {
        return None;
    }
    let action = options[rng.below(options.len())].clone();
    Some(Decision {
        action,
        annotation: None,
    })
}

/// Rollout parameters. The defaults keep a decision well under a second on
/// one core in a release build (see `pandemic-core/tests/bots.rs`).
#[derive(Clone, Copy, Debug)]
pub struct RolloutBudget {
    /// How many of the Heuristic's top options to compare.
    pub candidates: usize,
    /// How many sampled worlds each option is played on.
    pub samples: usize,
    /// Whole turns simulated after the current one.
    pub extra_turns: u32,
    /// Beam width of the Heuristic turn planner that plays the simulated turns.
    pub policy_beam: usize,
}

impl RolloutBudget {
    pub const DEFAULT: RolloutBudget = RolloutBudget {
        candidates: 4,
        samples: 8,
        extra_turns: 1,
        policy_beam: 1,
    };
}

fn rollout(
    state: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
) -> Option<Decision> {
    rollout_with(state, seat, consent_ok, rng, RolloutBudget::DEFAULT)
}

pub(crate) fn rollout_with(
    state: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
    budget: RolloutBudget,
) -> Option<Decision> {
    let first = determinize(state, rng);
    let mut ranked = heuristic::ranked(&first, seat, consent_ok, rng);
    let only_actions = matches!(state.waiting_for(), Waiting::Actions { player } if player == seat);
    if !only_actions || ranked.len() < 2 {
        let action = ranked.first()?.action.clone();
        return Some(Decision {
            action,
            annotation: None,
        });
    }
    ranked.truncate(budget.candidates);
    let horizon = state.turn_number + 1 + budget.extra_turns;
    let mut totals = vec![0.0; ranked.len()];
    for i in 0..budget.samples {
        let world = if i == 0 {
            first.clone()
        } else {
            determinize(state, rng)
        };
        // Common random numbers: every option sees the same world and the
        // same policy noise in this sample.
        let noise = rng.next_u64();
        for (total, option) in totals.iter_mut().zip(&ranked) {
            let mut sim = world.clone();
            if sim.apply_unplanned(seat, &option.action).is_err() {
                *total = f64::NEG_INFINITY;
                continue;
            }
            let mut sim_rng = GameRng::new(noise);
            simulate(&mut sim, horizon, budget.policy_beam, &mut sim_rng);
            *total += heuristic::evaluate(&sim);
        }
    }
    let n = budget.samples.max(1) as f64;
    let mut candidates: Vec<Scored> = ranked
        .into_iter()
        .zip(totals)
        .map(|(s, total)| Scored {
            action: s.action,
            score: total / n,
        })
        .collect();
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    let action = candidates[0].action.clone();
    Some(Decision {
        action,
        annotation: Some(Annotation {
            candidates,
            note: format!(
                "mean score over {} sampled decks, {} turns ahead",
                budget.samples,
                budget.extra_turns + 1
            ),
        }),
    })
}

/// Play every seat with the Heuristic until `horizon` turns have started or
/// the game ends. Runs on a determinized copy.
fn simulate(sim: &mut GameState, horizon: u32, beam: usize, rng: &mut GameRng) {
    let all = |_: PlayerId| true;
    for _ in 0..400 {
        if sim.outcome.is_some() || sim.turn_number >= horizon {
            return;
        }
        let seat = match sim.waiting_for() {
            Waiting::Finished { .. } => return,
            Waiting::Actions { player }
            | Waiting::Respond { player, .. }
            | Waiting::Discard { player }
            | Waiting::Forecast { player } => player,
            Waiting::Window { players, .. } => players[0],
        };
        let Some(choice) = heuristic::ranked_with(sim, seat, &all, rng, beam)
            .into_iter()
            .next()
        else {
            return;
        };
        if sim.apply_unplanned(seat, &choice.action).is_err() {
            return;
        }
    }
}

/// The Planner with a custom budget and weights, for tuning tools.
#[doc(hidden)]
pub fn decide_planner(
    state: &GameState,
    ctx: &BotContext,
    budget: PlannerBudget,
    weights: &planner_eval::Weights,
) -> Option<Decision> {
    let mut rng = GameRng::new(planner_seed(state, ctx));
    let consent_ok = |p: PlayerId| ctx.bot_seats.get(p).copied().unwrap_or(false);
    planner::decide(state, ctx.seat, &consent_ok, &mut rng, budget, weights)
}

/// Play a whole game with one strategy per seat. Used by tests, the WASM
/// simulator and benchmarks. Stops after `max_actions` actions.
pub fn play_game(config: GameConfig, strategies: &[Strategy], max_actions: usize) -> Game {
    let mut game = Game::new(config).expect("valid config");
    let bots = vec![true; strategies.len()];
    for _ in 0..max_actions {
        let Some(seat) = seat_to_act(game.state(), &bots) else {
            break;
        };
        let ctx = BotContext {
            seat,
            strategy: strategies[seat],
            action_idx: game.revision(),
            bot_seats: bots.clone(),
        };
        let Some(decision) = decide(game.state(), &ctx) else {
            break;
        };
        game.apply(seat, decision.action)
            .expect("bots only play legal actions");
    }
    game
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategy_seed_varies_with_every_input() {
        let base = strategy_seed(1, 2, 3);
        assert_ne!(base, strategy_seed(2, 2, 3));
        assert_ne!(base, strategy_seed(1, 3, 3));
        assert_ne!(base, strategy_seed(1, 2, 4));
        assert_eq!(base, strategy_seed(1, 2, 3));
    }

    #[test]
    fn ids_round_trip() {
        for s in Strategy::ALL {
            assert_eq!(Strategy::from_id(s.id()), Some(s));
            assert_eq!(
                serde_json::to_string(&s).unwrap(),
                format!("\"{}\"", s.id())
            );
        }
    }
}
