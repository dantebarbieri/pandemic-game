use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use rand::Rng;
use tokio::sync::Mutex;

use crate::room::{Room, SharedRoom, Timings, validate_name};
use crate::session::SessionToken;

/// Uppercase consonants and digits without look-alikes (no vowels, so no words).
pub const ROOM_CODE_ALPHABET: &[u8] = b"BCDFGHJKMNPQRSTVWXZ23456789";
pub const ROOM_CODE_LEN: usize = 4;

pub fn random_room_code(rng: &mut impl Rng) -> String {
    (0..ROOM_CODE_LEN)
        .map(|_| ROOM_CODE_ALPHABET[rng.random_range(0..ROOM_CODE_ALPHABET.len())] as char)
        .collect()
}

/// Codes are matched case-insensitively and ignoring surrounding whitespace.
pub fn normalize_code(code: &str) -> String {
    code.trim().to_ascii_uppercase()
}

/// What a session token authenticates: the room it belongs to. Whether the
/// holder is a seated player or a spectator is tracked by the room itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRef {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LobbyError {
    NotFound,
    BadRequest(String),
}

impl std::fmt::Display for LobbyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LobbyError::NotFound => f.write_str("Room not found"),
            LobbyError::BadRequest(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for LobbyError {}

impl From<String> for LobbyError {
    fn from(msg: String) -> Self {
        LobbyError::BadRequest(msg)
    }
}

impl IntoResponse for LobbyError {
    fn into_response(self) -> Response {
        let status = match self {
            LobbyError::NotFound => StatusCode::NOT_FOUND,
            LobbyError::BadRequest(_) => StatusCode::BAD_REQUEST,
        };
        (status, self.to_string()).into_response()
    }
}

pub struct Lobby {
    pub rooms: DashMap<String, SharedRoom>,
    pub sessions: DashMap<String, SessionRef>,
    pub max_rooms: usize,
    pub timings: Timings,
}

impl Lobby {
    pub fn new(max_rooms: usize) -> Self {
        Self::with_timings(max_rooms, Timings::default())
    }

    pub fn with_timings(max_rooms: usize, timings: Timings) -> Self {
        Self {
            rooms: DashMap::new(),
            sessions: DashMap::new(),
            max_rooms,
            timings,
        }
    }

    /// Returns `(room_code, session_token, slot)`; the creator takes slot 0.
    pub fn create_room(
        &self,
        player_name: &str,
    ) -> Result<(String, SessionToken, usize), LobbyError> {
        let name = validate_name(player_name)?;
        if self.rooms.len() >= self.max_rooms {
            return Err(LobbyError::BadRequest(
                "Server is at maximum room capacity".to_string(),
            ));
        }

        let token = SessionToken::new();
        let mut rng = rand::rng();
        loop {
            let code = random_room_code(&mut rng);
            if let Entry::Vacant(slot) = self.rooms.entry(code.clone()) {
                let room = Room::new(code.clone(), name, token.clone(), self.timings);
                slot.insert(Arc::new(Mutex::new(room)));
                self.sessions
                    .insert(token.to_string(), SessionRef { code: code.clone() });
                return Ok((code, token, 0));
            }
        }
    }

    /// Returns `(session_token, slot)`.
    pub async fn join_room(
        &self,
        code: &str,
        player_name: &str,
    ) -> Result<(SessionToken, usize), LobbyError> {
        let name = validate_name(player_name)?;
        let room_ref = self.get_room(code).ok_or(LobbyError::NotFound)?;
        let mut room = room_ref.lock().await;

        let token = SessionToken::new();
        let slot = room.join_player(name, token.clone())?;
        self.sessions.insert(
            token.to_string(),
            SessionRef {
                code: room.code.clone(),
            },
        );
        Ok((token, slot))
    }

    /// Spectators may join in any phase. Returns `(session_token, spectator_index)`.
    pub async fn spectate_room(
        &self,
        code: &str,
        player_name: &str,
    ) -> Result<(SessionToken, usize), LobbyError> {
        let name = validate_name(player_name)?;
        let room_ref = self.get_room(code).ok_or(LobbyError::NotFound)?;
        let mut room = room_ref.lock().await;

        let token = SessionToken::new();
        let idx = room.add_spectator(name, token.clone())?;
        self.sessions.insert(
            token.to_string(),
            SessionRef {
                code: room.code.clone(),
            },
        );
        Ok((token, idx))
    }

    pub fn get_session(&self, token: &str) -> Option<SessionRef> {
        self.sessions.get(token).map(|entry| entry.clone())
    }

    pub fn get_room(&self, code: &str) -> Option<SharedRoom> {
        self.rooms
            .get(&normalize_code(code))
            .map(|entry| entry.clone())
    }

    /// Release timed-out seats and drop abandoned rooms. Uses `try_lock` so a
    /// room in active use is simply looked at again on the next pass.
    pub fn cleanup_stale_rooms(&self, finished_timeout: Duration, disconnect_timeout: Duration) {
        let mut to_remove = Vec::new();

        for entry in self.rooms.iter() {
            let Ok(mut room) = entry.value().try_lock() else {
                continue;
            };
            for token in room.reap() {
                self.sessions.remove(&token);
            }
            if room.is_stale(finished_timeout, disconnect_timeout) {
                room.close("This room was closed due to inactivity");
                for token in room.tokens() {
                    self.sessions.remove(&token);
                }
                to_remove.push(entry.key().clone());
            }
        }

        for code in to_remove {
            self.rooms.remove(&code);
            tracing::info!("Cleaned up stale room: {code}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_codes_use_the_safe_alphabet() {
        let mut rng = rand::rng();
        for _ in 0..500 {
            let code = random_room_code(&mut rng);
            assert_eq!(code.len(), ROOM_CODE_LEN);
            assert!(
                code.bytes().all(|b| ROOM_CODE_ALPHABET.contains(&b)),
                "{code}"
            );
            assert!(!code.contains(['A', 'E', 'I', 'O', 'U', '0', '1', 'L']));
        }
    }

    #[test]
    fn codes_are_unique_within_a_lobby() {
        let lobby = Lobby::new(1000);
        let mut codes = std::collections::HashSet::new();
        for i in 0..200 {
            let (code, _, _) = lobby.create_room(&format!("P{i}")).unwrap();
            assert!(codes.insert(code));
        }
    }

    #[test]
    fn code_lookup_ignores_case_and_whitespace() {
        let lobby = Lobby::new(10);
        let (code, _, _) = lobby.create_room("Alice").unwrap();
        assert!(
            lobby
                .get_room(&format!(" {} ", code.to_lowercase()))
                .is_some()
        );
        assert!(lobby.get_room("????").is_none());
    }

    #[test]
    fn create_room_validates_the_name_and_capacity() {
        let lobby = Lobby::new(1);
        assert!(matches!(
            lobby.create_room("   "),
            Err(LobbyError::BadRequest(_))
        ));
        assert!(lobby.create_room("Alice").is_ok());
        assert!(matches!(
            lobby.create_room("Bob"),
            Err(LobbyError::BadRequest(_))
        ));
    }
}
