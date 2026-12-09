//! The public entry point: a game plus the log of accepted actions.

use serde::{Deserialize, Serialize};

use crate::action::{GameEvent, PlayerAction, RuleError};
use crate::config::{ConfigError, GameConfig};
use crate::state::GameState;
use crate::types::PlayerId;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedAction {
    pub actor: PlayerId,
    pub action: PlayerAction,
}

/// Everything needed to rebuild a game: the config (which includes the seed) and
/// the accepted actions in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameHistory {
    pub config: GameConfig,
    pub actions: Vec<LoggedAction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    Config(ConfigError),
    Action { index: usize, error: RuleError },
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplayError::Config(e) => write!(f, "invalid config: {e}"),
            ReplayError::Action { index, error } => write!(f, "action {index} rejected: {error}"),
        }
    }
}

impl std::error::Error for ReplayError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    state: GameState,
    history: Vec<LoggedAction>,
    start_events: Vec<GameEvent>,
}

impl Game {
    pub fn new(config: GameConfig) -> Result<Self, ConfigError> {
        let (state, start_events) = GameState::new(config)?;
        Ok(Self {
            state,
            history: Vec::new(),
            start_events,
        })
    }

    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Setup events (first player, initial infection), for the log.
    pub fn start_events(&self) -> &[GameEvent] {
        &self.start_events
    }

    /// Validate and run one action. On `Err` nothing has changed.
    pub fn apply(
        &mut self,
        actor: PlayerId,
        action: PlayerAction,
    ) -> Result<Vec<GameEvent>, RuleError> {
        let events = self.state.apply(actor, &action)?;
        self.history.push(LoggedAction { actor, action });
        Ok(events)
    }

    pub fn history(&self) -> GameHistory {
        GameHistory {
            config: self.state.config.clone(),
            actions: self.history.clone(),
        }
    }

    pub fn replay(history: &GameHistory) -> Result<Self, ReplayError> {
        let mut game = Game::new(history.config.clone()).map_err(ReplayError::Config)?;
        for (index, logged) in history.actions.iter().enumerate() {
            game.apply(logged.actor, logged.action.clone())
                .map_err(|error| ReplayError::Action { index, error })?;
        }
        Ok(game)
    }
}
