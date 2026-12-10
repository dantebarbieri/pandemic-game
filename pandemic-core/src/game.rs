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
    /// Turn-rules revision the history was recorded under; `0` for old saves.
    #[serde(default)]
    pub rules: u32,
    pub config: GameConfig,
    pub actions: Vec<LoggedAction>,
}

impl GameHistory {
    /// Bumped whenever a rules change makes older histories replay differently.
    /// 2 = explicit commit (`EndActions`) plus Undo / Reset.
    pub const RULES_REV: u32 = 2;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    Config(ConfigError),
    Action { index: usize, error: RuleError },
    Version { found: u32, expected: u32 },
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplayError::Config(e) => write!(f, "invalid config: {e}"),
            ReplayError::Action { index, error } => write!(f, "action {index} rejected: {error}"),
            ReplayError::Version { found, expected } => write!(
                f,
                "this saved game was made with older turn rules (rules revision {found}, expected {expected})"
            ),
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

    /// Number of accepted actions (Undo and Reset included): only ever grows.
    pub fn revision(&self) -> u64 {
        self.history.len() as u64
    }

    /// FNV-1a over the full serialized state, as 16 hex digits. Two games with
    /// the same history always hash alike; used to check a resumed game.
    pub fn state_hash(&self) -> String {
        let bytes = serde_json::to_vec(&self.state).expect("game state serializes");
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    pub fn history(&self) -> GameHistory {
        GameHistory {
            rules: GameHistory::RULES_REV,
            config: self.state.config.clone(),
            actions: self.history.clone(),
        }
    }

    pub fn replay(history: &GameHistory) -> Result<Self, ReplayError> {
        if history.rules != GameHistory::RULES_REV {
            return Err(ReplayError::Version {
                found: history.rules,
                expected: GameHistory::RULES_REV,
            });
        }
        let mut game = Game::new(history.config.clone()).map_err(ReplayError::Config)?;
        for (index, logged) in history.actions.iter().enumerate() {
            game.apply(logged.actor, logged.action.clone())
                .map_err(|error| ReplayError::Action { index, error })?;
        }
        Ok(game)
    }
}
