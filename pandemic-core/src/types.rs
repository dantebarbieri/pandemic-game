//! Small value types shared by every other module.

use serde::{Deserialize, Serialize};

use crate::data::{CITIES, CityData};

/// Seat index of a player (0-based, turn order).
pub type PlayerId = usize;

/// The four disease colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Color {
    Blue,
    Yellow,
    Black,
    Red,
}

impl Color {
    pub const ALL: [Color; 4] = [Color::Blue, Color::Yellow, Color::Black, Color::Red];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Color::Blue => "Blue",
            Color::Yellow => "Yellow",
            Color::Black => "Black",
            Color::Red => "Red",
        }
    }
}

/// Opaque id of a city: an index into [`CITIES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CityId(pub u8);

impl CityId {
    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn data(self) -> &'static CityData {
        &CITIES[self.index()]
    }

    pub fn name(self) -> &'static str {
        self.data().name
    }

    pub fn color(self) -> Color {
        self.data().color
    }

    pub fn neighbors(self) -> &'static [CityId] {
        self.data().adjacent
    }

    pub fn is_adjacent(self, other: CityId) -> bool {
        self.neighbors().contains(&other)
    }

    pub fn all() -> impl Iterator<Item = CityId> {
        (0..CITIES.len() as u8).map(CityId)
    }
}

/// The seven roles of the base game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    ContingencyPlanner,
    Dispatcher,
    Medic,
    OperationsExpert,
    QuarantineSpecialist,
    Researcher,
    Scientist,
}

impl Role {
    pub const ALL: [Role; 7] = [
        Role::ContingencyPlanner,
        Role::Dispatcher,
        Role::Medic,
        Role::OperationsExpert,
        Role::QuarantineSpecialist,
        Role::Researcher,
        Role::Scientist,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Role::ContingencyPlanner => "Contingency Planner",
            Role::Dispatcher => "Dispatcher",
            Role::Medic => "Medic",
            Role::OperationsExpert => "Operations Expert",
            Role::QuarantineSpecialist => "Quarantine Specialist",
            Role::Researcher => "Researcher",
            Role::Scientist => "Scientist",
        }
    }
}

/// The five event cards of the base game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EventKind {
    Airlift,
    Forecast,
    GovernmentGrant,
    OneQuietNight,
    ResilientPopulation,
}

impl EventKind {
    pub const ALL: [EventKind; 5] = [
        EventKind::Airlift,
        EventKind::Forecast,
        EventKind::GovernmentGrant,
        EventKind::OneQuietNight,
        EventKind::ResilientPopulation,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EventKind::Airlift => "Airlift",
            EventKind::Forecast => "Forecast",
            EventKind::GovernmentGrant => "Government Grant",
            EventKind::OneQuietNight => "One Quiet Night",
            EventKind::ResilientPopulation => "Resilient Population",
        }
    }
}

/// A card in the player deck, a hand, or the player discard pile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum PlayerCard {
    City(CityId),
    Event(EventKind),
    Epidemic,
}

/// Progress of the cure for one disease color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CureStatus {
    Uncured,
    Cured,
    Eradicated,
}

impl CureStatus {
    pub fn is_cured(self) -> bool {
        !matches!(self, CureStatus::Uncured)
    }
}
