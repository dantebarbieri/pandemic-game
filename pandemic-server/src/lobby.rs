use std::collections::HashMap;
use std::sync::{Arc, Mutex as SyncMutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use pandemic_core::{Game, GameHistory, LoggedAction};
use rand::Rng;
use tokio::sync::{Mutex, watch};
use uuid::Uuid;

use crate::history;
use crate::limits::{self, Limiter};
use crate::room::{
    self, Identity, Room, RoomPhase, RoomSnapshot, Services, SharedRoom, Timings, Who,
    validate_name,
};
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
    /// Quiesced for a deploy; retry after this many milliseconds.
    Paused(u64),
    /// Draining before a deploy: no new rooms until it is over.
    Draining,
    /// A bearer token was sent but is not valid.
    Unauthorized,
    /// A bearer token cannot be checked until accounts is reachable again.
    Unchecked,
}

impl std::fmt::Display for LobbyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LobbyError::NotFound => f.write_str("Room not found"),
            LobbyError::BadRequest(msg) => f.write_str(msg),
            LobbyError::Paused(_) => f.write_str("updating"),
            LobbyError::Draining => {
                f.write_str("The server is about to update. Try again in a few minutes.")
            }
            LobbyError::Unauthorized => f.write_str("Sign in again"),
            LobbyError::Unchecked => {
                f.write_str("Your account could not be checked. Try again in a moment.")
            }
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
            LobbyError::Unauthorized => StatusCode::UNAUTHORIZED,
            LobbyError::Unchecked => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    [(axum::http::header::RETRY_AFTER, "2".to_string())],
                    self.to_string(),
                )
                    .into_response();
            }
            LobbyError::Draining => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    [(axum::http::header::RETRY_AFTER, "60".to_string())],
                    self.to_string(),
                )
                    .into_response();
            }
            LobbyError::Paused(ms) => {
                let secs = ms.div_ceil(1000).max(1).to_string();
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    [(axum::http::header::RETRY_AFTER, secs)],
                    "updating",
                )
                    .into_response();
            }
        };
        (status, self.to_string()).into_response()
    }
}

pub struct Lobby {
    pub rooms: DashMap<String, SharedRoom>,
    pub sessions: DashMap<String, SessionRef>,
    /// Room code per party link. An entry lives exactly as long as its room.
    parties: SyncMutex<HashMap<Uuid, String>>,
    pub max_rooms: usize,
    pub timings: Timings,
    /// Durable game log; `None` keeps everything in memory.
    pub store: Option<Arc<Store>>,
    /// Flipped to `true` when the server begins shutting down.
    pub shutdown: watch::Sender<bool>,
    /// Accounts and the deploy barrier, shared with every room.
    pub services: Services,
    /// Browser-played game submissions per account (`POST /api/history/local`).
    pub local_limits: crate::local::RateLimiter,
    /// Replay links changed, and shared replays opened, per client address.
    pub share_limit: Limiter,
    pub shared_view_limit: Limiter,
}

/// A room a signed-in account holds a place in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRoom {
    pub code: String,
    pub phase: &'static str,
    pub spectator: bool,
    pub rated: bool,
}

impl Lobby {
    pub fn new(max_rooms: usize) -> Self {
        Self::with_timings(max_rooms, Timings::default())
    }

    pub fn with_timings(max_rooms: usize, timings: Timings) -> Self {
        Self {
            rooms: DashMap::new(),
            sessions: DashMap::new(),
            parties: SyncMutex::default(),
            max_rooms,
            timings,
            store: None,
            shutdown: watch::channel(false).0,
            services: Services::default(),
            local_limits: Default::default(),
            share_limit: Limiter::new(limits::MAX_SHARES),
            shared_view_limit: Limiter::new(limits::MAX_SHARED_VIEWS),
        }
    }

    pub fn with_store(mut self, store: Option<Arc<Store>>) -> Self {
        self.store = store;
        self.gate_store();
        self
    }

    pub fn with_services(mut self, services: Services) -> Self {
        self.services = services;
        self.gate_store();
        self
    }

    fn gate_store(&self) {
        if let Some(store) = &self.store {
            store.set_gate(self.services.quiesce.clone());
        }
    }

    fn check_paused(&self) -> Result<(), LobbyError> {
        match self.services.quiesce.retry_after_ms() {
            Some(ms) => Err(LobbyError::Paused(ms)),
            None => Ok(()),
        }
    }

    /// Credit a finished deploy pause to every room's timers (§8.5).
    pub async fn credit_pause(&self, paused: Duration) {
        let rooms: Vec<SharedRoom> = self.rooms.iter().map(|e| e.value().clone()).collect();
        for room in rooms {
            room.lock().await.credit_pause(paused);
        }
    }

    /// Rooms with a game in progress.
    pub async fn games_in_progress(&self) -> usize {
        let rooms: Vec<SharedRoom> = self.rooms.iter().map(|e| e.value().clone()).collect();
        let mut n = 0;
        for room in rooms {
            if room.lock().await.phase == RoomPhase::Playing {
                n += 1;
            }
        }
        n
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
            let abandoned = self.abandoned_history(&stored);
            match self.resume_one(store, stored) {
                Ok(room) => {
                    if let Err(e) = store.mark_resumed(&game_id) {
                        tracing::error!("recovering the ledger of game {game_id} failed: {e}");
                    }
                    resumed.push(room);
                }
                Err(reason) => {
                    tracing::error!("game {game_id} cannot be resumed: {reason}");
                    if let Err(e) = store.mark_broken(&game_id, abandoned) {
                        tracing::error!("marking game {game_id} broken failed: {e}");
                    }
                }
            }
        }
        resumed
    }

    /// The history report of a stored game that cannot be resumed: no result.
    fn abandoned_history(&self, stored: &StoredGame) -> Option<game_accounts::HistoryReport> {
        let accounts = self.services.accounts.as_deref()?;
        let snapshot: RoomSnapshot = serde_json::from_str(&stored.room).ok()?;
        let history = GameHistory {
            rules: stored.rules_rev,
            config: stored.config.clone(),
            actions: stored
                .actions
                .iter()
                .map(|row| LoggedAction {
                    actor: row.actor,
                    action: row.action.clone(),
                })
                .collect(),
        };
        let human_moved = room::human_moved_in(&snapshot, &history);
        let seats = room::seat_infos(
            snapshot
                .game_slots
                .iter()
                .map(|slot| snapshot.slots.get(*slot).cloned().flatten()),
            None,
            Some(accounts),
        );
        history::build(history::Input {
            seats,
            rated: stored.rated,
            difficulty: stored.config.difficulty,
            started_at: snapshot.started_at,
            moves: stored.actions.len() as u64,
            human_moved,
            ending: history::Ending::Abandoned,
            state: None,
        })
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
        )
        .with_services(self.services.clone());
        for (_, token) in room.human_tokens() {
            self.sessions
                .insert(token, SessionRef { code: code.clone() });
        }
        if let Some(party) = room.party {
            self.parties.lock().unwrap().insert(party, code.clone());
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
        self.create_room_as(player_name, None, false)
    }

    /// [`Lobby::create_room`] for a signed-in creator, optionally rated.
    pub fn create_room_as(
        &self,
        player_name: &str,
        identity: Option<Identity>,
        rated: bool,
    ) -> Result<(String, SessionToken, usize), LobbyError> {
        self.open_room(player_name, identity, rated, None)
    }

    fn open_room(
        &self,
        player_name: &str,
        identity: Option<Identity>,
        rated: bool,
        party: Option<Uuid>,
    ) -> Result<(String, SessionToken, usize), LobbyError> {
        self.check_paused()?;
        if self.services.draining() {
            return Err(LobbyError::Draining);
        }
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
                    .with_store(self.store.clone())
                    .with_services(self.services.clone())
                    .with_party(party)
                    .with_owner(identity, rated)?;
                slot.insert(Arc::new(Mutex::new(room)));
                self.sessions
                    .insert(token.to_string(), SessionRef { code: code.clone() });
                return Ok((code, token, 0));
            }
        }
    }

    /// Join the party's room, or open a casual one if it has none. Returns
    /// `(room_code, session_token, slot, created)`.
    pub async fn open_party_as(
        &self,
        party: Uuid,
        player_name: &str,
        identity: Option<Identity>,
    ) -> Result<(String, SessionToken, usize, bool), LobbyError> {
        loop {
            // Looked up and created under one lock, so two people opening the
            // link at once land in the same room.
            let code = {
                let mut parties = self.parties.lock().unwrap();
                match parties.get(&party) {
                    Some(code) => code.clone(),
                    None => {
                        let (code, token, slot) =
                            self.open_room(player_name, identity, false, Some(party))?;
                        parties.insert(party, code.clone());
                        return Ok((code, token, slot, true));
                    }
                }
            };
            match self.join_room_as(&code, player_name, identity).await {
                // The room closed in between: open a new one.
                Err(LobbyError::NotFound) => continue,
                joined => return joined.map(|(token, slot)| (code, token, slot, false)),
            }
        }
    }

    /// The code of the party's live room, if any.
    pub fn party_room(&self, party: Uuid) -> Option<String> {
        self.parties.lock().unwrap().get(&party).cloned()
    }

    /// Returns `(session_token, slot)`.
    pub async fn join_room(
        &self,
        code: &str,
        player_name: &str,
    ) -> Result<(SessionToken, usize), LobbyError> {
        self.join_room_as(code, player_name, None).await
    }

    /// [`Lobby::join_room`] for a signed-in player. An account that already
    /// holds a seat here gets that seat back instead of a second one.
    pub async fn join_room_as(
        &self,
        code: &str,
        player_name: &str,
        identity: Option<Identity>,
    ) -> Result<(SessionToken, usize), LobbyError> {
        let name = validate_name(player_name)?;
        let room_ref = self.get_room(code).ok_or(LobbyError::NotFound)?;
        let mut room = room_ref.lock().await;
        if let Some(id) = identity
            && let Some((Who::Player(slot), token)) = room.token_of_account(id.account_id)
        {
            return Ok((SessionToken::from(token), slot));
        }

        let token = SessionToken::new();
        let slot = room.join_player_as(name, token.clone(), identity)?;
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
        self.spectate_room_as(code, player_name, None).await
    }

    pub async fn spectate_room_as(
        &self,
        code: &str,
        player_name: &str,
        identity: Option<Identity>,
    ) -> Result<(SessionToken, usize), LobbyError> {
        let name = validate_name(player_name)?;
        let room_ref = self.get_room(code).ok_or(LobbyError::NotFound)?;
        let mut room = room_ref.lock().await;
        if let Some(id) = identity
            && let Some((Who::Spectator(idx), token)) = room.token_of_account(id.account_id)
        {
            return Ok((SessionToken::from(token), idx));
        }

        let token = SessionToken::new();
        let idx = room.add_spectator_as(name, token.clone(), identity)?;
        self.sessions.insert(
            token.to_string(),
            SessionRef {
                code: room.code.clone(),
            },
        );
        Ok((token, idx))
    }

    /// Every room `account` holds a place in, for "resume your games".
    pub async fn rooms_of(&self, account: game_accounts::AccountId) -> Vec<AccountRoom> {
        let rooms: Vec<SharedRoom> = self.rooms.iter().map(|e| e.value().clone()).collect();
        let mut found = Vec::new();
        for room in rooms {
            let room = room.lock().await;
            if let Some((who, _)) = room.token_of_account(account) {
                found.push(AccountRoom {
                    code: room.code.clone(),
                    phase: room.phase_label(),
                    spectator: matches!(who, Who::Spectator(_)),
                    rated: room.rated,
                });
            }
        }
        found.sort_by(|a, b| a.code.cmp(&b.code));
        found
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

        // Closing a room saves, so the list of rooms must not stay locked.
        let rooms: Vec<(String, SharedRoom)> = self
            .rooms
            .iter()
            .map(|e| (e.key().clone(), e.value().clone()))
            .collect();
        for (code, room) in rooms {
            let Ok(mut room) = room.try_lock() else {
                continue;
            };
            for token in room.reap() {
                self.sessions.remove(&token);
            }
            if room.is_stale(finished_timeout, disconnect_timeout) && room.may_close() {
                room.close("This room was closed due to inactivity");
                for token in room.tokens() {
                    self.sessions.remove(&token);
                }
                to_remove.push(code);
            }
        }

        if !to_remove.is_empty() {
            self.parties
                .lock()
                .unwrap()
                .retain(|_, code| !to_remove.contains(code));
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
