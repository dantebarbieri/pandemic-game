//! The Planner's board evaluation. Like the Heuristic's, it reads only public
//! fields, but it also weighs how likely each infected city is to be drawn
//! soon (with the chance of an epidemic in the next draw) and how close the
//! team is to each cure.

use crate::action::Outcome;
use crate::state::{GameState, HAND_LIMIT};
use crate::types::{CityId, Color, CureStatus, PlayerCard};

use super::determinize::pile_sizes;
use super::heuristic::{distance, share_prospect, station_distance};

/// Number of weights.
pub const N: usize = 22;

/// Names of the weights, for tuning tools.
pub const NAMES: [&str; N] = [
    "cure",
    "eradicate",
    "outbreak",
    "outbreak_late",
    "supply",
    "cube1",
    "cube2",
    "cube3",
    "cured_cube",
    "risk",
    "coverage",
    "card",
    "ready",
    "ready_distance",
    "concentration",
    "share",
    "team_cards",
    "station",
    "station_extra",
    "event",
    "over_limit",
    "near_station",
];

/// Evaluation weights, indexed as in [`NAMES`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weights(pub [f64; N]);

impl Weights {
    pub const DEFAULT: Weights = Weights([
        2100.0, // cure
        150.0,  // eradicate
        150.0,  // outbreak
        300.0,  // outbreak_late
        8.4,    // supply
        7.0,    // cube1
        25.2,   // cube2
        140.0,  // cube3
        0.7,    // cured_cube
        5.6,    // risk
        0.4,    // coverage
        120.0,  // card
        400.0,  // ready
        42.0,   // ready_distance
        6.0,    // concentration
        6.0,    // share
        20.0,   // team_cards
        30.0,   // station
        42.0,   // station_extra
        30.0,   // event
        50.0,   // over_limit
        7.0,    // near_station
    ]);
}

/// Chance that the next player-card draw step (two cards) reveals an epidemic.
/// The deck is built from equal piles with one epidemic each, so this follows
/// from the deck size and the number of epidemics already drawn.
pub fn epidemic_chance(s: &GameState) -> f64 {
    let sizes = pile_sizes(s);
    let full: usize = sizes.iter().sum();
    let left = s.player_deck.len();
    if full < left {
        return 0.0;
    }
    let drawn = full - left;
    let next = drawn..(drawn + 2).min(full);
    let mut start = 0;
    let mut chance = 0.0;
    for (k, size) in sizes.iter().enumerate() {
        let end = start + size;
        if k >= usize::from(s.epidemics_drawn) && end > drawn {
            let from = start.max(drawn);
            let ours = next.clone().filter(|i| (from..end).contains(i)).count();
            chance += ours as f64 / (end - from) as f64;
        }
        start = end;
    }
    chance.min(1.0)
}

/// How good the board is for the team. Higher is better.
pub fn evaluate(s: &GameState, w: &Weights) -> f64 {
    let w = &w.0;
    match s.outcome {
        Some(Outcome::Won) => return 1_000_000.0,
        Some(Outcome::Lost { .. }) => return -1_000_000.0 + f64::from(s.turn_number) * 100.0,
        None => {}
    }
    let mut score = 0.0;
    for color in Color::ALL {
        match s.cure(color) {
            CureStatus::Uncured => {}
            CureStatus::Cured => score += w[0],
            CureStatus::Eradicated => score += w[0] + w[1],
        }
        let supply = s.supply[color.index()];
        if supply < 8 {
            score -= f64::from(8 - supply).powi(2) * w[4];
        }
    }
    score -= w[2] * f64::from(s.outbreaks);
    if s.outbreaks >= 5 {
        score -= w[3] * f64::from(s.outbreaks - 4);
    }

    // Chance each city is drawn in the next infection step.
    let epi = epidemic_chance(s);
    let rate = f64::from(s.infection_rate());
    let in_deck = if s.infection_deck.is_empty() {
        0.0
    } else {
        (1.0 - epi) * (rate / s.infection_deck.len() as f64).min(1.0)
    };
    let in_discard = epi * (rate / (s.infection_discard.len() + 1) as f64).min(1.0);
    let mut draw = [0.0f64; crate::data::CITY_COUNT];
    for c in &s.infection_deck {
        draw[c.index()] = in_deck;
    }
    for c in &s.infection_discard {
        draw[c.index()] = in_discard;
    }

    let cube_weight = [0.0, w[5], w[6], w[7]];
    let mut hot: Vec<(CityId, f64)> = Vec::new();
    for city in CityId::all() {
        for color in Color::ALL {
            let cubes = s.cubes_at(city, color);
            if cubes == 0 {
                continue;
            }
            let mut v = cube_weight[usize::from(cubes.min(3))];
            if s.cure(color).is_cured() {
                v *= w[8];
            }
            if !s.is_quarantined(city) {
                v *= 1.0 + w[9] * draw[city.index()];
            }
            score -= v;
            if cubes >= 2 {
                hot.push((city, v));
            }
        }
    }

    for color in Color::ALL {
        if s.cure(color).is_cured() {
            continue;
        }
        let mut best = 0.0f64;
        let mut collector = 0;
        let mut concentration = 0.0;
        let mut total = 0;
        for p in 0..s.players.len() {
            let have = s.city_cards_of_color(p, color).len();
            let need = s.cards_for_cure(p);
            total += have;
            concentration += (have * have) as f64;
            let mut v = w[11] * have.min(need) as f64;
            if have >= need {
                v += w[12];
                v -= w[13] * f64::from(station_distance(s, s.location(p)));
            } else if have + 1 == need {
                v -= w[21] * f64::from(station_distance(s, s.location(p)).min(6));
            }
            if v > best {
                best = v;
                collector = p;
            }
        }
        let have = s.city_cards_of_color(collector, color).len();
        let missing = s.cards_for_cure(collector).saturating_sub(have);
        let others = (total - have).min(missing);
        score +=
            best + w[14] * concentration + w[15] * share_prospect(s, color) + w[16] * others as f64;
    }

    let stations = s.station_count();
    score += w[17] * stations.min(4) as f64 + w[18] * stations.saturating_sub(4) as f64;

    for player in &s.players {
        let events = player
            .hand
            .iter()
            .filter(|c| matches!(c, PlayerCard::Event(_)))
            .count()
            + usize::from(player.stored_event.is_some());
        score += w[19] * events as f64;
        if player.hand.len() > HAND_LIMIT {
            score -= w[20];
        }
    }
    for (city, v) in hot {
        let near = s
            .players
            .iter()
            .map(|p| distance(p.location, city).min(8))
            .min()
            .unwrap_or(8);
        score -= w[10] * v * f64::from(near) / 8.0;
    }
    score
}
