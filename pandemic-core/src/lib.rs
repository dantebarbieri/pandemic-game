//! Rules engine for the base 2013 edition of Pandemic.
//!
//! Pure Rust, no I/O, no OS randomness: a game is a deterministic function of its
//! [`GameConfig`] (which carries the seed) and the ordered list of accepted
//! actions, so it can be replayed, serialized and shipped to WebAssembly.

pub mod action;
pub mod bot;
pub mod config;
pub mod data;
pub mod game;
pub mod legal;
pub mod rng;
pub mod role_choice;
pub mod state;
pub mod types;
pub mod view;

mod engine;
pub mod plan;
pub mod replay;
mod rules;
mod setup;

pub use action::{
    ErrorKind, EventPlay, EventSource, GameEvent, LossReason, MoveKind, Outcome, PlayerAction,
    PreventedBy, RuleError, Waiting, WindowKind,
};
pub use config::{ConfigError, Difficulty, GameConfig, PlayerCountPolicy};
pub use data::{CITIES, CITY_COUNT, CityData, city};
pub use game::{Game, GameHistory, LoggedAction, ReplayError};
pub use legal::EventOffer;
pub use plan::{BarrierKind, NextUndo, Plan, PlanBarrier, PlanView};
pub use state::{GameState, Step};
pub use types::{CityId, Color, CureStatus, EventKind, PlayerCard, PlayerId, Role};
pub use view::{PlayerSummary, PlayerView};
