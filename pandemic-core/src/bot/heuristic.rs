//! The Heuristic bot: one-step lookahead over a hand-picked candidate set,
//! scored by a weighted evaluation of the whole board.

use std::sync::OnceLock;

use crate::action::{EventPlay, EventSource, MoveKind, Outcome, PlayerAction, Waiting, WindowKind};
use crate::rng::GameRng;
use crate::state::{GameState, HAND_LIMIT};
use crate::types::{CityId, Color, CureStatus, EventKind, PlayerCard, PlayerId, Role};

use super::Scored;

const CITY_COUNT: usize = crate::data::CITY_COUNT;

/// Shortest driving distance between every pair of cities.
fn distances() -> &'static Vec<[u8; CITY_COUNT]> {
    static TABLE: OnceLock<Vec<[u8; CITY_COUNT]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        CityId::all()
            .map(|from| {
                let mut dist = [u8::MAX; CITY_COUNT];
                dist[from.index()] = 0;
                let mut queue = std::collections::VecDeque::from([from]);
                while let Some(c) = queue.pop_front() {
                    let d = dist[c.index()];
                    for n in c.neighbors() {
                        if dist[n.index()] == u8::MAX {
                            dist[n.index()] = d + 1;
                            queue.push_back(*n);
                        }
                    }
                }
                dist
            })
            .collect()
    })
}

pub(crate) fn distance(a: CityId, b: CityId) -> u8 {
    distances()[a.index()][b.index()]
}

pub(crate) fn station_distance(s: &GameState, from: CityId) -> u8 {
    CityId::all()
        .filter(|c| s.has_station(*c))
        .map(|c| distance(from, c))
        .min()
        .unwrap_or(10)
}

fn cube_weight(cubes: u8) -> f64 {
    match cubes {
        0 => 0.0,
        1 => 5.0,
        2 => 18.0,
        _ => 70.0,
    }
}

/// Evaluation weights.
struct Weights {
    card: f64,
    ready: f64,
    ready_distance: f64,
    concentration: f64,
    share: f64,
    coverage: f64,
}

const W: Weights = Weights {
    card: 60.0,
    ready: 400.0,
    ready_distance: 60.0,
    concentration: 6.0,
    share: 12.0,
    coverage: 0.6,
};

/// How good the board is for the team. Higher is better. Reads only public
/// fields (no deck order), so it is safe on the real state.
pub(crate) fn evaluate(s: &GameState) -> f64 {
    match s.outcome {
        Some(Outcome::Won) => return 1_000_000.0,
        Some(Outcome::Lost { .. }) => return -1_000_000.0 + f64::from(s.turn_number) * 100.0,
        None => {}
    }
    let mut score = 0.0;
    for color in Color::ALL {
        match s.cure(color) {
            CureStatus::Uncured => {}
            CureStatus::Cured => score += 1500.0,
            CureStatus::Eradicated => score += 1800.0,
        }
        let supply = s.supply[color.index()];
        if supply < 8 {
            score -= f64::from(8 - supply).powi(2) * 12.0;
        }
    }
    score -= 150.0 * f64::from(s.outbreaks);
    if s.outbreaks >= 5 {
        score -= 300.0 * f64::from(s.outbreaks - 4);
    }

    let mut hot: Vec<(CityId, f64)> = Vec::new();
    for city in CityId::all() {
        let in_discard = s.infection_discard.contains(&city);
        for color in Color::ALL {
            let cubes = s.cubes_at(city, color);
            if cubes == 0 {
                continue;
            }
            let mut w = cube_weight(cubes);
            if s.cure(color).is_cured() {
                w *= 0.5;
            }
            if in_discard {
                // Safe until the next epidemic puts the discard back on top.
                w *= 0.8;
            }
            score -= w;
            if cubes >= 2 {
                hot.push((city, w));
            }
        }
    }

    for color in Color::ALL {
        if s.cure(color).is_cured() {
            continue;
        }
        let mut best = 0.0f64;
        let mut concentration = 0.0;
        for (p, _) in s.players.iter().enumerate() {
            let have = s.city_cards_of_color(p, color).len();
            let need = s.cards_for_cure(p);
            concentration += (have * have) as f64;
            let mut v = W.card * have.min(need) as f64;
            if have >= need {
                v += W.ready;
                v -= W.ready_distance * f64::from(station_distance(s, s.location(p)));
            }
            best = best.max(v);
        }
        score += best + W.concentration * concentration + W.share * share_prospect(s, color);
    }

    let stations = s.station_count();
    score += 60.0 * stations.min(4) as f64 + 15.0 * stations.saturating_sub(4) as f64;

    for player in &s.players {
        let events = player
            .hand
            .iter()
            .filter(|c| matches!(c, PlayerCard::Event(_)))
            .count()
            + usize::from(player.stored_event.is_some());
        score += 30.0 * events as f64;
        if player.hand.len() > HAND_LIMIT {
            score -= 50.0;
        }
    }
    // Every hot city wants a pawn nearby to deal with it.
    for (city, w) in hot {
        let near = s
            .players
            .iter()
            .map(|p| distance(p.location, city).min(8))
            .min()
            .unwrap_or(8);
        score -= W.coverage * w * f64::from(near) / 8.0;
    }
    score
}

/// How close the team is to a Share Knowledge that moves a `color` card to the
/// player collecting that color: 0 when nobody can meet soon, up to 6 when
/// the pair already stand on the right city.
pub(crate) fn share_prospect(s: &GameState, color: Color) -> f64 {
    let Some((collector, have)) = s
        .players
        .iter()
        .enumerate()
        .map(|(p, _)| (p, s.city_cards_of_color(p, color).len()))
        .max_by_key(|(p, n)| (*n, usize::MAX - p))
    else {
        return 0.0;
    };
    if have == 0 || have >= s.cards_for_cure(collector) {
        return 0.0;
    }
    let at = s.location(collector);
    let mut best = u8::MAX;
    for (giver, player) in s.players.iter().enumerate() {
        if giver == collector {
            continue;
        }
        for card in s.city_cards_of_color(giver, color) {
            let cost = if player.role == Role::Researcher {
                distance(at, player.location)
            } else {
                distance(at, card).saturating_add(distance(player.location, card))
            };
            best = best.min(cost);
        }
    }
    f64::from(6u8.saturating_sub(best))
}

/// Probability that at least one of `risky` cards is among the next `draws`
/// cards of a uniformly shuffled deck of `deck` cards.
fn hit_chance(deck: usize, risky: usize, draws: usize) -> f64 {
    if deck == 0 || risky == 0 {
        return 0.0;
    }
    let mut miss = 1.0;
    for i in 0..draws.min(deck) {
        if deck - i <= risky {
            return 1.0;
        }
        miss *= (deck - risky - i) as f64 / (deck - i) as f64;
    }
    1.0 - miss
}

fn danger(s: &GameState, city: CityId) -> u8 {
    let color = city.color();
    if s.cure(color) == CureStatus::Eradicated {
        0
    } else {
        s.cubes_at(city, color)
    }
}

/// Infection cards whose draw would cause an outbreak.
fn outbreak_cards(s: &GameState) -> usize {
    s.infection_deck
        .iter()
        .filter(|c| danger(s, **c) >= 3 && !s.is_quarantined(**c))
        .count()
}

fn event_source(s: &GameState, seat: PlayerId, kind: EventKind) -> Option<EventSource> {
    if s.players[seat].hand.contains(&PlayerCard::Event(kind)) {
        Some(EventSource::Hand)
    } else if s.players[seat].stored_event == Some(kind) {
        Some(EventSource::Stored)
    } else {
        None
    }
}

fn play(s: &GameState, seat: PlayerId, play: EventPlay) -> Option<PlayerAction> {
    event_source(s, seat, play.kind()).map(|source| PlayerAction::PlayEvent { play, source })
}

/// Cities worth flying to.
fn targets(s: &GameState) -> Vec<CityId> {
    CityId::all()
        .filter(|c| Color::ALL.iter().any(|col| s.cubes_at(*c, *col) >= 2))
        .collect()
}

/// Everything the Heuristic considers for `seat` during its own action phase.
pub(crate) fn action_candidates(
    s: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
) -> Vec<PlayerAction> {
    let mut out = Vec::new();
    let me = &s.players[seat];
    let here = me.location;
    let cards: Vec<CityId> = me
        .hand
        .iter()
        .filter_map(|c| match c {
            PlayerCard::City(id) => Some(*id),
            _ => None,
        })
        .collect();
    let mv = |mv| PlayerAction::Move { target: seat, mv };
    for n in here.neighbors() {
        out.push(mv(MoveKind::Drive { to: *n }));
    }
    for c in CityId::all().filter(|c| s.has_station(*c) && *c != here) {
        out.push(mv(MoveKind::Shuttle { to: c }));
    }
    for c in &cards {
        out.push(mv(MoveKind::Direct { to: *c }));
    }
    let hot = targets(s);
    let mut far: Vec<CityId> = hot.clone();
    far.extend(CityId::all().filter(|c| s.has_station(*c)));
    if cards.contains(&here) {
        for c in &far {
            out.push(mv(MoveKind::Charter { to: *c }));
        }
    }
    if me.role == Role::OperationsExpert
        && s.has_station(here)
        && !s.ops_move_used
        && let Some(discard) = least_useful_card(s, seat)
    {
        for c in &far {
            out.push(mv(MoveKind::OpsExpert { to: *c, discard }));
        }
    }
    if me.role == Role::Dispatcher {
        for p in &s.players {
            out.push(mv(MoveKind::Join { to: p.location }));
        }
    }
    if s.station_count() < crate::state::MAX_STATIONS {
        out.push(PlayerAction::BuildStation { remove_from: None });
    } else {
        for c in CityId::all().filter(|c| s.has_station(*c)) {
            out.push(PlayerAction::BuildStation {
                remove_from: Some(c),
            });
        }
    }
    for color in Color::ALL {
        if s.cubes_at(here, color) > 0 {
            out.push(PlayerAction::Treat { color });
        }
    }
    for (other, p) in s.players.iter().enumerate() {
        if other == seat || p.location != here || !consent_ok(other) {
            continue;
        }
        for c in &cards {
            out.push(PlayerAction::ShareKnowledge {
                giver: seat,
                receiver: other,
                city: *c,
            });
        }
        for card in &p.hand {
            if let PlayerCard::City(c) = card {
                out.push(PlayerAction::ShareKnowledge {
                    giver: other,
                    receiver: seat,
                    city: *c,
                });
            }
        }
    }
    for color in Color::ALL {
        let mut of_color = s.city_cards_of_color(seat, color);
        let need = s.cards_for_cure(seat);
        if of_color.len() >= need {
            of_color.truncate(need);
            out.push(PlayerAction::DiscoverCure {
                color,
                cards: of_color,
            });
        }
    }
    if me.role == Role::ContingencyPlanner && me.stored_event.is_none() {
        for card in &s.player_discard {
            if let PlayerCard::Event(event) = card {
                out.push(PlayerAction::TakeEvent { event: *event });
            }
        }
    }
    if !s.has_station(here)
        && s.station_count() < crate::state::MAX_STATIONS
        && let Some(a) = play(
            s,
            seat,
            EventPlay::GovernmentGrant {
                to: here,
                remove_from: None,
            },
        )
    {
        out.push(a);
    }
    for c in hot {
        if let Some(a) = play(
            s,
            seat,
            EventPlay::Airlift {
                target: seat,
                to: c,
            },
        ) {
            out.push(a);
        }
    }
    out.retain(|a| s.check(seat, a).is_ok());
    out
}

/// The city card whose loss hurts least: from the color this seat holds fewest of.
fn least_useful_card(s: &GameState, seat: PlayerId) -> Option<CityId> {
    s.players[seat]
        .hand
        .iter()
        .filter_map(|c| match c {
            PlayerCard::City(id) => Some(*id),
            _ => None,
        })
        .min_by_key(|c| {
            let color = c.color();
            let cured = u8::from(s.cure(color).is_cured());
            // Cured colors are worthless for cures, so drop those first.
            (1 - cured, s.city_cards_of_color(seat, color).len())
        })
}

/// Score each candidate by applying it to a copy of `world` and evaluating.
fn score_candidates(
    world: &GameState,
    seat: PlayerId,
    candidates: Vec<PlayerAction>,
    rng: &mut GameRng,
) -> Vec<Scored> {
    let mut out: Vec<Scored> = candidates
        .into_iter()
        .filter_map(|action| {
            let mut next = world.clone();
            next.apply_unplanned(seat, &action).ok()?;
            // Ties are broken by a tiny bit of noise from the strategy RNG.
            let jitter = (rng.next_u64() % 1000) as f64 / 4000.0;
            Some(Scored {
                score: evaluate(&next) + jitter,
                action,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// How many partial turns the planner keeps at each depth.
const BEAM_WIDTH: usize = 8;

/// Rank `seat`'s next action by the best position reachable with the rest of
/// its actions this turn (a beam search that never looks past `EndActions`, so
/// no card is drawn).
fn plan_turn(
    world: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
    beam: usize,
) -> Vec<Scored> {
    struct Node {
        state: GameState,
        first: usize,
        score: f64,
    }
    let in_turn = |s: &GameState| {
        s.outcome.is_none()
            && s.actions_left > 0
            && matches!(s.waiting_for(), Waiting::Actions { player } if player == seat)
    };
    let step = |s: &GameState, action: &PlayerAction| -> Option<GameState> {
        let mut next = s.clone();
        next.apply_unplanned(seat, action).ok()?;
        // A bot partner agrees to Share Knowledge straight away.
        if let Waiting::Respond { player, .. } = next.waiting_for() {
            next.apply_unplanned(player, &PlayerAction::Approve).ok()?;
        }
        Some(next)
    };
    let mut jitter = || (rng.next_u64() % 1000) as f64 / 4000.0;

    let firsts = action_candidates(world, seat, consent_ok);
    let mut best = vec![f64::NEG_INFINITY; firsts.len()];
    let mut frontier = Vec::new();
    for (i, action) in firsts.iter().enumerate() {
        if let Some(state) = step(world, action) {
            let score = evaluate(&state) + jitter();
            best[i] = score;
            frontier.push(Node {
                state,
                first: i,
                score,
            });
        }
    }
    let depth = usize::from(world.actions_left) + 1;
    for _ in 1..depth {
        frontier.retain(|n| in_turn(&n.state));
        frontier.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut kept: Vec<Node> = Vec::new();
        for node in frontier {
            if kept.len() == beam {
                break;
            }
            if !kept.iter().any(|k| k.state == node.state) {
                kept.push(node);
            }
        }
        if kept.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for node in &kept {
            for action in action_candidates(&node.state, seat, consent_ok) {
                if let Some(state) = step(&node.state, &action) {
                    let score = evaluate(&state) + jitter();
                    best[node.first] = best[node.first].max(score);
                    next.push(Node {
                        state,
                        first: node.first,
                        score,
                    });
                }
            }
        }
        frontier = next;
    }
    let mut out: Vec<Scored> = firsts
        .into_iter()
        .zip(best)
        .filter(|(_, s)| s.is_finite())
        .map(|(action, score)| Scored { action, score })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// A ranked list of the Heuristic's options for `seat` in `world` (already a
/// sample of what the seat may know). The first entry is its choice. Returns an
/// empty list when the seat has nothing to do.
pub(crate) fn ranked(
    world: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
) -> Vec<Scored> {
    ranked_with(world, seat, consent_ok, rng, BEAM_WIDTH)
}

/// [`ranked`] with a given turn-planner beam width.
pub(crate) fn ranked_with(
    world: &GameState,
    seat: PlayerId,
    consent_ok: &dyn Fn(PlayerId) -> bool,
    rng: &mut GameRng,
    beam: usize,
) -> Vec<Scored> {
    let only = |action: PlayerAction| vec![Scored { score: 0.0, action }];
    match world.waiting_for() {
        Waiting::Finished { .. } => Vec::new(),
        Waiting::Forecast { player } if player == seat => {
            let Some(f) = &world.forecast else {
                return Vec::new();
            };
            let mut order = f.cards.clone();
            // Least dangerous on top, so the next draws hit quiet cities.
            order.sort_by_key(|c| (danger(world, *c), c.0));
            only(PlayerAction::ForecastOrder { order })
        }
        Waiting::Respond { player, .. } if player == seat => only(PlayerAction::Approve),
        Waiting::Discard { player } if player == seat => {
            let mut seen = Vec::new();
            let candidates: Vec<PlayerAction> = world.players[seat]
                .hand
                .iter()
                .filter(|c| {
                    let fresh = !seen.contains(*c);
                    seen.push(**c);
                    fresh
                })
                .map(|card| PlayerAction::Discard { card: *card })
                .collect();
            score_candidates(world, seat, candidates, rng)
        }
        Waiting::Window { kind, players } if players.contains(&seat) => {
            window_choice(world, seat, kind)
                .map(only)
                .unwrap_or_else(|| only(PlayerAction::PassWindow))
        }
        Waiting::Actions { player } if player == seat => {
            if world.victory_pending() || world.actions_left == 0 {
                return only(PlayerAction::EndActions);
            }
            let ranked = plan_turn(world, seat, consent_ok, rng, beam);
            if ranked.is_empty() {
                only(PlayerAction::EndActions)
            } else {
                ranked
            }
        }
        _ => Vec::new(),
    }
}

/// Which event, if any, to play in an event window.
fn window_choice(s: &GameState, seat: PlayerId, kind: WindowKind) -> Option<PlayerAction> {
    let worst_discard = s
        .infection_discard
        .iter()
        .copied()
        .max_by_key(|c| (danger(s, *c), c.0));
    if let Some(city) = worst_discard {
        let threshold = if kind == WindowKind::EpidemicIntensify {
            2
        } else {
            3
        };
        if danger(s, city) >= threshold
            && let Some(a) = play(s, seat, EventPlay::ResilientPopulation { city })
        {
            return Some(a);
        }
    }
    if kind != WindowKind::BeforeInfect {
        return None;
    }
    let risk = hit_chance(
        s.infection_deck.len(),
        outbreak_cards(s),
        usize::from(s.infection_rate()),
    );
    if risk >= 0.5
        && let Some(a) = play(s, seat, EventPlay::OneQuietNight)
    {
        return Some(a);
    }
    if risk >= 0.3
        && let Some(a) = play(s, seat, EventPlay::Forecast)
    {
        return Some(a);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_symmetric_and_connected() {
        for a in CityId::all() {
            for b in CityId::all() {
                assert_eq!(distance(a, b), distance(b, a));
                assert!(distance(a, b) < 20);
            }
        }
    }

    #[test]
    fn hit_chance_is_a_probability() {
        assert_eq!(hit_chance(10, 0, 3), 0.0);
        assert_eq!(hit_chance(10, 10, 1), 1.0);
        let p = hit_chance(20, 2, 2);
        assert!(p > 0.18 && p < 0.2, "{p}");
    }
}
