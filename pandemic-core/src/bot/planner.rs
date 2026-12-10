//! The Planner bot: plans whole turns, then tests the best few plans against
//! many sampled decks before committing to one.
//!
//! 1. A beam search over the seat's own actions builds complete turn plans
//!    (every action of the turn), ranked by the board evaluation.
//! 2. The best few distinct plans are each played on the same sampled worlds
//!    (see [`determinize`]): the plan, the draw and infection steps that follow
//!    it, and the next players' turns played by a greedy policy. Each world is
//!    then scored, so a plan that leaves a likely outbreak behind is punished
//!    by the samples where it happens.
//! 3. The bot plays the first action of the plan with the best mean score. It
//!    plans again on every action, so it adapts as soon as anything changes.

use crate::action::{PlayerAction, Waiting};
use crate::rng::GameRng;
use crate::state::GameState;
use crate::types::{PlayerCard, PlayerId};

use super::planner_eval::{Weights, evaluate};
use super::{Annotation, Decision, Scored, determinize, heuristic, simulate};

/// Search parameters. The defaults keep a decision well under a second on one
/// core in a release build (see `pandemic-core/tests/bots.rs`).
#[derive(Clone, Copy, Debug)]
pub struct PlannerBudget {
    /// Partial turns kept at each depth of the turn search.
    pub beam: usize,
    /// Complete turn plans tested on sampled worlds.
    pub plans: usize,
    /// Sampled worlds per plan.
    pub samples: usize,
    /// Turns of other players simulated after this one.
    pub extra_turns: u32,
    /// Beam width of the greedy policy that plays the simulated turns.
    pub policy_beam: usize,
}

impl PlannerBudget {
    pub const DEFAULT: PlannerBudget = PlannerBudget {
        beam: 8,
        plans: 6,
        samples: 12,
        extra_turns: 1,
        policy_beam: 1,
    };
}

pub(crate) fn decide(
    state: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
    budget: PlannerBudget,
    weights: &Weights,
) -> Option<Decision> {
    let first = determinize(state, rng);
    if let Waiting::Discard { player } = state.waiting_for()
        && player == seat
    {
        let card = best_discard(&first, seat, weights)?;
        return Some(Decision {
            action: PlayerAction::Discard { card },
            annotation: None,
        });
    }
    let own_actions = matches!(state.waiting_for(), Waiting::Actions { player } if player == seat);
    if !own_actions || state.victory_pending() || state.actions_left == 0 {
        let action = heuristic::ranked(&first, seat, consent_ok, rng)
            .into_iter()
            .next()?
            .action;
        return Some(Decision {
            action,
            annotation: None,
        });
    }
    let plans = turn_plans(&first, seat, consent_ok, rng, budget, weights);
    if plans.is_empty() {
        return Some(Decision {
            action: PlayerAction::EndActions,
            annotation: None,
        });
    }
    if plans.len() == 1 {
        return Some(Decision {
            action: plans[0][0].clone(),
            annotation: None,
        });
    }
    let horizon = state.turn_number + 1 + budget.extra_turns;
    let mut totals = vec![0.0; plans.len()];
    for i in 0..budget.samples {
        let world = if i == 0 {
            first.clone()
        } else {
            determinize(state, rng)
        };
        // Common random numbers: every plan meets the same world and the same
        // policy noise in this sample.
        let noise = rng.next_u64();
        for (total, plan) in totals.iter_mut().zip(&plans) {
            let mut sim = world.clone();
            if !play_plan(&mut sim, seat, plan, weights) {
                *total = f64::NEG_INFINITY;
                continue;
            }
            if sim.outcome.is_none()
                && matches!(sim.waiting_for(), Waiting::Actions { player } if player == seat)
                && sim
                    .apply_unplanned(seat, &PlayerAction::EndActions)
                    .is_err()
            {
                *total = f64::NEG_INFINITY;
                continue;
            }
            let mut sim_rng = GameRng::new(noise);
            simulate(&mut sim, horizon, budget.policy_beam, &mut sim_rng);
            *total += evaluate(&sim, weights);
        }
    }
    let n = budget.samples.max(1) as f64;
    let mut scored: Vec<(f64, &Vec<PlayerAction>)> = totals
        .into_iter()
        .map(|t| t / n)
        .zip(&plans)
        .filter(|(s, _)| s.is_finite())
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let action = scored.first()?.1[0].clone();
    let mut candidates: Vec<Scored> = Vec::new();
    for (score, plan) in &scored {
        if !candidates.iter().any(|c| c.action == plan[0]) {
            candidates.push(Scored {
                action: plan[0].clone(),
                score: *score,
            });
        }
    }
    let best_plan = scored[0]
        .1
        .iter()
        .map(|a| format!("{a:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(Decision {
        action,
        annotation: Some(Annotation {
            candidates,
            note: format!(
                "best of {} whole-turn plans over {} sampled decks, {} turns ahead; plan: {}",
                scored.len(),
                budget.samples,
                budget.extra_turns + 1,
                best_plan
            ),
        }),
    })
}

/// Apply `action` for `seat`, then settle anything it triggers that a bot team
/// would settle at once: a partner approves a request, and a player over the
/// hand limit discards the card the evaluation misses least.
fn step(
    s: &GameState,
    seat: PlayerId,
    action: &PlayerAction,
    weights: &Weights,
) -> Option<GameState> {
    let mut next = s.clone();
    next.apply_unplanned(seat, action).ok()?;
    for _ in 0..4 {
        match next.waiting_for() {
            Waiting::Respond { player, .. } => {
                next.apply_unplanned(player, &PlayerAction::Approve).ok()?;
            }
            Waiting::Discard { player } => {
                let card = best_discard(&next, player, weights)?;
                next.apply_unplanned(player, &PlayerAction::Discard { card })
                    .ok()?;
            }
            _ => break,
        }
    }
    Some(next)
}

fn best_discard(s: &GameState, player: PlayerId, weights: &Weights) -> Option<PlayerCard> {
    let mut best: Option<(f64, PlayerCard)> = None;
    for card in &s.players[player].hand {
        if best.is_some_and(|(_, c)| c == *card) {
            continue;
        }
        let mut next = s.clone();
        if next
            .apply_unplanned(player, &PlayerAction::Discard { card: *card })
            .is_err()
        {
            continue;
        }
        let v = evaluate(&next, weights);
        if best.is_none_or(|(b, _)| v > b) {
            best = Some((v, *card));
        }
    }
    best.map(|(_, c)| c)
}

/// Replay a plan on a sampled world. False if it stops being legal.
fn play_plan(
    sim: &mut GameState,
    seat: PlayerId,
    plan: &[PlayerAction],
    weights: &Weights,
) -> bool {
    for action in plan {
        match step(sim, seat, action, weights) {
            Some(next) => *sim = next,
            None => return false,
        }
    }
    true
}

/// The best distinct complete plans for the rest of `seat`'s turn.
fn turn_plans(
    world: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
    budget: PlannerBudget,
    weights: &Weights,
) -> Vec<Vec<PlayerAction>> {
    struct Node {
        state: GameState,
        actions: Vec<PlayerAction>,
        score: f64,
    }
    let in_turn = |s: &GameState| {
        s.outcome.is_none()
            && s.actions_left > 0
            && matches!(s.waiting_for(), Waiting::Actions { player } if player == seat)
    };
    let mut jitter = || (rng.next_u64() % 1000) as f64 / 4000.0;
    let mut frontier = vec![Node {
        state: world.clone(),
        actions: Vec::new(),
        score: 0.0,
    }];
    let mut done: Vec<Node> = Vec::new();
    for _ in 0..=usize::from(world.actions_left) {
        let mut children = Vec::new();
        for node in &frontier {
            for action in heuristic::action_candidates(&node.state, seat, consent_ok) {
                if let Some(state) = step(&node.state, seat, &action, weights) {
                    let score = evaluate(&state, weights) + jitter();
                    let mut actions = node.actions.clone();
                    actions.push(action);
                    children.push(Node {
                        state,
                        actions,
                        score,
                    });
                }
            }
        }
        let (open, closed): (Vec<Node>, Vec<Node>) =
            children.into_iter().partition(|n| in_turn(&n.state));
        done.extend(closed);
        let mut open = open;
        open.sort_by(|a, b| b.score.total_cmp(&a.score));
        frontier.clear();
        for node in open {
            if frontier.len() == budget.beam {
                break;
            }
            if !frontier.iter().any(|k| k.state == node.state) {
                frontier.push(node);
            }
        }
        if frontier.is_empty() {
            break;
        }
    }
    // A turn the search could not finish still counts as a plan.
    done.extend(frontier);
    done.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Node> = Vec::new();
    for node in done {
        if kept.len() == budget.plans {
            break;
        }
        if !kept.iter().any(|k| k.state == node.state) {
            kept.push(node);
        }
    }
    kept.into_iter().map(|n| n.actions).collect()
}
