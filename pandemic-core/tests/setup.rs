mod common;

use common::{check_invariants, city};
use pandemic_core::data::city as c;
use pandemic_core::{
    CITIES, CITY_COUNT, CityId, Color, ConfigError, Difficulty, GameConfig, GameState, PlayerCard,
    Role, Step,
};

fn state(players: usize, difficulty: Difficulty, seed: u64) -> GameState {
    GameState::new(GameConfig::new(players, difficulty, seed))
        .expect("valid config")
        .0
}

#[test]
fn starting_hand_is_six_minus_players() {
    for (players, expected) in [(2, 4), (3, 3), (4, 2), (5, 1), (6, 0)] {
        for seed in 0..25 {
            let s = state(players, Difficulty::Standard, seed);
            for p in &s.players {
                assert_eq!(p.hand.len(), expected, "{players} players, seed {seed}");
            }
            check_invariants(&s);
        }
    }
}

#[test]
fn unsupported_player_counts_are_rejected() {
    for players in [0, 1, 7, 8] {
        let err = GameState::new(GameConfig::new(players, Difficulty::Standard, 1))
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(err, ConfigError::PlayerCount { .. }), "{players}");
    }
}

#[test]
fn six_players_start_with_empty_hands_and_a_random_first_player() {
    let mut firsts = std::collections::HashSet::new();
    for seed in 0..60 {
        let s = state(6, Difficulty::Standard, seed);
        assert!(s.first_player_random);
        assert!(s.players.iter().all(|p| p.hand.is_empty()));
        assert_eq!(s.turn, s.first_player);
        firsts.insert(s.first_player);
    }
    assert!(
        firsts.len() > 1,
        "the first player should vary with the seed"
    );
}

#[test]
fn first_player_holds_the_most_populous_city_card() {
    for players in 2..=4 {
        for seed in 0..40 {
            let s = state(players, Difficulty::Heroic, seed);
            assert!(!s.first_player_random);
            let mut best: Option<(u32, usize)> = None;
            for (seat, p) in s.players.iter().enumerate() {
                for card in &p.hand {
                    if let PlayerCard::City(cid) = card {
                        let pop = cid.data().population;
                        if best.is_none_or(|(b, _)| pop > b) {
                            best = Some((pop, seat));
                        }
                    }
                }
            }
            if let Some((_, seat)) = best {
                assert_eq!(s.first_player, seat);
            }
        }
    }
}

#[test]
fn setup_matches_the_printed_layout() {
    for seed in 0..30 {
        let roles = [Role::QuarantineSpecialist, Role::Medic, Role::Scientist];
        let mut cfg = GameConfig::new(3, Difficulty::Standard, seed);
        cfg.roles = Some(roles.to_vec());
        let (s, _) = GameState::new(cfg).unwrap();

        assert_eq!(s.infection_discard.len(), 9);
        assert_eq!(s.infection_deck.len(), CITY_COUNT - 9);
        let counts: Vec<u8> = s
            .infection_discard
            .iter()
            .map(|cid| s.cubes_at(*cid, cid.color()))
            .collect();
        assert_eq!(counts, vec![3, 3, 3, 2, 2, 2, 1, 1, 1], "seed {seed}");

        let stations: Vec<usize> = (0..CITY_COUNT).filter(|i| s.cities[*i].station).collect();
        assert_eq!(stations, vec![c::ATLANTA.index()]);
        assert!(s.players.iter().all(|p| p.location == c::ATLANTA));
        assert_eq!(s.step, Step::Actions);
        assert_eq!(s.actions_left, 4);
        assert_eq!(s.outbreaks, 0);
        assert_eq!(s.infection_rate(), 2);
        assert!(s.cures.iter().all(|x| !x.is_cured()));
        check_invariants(&s);
    }
}

#[test]
fn epidemics_split_the_deck_into_equal_piles_with_larger_ones_on_top() {
    for players in 2..=6 {
        for difficulty in [
            Difficulty::Introductory,
            Difficulty::Standard,
            Difficulty::Heroic,
        ] {
            let s = state(players, difficulty, 11);
            let epidemics = difficulty.epidemics();
            let cards = s.player_deck.len() - epidemics;
            let (base, extra) = (cards / epidemics, cards % epidemics);
            let mut start = 0;
            for pile in 0..epidemics {
                let size = base + usize::from(pile < extra) + 1;
                let slice = &s.player_deck[start..start + size];
                let n = slice
                    .iter()
                    .filter(|x| matches!(x, PlayerCard::Epidemic))
                    .count();
                assert_eq!(n, 1, "pile {pile} of {epidemics} at {players} players");
                start += size;
            }
            assert_eq!(start, s.player_deck.len());
        }
    }
}

#[test]
fn map_data_is_consistent() {
    assert_eq!(CITIES.len(), CITY_COUNT);
    assert_eq!(CITY_COUNT, 48);
    for color in Color::ALL {
        let n = CITIES.iter().filter(|d| d.color == color).count();
        assert_eq!(n, 12, "{color:?} cities");
    }

    let mut edges = 0;
    let mut names = std::collections::HashSet::new();
    for (i, d) in CITIES.iter().enumerate() {
        assert_eq!(d.id.index(), i);
        assert!(names.insert(d.name), "duplicate name {}", d.name);
        for n in d.adjacent {
            assert_ne!(*n, d.id, "{} is adjacent to itself", d.name);
            assert!(
                n.neighbors().contains(&d.id),
                "{} -> {} is not symmetric",
                d.name,
                n.name()
            );
            edges += 1;
        }
        let unique: std::collections::HashSet<_> = d.adjacent.iter().collect();
        assert_eq!(
            unique.len(),
            d.adjacent.len(),
            "{} repeats a neighbour",
            d.name
        );
    }
    assert_eq!(edges / 2, 93);

    // Connections that wrap around the Pacific.
    for (a, b) in [
        (c::SYDNEY, c::LOS_ANGELES),
        (c::SAN_FRANCISCO, c::TOKYO),
        (c::SAN_FRANCISCO, c::MANILA),
    ] {
        assert!(a.is_adjacent(b), "{} - {}", a.name(), b.name());
    }
    assert_eq!(c::ATLANTA.neighbors().len(), 3);
    assert_eq!(c::CHICAGO.data().population, c::LIMA.data().population);
    assert_eq!(c::SHANGHAI.data().population, c::TAIPEI.data().population);
    assert_eq!(city("Tokyo"), c::TOKYO);
    assert!(CityId::all().all(|x| x.data().lat.abs() <= 90.0 && x.data().lon.abs() <= 180.0));
}
