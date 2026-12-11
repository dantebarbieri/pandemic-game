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

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use crate::action::{MoveKind, PlayerAction, Waiting};
use crate::rng::GameRng;
use crate::state::GameState;
use crate::types::{CityId, PlayerCard, PlayerId};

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
    let run = current_run(state, seat);
    let plans = turn_plans(&first, seat, run, consent_ok, rng, budget, weights);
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
///
/// Plans grow one step at a time, where a step is a single action, ending the
/// turn early, or a whole shortest route (drives and shuttle flights) to a
/// city that matters. A plan whose position another plan already reached with
/// more actions to spare is dropped, so no plan wanders: the spare actions go
/// to treating, sharing or building along the way, or the turn ends early.
/// Equal plans are ranked by how few actions they spend.
fn turn_plans(
    world: &GameState,
    seat: PlayerId,
    run: Run,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
    budget: PlannerBudget,
    weights: &Weights,
) -> Vec<Vec<PlayerAction>> {
    struct Node {
        state: GameState,
        actions: Vec<PlayerAction>,
        /// The evaluation; `rank` adds the tie-breaking jitter.
        value: f64,
        rank: f64,
        /// Every action so far is a ground move continuing `run`.
        on_run: bool,
    }
    let in_turn = |s: &GameState| {
        s.outcome.is_none()
            && s.actions_left > 0
            && matches!(s.waiting_for(), Waiting::Actions { player } if player == seat)
    };
    let mut jitter = || (rng.next_u64() % 1000) as f64 / 4000.0;
    let turn_actions = usize::from(world.actions_left);
    // Level = steps taken: at least one more than the parent, and at least
    // the actions spent (a route spends several). Free actions such as events
    // still take a level, so the search ends.
    let max_level = turn_actions + 3;
    let mut levels: Vec<Vec<Node>> = vec![Vec::new()];
    levels[0].push(Node {
        state: world.clone(),
        actions: Vec::new(),
        value: 0.0,
        rank: 0.0,
        on_run: true,
    });
    // Ground moves that continue this turn's route must keep it a shortest
    // route, even across decisions: no detours and no doubling back.
    let run_dist = (run.moves == 0
        || ground_distances(world, run.start, usize::MAX)[world.players[seat].location.index()]
            == run.moves)
        .then(|| ground_distances(world, run.start, usize::MAX));
    let mut seen = Positions::default();
    let mut done: Vec<Node> = Vec::new();
    let mut depth = 0;
    while depth < levels.len() && depth <= max_level {
        let mut open = std::mem::take(&mut levels[depth]);
        open.sort_by(|a, b| b.rank.total_cmp(&a.rank));
        let mut frontier: Vec<Node> = Vec::new();
        for node in open {
            if frontier.len() == budget.beam {
                break;
            }
            if frontier.iter().any(|k| k.state == node.state) || seen.beaten(&node.state) {
                continue;
            }
            frontier.push(node);
        }
        for node in frontier {
            let mut steps: Vec<Vec<PlayerAction>> =
                heuristic::action_candidates(&node.state, seat, consent_ok)
                    .into_iter()
                    .map(|a| vec![a])
                    .collect();
            steps.push(vec![PlayerAction::EndActions]);
            steps.extend(routes(&node.state, seat));
            let mut grew = false;
            for step_actions in steps {
                let mut state = node.state.clone();
                if !play_plan(&mut state, seat, &step_actions, weights) {
                    continue;
                }
                let on_run = node.on_run && step_actions.iter().all(|a| is_ground(a, seat));
                if on_run && let Some(dist) = &run_dist {
                    let moves = run.moves + node.actions.len() + step_actions.len();
                    if dist[state.players[seat].location.index()] != moves {
                        continue;
                    }
                }
                grew = true;
                let mut actions = node.actions.clone();
                actions.extend(step_actions);
                // A plan that spends every action ends the turn too, so it is
                // judged after the draw and infection like one that ends early.
                if state.outcome.is_none()
                    && state.actions_left == 0
                    && matches!(state.waiting_for(), Waiting::Actions { player } if player == seat)
                {
                    match step(&state, seat, &PlayerAction::EndActions, weights) {
                        Some(next) => state = next,
                        None => continue,
                    }
                    actions.push(PlayerAction::EndActions);
                }
                let value = evaluate(&state, weights);
                let child = Node {
                    on_run,
                    rank: value + jitter(),
                    value,
                    state,
                    actions,
                };
                if in_turn(&child.state) {
                    seen.record(&child.state);
                    let used = turn_actions.saturating_sub(usize::from(child.state.actions_left));
                    let at = (depth + 1).max(used);
                    if levels.len() <= at {
                        levels.resize_with(at + 1, Vec::new);
                    }
                    levels[at].push(child);
                } else {
                    done.push(child);
                }
            }
            // A turn the search could not finish still counts as a plan.
            if !grew && depth > 0 {
                done.push(node);
            }
        }
        depth += 1;
    }
    // Plans cut off by the level cap also count.
    done.extend(levels.into_iter().skip(depth).flatten());
    done.sort_by(|a, b| {
        b.value
            .total_cmp(&a.value)
            .then(a.actions.len().cmp(&b.actions.len()))
    });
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

/// Positions reached inside the turn, to drop plans that reach one with fewer
/// actions left than another plan did.
#[derive(Default)]
struct Positions(HashMap<u64, Vec<GameState>>);

impl Positions {
    fn key(s: &GameState) -> u64 {
        let mut h = DefaultHasher::new();
        for c in &s.cities {
            c.cubes.hash(&mut h);
            c.station.hash(&mut h);
        }
        for p in &s.players {
            p.location.hash(&mut h);
            p.hand.hash(&mut h);
            p.stored_event.hash(&mut h);
        }
        s.ops_move_used.hash(&mut h);
        s.supply.hash(&mut h);
        s.outbreaks.hash(&mut h);
        s.player_discard.len().hash(&mut h);
        s.pending.is_some().hash(&mut h);
        h.finish()
    }

    /// Equal apart from the actions left, and `other` has more of them.
    fn beats(other: &GameState, s: &GameState) -> bool {
        if other.actions_left <= s.actions_left {
            return false;
        }
        let mut other = other.clone();
        other.actions_left = s.actions_left;
        other == *s
    }

    fn beaten(&self, s: &GameState) -> bool {
        self.0
            .get(&Self::key(s))
            .is_some_and(|v| v.iter().any(|o| Self::beats(o, s)))
    }

    fn record(&mut self, s: &GameState) {
        let v = self.0.entry(Self::key(s)).or_default();
        if !v
            .iter()
            .any(|o| o.actions_left >= s.actions_left && Self::beats_or_eq(o, s))
        {
            v.push(s.clone());
        }
    }

    fn beats_or_eq(other: &GameState, s: &GameState) -> bool {
        other == s || Self::beats(other, s)
    }
}

/// The pawn's route so far this turn: where its latest unbroken run of ground
/// moves began, and how many moves it took.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub start: CityId,
    pub moves: usize,
}

/// A drive or shuttle flight of the seat's own pawn.
fn is_ground(action: &PlayerAction, seat: PlayerId) -> bool {
    matches!(
        action,
        PlayerAction::Move { target, mv: MoveKind::Drive { .. } | MoveKind::Shuttle { .. } }
            if *target == seat
    )
}

/// Read the current run from the undoable history of this action phase.
pub(crate) fn current_run(state: &GameState, seat: PlayerId) -> Run {
    let mut run = Run {
        start: state.players[seat].location,
        moves: 0,
    };
    if state.turn != seat {
        return run;
    }
    for step in state.plan.snapshots.iter().rev() {
        if step.actor != seat || !is_ground(&step.action, seat) {
            break;
        }
        run.start = step.before.players[seat].location;
        run.moves += 1;
    }
    run
}

/// Ground distance from `start` to every city, by drive and shuttle flight.
fn ground_distances(s: &GameState, start: CityId, reach: usize) -> Vec<usize> {
    ground_search(s, start, reach).0
}

fn ground_search(s: &GameState, start: CityId, reach: usize) -> (Vec<usize>, Vec<Option<CityId>>) {
    let n = s.cities.len();
    let mut prev: Vec<Option<CityId>> = vec![None; n];
    let mut dist: Vec<usize> = vec![usize::MAX; n];
    dist[start.index()] = 0;
    let stations: Vec<CityId> = CityId::all().filter(|c| s.has_station(*c)).collect();
    let mut queue = VecDeque::from([start]);
    while let Some(c) = queue.pop_front() {
        let d = dist[c.index()];
        if d == reach {
            continue;
        }
        let shuttles: &[CityId] = if s.has_station(c) { &stations } else { &[] };
        for &next in c.neighbors().iter().chain(shuttles) {
            if dist[next.index()] == usize::MAX {
                dist[next.index()] = d + 1;
                prev[next.index()] = Some(c);
                queue.push_back(next);
            }
        }
    }
    (dist, prev)
}

/// Shortest routes by drive and shuttle flight, two or more actions long and
/// within the actions left, to every city worth reaching: one with cubes, a
/// research station, a teammate, or a city whose card the seat holds (to
/// charter from). Single moves and card flights are ordinary candidates.
pub(crate) fn routes(s: &GameState, seat: PlayerId) -> Vec<Vec<PlayerAction>> {
    let me = &s.players[seat];
    let start = me.location;
    let reach = usize::from(s.actions_left);
    if reach < 2 {
        return Vec::new();
    }
    let (dist, prev) = ground_search(s, start, reach);
    let wanted = |c: CityId| {
        s.cities[c.index()].cubes.iter().any(|n| *n > 0)
            || s.has_station(c)
            || s.players
                .iter()
                .enumerate()
                .any(|(i, p)| i != seat && p.location == c)
            || me.hand.contains(&PlayerCard::City(c))
    };
    let mut out = Vec::new();
    for dest in CityId::all() {
        let d = dist[dest.index()];
        if d < 2 || d == usize::MAX || !wanted(dest) {
            continue;
        }
        let mut path = Vec::with_capacity(d);
        let mut at = dest;
        while let Some(from) = prev[at.index()] {
            let mv = if from.is_adjacent(at) {
                MoveKind::Drive { to: at }
            } else {
                MoveKind::Shuttle { to: at }
            };
            path.push(PlayerAction::Move { target: seat, mv });
            at = from;
        }
        path.reverse();
        out.push(path);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Color, Role};
    use crate::{Difficulty, Game, GameConfig};

    fn city(name: &str) -> CityId {
        CityId::all().find(|c| c.name() == name).unwrap()
    }

    /// A clean board: no cubes, empty hands, the other pawn far away, and the
    /// seat to act standing in `at` with four actions.
    fn clean_board(at: &str) -> (GameState, PlayerId) {
        let game = Game::new(GameConfig::new(2, Difficulty::Introductory, 7)).unwrap();
        let mut s = game.state().clone();
        let seat = s.turn;
        assert!(matches!(s.waiting_for(), Waiting::Actions { player } if player == seat));
        assert_eq!(s.actions_left, 4);
        for c in &mut s.cities {
            c.cubes = [0; 4];
        }
        s.supply = [24; 4];
        for (i, p) in s.players.iter_mut().enumerate() {
            p.hand.clear();
            p.role = if i == seat {
                Role::Scientist
            } else {
                Role::Researcher
            };
            p.location = city("Tokyo");
        }
        s.players[seat].location = city(at);
        (s, seat)
    }

    fn put_cubes(s: &mut GameState, at: &str, n: u8) {
        s.cities[city(at).index()].cubes[Color::Blue.index()] = n;
        s.supply[Color::Blue.index()] -= n;
    }

    /// Lets the Planner play `seat`'s whole action phase.
    fn play_turn(mut s: GameState, seat: PlayerId) -> Vec<PlayerAction> {
        let mut rng = GameRng::new(11);
        let mut played = Vec::new();
        while s.outcome.is_none()
            && matches!(s.waiting_for(), Waiting::Actions { player } if player == seat)
        {
            let d = decide(
                &s,
                seat,
                &|_| true,
                &mut rng,
                PlannerBudget::DEFAULT,
                &Weights::DEFAULT,
            )
            .unwrap();
            played.push(d.action.clone());
            s = step(&s, seat, &d.action, &Weights::DEFAULT).unwrap();
        }
        played
    }

    fn moves(played: &[PlayerAction]) -> usize {
        played
            .iter()
            .filter(|a| matches!(a, PlayerAction::Move { .. }))
            .count()
    }

    fn treats(played: &[PlayerAction]) -> usize {
        played
            .iter()
            .filter(|a| matches!(a, PlayerAction::Treat { .. }))
            .count()
    }

    #[test]
    fn treats_on_the_way_along_the_shortest_route() {
        // Atlanta -> Washington (one cube) -> New York (three cubes) is the
        // shortest route, two drives, which leaves two actions to treat.
        let (mut s, seat) = clean_board("Atlanta");
        put_cubes(&mut s, "Washington", 1);
        put_cubes(&mut s, "New York", 3);
        let played = play_turn(s, seat);
        assert_eq!(moves(&played), 2, "{played:?}");
        assert_eq!(treats(&played), 2, "{played:?}");
    }

    #[test]
    fn ends_the_turn_rather_than_spend_actions_for_nothing() {
        // With every weight zero no plan is better than another, and the
        // tie goes to the plan that spends the fewest actions.
        let (s, seat) = clean_board("Atlanta");
        let flat = Weights([0.0; super::super::planner_eval::N]);
        let mut rng = GameRng::new(3);
        let d = decide(&s, seat, &|_| true, &mut rng, PlannerBudget::DEFAULT, &flat).unwrap();
        assert_eq!(d.action, PlayerAction::EndActions);
    }

    #[test]
    fn routes_are_shortest_and_use_shuttles() {
        let (mut s, seat) = clean_board("Atlanta");
        put_cubes(&mut s, "Kolkata", 1);
        s.cities[city("Hong Kong").index()].station = true;
        let to_kolkata: Vec<_> = routes(&s, seat)
            .into_iter()
            .filter(|r| {
                matches!(r.last(), Some(PlayerAction::Move { mv: MoveKind::Drive { to }, .. }) if *to == city("Kolkata"))
            })
            .collect();
        // Shuttle to Hong Kong, then drive to Kolkata.
        assert_eq!(to_kolkata.len(), 1);
        assert_eq!(to_kolkata[0].len(), 2, "{:?}", to_kolkata[0]);
        assert!(matches!(
            to_kolkata[0][0],
            PlayerAction::Move {
                mv: MoveKind::Shuttle { .. },
                ..
            }
        ));
    }
}
