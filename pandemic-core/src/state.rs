//! Serializable game state and small read-only helpers.

use serde::{Deserialize, Serialize};

use crate::action::{Outcome, PlayerAction, WindowKind};
use crate::config::GameConfig;
use crate::plan::Plan;
use crate::rng::GameRng;
use crate::types::{CityId, Color, CureStatus, EventKind, PlayerCard, PlayerId, Role};

pub const HAND_LIMIT: usize = 7;
pub const ACTIONS_PER_TURN: u8 = 4;
pub const CARDS_PER_DRAW: u8 = 2;
pub const MAX_OUTBREAKS: u8 = 8;
pub const MAX_STATIONS: usize = 6;
pub const CUBES_PER_COLOR: u8 = 24;
pub const MAX_CUBES_PER_CITY: u8 = 3;
pub const FORECAST_CARDS: usize = 6;
/// Infection rate track: cards drawn in the Infect Cities step.
pub const INFECTION_RATES: [u8; 7] = [2, 2, 2, 3, 3, 4, 4];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub role: Role,
    pub location: CityId,
    pub hand: Vec<PlayerCard>,
    /// Contingency Planner only: an event card kept outside the hand.
    pub stored_event: Option<EventKind>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityState {
    /// Cubes on the city, indexed by [`Color::index`].
    pub cubes: [u8; 4],
    pub station: bool,
}

/// Where the automatic turn sequence currently is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// The active player takes actions.
    Actions,
    /// Draw two player cards.
    Draw,
    /// Epidemic: increase the rate, infect the bottom card.
    EpidemicInfect,
    /// Epidemic: Resilient Population window before intensifying.
    EpidemicWindow,
    /// Epidemic: reshuffle the infection discard onto the deck.
    EpidemicIntensify,
    /// Check the hand limit of the active player.
    HandLimit,
    /// Event window before infecting cities.
    BeforeInfect,
    /// Infect cities.
    Infect,
    /// Pass the turn.
    EndTurn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub kind: WindowKind,
    /// Players who still have to play an event or pass.
    pub awaiting: Vec<PlayerId>,
}

/// An action waiting for another player's consent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingRequest {
    pub requester: PlayerId,
    pub responder: PlayerId,
    pub action: PlayerAction,
}

/// Forecast in progress: the top infection cards the player is rearranging.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastState {
    pub player: PlayerId,
    pub cards: Vec<CityId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub config: GameConfig,
    pub(crate) rng: GameRng,
    pub cities: Vec<CityState>,
    /// Cubes left in the supply, indexed by [`Color::index`].
    pub supply: [u8; 4],
    pub cures: [CureStatus; 4],
    pub outbreaks: u8,
    pub infection_rate_index: u8,
    /// Index 0 is the top of the deck.
    pub infection_deck: Vec<CityId>,
    pub infection_discard: Vec<CityId>,
    /// Cards removed from the game by Resilient Population.
    pub infection_removed: Vec<CityId>,
    /// Index 0 is the top of the deck.
    pub player_deck: Vec<PlayerCard>,
    pub player_discard: Vec<PlayerCard>,
    /// Event cards removed from the game (played from the Contingency Planner's slot).
    pub events_removed: Vec<EventKind>,
    pub players: Vec<Player>,
    pub first_player: PlayerId,
    /// True when nobody held a city card and the first player was drawn at random.
    pub first_player_random: bool,
    pub turn: PlayerId,
    pub turn_number: u32,
    pub actions_left: u8,
    pub step: Step,
    /// Epidemic cards revealed so far; they leave the game once resolved.
    pub epidemics_drawn: u8,
    /// Player cards still to be drawn in the current draw step. Cards are drawn one
    /// at a time so an epidemic is fully resolved before the next card is drawn.
    pub draws_left: u8,
    pub ops_move_used: bool,
    pub skip_infect: bool,
    pub window: Option<Window>,
    pub pending: Option<PendingRequest>,
    pub forecast: Option<ForecastState>,
    /// A player who must discard down to the hand limit right now.
    pub forced_discard: Option<PlayerId>,
    pub outcome: Option<Outcome>,
    /// Undoable history of the action phase; never sent to clients.
    #[serde(default)]
    pub(crate) plan: Plan,
}

impl GameState {
    pub fn infection_rate(&self) -> u8 {
        INFECTION_RATES[self.infection_rate_index as usize]
    }

    pub fn station_count(&self) -> usize {
        self.cities.iter().filter(|c| c.station).count()
    }

    pub fn has_station(&self, city: CityId) -> bool {
        self.cities[city.index()].station
    }

    pub fn cubes_at(&self, city: CityId, color: Color) -> u8 {
        self.cities[city.index()].cubes[color.index()]
    }

    pub fn cure(&self, color: Color) -> CureStatus {
        self.cures[color.index()]
    }

    pub fn location(&self, player: PlayerId) -> CityId {
        self.players[player].location
    }

    pub fn role(&self, player: PlayerId) -> Role {
        self.players[player].role
    }

    pub fn total_cubes_on_board(&self, color: Color) -> u8 {
        CUBES_PER_COLOR - self.supply[color.index()]
    }

    pub fn is_over(&self) -> bool {
        self.outcome.is_some()
    }

    pub fn holds_event(&self, player: PlayerId, kind: EventKind) -> bool {
        let p = &self.players[player];
        p.hand.contains(&PlayerCard::Event(kind)) || p.stored_event == Some(kind)
    }

    pub fn holds_any_event(&self, player: PlayerId) -> bool {
        EventKind::ALL.iter().any(|k| self.holds_event(player, *k))
    }

    pub fn has_city_card(&self, player: PlayerId, city: CityId) -> bool {
        self.players[player].hand.contains(&PlayerCard::City(city))
    }

    pub fn city_cards_of_color(&self, player: PlayerId, color: Color) -> Vec<CityId> {
        self.players[player]
            .hand
            .iter()
            .filter_map(|c| match c {
                PlayerCard::City(id) if id.color() == color => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// Cities protected by the Quarantine Specialist: her own and its neighbors.
    pub fn is_quarantined(&self, city: CityId) -> bool {
        self.players.iter().any(|p| {
            p.role == Role::QuarantineSpecialist
                && (p.location == city || p.location.is_adjacent(city))
        })
    }

    pub fn medic_in(&self, city: CityId) -> bool {
        self.players
            .iter()
            .any(|p| p.role == Role::Medic && p.location == city)
    }

    /// Cards required for a cure by this player.
    pub fn cards_for_cure(&self, player: PlayerId) -> usize {
        if self.players[player].role == Role::Scientist {
            4
        } else {
            5
        }
    }
}
