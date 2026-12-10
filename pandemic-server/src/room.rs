use std::sync::Arc;
use std::time::{Duration, Instant};

use pandemic_core::{
    Difficulty, ErrorKind, Game, GameConfig, Outcome, PlayerAction, PlayerId, RuleError,
};
use rand::Rng;
use tokio::sync::{Mutex, mpsc};

pub use crate::messages::RoomPhase;
use crate::messages::{LobbyPlayer, LobbySpectator, RoomLobbyState, ServerMessage};
use crate::session::SessionToken;

pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 6;
pub const MAX_SPECTATORS: usize = 32;
pub const MAX_NAME_CHARS: usize = 24;

const LOBBY_IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// How long disconnected people are tolerated before the room reacts.
#[derive(Debug, Clone, Copy)]
pub struct Timings {
    /// Lobby only: a seat that has been disconnected this long is released.
    pub disconnect_grace: Duration,
    /// A disconnected host hands the room to a connected player after this long.
    pub host_handoff: Duration,
    /// A disconnected spectator is dropped after this long, in any phase.
    pub spectator_grace: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            disconnect_grace: Duration::from_secs(60),
            host_handoff: Duration::from_secs(30),
            spectator_grace: Duration::from_secs(300),
        }
    }
}

pub type Outbox = mpsc::UnboundedSender<ServerMessage>;

#[derive(Debug)]
pub struct Connection {
    pub id: u64,
    pub tx: Outbox,
}

/// A seated player or a spectator. The token is their identity.
#[derive(Debug)]
pub struct Member {
    pub name: String,
    pub token: SessionToken,
    pub conn: Option<Connection>,
    pub disconnected_at: Option<Instant>,
}

impl Member {
    fn new(name: String, token: SessionToken) -> Self {
        Self {
            name,
            token,
            conn: None,
            // Counts from the moment of joining so a seat that never connects is reaped.
            disconnected_at: Some(Instant::now()),
        }
    }

    pub fn connected(&self) -> bool {
        self.conn.is_some()
    }

    fn disconnect_secs(&self) -> Option<u64> {
        if self.connected() {
            None
        } else {
            self.disconnected_at.map(|t| t.elapsed().as_secs())
        }
    }
}

/// Who a session token currently is inside a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Player(usize),
    Spectator(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomError {
    pub code: &'static str,
    pub message: String,
}

impl RoomError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn bad_request(message: impl Into<String>) -> Self {
        Self::new("BadRequest", message)
    }

    fn wrong_phase(message: impl Into<String>) -> Self {
        Self::new("WrongPhase", message)
    }

    fn not_host() -> Self {
        Self::new("NotHost", "Only the host can do that")
    }

    fn not_seated() -> Self {
        Self::new("NotSeated", "You are not seated in this room")
    }
}

impl std::fmt::Display for RoomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RoomError {}

impl From<RuleError> for RoomError {
    fn from(e: RuleError) -> Self {
        Self::new(error_code(e.kind), e.message)
    }
}

pub fn error_code(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::GameOver => "GameOver",
        ErrorKind::WrongPhase => "WrongPhase",
        ErrorKind::NotYourTurn => "NotYourTurn",
        ErrorKind::NoActionsLeft => "NoActionsLeft",
        ErrorKind::UnknownPlayer => "UnknownPlayer",
        ErrorKind::MissingCard => "MissingCard",
        ErrorKind::IllegalTarget => "IllegalTarget",
        ErrorKind::IllegalAction => "IllegalAction",
    }
}

/// Trim, drop control characters and cap at [`MAX_NAME_CHARS`].
pub fn validate_name(raw: &str) -> Result<String, String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let capped: String = cleaned.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = capped.trim().to_string();
    if name.is_empty() {
        Err("Name cannot be empty".to_string())
    } else {
        Ok(name)
    }
}

pub struct Room {
    pub code: String,
    pub phase: RoomPhase,
    pub difficulty: Difficulty,
    /// Slot of the host; `None` only while nobody is seated.
    pub creator: Option<usize>,
    /// Six stable lobby slots.
    pub slots: Vec<Option<Member>>,
    pub spectators: Vec<Member>,
    pub game: Option<Game>,
    /// Added to the game's revision so revisions never repeat within a room.
    rev_base: u64,
    /// `PlayerId` -> lobby slot for the current game, ascending by slot.
    pub game_slots: Vec<usize>,
    pub last_outcome: Option<Outcome>,
    pub last_activity: Instant,
    pub timings: Timings,
    next_conn_id: u64,
}

pub type SharedRoom = Arc<Mutex<Room>>;

impl Room {
    pub fn new(code: String, creator_name: String, token: SessionToken, timings: Timings) -> Self {
        let mut slots: Vec<Option<Member>> = (0..MAX_PLAYERS).map(|_| None).collect();
        slots[0] = Some(Member::new(creator_name, token));
        Room {
            code,
            phase: RoomPhase::Lobby,
            difficulty: Difficulty::Standard,
            creator: Some(0),
            slots,
            spectators: Vec::new(),
            game: None,
            rev_base: 0,
            game_slots: Vec::new(),
            last_outcome: None,
            last_activity: Instant::now(),
            timings,
            next_conn_id: 0,
        }
    }

    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn phase_label(&self) -> &'static str {
        self.phase.label()
    }

    pub fn seated_count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub fn anyone_connected(&self) -> bool {
        self.members().any(|(_, m)| m.connected())
    }

    pub fn who(&self, token: &str) -> Option<Who> {
        let seat = self
            .slots
            .iter()
            .position(|m| m.as_ref().is_some_and(|m| m.token.as_str() == token));
        if let Some(slot) = seat {
            return Some(Who::Player(slot));
        }
        self.spectators
            .iter()
            .position(|s| s.token.as_str() == token)
            .map(Who::Spectator)
    }

    fn member(&self, who: Who) -> Option<&Member> {
        match who {
            Who::Player(slot) => self.slots.get(slot)?.as_ref(),
            Who::Spectator(idx) => self.spectators.get(idx),
        }
    }

    fn member_mut(&mut self, who: Who) -> Option<&mut Member> {
        match who {
            Who::Player(slot) => self.slots.get_mut(slot)?.as_mut(),
            Who::Spectator(idx) => self.spectators.get_mut(idx),
        }
    }

    fn members(&self) -> impl Iterator<Item = (Who, &Member)> {
        let players = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, m)| m.as_ref().map(|m| (Who::Player(slot), m)));
        let watchers = self
            .spectators
            .iter()
            .enumerate()
            .map(|(idx, m)| (Who::Spectator(idx), m));
        players.chain(watchers)
    }

    fn name_taken(&self, name: &str) -> bool {
        self.members()
            .any(|(_, m)| m.name.to_lowercase() == name.to_lowercase())
    }

    fn pid_of_slot(&self, slot: usize) -> Option<PlayerId> {
        self.game_slots.iter().position(|s| *s == slot)
    }

    fn viewer_of(&self, who: Who) -> Option<PlayerId> {
        match who {
            Who::Player(slot) => self.pid_of_slot(slot),
            Who::Spectator(_) => None,
        }
    }

    // ─── Joining ────────────────────────────────────────────────────

    /// Seat a new player in the lowest free slot. Lobby only.
    pub fn join_player(&mut self, name: String, token: SessionToken) -> Result<usize, String> {
        if self.phase != RoomPhase::Lobby {
            return Err("Game already started".to_string());
        }
        if self.name_taken(&name) {
            return Err("That name is already taken in this room".to_string());
        }
        let slot = self
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or_else(|| "Room is full".to_string())?;
        self.slots[slot] = Some(Member::new(name.clone(), token));
        if self.creator.is_none() {
            self.creator = Some(slot);
        }
        self.touch();
        self.broadcast(
            &ServerMessage::PlayerJoined {
                player_index: slot,
                name,
            },
            None,
        );
        self.broadcast_lobby_state();
        Ok(slot)
    }

    /// Spectators may join in any phase. Returns their index in the list.
    pub fn add_spectator(&mut self, name: String, token: SessionToken) -> Result<usize, String> {
        if self.name_taken(&name) {
            return Err("That name is already taken in this room".to_string());
        }
        if self.spectators.len() >= MAX_SPECTATORS {
            return Err("Too many spectators".to_string());
        }
        self.spectators.push(Member::new(name, token));
        self.touch();
        self.broadcast_lobby_state();
        Ok(self.spectators.len() - 1)
    }

    // ─── Connections ────────────────────────────────────────────────

    /// Bind a socket to a token, replacing any previous socket for it, and queue
    /// the initial `RoomState` (+ `GameState` when a game exists) on it.
    pub fn attach(&mut self, token: &str, tx: Outbox) -> Option<(Who, u64)> {
        let who = self.who(token)?;
        self.next_conn_id += 1;
        let id = self.next_conn_id;
        let member = self.member_mut(who)?;
        // Tell the old connection why it is going, then drop its sender to end its socket loop.
        if let Some(old) = member.conn.replace(Connection { id, tx }) {
            let _ = old.tx.send(ServerMessage::Replaced);
        }
        member.disconnected_at = None;
        self.touch();

        self.send_to(
            who,
            ServerMessage::RoomState {
                state: self.lobby_state(),
            },
        );
        self.send_game_state(who);

        if let Who::Player(slot) = who {
            self.broadcast(
                &ServerMessage::PlayerReconnected { player_index: slot },
                Some(id),
            );
        }
        self.broadcast_lobby_state_except(Some(id));
        Some((who, id))
    }

    /// Current client-visible revision; `None` without a game.
    pub fn rev(&self) -> Option<u64> {
        self.game.as_ref().map(|g| self.rev_base + g.revision())
    }

    /// Send `who` a fresh `GameState` when a game exists.
    fn send_game_state(&self, who: Who) {
        if let (Some(game), Some(rev)) = (&self.game, self.rev()) {
            self.send_to(
                who,
                ServerMessage::GameState {
                    rev,
                    state: Box::new(game.state().view(self.viewer_of(who))),
                },
            );
        }
    }

    /// Mark a socket gone. Returns `None` when it was already replaced or removed.
    pub fn detach(&mut self, token: &str, conn_id: u64) -> Option<Detached> {
        let who = self.who(token)?;
        let was_host = matches!(who, Who::Player(slot) if self.creator == Some(slot));
        let member = self.member_mut(who)?;
        if member.conn.as_ref().map(|c| c.id) != Some(conn_id) {
            return None;
        }
        member.conn = None;
        member.disconnected_at = Some(Instant::now());
        self.touch();

        if let Who::Player(slot) = who {
            self.broadcast(&ServerMessage::PlayerLeft { player_index: slot }, None);
        }
        self.broadcast_lobby_state();
        Some(Detached { who, was_host })
    }

    /// Release what has been disconnected too long and hand the host role to a
    /// connected player if needed. Returns the session tokens that were removed.
    pub fn reap(&mut self) -> Vec<String> {
        let mut removed = Vec::new();
        let mut changed = false;
        let grace = self.timings.disconnect_grace;
        let spectator_grace = self.timings.spectator_grace;
        let expired = |m: &Member, limit: Duration| {
            m.conn.is_none() && m.disconnected_at.is_some_and(|t| t.elapsed() >= limit)
        };

        if self.phase == RoomPhase::Lobby {
            for slot in 0..self.slots.len() {
                if self.slots[slot].as_ref().is_some_and(|m| expired(m, grace))
                    && let Some(m) = self.release_slot(slot)
                {
                    removed.push(m.token.to_string());
                    changed = true;
                }
            }
        }

        let before = self.spectators.len();
        self.spectators.retain(|m| {
            let gone = expired(m, spectator_grace);
            if gone {
                removed.push(m.token.to_string());
            }
            !gone
        });
        changed |= self.spectators.len() != before;

        changed |= self.hand_off_absent_host();

        if changed {
            self.touch();
            self.broadcast_lobby_state();
        }
        removed
    }

    pub fn is_stale(&self, finished_timeout: Duration, disconnect_timeout: Duration) -> bool {
        let elapsed = self.last_activity.elapsed();
        let abandoned = !self.anyone_connected() && elapsed > disconnect_timeout;
        match self.phase {
            RoomPhase::Lobby => abandoned || elapsed > LOBBY_IDLE_TIMEOUT,
            RoomPhase::Playing => abandoned,
            RoomPhase::Finished => abandoned || elapsed > finished_timeout,
        }
    }

    /// Tell everyone still connected that the room is gone and drop their sockets.
    pub fn close(&mut self, reason: &str) {
        self.broadcast(
            &ServerMessage::Kicked {
                reason: reason.to_string(),
            },
            None,
        );
        for m in self.slots.iter_mut().flatten().chain(&mut self.spectators) {
            m.conn = None;
        }
    }

    pub fn tokens(&self) -> Vec<String> {
        self.members().map(|(_, m)| m.token.to_string()).collect()
    }

    // ─── Host ───────────────────────────────────────────────────────

    fn require_host(&self, token: &str) -> Result<usize, RoomError> {
        match self.who(token) {
            Some(Who::Player(slot)) if self.creator == Some(slot) => Ok(slot),
            Some(_) => Err(RoomError::not_host()),
            None => Err(RoomError::not_seated()),
        }
    }

    fn release_slot(&mut self, slot: usize) -> Option<Member> {
        let member = self.slots.get_mut(slot)?.take()?;
        if self.creator == Some(slot) {
            self.elect_host();
        }
        Some(member)
    }

    fn elect_host(&mut self) {
        let connected = self
            .slots
            .iter()
            .position(|m| m.as_ref().is_some_and(Member::connected));
        self.creator = connected.or_else(|| self.slots.iter().position(Option::is_some));
    }

    /// A host who stayed away past the handoff delay yields to a connected player.
    fn hand_off_absent_host(&mut self) -> bool {
        let Some(host) = self.creator else {
            return false;
        };
        let absent = self.slots[host].as_ref().is_some_and(|m| {
            m.conn.is_none()
                && m.disconnected_at
                    .is_some_and(|t| t.elapsed() >= self.timings.host_handoff)
        });
        if !absent {
            return false;
        }
        let successor = self
            .slots
            .iter()
            .position(|m| m.as_ref().is_some_and(Member::connected));
        match successor {
            Some(slot) => {
                self.creator = Some(slot);
                true
            }
            None => false,
        }
    }

    pub fn set_difficulty(&mut self, token: &str, difficulty: Difficulty) -> Result<(), RoomError> {
        self.require_host(token)?;
        self.require_lobby("change the difficulty")?;
        self.difficulty = difficulty;
        self.touch();
        self.broadcast_lobby_state();
        Ok(())
    }

    /// Legacy `SetOpenHands` from a client built before hands became always
    /// public: asking for public hands changes nothing, anything else is refused
    /// so an old client cannot believe it made hands private.
    pub fn set_open_hands(&self, open_hands: Option<bool>) -> Result<(), RoomError> {
        if open_hands == Some(true) {
            return Ok(());
        }
        Err(RoomError::bad_request(
            "Hands are always public. Reload the page to update the app.",
        ))
    }

    /// Returns the kicked player's session token.
    pub fn kick_player(&mut self, token: &str, slot: usize) -> Result<String, RoomError> {
        let host = self.require_host(token)?;
        self.require_lobby("kick players")?;
        if slot == host {
            return Err(RoomError::bad_request("You cannot kick yourself"));
        }
        if self.slots.get(slot).is_none_or(Option::is_none) {
            return Err(RoomError::bad_request("That slot is empty"));
        }
        let member = self.release_slot(slot).expect("slot checked above");
        Self::notify_kicked(&member, "You were kicked by the host");
        self.touch();
        self.broadcast_lobby_state();
        Ok(member.token.to_string())
    }

    /// Returns the kicked spectator's session token.
    pub fn kick_spectator(&mut self, token: &str, idx: usize) -> Result<String, RoomError> {
        self.require_host(token)?;
        if idx >= self.spectators.len() {
            return Err(RoomError::bad_request("No such spectator"));
        }
        let member = self.spectators.remove(idx);
        Self::notify_kicked(&member, "You were removed by the host");
        self.touch();
        self.broadcast_lobby_state();
        Ok(member.token.to_string())
    }

    pub fn promote_host(&mut self, token: &str, slot: usize) -> Result<(), RoomError> {
        self.require_host(token)?;
        if self.slots.get(slot).is_none_or(Option::is_none) {
            return Err(RoomError::bad_request("That slot is empty"));
        }
        self.creator = Some(slot);
        self.touch();
        self.broadcast_lobby_state();
        Ok(())
    }

    fn notify_kicked(member: &Member, reason: &str) {
        if let Some(conn) = &member.conn {
            let _ = conn.tx.send(ServerMessage::Kicked {
                reason: reason.to_string(),
            });
        }
    }

    fn require_lobby(&self, what: &str) -> Result<(), RoomError> {
        if self.phase == RoomPhase::Lobby {
            Ok(())
        } else {
            Err(RoomError::wrong_phase(format!(
                "Cannot {what} outside the lobby"
            )))
        }
    }

    // ─── Seats (lobby) ──────────────────────────────────────────────

    /// Move to an empty slot. Seated players and spectators; lobby only.
    pub fn take_slot(&mut self, token: &str, slot: usize) -> Result<(), RoomError> {
        let who = self.who(token).ok_or_else(RoomError::not_seated)?;
        self.require_lobby("change seats")?;
        if slot >= MAX_PLAYERS {
            return Err(RoomError::bad_request("Invalid slot"));
        }
        if self.slots[slot].is_some() {
            if who == Who::Player(slot) {
                return Err(RoomError::bad_request("You already sit in that slot"));
            }
            if self.seated_count() == MAX_PLAYERS {
                return Err(RoomError::new("RoomFull", "All slots are taken"));
            }
            return Err(RoomError::bad_request("That slot is taken"));
        }
        match who {
            Who::Player(from) => {
                self.slots[slot] = self.slots[from].take();
                if self.creator == Some(from) {
                    self.creator = Some(slot);
                }
            }
            Who::Spectator(idx) => {
                self.slots[slot] = Some(self.spectators.remove(idx));
                if self.creator.is_none() {
                    self.creator = Some(slot);
                }
            }
        }
        self.touch();
        self.broadcast_lobby_state();
        Ok(())
    }

    /// Give up the seat and watch instead. Lobby only.
    pub fn become_spectator(&mut self, token: &str) -> Result<(), RoomError> {
        let Some(Who::Player(slot)) = self.who(token) else {
            return Err(RoomError::not_seated());
        };
        self.require_lobby("change seats")?;
        if self.spectators.len() >= MAX_SPECTATORS {
            return Err(RoomError::bad_request("Too many spectators"));
        }
        let member = self.release_slot(slot).expect("seat found above");
        self.spectators.push(member);
        self.touch();
        self.broadcast_lobby_state();
        Ok(())
    }

    // ─── Game lifecycle ─────────────────────────────────────────────

    pub fn start_game(&mut self, token: &str) -> Result<(), RoomError> {
        self.require_host(token)?;
        if self.phase != RoomPhase::Lobby {
            return Err(RoomError::wrong_phase("A game is already in progress"));
        }
        let seated: Vec<usize> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, m)| m.as_ref().map(|_| slot))
            .collect();
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&seated.len()) {
            return Err(RoomError::new(
                "NeedPlayers",
                format!("Need {MIN_PLAYERS}-{MAX_PLAYERS} seated players to start"),
            ));
        }

        let seed: u64 = rand::rng().random();
        let config = GameConfig::new(seated.len(), self.difficulty, seed);
        let game = Game::new(config).map_err(|e| RoomError::bad_request(e.to_string()))?;

        self.game = Some(game);
        self.game_slots = seated;
        self.phase = RoomPhase::Playing;
        self.last_outcome = None;
        self.touch();

        self.broadcast_lobby_state();
        let rev = self.rev_base;
        self.broadcast_game(|game, viewer| {
            let state = game.state();
            ServerMessage::GameStarted {
                rev,
                events: game.start_events().to_vec(),
                state: Box::new(state.view(viewer)),
            }
        });
        Ok(())
    }

    /// Run an action for the connection's own seat and broadcast the result.
    /// `rev` must equal the room's current revision, otherwise the sender gets
    /// a fresh `GameState` and a `StaleState` error.
    pub fn apply_action(
        &mut self,
        token: &str,
        rev: u64,
        action: PlayerAction,
    ) -> Result<(), RoomError> {
        let Some(who @ Who::Player(slot)) = self.who(token) else {
            return Err(RoomError::not_seated());
        };
        let Some(actor) = self.pid_of_slot(slot) else {
            return Err(RoomError::wrong_phase("No game in progress"));
        };
        let current = self
            .rev()
            .ok_or_else(|| RoomError::wrong_phase("No game in progress"))?;
        if rev != current {
            self.send_game_state(who);
            return Err(RoomError::new(
                "StaleState",
                "The game changed since you last saw it",
            ));
        }
        let game = self.game.as_mut().expect("checked above");
        let events = game.apply(actor, action.clone())?;
        let outcome = game.state().outcome;
        let rev = self.rev_base + game.revision();
        self.touch();

        self.broadcast_game(|game, viewer| {
            let state = game.state();
            ServerMessage::ActionApplied {
                rev,
                player: actor,
                action: state.redact_action(viewer, actor, &action),
                events: events.clone(),
                state: Box::new(state.view(viewer)),
            }
        });

        if let Some(outcome) = outcome {
            self.phase = RoomPhase::Finished;
            self.last_outcome = Some(outcome);
            self.broadcast_lobby_state();
        }
        Ok(())
    }

    /// `PlayAgain`: finished game back to the lobby with the same people seated.
    pub fn play_again(&mut self, token: &str) -> Result<(), RoomError> {
        self.require_host(token)?;
        if self.phase != RoomPhase::Finished {
            return Err(RoomError::wrong_phase("The game is not finished"));
        }
        self.back_to_lobby();
        Ok(())
    }

    /// `ReturnToLobby`: abandon or leave a game, keeping the seats.
    pub fn return_to_lobby(&mut self, token: &str) -> Result<(), RoomError> {
        self.require_host(token)?;
        match self.phase {
            RoomPhase::Lobby => return Err(RoomError::wrong_phase("Already in the lobby")),
            RoomPhase::Playing => self.last_outcome = None,
            RoomPhase::Finished => {}
        }
        self.back_to_lobby();
        Ok(())
    }

    fn back_to_lobby(&mut self) {
        if let Some(game) = self.game.take() {
            self.rev_base += game.revision() + 1;
        }
        self.game_slots.clear();
        self.phase = RoomPhase::Lobby;
        // Seats that were waited for during the game get a fresh lobby grace period.
        for m in self.slots.iter_mut().flatten() {
            if m.conn.is_none() {
                m.disconnected_at = Some(Instant::now());
            }
        }
        self.touch();
        self.broadcast_lobby_state();
    }

    // ─── Views and broadcasting ─────────────────────────────────────

    pub fn lobby_state(&self) -> RoomLobbyState {
        let players = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, m)| {
                m.as_ref().map(|m| LobbyPlayer {
                    slot,
                    player_id: self.pid_of_slot(slot),
                    name: m.name.clone(),
                    connected: m.connected(),
                    disconnect_secs: m.disconnect_secs(),
                })
            })
            .collect();
        let spectators = self
            .spectators
            .iter()
            .enumerate()
            .map(|(idx, m)| LobbySpectator {
                idx,
                name: m.name.clone(),
                connected: m.connected(),
                disconnect_secs: m.disconnect_secs(),
            })
            .collect();
        let idle_timeout_secs = (self.phase == RoomPhase::Lobby).then(|| {
            LOBBY_IDLE_TIMEOUT
                .as_secs()
                .saturating_sub(self.last_activity.elapsed().as_secs())
        });

        RoomLobbyState {
            room_code: self.code.clone(),
            phase: self.phase,
            players,
            spectators,
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            difficulty: self.difficulty,
            open_hands: true,
            creator: self.creator.unwrap_or(0),
            idle_timeout_secs,
            last_outcome: self.last_outcome,
        }
    }

    pub fn broadcast_lobby_state(&self) {
        self.broadcast_lobby_state_except(None);
    }

    fn broadcast_lobby_state_except(&self, except: Option<u64>) {
        self.broadcast(
            &ServerMessage::RoomState {
                state: self.lobby_state(),
            },
            except,
        );
    }

    fn send_to(&self, who: Who, msg: ServerMessage) {
        if let Some(conn) = self.member(who).and_then(|m| m.conn.as_ref()) {
            let _ = conn.tx.send(msg);
        }
    }

    fn broadcast(&self, msg: &ServerMessage, except: Option<u64>) {
        for (_, member) in self.members() {
            if let Some(conn) = &member.conn
                && Some(conn.id) != except
            {
                let _ = conn.tx.send(msg.clone());
            }
        }
    }

    /// Send every connection its own message: players get their seat's view,
    /// spectators share the viewer-less one.
    fn broadcast_game(&self, build: impl Fn(&Game, Option<PlayerId>) -> ServerMessage) {
        let Some(game) = &self.game else {
            return;
        };
        let mut spectator_msg: Option<ServerMessage> = None;
        for (who, member) in self.members() {
            let Some(conn) = &member.conn else {
                continue;
            };
            let msg = match who {
                Who::Player(_) => build(game, self.viewer_of(who)),
                Who::Spectator(_) => spectator_msg
                    .get_or_insert_with(|| build(game, None))
                    .clone(),
            };
            let _ = conn.tx.send(msg);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detached {
    pub who: Who,
    pub was_host: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pandemic_core::Waiting;

    fn instant_timings() -> Timings {
        Timings {
            disconnect_grace: Duration::ZERO,
            host_handoff: Duration::ZERO,
            spectator_grace: Duration::ZERO,
        }
    }

    fn room_with(names: &[&str], timings: Timings) -> (Room, Vec<String>) {
        let first = SessionToken::new();
        let mut tokens = vec![first.to_string()];
        let mut room = Room::new("TEST".into(), names[0].into(), first, timings);
        for name in &names[1..] {
            let token = SessionToken::new();
            tokens.push(token.to_string());
            room.join_player((*name).into(), token).unwrap();
        }
        (room, tokens)
    }

    #[test]
    fn names_are_trimmed_capped_and_non_empty() {
        assert_eq!(validate_name("  Alice  ").unwrap(), "Alice");
        assert!(validate_name("   ").is_err());
        assert!(validate_name("\u{7}\n").is_err());
        let long = "x".repeat(60);
        assert_eq!(
            validate_name(&long).unwrap().chars().count(),
            MAX_NAME_CHARS
        );
        let padded = format!("{}   tail", "y".repeat(MAX_NAME_CHARS - 1));
        assert_eq!(
            validate_name(&padded).unwrap(),
            "y".repeat(MAX_NAME_CHARS - 1)
        );
        assert_eq!(validate_name("Zoë 🦠").unwrap(), "Zoë 🦠");
    }

    #[test]
    fn duplicate_names_are_rejected_case_insensitively() {
        let (mut room, _) = room_with(&["Alice"], Timings::default());
        assert!(
            room.join_player("alice".into(), SessionToken::new())
                .is_err()
        );
        assert!(
            room.add_spectator("ALICE".into(), SessionToken::new())
                .is_err()
        );
        assert!(room.join_player("Bob".into(), SessionToken::new()).is_ok());
    }

    #[test]
    fn seventh_player_is_rejected_and_slots_are_stable() {
        let names = ["A", "B", "C", "D", "E", "F"];
        let (mut room, tokens) = room_with(&names, Timings::default());
        assert_eq!(room.seated_count(), MAX_PLAYERS);
        assert!(room.join_player("G".into(), SessionToken::new()).is_err());

        room.kick_player(&tokens[0], 2).unwrap();
        let slot = room.join_player("G".into(), SessionToken::new()).unwrap();
        assert_eq!(slot, 2);
    }

    #[test]
    fn slots_map_to_player_ids_in_ascending_order() {
        let (mut room, tokens) = room_with(&["A", "B", "C"], Timings::default());
        room.take_slot(&tokens[1], 5).unwrap();
        room.start_game(&tokens[0]).unwrap();
        assert_eq!(room.game_slots, vec![0, 2, 5]);
        let state = room.lobby_state();
        let ids: Vec<_> = state
            .players
            .iter()
            .map(|p| (p.slot, p.player_id))
            .collect();
        assert_eq!(ids, vec![(0, Some(0)), (2, Some(1)), (5, Some(2))]);
    }

    #[test]
    fn host_leaving_in_lobby_passes_to_next_player() {
        let (mut room, tokens) = room_with(&["A", "B", "C"], instant_timings());
        let (tx, _rx) = mpsc::unbounded_channel();
        room.attach(&tokens[1], tx).unwrap();
        // A (the host) never connected, so reaping releases the seat.
        let removed = room.reap();
        assert!(removed.contains(&tokens[0]));
        assert_eq!(room.creator, Some(1));
    }

    #[test]
    fn seats_are_kept_during_a_game() {
        let (mut room, tokens) = room_with(&["A", "B"], instant_timings());
        room.start_game(&tokens[0]).unwrap();
        assert!(room.reap().is_empty());
        assert_eq!(room.seated_count(), 2);
    }

    #[test]
    fn full_game_runs_to_an_outcome_and_can_be_replayed() {
        let (mut room, tokens) = room_with(&["A", "B"], Timings::default());
        room.start_game(&tokens[0]).unwrap();

        for _ in 0..5000 {
            let state = room.game.as_ref().unwrap().state();
            if state.outcome.is_some() {
                break;
            }
            let actor = match state.waiting_for() {
                Waiting::Actions { player }
                | Waiting::Respond { player, .. }
                | Waiting::Discard { player }
                | Waiting::Forecast { player } => player,
                Waiting::Window { players, .. } => players[0],
                Waiting::Finished { .. } => break,
            };
            let legal = state.view(Some(actor)).legal;
            let action = legal
                .iter()
                .find(|a| matches!(a, PlayerAction::EndActions))
                .or_else(|| legal.first())
                .expect("a legal action exists while the game runs")
                .clone();
            let slot = room.game_slots[actor];
            let rev = room.rev().unwrap();
            room.apply_action(&tokens[slot], rev, action).unwrap();
        }

        assert_eq!(room.phase, RoomPhase::Finished);
        assert!(room.last_outcome.is_some());
        assert_eq!(room.lobby_state().last_outcome, room.last_outcome);

        let rev = room.rev().unwrap();
        let err = room
            .apply_action(&tokens[0], rev, PlayerAction::EndActions)
            .unwrap_err();
        assert_eq!(err.code, "GameOver");

        assert_eq!(room.play_again(&tokens[1]).unwrap_err().code, "NotHost");
        room.play_again(&tokens[0]).unwrap();
        assert_eq!(room.phase, RoomPhase::Lobby);
        assert_eq!(room.seated_count(), 2);
        room.start_game(&tokens[0]).unwrap();
        assert_eq!(room.phase, RoomPhase::Playing);
    }
}
