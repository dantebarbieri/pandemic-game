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

/// The always-on house rule: how many players are supported and how many cards each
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
    PreferenceCount {
        expected: usize,
        got: usize,
    },
    RolesAndPreferences,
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
            ConfigError::PreferenceCount { expected, got } => {
                write!(f, "expected {expected} role preference lists, got {got}")
            }
            ConfigError::RolesAndPreferences => {
                write!(f, "fixed roles and role preferences cannot both be set")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Everything needed to start a game deterministically.
///
/// Player hands are always public (the game is cooperative), so there is no
/// hand-visibility option. Configs and saved histories from older builds may
/// still carry an `open_hands` field; serde ignores it, whatever its value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    pub players: usize,
    pub difficulty: Difficulty,
    #[serde(with = "u64_str")]
    pub seed: u64,
    /// Fixed role per seat; `None` deals roles randomly from the seed.
    #[serde(default)]
    pub roles: Option<Vec<Role>>,
    /// Role-preference house rule (casual games only): the roles each seat
    /// would accept, an empty list meaning any. Resolved from the seed by
    /// [`crate::role_choice::assign_roles`]. `None` deals roles randomly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_preferences: Option<Vec<Vec<Role>>>,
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
            role_preferences: None,
            policy: PlayerCountPolicy::HOUSE,
        }
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        self.policy.validate(self.players)?;
        if let Some(prefs) = &self.role_preferences {
            if self.roles.is_some() {
                return Err(ConfigError::RolesAndPreferences);
            }
            if prefs.len() != self.players {
                return Err(ConfigError::PreferenceCount {
                    expected: self.players,
                    got: prefs.len(),
                });
            }
        }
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
