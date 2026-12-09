//! Game configuration, including the house player-count policy.

use serde::{Deserialize, Serialize};

use crate::rng::u64_str;
use crate::types::Role;

/// Number of epidemic cards shuffled into the player deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Introductory,
    Standard,
    Heroic,
}

impl Difficulty {
    pub fn epidemics(self) -> usize {
        match self {
            Difficulty::Introductory => 4,
            Difficulty::Standard => 5,
            Difficulty::Heroic => 6,
        }
    }
}

/// The only house rule: how many players are supported and how many cards each
/// starts with. Both archived implementations deal `6 - N` cards to each of
/// `N` players (`pandemic-cli` `src/main.rs:58-60`, `pandemic-svelte`
/// `src/lib/util.ts:53` with `MaxPlayerCount = 6`). For 2/3/4 players this equals
/// the printed 4/3/2 table; it extends to 5 players (1 card) and 6 players (0).
/// See `docs/rules-trace.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerCountPolicy {
    pub min_players: usize,
    pub max_players: usize,
    /// Each player starts with `hand_base - players` cards.
    pub hand_base: usize,
}

impl PlayerCountPolicy {
    /// 2–6 players, `6 - N` starting cards.
    pub const HOUSE: PlayerCountPolicy = PlayerCountPolicy {
        min_players: 2,
        max_players: 6,
        hand_base: 6,
    };

    pub fn validate(&self, players: usize) -> Result<(), ConfigError> {
        if players < self.min_players || players > self.max_players {
            return Err(ConfigError::PlayerCount {
                players,
                min: self.min_players,
                max: self.max_players,
            });
        }
        if players > self.hand_base {
            return Err(ConfigError::PlayerCount {
                players,
                min: self.min_players,
                max: self.hand_base.min(self.max_players),
            });
        }
        Ok(())
    }

    pub fn initial_hand(&self, players: usize) -> usize {
        self.hand_base.saturating_sub(players)
    }
}

impl Default for PlayerCountPolicy {
    fn default() -> Self {
        Self::HOUSE
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigError {
    PlayerCount {
        players: usize,
        min: usize,
        max: usize,
    },
    RoleCount {
        expected: usize,
        got: usize,
    },
    DuplicateRole(Role),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::PlayerCount { players, min, max } => {
                write!(
                    f,
                    "{players} players is not supported (allowed: {min}–{max})"
                )
            }
            ConfigError::RoleCount { expected, got } => {
                write!(f, "expected {expected} roles, got {got}")
            }
            ConfigError::DuplicateRole(r) => write!(f, "role {} assigned twice", r.name()),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Everything needed to start a game deterministically.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    pub players: usize,
    pub difficulty: Difficulty,
    #[serde(with = "u64_str")]
    pub seed: u64,
    /// Fixed role per seat; `None` deals roles randomly from the seed.
    #[serde(default)]
    pub roles: Option<Vec<Role>>,
    /// Show every hand to everybody. `None` follows the rulebook default:
    /// open in Introductory, private otherwise.
    #[serde(default)]
    pub open_hands: Option<bool>,
    #[serde(default)]
    pub policy: PlayerCountPolicy,
}

impl GameConfig {
    pub fn new(players: usize, difficulty: Difficulty, seed: u64) -> Self {
        Self {
            players,
            difficulty,
            seed,
            roles: None,
            open_hands: None,
            policy: PlayerCountPolicy::HOUSE,
        }
    }

    pub fn hands_are_open(&self) -> bool {
        self.open_hands
            .unwrap_or(self.difficulty == Difficulty::Introductory)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        self.policy.validate(self.players)?;
        if let Some(roles) = &self.roles {
            if roles.len() != self.players {
                return Err(ConfigError::RoleCount {
                    expected: self.players,
                    got: roles.len(),
                });
            }
            for (i, r) in roles.iter().enumerate() {
                if roles[..i].contains(r) {
                    return Err(ConfigError::DuplicateRole(*r));
                }
            }
        }
        Ok(())
    }
}
