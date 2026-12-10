//! The public vocabulary of the engine: actions in, events and errors out.

use serde::{Deserialize, Serialize};

use crate::plan::PlanBarrier;
use crate::types::{CityId, Color, EventKind, PlayerCard, PlayerId, Role};

/// How a pawn travels. The actor always pays any card cost from their own hand,
/// which is what lets the Dispatcher move other pawns "as if they were his own".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum MoveKind {
    /// Move to an adjacent city.
    Drive { to: CityId },
    /// Discard the card of the destination city.
    Direct { to: CityId },
    /// Discard the card of the city the pawn is in; move anywhere.
    Charter { to: CityId },
    /// Station to station.
    Shuttle { to: CityId },
    /// Operations Expert only: from a station, discard any city card, move anywhere.
    OpsExpert { to: CityId, discard: CityId },
    /// Dispatcher only: move any pawn to a city that holds another pawn.
    Join { to: CityId },
}

impl MoveKind {
    pub fn destination(&self) -> CityId {
        match self {
            MoveKind::Drive { to }
            | MoveKind::Direct { to }
            | MoveKind::Charter { to }
            | MoveKind::Shuttle { to }
            | MoveKind::OpsExpert { to, .. }
            | MoveKind::Join { to } => *to,
        }
    }
}

/// An event card together with its parameters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EventPlay {
    Airlift {
        target: PlayerId,
        to: CityId,
    },
    Forecast,
    GovernmentGrant {
        to: CityId,
        remove_from: Option<CityId>,
    },
    OneQuietNight,
    ResilientPopulation {
        city: CityId,
    },
}

impl EventPlay {
    pub fn kind(&self) -> EventKind {
        match self {
            EventPlay::Airlift { .. } => EventKind::Airlift,
            EventPlay::Forecast => EventKind::Forecast,
            EventPlay::GovernmentGrant { .. } => EventKind::GovernmentGrant,
            EventPlay::OneQuietNight => EventKind::OneQuietNight,
            EventPlay::ResilientPopulation { .. } => EventKind::ResilientPopulation,
        }
    }
}

/// Where an event card comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventSource {
    #[default]
    Hand,
    /// The Contingency Planner's stored card.
    Stored,
}

/// Everything a player can ask the engine to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum PlayerAction {
    /// Costs 1 action. `target` is another player only for the Dispatcher.
    Move { target: PlayerId, mv: MoveKind },
    /// Costs 1 action. `remove_from` is required when all 6 stations are placed.
    BuildStation { remove_from: Option<CityId> },
    /// Costs 1 action.
    Treat { color: Color },
    /// Costs 1 action. The active player must be the giver or the receiver.
    ShareKnowledge {
        giver: PlayerId,
        receiver: PlayerId,
        city: CityId,
    },
    /// Costs 1 action. `cards` are same-colored city cards from the active hand.
    DiscoverCure { color: Color, cards: Vec<CityId> },
    /// Contingency Planner: costs 1 action, stores an event from the discard pile.
    TakeEvent { event: EventKind },
    /// Stop taking actions and move on to the draw step.
    EndActions,
    /// Play an event card (any holder, any time the engine is waiting for input).
    PlayEvent {
        play: EventPlay,
        #[serde(default)]
        source: EventSource,
    },
    /// Give up a card while over the hand limit.
    Discard { card: PlayerCard },
    /// Approve a pending request (responder only).
    Approve,
    /// Decline a pending request (responder only).
    Decline,
    /// Withdraw a pending request (requester only).
    CancelRequest,
    /// Put the Forecast cards back, `order[0]` becoming the new top card.
    ForecastOrder { order: Vec<CityId> },
    /// Decline to play an event in the current window.
    PassWindow,
    /// Take back the newest planned step of the action phase.
    Undo,
    /// Take back every planned step since the start of the turn (or the last reveal).
    Reset,
}

/// Moments at which players holding events are asked whether they want to play one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowKind {
    /// After the draw step and hand limit, before cities are infected.
    BeforeInfect,
    /// Between an epidemic's Infect and Intensify steps (only Resilient Population).
    EpidemicIntensify,
}

/// Why the team lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LossReason {
    OutbreaksReached8,
    CubesExhausted { color: Color },
    PlayerDeckExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Won,
    Lost { reason: LossReason },
}

/// Why a cube did not land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreventedBy {
    Eradicated,
    Quarantine,
    Medic,
}

/// Things that happened, for logs, animation and tests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum GameEvent {
    GameStarted {
        first_player: PlayerId,
        first_player_random: bool,
    },
    TurnStarted {
        player: PlayerId,
    },
    Moved {
        player: PlayerId,
        by: PlayerId,
        from: CityId,
        to: CityId,
    },
    StationBuilt {
        city: CityId,
        removed_from: Option<CityId>,
    },
    Treated {
        player: PlayerId,
        city: CityId,
        color: Color,
        removed: u8,
    },
    KnowledgeShared {
        giver: PlayerId,
        receiver: PlayerId,
        city: CityId,
    },
    CureDiscovered {
        player: PlayerId,
        color: Color,
        cards: Vec<CityId>,
    },
    Eradicated {
        color: Color,
    },
    /// Hands are public, so every viewer sees the drawn card.
    CardDrawn {
        player: PlayerId,
        card: PlayerCard,
    },
    EpidemicDrawn {
        player: PlayerId,
    },
    EpidemicIncrease {
        infection_rate: u8,
    },
    EpidemicInfect {
        city: CityId,
    },
    EpidemicIntensify,
    InfectionCardDrawn {
        city: CityId,
    },
    CubePlaced {
        city: CityId,
        color: Color,
    },
    Prevented {
        city: CityId,
        color: Color,
        by: PreventedBy,
    },
    Outbreak {
        city: CityId,
        color: Color,
    },
    EventPlayed {
        player: PlayerId,
        event: EventKind,
    },
    EventStored {
        player: PlayerId,
        event: EventKind,
    },
    ForecastStarted {
        player: PlayerId,
    },
    ForecastDone {
        player: PlayerId,
    },
    Discarded {
        player: PlayerId,
        card: PlayerCard,
    },
    RequestMade {
        requester: PlayerId,
        responder: PlayerId,
    },
    RequestApproved,
    RequestDeclined,
    /// Bundles written before the American-English rename spell it `RequestCancelled`.
    #[serde(alias = "RequestCancelled")]
    RequestCanceled,
    Skipped {
        what: String,
    },
    Won,
    Lost {
        reason: LossReason,
    },
    /// `by` took back the newest planned step, which `actor` had taken.
    PlanUndone {
        by: PlayerId,
        actor: PlayerId,
        action: PlayerAction,
    },
    /// `by` took back `steps` planned steps; `barrier` is the reveal that limited the reset.
    PlanReset {
        by: PlayerId,
        steps: usize,
        barrier: Option<PlanBarrier>,
    },
}

/// Who or what the engine is waiting on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Waiting {
    /// The active player chooses actions (anybody may also play events).
    Actions {
        player: PlayerId,
    },
    /// `player` must approve or decline a request from `requester`.
    Respond {
        player: PlayerId,
        requester: PlayerId,
    },
    /// `player` is over the hand limit.
    Discard {
        player: PlayerId,
    },
    /// These players may play an event or pass.
    Window {
        kind: WindowKind,
        players: Vec<PlayerId>,
    },
    /// `player` must order the Forecast cards.
    Forecast {
        player: PlayerId,
    },
    Finished {
        outcome: Outcome,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    GameOver,
    WrongPhase,
    NotYourTurn,
    NoActionsLeft,
    UnknownPlayer,
    MissingCard,
    IllegalTarget,
    IllegalAction,
}

/// A rejected action. The game state is unchanged when this is returned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleError {
    pub kind: ErrorKind,
    pub message: String,
}

impl RuleError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub(crate) fn illegal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::IllegalAction, message)
    }
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for RuleError {}

/// Convenience used by role descriptions in views.
pub fn role_name(role: Role) -> &'static str {
    role.name()
}
