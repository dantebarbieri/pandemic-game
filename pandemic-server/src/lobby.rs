use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use pandemic_core::{Game, GameHistory, LoggedAction};
use rand::Rng;
use tokio::sync::{Mutex, watch};

use crate::room::{Room, RoomSnapshot, SharedRoom, Timings, validate_name};
use crate::session::SessionToken;
use crate::store::{Store, StoredGame};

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
    /// Durable game log; `None` keeps everything in memory.
    pub store: Option<Arc<Store>>,
    /// Flipped to `true` when the server begins shutting down.
    pub shutdown: watch::Sender<bool>,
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
            store: None,
            shutdown: watch::channel(false).0,
        }
    }

    pub fn with_store(mut self, store: Option<Arc<Store>>) -> Self {
        self.store = store;
        self
    }

    /// Tell every socket the server is restarting; they close with code 1012.
    pub fn begin_shutdown(&self) {
        self.shutdown.send_replace(true);
    }

    /// Rebuild every live game from the store. A game whose replay fails or
    /// does not reproduce the logged state hash is marked broken and skipped.
    /// Returns the resumed rooms.
    pub fn resume(&self) -> Vec<SharedRoom> {
        let Some(store) = &self.store else {
            return Vec::new();
        };
        let games = match store.live_games() {
            Ok(games) => games,
            Err(e) => {
                tracing::error!("reading live games failed: {e}");
                return Vec::new();
            }
        };
        let mut resumed = Vec::new();
        for stored in games {
            let game_id = stored.game_id.clone();
            match self.resume_one(store, stored) {
                Ok(room) => resumed.push(room),
                Err(reason) => {
                    tracing::error!("game {game_id} cannot be resumed: {reason}");
                    if let Err(e) = store.mark_broken(&game_id) {
                        tracing::error!("marking game {game_id} broken failed: {e}");
                    }
                }
            }
        }
        resumed
    }

    fn resume_one(&self, store: &Arc<Store>, stored: StoredGame) -> Result<SharedRoom, String> {
        let last_hash = stored.actions.last().map(|a| a.state_hash.clone());
        let mut annotations = Vec::with_capacity(stored.actions.len());
        let mut actions = Vec::with_capacity(stored.actions.len());
        for row in stored.actions {
            annotations.push(row.annotation);
            actions.push(LoggedAction {
                actor: row.actor,
                action: row.action,
            });
        }
        let history = GameHistory {
            rules: stored.rules_rev,
            config: stored.config,
            actions,
        };
        let game = Game::replay(&history).map_err(|e| e.to_string())?;
        if let Some(expected) = last_hash
            && game.state_hash() != expected
        {
            return Err(format!(
                "state hash {} does not match the logged {expected}",
                game.state_hash()
            ));
        }
        let snapshot: RoomSnapshot =
            serde_json::from_str(&stored.room).map_err(|e| format!("room snapshot: {e}"))?;
        let code = normalize_code(&stored.room_code);
        if self.rooms.contains_key(&code) {
            return Err(format!("room code {code} is already in use"));
        }
        let room = Room::restore(
            code.clone(),
            snapshot,
            game,
            stored.game_id,
            stored.rev_base,
            annotations,
            self.timings,
            Some(store.clone()),
        );
        for (_, token) in room.human_tokens() {
            self.sessions
                .insert(token, SessionRef { code: code.clone() });
        }
        let shared = Arc::new(Mutex::new(room));
        self.rooms.insert(code.clone(), shared.clone());
        tracing::info!("resumed room {code}");
        Ok(shared)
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
                let room = Room::new(code.clone(), name, token.clone(), self.timings)
                    .with_store(self.store.clone());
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
