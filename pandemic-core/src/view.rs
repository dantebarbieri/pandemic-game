//! What one viewer is allowed to see.

use serde::{Deserialize, Serialize};

use crate::action::*;
use crate::config::Difficulty;
use crate::legal::EventOffer;
use crate::plan::PlanView;
use crate::state::*;
use crate::types::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSummary {
    pub role: Role,
    pub location: CityId,
    /// `None` when this viewer may not see the hand.
    pub hand: Option<Vec<PlayerCard>>,
    pub hand_size: usize,
    pub stored_event: Option<EventKind>,
}

/// A filtered snapshot: no seed, no deck orders, and other players' hands only
/// when the table plays with open hands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    /// `None` for spectators.
    pub viewer: Option<PlayerId>,
    pub difficulty: Difficulty,
    pub open_hands: bool,
    pub cities: Vec<CityState>,
    pub supply: [u8; 4],
    pub cures: [CureStatus; 4],
    pub outbreaks: u8,
    pub infection_rate_index: u8,
    pub infection_rate: u8,
    pub infection_deck_size: usize,
    pub infection_discard: Vec<CityId>,
    pub infection_removed: Vec<CityId>,
    pub player_deck_size: usize,
    pub player_discard: Vec<PlayerCard>,
    pub events_removed: Vec<EventKind>,
    pub epidemics_total: usize,
    pub epidemics_drawn: u8,
    pub players: Vec<PlayerSummary>,
    pub first_player: PlayerId,
    pub first_player_random: bool,
    pub turn: PlayerId,
    pub turn_number: u32,
    pub actions_left: u8,
    pub skip_infect: bool,
    pub waiting: Waiting,
    pub pending: Option<PendingRequest>,
    /// The revealed Forecast cards, top first; only for the player rearranging them.
    pub forecast: Option<Vec<CityId>>,
    pub outcome: Option<Outcome>,
    pub legal: Vec<PlayerAction>,
    pub event_offers: Vec<EventOffer>,
    /// Summary of the undoable history; the snapshots themselves are never sent.
    pub plan: PlanView,
    /// All four cures are found but the win is not committed yet.
    pub victory_pending: bool,
}

impl GameState {
    pub fn view(&self, viewer: Option<PlayerId>) -> PlayerView {
        let open = self.config.hands_are_open();
        let players = self
            .players
            .iter()
            .enumerate()
            .map(|(i, p)| PlayerSummary {
                role: p.role,
                location: p.location,
                hand: (open || viewer == Some(i)).then(|| p.hand.clone()),
                hand_size: p.hand.len(),
                stored_event: p.stored_event,
            })
            .collect();
        let forecast = match (&self.forecast, viewer) {
            (Some(f), Some(v)) if f.player == v => Some(f.cards.clone()),
            _ => None,
        };
        let (legal, event_offers) = match viewer {
            Some(v) => (self.compact_legal_actions(v), self.event_offers(v)),
            None => (Vec::new(), Vec::new()),
        };
        PlayerView {
            viewer,
            difficulty: self.config.difficulty,
            open_hands: open,
            cities: self.cities.clone(),
            supply: self.supply,
            cures: self.cures,
            outbreaks: self.outbreaks,
            infection_rate_index: self.infection_rate_index,
            infection_rate: self.infection_rate(),
            infection_deck_size: self.infection_deck.len(),
            infection_discard: self.infection_discard.clone(),
            infection_removed: self.infection_removed.clone(),
            player_deck_size: self.player_deck.len(),
            player_discard: self.player_discard.clone(),
            events_removed: self.events_removed.clone(),
            epidemics_total: self.config.difficulty.epidemics(),
            epidemics_drawn: self.epidemics_drawn,
            players,
            first_player: self.first_player,
            first_player_random: self.first_player_random,
            turn: self.turn,
            turn_number: self.turn_number,
            actions_left: self.actions_left,
            skip_infect: self.skip_infect,
            waiting: self.waiting_for(),
            pending: self.pending.clone(),
            forecast,
            outcome: self.outcome,
            legal,
            event_offers,
            plan: self.plan_view(),
            victory_pending: self.victory_pending(),
        }
    }

    /// Hide what `viewer` must not learn from an action broadcast to everyone:
    /// the Forecast order stays with the player who chose it.
    pub fn redact_action(
        &self,
        viewer: Option<PlayerId>,
        actor: PlayerId,
        action: &PlayerAction,
    ) -> PlayerAction {
        match action {
            PlayerAction::ForecastOrder { .. } if viewer != Some(actor) => {
                PlayerAction::ForecastOrder { order: Vec::new() }
            }
            other => other.clone(),
        }
    }

    /// Hide what `viewer` must not learn from a batch of events.
    pub fn redact_events(&self, viewer: Option<PlayerId>, events: &[GameEvent]) -> Vec<GameEvent> {
        let open = self.config.hands_are_open();
        events
            .iter()
            .map(|e| match e {
                GameEvent::CardDrawn { player, .. } if !open && viewer != Some(*player) => {
                    GameEvent::CardDrawn {
                        player: *player,
                        card: None,
                    }
                }
                other => other.clone(),
            })
            .collect()
    }
}
