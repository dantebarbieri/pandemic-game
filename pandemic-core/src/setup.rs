//! Game setup: roles, decks, starting hands, first player.
//!
//! The random draws happen in a fixed order, so `(config)` alone reproduces a
//! game: roles (when not fixed; from the role preferences when any seat named
//! some), infection deck, player deck, epidemic piles, and finally the first
//! player (only when nobody holds a city card).

use crate::action::GameEvent;
use crate::config::{ConfigError, GameConfig};
use crate::data::city::ATLANTA;
use crate::plan::Plan;
use crate::rng::GameRng;
use crate::state::*;
use crate::types::{CityId, Color, CureStatus, EventKind, PlayerCard, PlayerId, Role};

impl GameState {
    /// Build the initial state. Infection setup events are returned for logging.
    pub fn new(config: GameConfig) -> Result<(GameState, Vec<GameEvent>), ConfigError> {
        config.validate()?;
        let n = config.players;
        let mut rng = GameRng::new(config.seed);

        let preferences = config
            .role_preferences
            .as_ref()
            .filter(|prefs| prefs.iter().any(|p| !p.is_empty()));
        let roles: Vec<Role> = match (&config.roles, preferences) {
            (Some(roles), _) => roles.clone(),
            (None, Some(prefs)) => crate::role_choice::assign_roles(prefs, &mut rng),
            (None, None) => {
                let mut all = Role::ALL.to_vec();
                rng.shuffle(&mut all);
                all.truncate(n);
                all
            }
        };

        let mut infection_deck: Vec<CityId> = CityId::all().collect();
        rng.shuffle(&mut infection_deck);

        let mut deck: Vec<PlayerCard> = CityId::all().map(PlayerCard::City).collect();
        deck.extend(EventKind::ALL.iter().map(|e| PlayerCard::Event(*e)));
        rng.shuffle(&mut deck);

        let mut players: Vec<Player> = roles
            .into_iter()
            .map(|role| Player {
                role,
                location: ATLANTA,
                hand: Vec::new(),
                stored_event: None,
            })
            .collect();

        let hand_size = config.policy.initial_hand(n);
        for p in players.iter_mut() {
            for _ in 0..hand_size {
                p.hand.push(deck.remove(0));
            }
        }

        // Equal-as-possible piles, one epidemic in each, larger piles on top.
        let piles = config.difficulty.epidemics();
        let base = deck.len() / piles;
        let extra = deck.len() % piles;
        let mut remaining = deck.into_iter();
        let mut player_deck = Vec::new();
        for i in 0..piles {
            let size = base + usize::from(i < extra);
            let mut pile: Vec<PlayerCard> = remaining.by_ref().take(size).collect();
            pile.push(PlayerCard::Epidemic);
            rng.shuffle(&mut pile);
            player_deck.extend(pile);
        }

        let (first_player, first_player_random) = pick_first_player(&players, &mut rng);

        let mut state = GameState {
            config,
            rng,
            cities: vec![CityState::default(); crate::data::CITY_COUNT],
            supply: [CUBES_PER_COLOR; 4],
            cures: [CureStatus::Uncured; 4],
            outbreaks: 0,
            infection_rate_index: 0,
            infection_deck,
            infection_discard: Vec::new(),
            infection_removed: Vec::new(),
            player_deck,
            player_discard: Vec::new(),
            events_removed: Vec::new(),
            players,
            first_player,
            first_player_random,
            turn: first_player,
            turn_number: 1,
            actions_left: ACTIONS_PER_TURN,
            step: Step::Actions,
            epidemics_drawn: 0,
            draws_left: 0,
            ops_move_used: false,
            skip_infect: false,
            window: None,
            pending: None,
            forecast: None,
            forced_discard: None,
            outcome: None,
            plan: Plan::default(),
        };
        state.cities[ATLANTA.index()].station = true;

        let mut events = vec![GameEvent::GameStarted {
            first_player,
            first_player_random,
        }];
        // Initial infection: three cities with 3 cubes, three with 2, three with 1.
        for cubes in [3u8, 2, 1] {
            for _ in 0..3 {
                let city = state.infection_deck.remove(0);
                state.infection_discard.push(city);
                events.push(GameEvent::InfectionCardDrawn { city });
                for _ in 0..cubes {
                    state.add_setup_cube(city, city.color(), &mut events);
                }
            }
        }
        events.push(GameEvent::TurnStarted {
            player: first_player,
        });
        Ok((state, events))
    }

    fn add_setup_cube(&mut self, city: CityId, color: Color, events: &mut Vec<GameEvent>) {
        self.supply[color.index()] -= 1;
        self.cities[city.index()].cubes[color.index()] += 1;
        events.push(GameEvent::CubePlaced { city, color });
    }
}

/// Highest-population city card in any hand starts; ties go to the earlier seat.
/// With no city cards at all (always at six players) a seat is drawn at random.
fn pick_first_player(players: &[Player], rng: &mut GameRng) -> (PlayerId, bool) {
    let mut best: Option<(u32, PlayerId)> = None;
    for (seat, p) in players.iter().enumerate() {
        for card in &p.hand {
            if let PlayerCard::City(c) = card {
                let pop = c.data().population;
                if best.is_none_or(|(b, _)| pop > b) {
                    best = Some((pop, seat));
                }
            }
        }
    }
    match best {
        Some((_, seat)) => (seat, false),
        None => (rng.below(players.len()), true),
    }
}
