#![allow(dead_code)]

use pandemic_core::state::{CUBES_PER_COLOR, MAX_OUTBREAKS, MAX_STATIONS};
use pandemic_core::{
    CITY_COUNT, CityId, Color, Difficulty, Game, GameConfig, GameState, PlayerAction, PlayerCard,
    Role, Step, Waiting,
};

pub fn new_game(players: usize, difficulty: Difficulty, seed: u64) -> Game {
    Game::new(GameConfig::new(players, difficulty, seed)).expect("valid config")
}

/// Fixed roles so scenarios do not depend on the seed's role draw.
pub fn game_with_roles(roles: &[Role], difficulty: Difficulty, seed: u64) -> Game {
    let mut cfg = GameConfig::new(roles.len(), difficulty, seed);
    cfg.roles = Some(roles.to_vec());
    Game::new(cfg).expect("valid config")
}

pub fn city(name: &str) -> CityId {
    CityId::all()
        .find(|c| c.name() == name)
        .unwrap_or_else(|| panic!("no city named {name}"))
}

/// The parts of [`check_invariants`] that also hold for hand-built scenarios
/// (which do not keep the card totals intact).
pub fn check_board_invariants(s: &GameState) {
    for color in Color::ALL {
        let on_board: u32 = s.cities.iter().map(|c| c.cubes[color.index()] as u32).sum();
        assert_eq!(
            on_board + s.supply[color.index()] as u32,
            CUBES_PER_COLOR as u32,
            "cube conservation for {color:?}"
        );
    }

    let stations = s.cities.iter().filter(|c| c.station).count();
    assert!(stations <= MAX_STATIONS, "too many stations");
    assert!(
        stations >= 1,
        "the Atlanta station can never be removed to zero"
    );

    for c in &s.cities {
        for n in c.cubes {
            assert!(n <= 3, "more than three cubes in a city");
        }
    }

    assert!(
        s.outbreaks <= MAX_OUTBREAKS,
        "outbreak counter past the limit"
    );
}

/// Everything that must hold in every reachable state.
pub fn check_invariants(s: &GameState) {
    check_board_invariants(s);

    let held: usize = s
        .players
        .iter()
        .map(|p| p.hand.len() + usize::from(p.stored_event.is_some()))
        .sum();
    let epidemics = s.config.difficulty.epidemics();
    assert_eq!(
        s.player_deck.len()
            + s.player_discard.len()
            + held
            + s.events_removed.len()
            + s.epidemics_drawn as usize,
        CITY_COUNT + 5 + epidemics,
        "player card conservation"
    );
    let epidemics_in_deck = s
        .player_deck
        .iter()
        .filter(|c| matches!(c, PlayerCard::Epidemic))
        .count();
    assert_eq!(
        epidemics_in_deck + s.epidemics_drawn as usize,
        epidemics,
        "epidemic card accounting"
    );

    let forecast = s.forecast.as_ref().map_or(0, |f| f.cards.len());
    assert_eq!(
        s.infection_deck.len() + s.infection_discard.len() + s.infection_removed.len() + forecast,
        CITY_COUNT,
        "infection card conservation"
    );

    let mut seen = std::collections::HashSet::new();
    for card in s.player_deck.iter().chain(s.player_discard.iter()) {
        if let PlayerCard::City(c) = card {
            assert!(seen.insert(*c), "duplicate city card {}", c.name());
        }
    }
    for p in &s.players {
        for card in &p.hand {
            if let PlayerCard::City(c) = card {
                assert!(seen.insert(*c), "duplicate city card {}", c.name());
            }
        }
    }

    if s.outcome.is_none()
        && matches!(s.step, Step::Actions)
        && s.pending.is_none()
        && s.forced_discard.is_none()
    {
        for p in &s.players {
            assert!(
                p.hand.len() <= 7,
                "hand over the limit while actions are open"
            );
        }
    }
}

/// Who may act right now, for driving a game from a test.
pub fn actors(w: &Waiting, players: usize) -> Vec<usize> {
    match w {
        Waiting::Actions { player }
        | Waiting::Discard { player }
        | Waiting::Forecast { player }
        | Waiting::Respond { player, .. } => vec![*player],
        Waiting::Window { players, .. } => players.clone(),
        Waiting::Finished { .. } => (0..players).collect(),
    }
}

pub fn expect_ok(game: &mut Game, actor: usize, action: PlayerAction) {
    if let Err(e) = game.apply(actor, action.clone()) {
        panic!("{action:?} by {actor} was rejected: {e}");
    }
}

/// A fresh game with fixed roles, an empty board, empty hands and a fully ordered
/// infection deck (index order), ready for hand-built scenarios. Everybody starts
/// in Atlanta and player 0 is to act.
pub fn blank(roles: &[Role]) -> GameState {
    let mut cfg = GameConfig::new(roles.len(), Difficulty::Standard, 1);
    cfg.roles = Some(roles.to_vec());
    let (mut s, _) = GameState::new(cfg).expect("valid config");
    for c in &mut s.cities {
        c.cubes = [0; 4];
    }
    s.supply = [CUBES_PER_COLOR; 4];
    for p in &mut s.players {
        p.hand.clear();
        p.location = pandemic_core::data::city::ATLANTA;
        p.stored_event = None;
    }
    s.player_discard.clear();
    s.infection_discard.clear();
    s.infection_deck = CityId::all().collect();
    // Two safe filler cards on top so an unplanned draw is never an epidemic.
    s.player_deck = vec![
        PlayerCard::City(city("Sydney")),
        PlayerCard::City(city("Taipei")),
        PlayerCard::City(city("Lima")),
        PlayerCard::City(city("Santiago")),
    ];
    s.epidemics_drawn = 0;
    s.turn = 0;
    s.first_player = 0;
    s.turn_number = 1;
    s.actions_left = 4;
    s.step = Step::Actions;
    s
}

pub fn give(s: &mut GameState, player: usize, cards: &[PlayerCard]) {
    s.players[player].hand.extend_from_slice(cards);
}

pub fn city_cards(names: &[&str]) -> Vec<PlayerCard> {
    names.iter().map(|n| PlayerCard::City(city(n))).collect()
}

/// Put these cities on top of the infection deck, in this order.
pub fn infect_next(s: &mut GameState, cities: &[CityId]) {
    s.infection_deck.retain(|c| !cities.contains(c));
    for (i, c) in cities.iter().enumerate() {
        s.infection_deck.insert(i, *c);
    }
}

pub fn must_apply(
    s: &mut GameState,
    actor: usize,
    action: PlayerAction,
) -> Vec<pandemic_core::GameEvent> {
    s.apply(actor, &action)
        .unwrap_or_else(|e| panic!("{action:?} by {actor} was rejected: {e}"))
}

pub fn must_reject(
    s: &mut GameState,
    actor: usize,
    action: PlayerAction,
) -> pandemic_core::RuleError {
    let before = s.clone();
    let err = s
        .apply(actor, &action)
        .expect_err(&format!("{action:?} by {actor} should be rejected"));
    assert_eq!(&before, s, "a rejected action must not change the state");
    err
}
