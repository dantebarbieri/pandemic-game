//! Sampling a full game state that a seat cannot tell apart from the real one.
//!
//! Bots receive the real [`GameState`] (the server and the browser both hold
//! it), but they may only use what their seat can see. Everything they read
//! goes through [`determinize`], which throws away the hidden parts (the order
//! of both decks, the engine RNG and the undo snapshots) and replaces them
//! with a random sample that is consistent with public information:
//!
//! * The *contents* of both draw piles are public: every card is either in a
//!   hand (hands are public), a discard pile, removed from the game, or still in
//!   its deck. Only their order is hidden, so a uniform shuffle of the real
//!   contents is a fair sample.
//! * Epidemic cards are not uniform: the deck was built from equal piles with
//!   one epidemic in each, larger piles on top. Pile boundaries follow from the
//!   config, and the `k`-th epidemic drawn always comes from pile `k`, so the
//!   sampler places one epidemic uniformly inside each pile whose epidemic is
//!   still in the deck.
//! * A seat that is ordering a Forecast already sees those cards in
//!   `state.forecast`, which is left as it is.
//!
//! Known limitation: after an epidemic the reshuffled discard pile sits on top
//! of the infection deck, which a careful player could remember. The sampler
//! does not track that (it would need the event history), so it treats the
//! infection deck as one uniformly shuffled pile.

use crate::plan::Plan;
use crate::rng::GameRng;
use crate::state::GameState;
use crate::types::{CityId, EventKind, PlayerCard};

/// A copy of `state` with every hidden ordering resampled from `rng`.
pub fn determinize(state: &GameState, rng: &mut GameRng) -> GameState {
    let mut world = state.clone();
    world.plan = Plan::default();
    world.rng = GameRng::new(rng.next_u64());
    // Sort first so the sample depends only on the contents, never on the
    // hidden order.
    world.infection_deck.sort_by_key(|c| c.0);
    rng.shuffle(&mut world.infection_deck);
    world.player_deck = sample_player_deck(state, rng);
    world
}

fn card_key(card: &PlayerCard) -> (u8, u8) {
    match card {
        PlayerCard::City(c) => (0, c.0),
        PlayerCard::Event(e) => (1, *e as u8),
        PlayerCard::Epidemic => (2, 0),
    }
}

/// Size (epidemic included) of each epidemic pile, top pile first.
pub(crate) fn pile_sizes(state: &GameState) -> Vec<usize> {
    let config = &state.config;
    let piles = config.difficulty.epidemics();
    let all = CityId::all().count() + EventKind::ALL.len();
    let dealt = config.players * config.policy.initial_hand(config.players);
    let cards = all.saturating_sub(dealt);
    let base = cards / piles;
    let extra = cards % piles;
    (0..piles)
        .map(|i| base + usize::from(i < extra) + 1)
        .collect()
}

fn sample_player_deck(state: &GameState, rng: &mut GameRng) -> Vec<PlayerCard> {
    let deck = &state.player_deck;
    let mut others: Vec<PlayerCard> = deck
        .iter()
        .copied()
        .filter(|c| *c != PlayerCard::Epidemic)
        .collect();
    others.sort_by_key(card_key);
    rng.shuffle(&mut others);
    let epidemics_left = deck.len() - others.len();

    let sizes = pile_sizes(state);
    let full: usize = sizes.iter().sum();
    let mut slots = vec![false; deck.len()];
    let mut placed = 0;
    if full >= deck.len() {
        let drawn = full - deck.len();
        let mut start = 0;
        for (k, size) in sizes.iter().enumerate() {
            let end = start + size;
            if k >= usize::from(state.epidemics_drawn) && end > drawn {
                let from = start.max(drawn);
                let pos = from + rng.below(end - from);
                slots[pos - drawn] = true;
                placed += 1;
            }
            start = end;
        }
    }
    if placed != epidemics_left {
        // The deck does not match the standard pile layout (should not happen);
        // fall back to placing the remaining epidemics uniformly.
        slots = vec![false; deck.len()];
        let mut positions: Vec<usize> = (0..deck.len()).collect();
        rng.shuffle(&mut positions);
        for p in positions.into_iter().take(epidemics_left) {
            slots[p] = true;
        }
    }
    let mut rest = others.into_iter();
    slots
        .into_iter()
        .map(|epidemic| {
            if epidemic {
                PlayerCard::Epidemic
            } else {
                rest.next().unwrap_or(PlayerCard::Epidemic)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Difficulty, GameConfig};

    fn sorted<T: std::fmt::Debug>(items: &[T]) -> Vec<String> {
        let mut v: Vec<String> = items.iter().map(|c| format!("{c:?}")).collect();
        v.sort();
        v
    }

    fn epidemics_per_pile(state: &GameState, deck: &[PlayerCard]) -> Vec<usize> {
        let mut start = 0;
        pile_sizes(state)
            .into_iter()
            .map(|size| {
                let n = deck[start..start + size]
                    .iter()
                    .filter(|c| **c == PlayerCard::Epidemic)
                    .count();
                start += size;
                n
            })
            .collect()
    }

    #[test]
    fn pile_layout_matches_setup() {
        for players in 2..=6 {
            for difficulty in [
                Difficulty::Introductory,
                Difficulty::Standard,
                Difficulty::Heroic,
            ] {
                let (state, _) = GameState::new(GameConfig::new(players, difficulty, 99)).unwrap();
                let sizes = pile_sizes(&state);
                assert_eq!(sizes.iter().sum::<usize>(), state.player_deck.len());
                assert!(
                    epidemics_per_pile(&state, &state.player_deck)
                        .iter()
                        .all(|n| *n == 1)
                );
            }
        }
    }

    #[test]
    fn samples_keep_contents_and_pile_structure() {
        let (state, _) = GameState::new(GameConfig::new(3, Difficulty::Heroic, 5)).unwrap();
        let mut rng = GameRng::new(1);
        for _ in 0..50 {
            let world = determinize(&state, &mut rng);
            assert_eq!(sorted(&world.player_deck), sorted(&state.player_deck));
            assert!(
                epidemics_per_pile(&state, &world.player_deck)
                    .iter()
                    .all(|n| *n == 1)
            );
            assert_eq!(sorted(&world.infection_deck), sorted(&state.infection_deck));
            assert!(world.plan.is_empty());
        }
    }
}
