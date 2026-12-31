use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use game_accounts::{AccountId, MatchResult, MatchSource, OpenMatch, Placement, Seat, TimeControl};
use pandemic_core::bot::{self, Annotation, BotContext, Decision, Strategy};
use pandemic_core::replay::{ReplayBundle, ReplaySeat};
use pandemic_core::{
    Difficulty, ErrorKind, Game, GameConfig, GameHistory, GameState, Outcome, PlayerAction,
    PlayerId, Role, RuleError,
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use crate::accounts::{self, Accounts};
use crate::bot_names;
use crate::history;
pub use crate::messages::RoomPhase;
use crate::messages::{LobbyPlayer, LobbySpectator, RoomLobbyState, ServerMessage};
use crate::quiesce::Quiesce;
use crate::session::SessionToken;
use crate::store::{self, Finish, NewGame, Store, Terminal};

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
    /// The same for a room opened from a party link, where people wait with
    /// their phone locked or in another app.
    pub party_grace: Duration,
    /// A disconnected host hands the room to a connected player after this long.
    pub host_handoff: Duration,
    /// A disconnected spectator is dropped after this long, in any phase.
    pub spectator_grace: Duration,
    /// Pause before each bot move so people can follow along.
    pub bot_delay: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            disconnect_grace: Duration::from_secs(60),
            party_grace: Duration::from_secs(600),
            host_handoff: Duration::from_secs(30),
            spectator_grace: Duration::from_secs(300),
            bot_delay: Duration::from_millis(600),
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
    /// The strategy playing this seat: a bot seat, or a person's seat the host
    /// handed to a bot while they were away (`takeover`).
    pub bot: Option<Strategy>,
    /// A person's seat played by a bot until they reconnect.
    pub takeover: bool,
    /// The signed-in account (or bot account) holding this place.
    pub account_id: Option<AccountId>,
    /// The account is a guest, not a saved (full) account.
    pub guest: bool,
    /// Roles this person would accept under the role-preference house rule,
    /// in Role::ALL order; empty means any.
    pub role_preferences: Vec<Role>,
}

impl Member {
    fn new(name: String, token: SessionToken) -> Self {
        Self {
            name,
            token,
            conn: None,
            // Counts from the moment of joining so a seat that never connects is reaped.
            disconnected_at: Some(Instant::now()),
            bot: None,
            takeover: false,
            account_id: None,
            guest: false,
            role_preferences: Vec::new(),
        }
    }

    fn new_bot(name: String, strategy: Strategy) -> Self {
        Self {
            name,
            // Never handed out, so nobody can connect as a bot.
            token: SessionToken::new(),
            conn: None,
            disconnected_at: None,
            bot: Some(strategy),
            takeover: false,
            account_id: None,
            guest: false,
            role_preferences: Vec::new(),
        }
    }

    pub fn connected(&self) -> bool {
        self.conn.is_some()
    }

    /// A seat that only a bot ever plays.
    pub fn is_bot_seat(&self) -> bool {
        self.bot.is_some() && !self.takeover
    }

    fn disconnect_secs(&self) -> Option<u64> {
        if self.connected() || self.is_bot_seat() {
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
    /// Set on `paused`: when to resend.
    pub retry_after_ms: Option<u64>,
}

impl RoomError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retry_after_ms: None,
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

fn storage_error() -> RoomError {
    RoomError::new(
        "StorageError",
        "The server could not save the game. Please try again.",
    )
}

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

/// The difficulty as rated results name it (`extra.difficulty`).
pub fn difficulty_label(d: Difficulty) -> &'static str {
    match d {
        Difficulty::Introductory => "introductory",
        Difficulty::Standard => "standard",
        Difficulty::Heroic => "heroic",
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
    /// Identifies the current game in the store and as its replay reference.
    pub game_id: Option<String>,
    /// Bot explanations, aligned with the game's action log.
    annotations: Vec<Option<Annotation>>,
    store: Option<Arc<Store>>,
    /// Last room snapshot written to the store, to skip unchanged writes.
    persisted_room: RefCell<String>,
    /// Replay reference of the last game that finished here.
    pub last_replay: Option<String>,
    /// Set while a task is playing the bot seats.
    pub(crate) bot_driver_active: bool,
    /// The room was closed; bots stop playing.
    closed: bool,
    /// A rated room (§7.7): full accounts only, no Undo or Reset, results
    /// reported through the match ledger.
    pub rated: bool,
    /// Role-preference house rule: seats list the roles they would accept and
    /// the deal honors them. Casual rooms only; never on in a rated room.
    pub role_choice: bool,
    /// The party link that opened this room, if any (docs/protocol.md).
    pub party: Option<Uuid>,
    /// Unix seconds when the current game started.
    started_at: i64,
    /// A person has made a move in the current game (history is only
    /// reported for such games).
    human_moved: bool,
    pub services: Services,
}

/// What every room shares with the server.
#[derive(Clone, Default)]
pub struct Services {
    pub accounts: Option<Arc<Accounts>>,
    pub quiesce: Arc<Quiesce>,
    /// Set by `game-admin drain on` before a rules-changing deploy: games in
    /// progress carry on, but no new room or game may start (§8.5).
    pub drain: Arc<AtomicBool>,
}

impl Services {
    pub fn draining(&self) -> bool {
        self.drain.load(Ordering::Relaxed)
    }
}

/// Who is asking for a place in a room, when they signed in.
#[derive(Debug, Clone, Copy)]
pub struct Identity {
    pub account_id: AccountId,
    pub guest: bool,
}

fn paused_error(retry_after_ms: u64) -> RoomError {
    RoomError {
        code: "paused",
        message: "The server is updating. Your move will be resent shortly.".to_string(),
        retry_after_ms: Some(retry_after_ms),
    }
}

pub type SharedRoom = Arc<Mutex<Room>>;

/// One bot move to compute outside the room lock.
pub struct BotJob {
    pub rev: u64,
    pub state: GameState,
    pub ctx: BotContext,
}

/// What survives a restart about a seat.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeatSnapshot {
    pub name: String,
    pub token: String,
    #[serde(default)]
    pub bot: Option<Strategy>,
    #[serde(default)]
    pub takeover: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guest: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub role_preferences: Vec<Role>,
}

/// What survives a restart about a room with a live game.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomSnapshot {
    pub difficulty: Difficulty,
    pub creator: Option<usize>,
    pub slots: Vec<Option<SeatSnapshot>>,
    pub spectators: Vec<SeatSnapshot>,
    pub game_slots: Vec<usize>,
    #[serde(default)]
    pub last_replay: Option<String>,
    #[serde(default)]
    pub rated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub role_choice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<Uuid>,
    #[serde(default)]
    pub started_at: i64,
    /// A person (not a bot) has made a move in the current game. `None` in
    /// snapshots written before this was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_moved: Option<bool>,
}

fn seat_snapshot(m: &Member) -> SeatSnapshot {
    SeatSnapshot {
        name: m.name.clone(),
        token: m.token.to_string(),
        bot: m.bot,
        takeover: m.takeover,
        account_id: m.account_id,
        guest: m.guest,
        role_preferences: m.role_preferences.clone(),
    }
}

fn member_from(s: SeatSnapshot) -> Member {
    let mut m = Member::new(s.name, SessionToken::from(s.token));
    m.bot = s.bot;
    m.takeover = s.takeover;
    m.account_id = s.account_id;
    m.guest = s.guest;
    m.role_preferences = s.role_preferences;
    if m.is_bot_seat() {
        m.disconnected_at = None;
    }
    m
}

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
            game_id: None,
            annotations: Vec::new(),
            store: None,
            persisted_room: RefCell::new(String::new()),
            last_replay: None,
            bot_driver_active: false,
            closed: false,
            rated: false,
            role_choice: false,
            party: None,
            started_at: 0,
            human_moved: false,
            services: Services::default(),
        }
    }

    /// Log games in `store` from now on.
    pub fn with_store(mut self, store: Option<Arc<Store>>) -> Self {
        self.store = store;
        self
    }

    pub fn with_services(mut self, services: Services) -> Self {
        self.services = services;
        self
    }

    pub fn with_party(mut self, party: Option<Uuid>) -> Self {
        self.party = party;
        self
    }

    /// The creator's account, and whether the room is rated. A rated room
    /// needs a full account and a server with rated rooms enabled.
    pub fn with_owner(mut self, identity: Option<Identity>, rated: bool) -> Result<Self, String> {
        if rated {
            let enabled = self
                .services
                .accounts
                .as_ref()
                .is_some_and(|a| a.rated_rooms);
            if !enabled {
                return Err("Rated rooms are not available on this server".to_string());
            }
            Self::require_full(identity)?;
        }
        self.rated = rated;
        if let Some(Some(m)) = self.slots.first_mut() {
            m.account_id = identity.map(|i| i.account_id);
            m.guest = identity.is_some_and(|i| i.guest);
        }
        Ok(self)
    }

    fn require_full(identity: Option<Identity>) -> Result<(), String> {
        match identity {
            Some(Identity { guest: false, .. }) => Ok(()),
            _ => Err("Rated rooms need a full account. Sign in to join.".to_string()),
        }
    }

    /// The token of the place `account` already holds here, if any.
    pub fn token_of_account(&self, account: AccountId) -> Option<(Who, String)> {
        self.members()
            .find(|(_, m)| m.account_id == Some(account) && !m.is_bot_seat())
            .map(|(who, m)| (who, m.token.to_string()))
    }

    /// Whether the holder of `token` took their place with an account.
    pub fn is_account_seat(&self, token: &str) -> bool {
        self.who(token)
            .and_then(|who| self.member(who))
            .is_some_and(|m| m.account_id.is_some())
    }

    /// Paused for a deploy: the error to answer with.
    fn check_paused(&self) -> Result<(), RoomError> {
        match self.services.quiesce.retry_after_ms() {
            Some(ms) => Err(paused_error(ms)),
            None => Ok(()),
        }
    }

    /// Push the room's timers forward by a deploy pause, so the pause does
    /// not count against anyone (§8.5).
    pub fn credit_pause(&mut self, paused: Duration) {
        let now = Instant::now();
        let shift = |t: Instant| (t + paused).min(now);
        self.last_activity = shift(self.last_activity);
        for m in self.slots.iter_mut().flatten().chain(&mut self.spectators) {
            if let Some(t) = m.disconnected_at {
                m.disconnected_at = Some(shift(t));
            }
        }
    }

    pub fn snapshot(&self) -> RoomSnapshot {
        RoomSnapshot {
            difficulty: self.difficulty,
            creator: self.creator,
            slots: self
                .slots
                .iter()
                .map(|m| m.as_ref().map(seat_snapshot))
                .collect(),
            spectators: self.spectators.iter().map(seat_snapshot).collect(),
            game_slots: self.game_slots.clone(),
            last_replay: self.last_replay.clone(),
            rated: self.rated,
            role_choice: self.role_choice,
            party: self.party,
            started_at: self.started_at,
            human_moved: Some(self.human_moved),
        }
    }

    /// Rebuild a room whose game was resumed from the store. Everyone starts
    /// disconnected and gets the normal reconnect handling.
    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        code: String,
        snapshot: RoomSnapshot,
        game: Game,
        game_id: String,
        rev_base: u64,
        annotations: Vec<Option<Annotation>>,
        timings: Timings,
        store: Option<Arc<Store>>,
    ) -> Self {
        let human_moved_fallback = human_moved_in(&snapshot, &game.history());
        let mut slots: Vec<Option<Member>> = snapshot
            .slots
            .into_iter()
            .map(|s| s.map(member_from))
            .collect();
        slots.resize_with(MAX_PLAYERS, || None);
        let outcome = game.state().outcome;
        let mut room = Room::new(code, String::new(), SessionToken::new(), timings);
        room.slots = slots;
        room.spectators = snapshot.spectators.into_iter().map(member_from).collect();
        room.creator = snapshot.creator;
        room.difficulty = snapshot.difficulty;
        room.game_slots = snapshot.game_slots;
        room.game = Some(game);
        room.rev_base = rev_base;
        room.phase = if outcome.is_some() {
            RoomPhase::Finished
        } else {
            RoomPhase::Playing
        };
        room.last_outcome = outcome;
        room.game_id = Some(game_id);
        room.annotations = annotations;
        room.store = store;
        room.last_replay = snapshot.last_replay;
        room.rated = snapshot.rated;
        room.role_choice = snapshot.role_choice && !snapshot.rated;
        room.party = snapshot.party;
        room.started_at = snapshot.started_at;
        room.human_moved = human_moved_fallback;
        *room.persisted_room.borrow_mut() =
            serde_json::to_string(&room.snapshot()).unwrap_or_default();
        room
    }

    /// Keep the stored snapshot of a live game in step with seat changes.
    fn persist_room(&self) {
        let (Some(store), Some(game_id), RoomPhase::Playing) =
            (&self.store, &self.game_id, self.phase)
        else {
            return;
        };
        let Ok(json) = serde_json::to_string(&self.snapshot()) else {
            return;
        };
        if *self.persisted_room.borrow() == json {
            return;
        }
        match store.update_room(game_id, &json) {
            Ok(()) => *self.persisted_room.borrow_mut() = json,
            Err(e) => tracing::error!("room {}: saving seats failed: {e}", self.code),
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

    /// Make sure `name` is free for a person who is joining. In the lobby a bot
    /// that has it takes another name; once a game starts, bots keep theirs.
    fn claim_name(&mut self, name: &str) -> Result<(), String> {
        if self.phase == RoomPhase::Lobby {
            let bot = self.slots.iter().position(|m| {
                m.as_ref().is_some_and(|m| {
                    m.is_bot_seat() && m.name.to_lowercase() == name.to_lowercase()
                })
            });
            if let Some(slot) = bot {
                let other = bot_names::pick(|name| self.name_taken(name));
                if let Some(m) = &mut self.slots[slot] {
                    m.name = other;
                }
            }
        }
        if self.name_taken(name) {
            return Err("That name is already taken in this room".to_string());
        }
        Ok(())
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
        self.join_player_as(name, token, None)
    }

    /// [`Room::join_player`] for a signed-in player.
    pub fn join_player_as(
        &mut self,
        name: String,
        token: SessionToken,
        identity: Option<Identity>,
    ) -> Result<usize, String> {
        if self.phase != RoomPhase::Lobby {
            return Err("Game already started".to_string());
        }
        if self.rated {
            Self::require_full(identity)?;
        }
        let slot = self
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or_else(|| "Room is full".to_string())?;
        self.claim_name(&name)?;
        let mut member = Member::new(name.clone(), token);
        member.account_id = identity.map(|i| i.account_id);
        member.guest = identity.is_some_and(|i| i.guest);
        self.slots[slot] = Some(member);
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
        self.add_spectator_as(name, token, None)
    }

    pub fn add_spectator_as(
        &mut self,
        name: String,
        token: SessionToken,
        identity: Option<Identity>,
    ) -> Result<usize, String> {
        if self.spectators.len() >= MAX_SPECTATORS {
            return Err("Too many spectators".to_string());
        }
        self.claim_name(&name)?;
        let mut member = Member::new(name, token);
        member.account_id = identity.map(|i| i.account_id);
        self.spectators.push(member);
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
        // A person who comes back takes their seat back from the bot.
        if member.takeover {
            member.takeover = false;
            member.bot = None;
        }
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

    /// How long a disconnected lobby seat is kept.
    pub fn lobby_grace(&self) -> Duration {
        if self.party.is_some() {
            self.timings.party_grace
        } else {
            self.timings.disconnect_grace
        }
    }

    /// Give up a party-lobby seat at once when its player chose to leave;
    /// other rooms and phases keep it for the usual grace period.
    pub fn leave(&mut self, slot: usize) -> Option<String> {
        if self.party.is_none() || self.phase != RoomPhase::Lobby {
            return None;
        }
        let member = self.release_slot(slot)?;
        self.touch();
        self.broadcast_lobby_state();
        Some(member.token.to_string())
    }

    /// Release what has been disconnected too long and hand the host role to a
    /// connected player if needed. Returns the session tokens that were removed.
    pub fn reap(&mut self) -> Vec<String> {
        let mut removed = Vec::new();
        if self.services.quiesce.active() {
            return removed;
        }
        let mut changed = false;
        let grace = self.lobby_grace();
        let spectator_grace = self.timings.spectator_grace;
        let expired = |m: &Member, limit: Duration| {
            m.conn.is_none()
                && !m.is_bot_seat()
                && m.disconnected_at.is_some_and(|t| t.elapsed() >= limit)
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
        if self.services.quiesce.active() {
            return false;
        }
        let elapsed = self.last_activity.elapsed();
        let abandoned = !self.anyone_connected() && elapsed > disconnect_timeout;
        match self.phase {
            RoomPhase::Lobby => abandoned || elapsed > LOBBY_IDLE_TIMEOUT,
            RoomPhase::Playing => abandoned,
            RoomPhase::Finished => abandoned || elapsed > finished_timeout,
        }
    }

    /// Whether a stale room may be closed now. Abandoning a rated game counts
    /// as a team loss, which is only charged while accounts is healthy
    /// (§8.5); until then the room waits, its timers restarted.
    pub fn may_close(&mut self) -> bool {
        if !self.rated || self.phase != RoomPhase::Playing {
            return true;
        }
        let allowed = self
            .services
            .accounts
            .as_ref()
            .is_some_and(|a| a.penalties_allowed());
        if !allowed {
            self.touch();
        }
        allowed
    }

    /// Tell everyone still connected that the room is gone and drop their sockets.
    pub fn close(&mut self, reason: &str) {
        self.closed = true;
        let terminal = self.forfeit_terminal();
        self.end_stored_game(store::status::ABANDONED, terminal);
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

    /// Tokens people (not bots) connect with.
    pub fn human_tokens(&self) -> Vec<(Who, String)> {
        self.members()
            .filter(|(_, m)| !m.is_bot_seat())
            .map(|(who, m)| (who, m.token.to_string()))
            .collect()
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
        self.creator = connected.or_else(|| {
            self.slots
                .iter()
                .position(|m| m.as_ref().is_some_and(|m| !m.is_bot_seat()))
        });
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

    /// Turn the role-preference house rule on or off. Host only; lobby only;
    /// refused in rated rooms, which always deal random roles.
    pub fn set_role_choice(&mut self, token: &str, enabled: bool) -> Result<(), RoomError> {
        self.require_host(token)?;
        self.require_lobby("change the house rules")?;
        if enabled && self.rated {
            return Err(RoomError::bad_request(
                "Choosing roles is a house rule for casual rooms. Rated games always deal random roles.",
            ));
        }
        self.role_choice = enabled;
        self.touch();
        self.broadcast_lobby_state();
        Ok(())
    }

    /// The roles a seated player would accept (empty = any). Lobby only.
    pub fn set_role_preferences(&mut self, token: &str, roles: Vec<Role>) -> Result<(), RoomError> {
        let Some(Who::Player(slot)) = self.who(token) else {
            return Err(RoomError::not_seated());
        };
        self.require_lobby("change role preferences")?;
        let member = self.slots[slot].as_mut().expect("seat found above");
        member.role_preferences = Role::ALL
            .into_iter()
            .filter(|r| roles.contains(r))
            .collect();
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
        if self.slots[slot].as_ref().is_some_and(Member::is_bot_seat) {
            return Err(RoomError::bad_request("A bot cannot be the host"));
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

    // ─── Bots ───────────────────────────────────────────────────────

    /// Seat a bot in `slot` (or the lowest free slot). Host only; lobby only.
    pub fn add_bot(
        &mut self,
        token: &str,
        slot: Option<usize>,
        strategy: Option<&str>,
    ) -> Result<usize, RoomError> {
        self.require_host(token)?;
        self.require_lobby("add bots")?;
        let strategy = match strategy {
            None => Strategy::DEFAULT,
            Some(id) => Strategy::from_id(id)
                .filter(|s| Strategy::OFFERED.contains(s))
                .ok_or_else(|| RoomError::bad_request(format!("Unknown bot strategy {id:?}")))?,
        };
        let slot = match slot {
            Some(s) if s >= MAX_PLAYERS => return Err(RoomError::bad_request("Invalid slot")),
            Some(s) if self.slots[s].is_some() => {
                return Err(RoomError::bad_request("That slot is taken"));
            }
            Some(s) => s,
            None => self
                .slots
                .iter()
                .position(Option::is_none)
                .ok_or_else(|| RoomError::new("RoomFull", "All slots are taken"))?,
        };
        let name = bot_names::pick(|name| self.name_taken(name));
        self.slots[slot] = Some(Member::new_bot(name, strategy));
        // Humans vs the game only: a bot teammate makes the room casual.
        self.rated = false;
        self.touch();
        self.broadcast_lobby_state();
        Ok(slot)
    }

    /// Let a bot play the seat of someone who is away until they reconnect.
    /// Host only; during a game.
    pub fn hand_to_bot(&mut self, token: &str, slot: usize) -> Result<(), RoomError> {
        self.require_host(token)?;
        if self.phase != RoomPhase::Playing {
            return Err(RoomError::wrong_phase("No game in progress"));
        }
        if self.pid_of_slot(slot).is_none() {
            return Err(RoomError::bad_request("That seat is not in the game"));
        }
        let Some(member) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return Err(RoomError::bad_request("That slot is empty"));
        };
        if member.bot.is_some() {
            return Err(RoomError::bad_request("A bot already plays that seat"));
        }
        if member.connected() {
            return Err(RoomError::bad_request(
                "Only the seat of someone who is away can go to a bot",
            ));
        }
        member.bot = Some(Strategy::DEFAULT);
        member.takeover = true;
        self.touch();
        self.broadcast_lobby_state();
        Ok(())
    }

    /// `is_bot` per engine seat.
    fn bot_seats(&self) -> Vec<bool> {
        self.game_slots
            .iter()
            .map(|slot| self.slots[*slot].as_ref().is_some_and(|m| m.bot.is_some()))
            .collect()
    }

    /// The next bot move the game is waiting for, if any.
    pub fn next_bot_job(&self) -> Option<BotJob> {
        if self.closed || self.phase != RoomPhase::Playing {
            return None;
        }
        let game = self.game.as_ref()?;
        let bot_seats = self.bot_seats();
        let seat = bot::seat_to_act(game.state(), &bot_seats)?;
        let strategy = self.slots[self.game_slots[seat]].as_ref()?.bot?;
        Some(BotJob {
            rev: self.rev()?,
            state: game.state().clone(),
            ctx: BotContext {
                seat,
                strategy,
                action_idx: game.revision(),
                bot_seats,
            },
        })
    }

    /// Apply a bot's decision if the game is still where the bot saw it.
    pub fn apply_bot(
        &mut self,
        rev: u64,
        seat: PlayerId,
        decision: Decision,
    ) -> Result<(), RoomError> {
        if self.closed || self.phase != RoomPhase::Playing || self.rev() != Some(rev) {
            return Ok(());
        }
        let still_bot = self
            .game_slots
            .get(seat)
            .and_then(|slot| self.slots[*slot].as_ref())
            .is_some_and(|m| m.bot.is_some());
        if !still_bot {
            return Ok(());
        }
        self.commit(seat, decision.action, decision.annotation)
    }

    // ─── Game lifecycle ─────────────────────────────────────────────

    /// The account seated at each engine seat, for the game's ledger row.
    /// Casual games list whoever is signed in; a rated game needs every seat
    /// to have an account and accounts to be up. Rated games start with
    /// humans only; a bot can join one only by taking over an away seat.
    fn ledger_seats(&self, seated: &[usize]) -> Result<Vec<Seat>, RoomError> {
        let accounts = self.services.accounts.as_ref();
        if self.rated && !accounts.is_some_and(|a| a.rated_available()) {
            return Err(RoomError::new(
                "RatedUnavailable",
                "Accounts are unreachable, so rated games cannot start right now",
            ));
        }
        let mut seats = Vec::new();
        for (seat, slot) in seated.iter().enumerate() {
            let Some(m) = self.slots[*slot].as_ref() else {
                continue;
            };
            let bot = m.is_bot_seat();
            let account = if bot {
                m.bot.and_then(|s| accounts.and_then(|a| a.bot_account(s)))
            } else {
                m.account_id
            };
            match account {
                Some(account_id) => seats.push(Seat {
                    seat: seat as u16,
                    account_id,
                    bot,
                }),
                None if self.rated => {
                    return Err(RoomError::new(
                        "RatedUnavailable",
                        format!("{} has no account for a rated game", m.name),
                    ));
                }
                None => {}
            }
        }
        Ok(seats)
    }

    /// The rated result of the finished current game (§7.7): the team wins
    /// or loses together against the game.
    fn rated_result(&self, won: bool) -> Option<MatchResult> {
        if !self.rated {
            return None;
        }
        let game = self.game.as_ref()?;
        let ended_at = store::now();
        Some(MatchResult {
            placements: (0..self.game_slots.len())
                .map(|seat| Placement {
                    seat: seat as u16,
                    place: 1,
                })
                .collect(),
            ended_at,
            duration_secs: (ended_at - self.started_at).max(0) as u64,
            moves: game.revision(),
            extra: serde_json::json!({
                "won": won,
                "difficulty": difficulty_label(self.difficulty),
            }),
        })
    }

    pub fn start_game(&mut self, token: &str) -> Result<(), RoomError> {
        self.require_host(token)?;
        if self.phase != RoomPhase::Lobby {
            return Err(RoomError::wrong_phase("A game is already in progress"));
        }
        self.check_paused()?;
        if self.services.draining() {
            return Err(RoomError::new(
                "Draining",
                "The server is about to update. New games can start after the update.",
            ));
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
        if self.rated
            && seated
                .iter()
                .any(|s| self.slots[*s].as_ref().is_some_and(Member::is_bot_seat))
        {
            self.rated = false;
            self.broadcast_lobby_state();
        }
        let ledger_seats = self.ledger_seats(&seated)?;

        let seed: u64 = rand::rng().random();
        let mut config = GameConfig::new(seated.len(), self.difficulty, seed);
        // Rated games always deal random roles.
        if self.role_choice && !self.rated {
            config.role_preferences = Some(
                seated
                    .iter()
                    .map(|s| {
                        self.slots[*s]
                            .as_ref()
                            .map(|m| m.role_preferences.clone())
                            .unwrap_or_default()
                    })
                    .collect(),
            );
        }
        let game = Game::new(config).map_err(|e| RoomError::bad_request(e.to_string()))?;
        let game_id = uuid::Uuid::new_v4();

        self.game_slots = seated;
        if let Some(store) = &self.store {
            let snapshot = serde_json::to_string(&self.snapshot()).unwrap_or_default();
            let open = self.rated.then(|| OpenMatch {
                local_ref: game_id,
                pool: accounts::POOL.to_string(),
                rules_version: GameHistory::RULES_REV.to_string(),
                source: MatchSource::Room,
                request_id: None,
                room_code: self.code.clone(),
                seats: ledger_seats.clone(),
                time_control: TimeControl::Realtime { turn_secs: 0 },
                rated: true,
                variant: difficulty_label(self.difficulty).to_string(),
                config: serde_json::json!({
                    "players": self.game_slots.len(),
                    "difficulty": difficulty_label(self.difficulty),
                }),
            });
            let written = store.start_game(NewGame {
                game_id: &game_id.to_string(),
                room_code: &self.code,
                rev_base: self.rev_base,
                rules_rev: GameHistory::RULES_REV,
                config: &game.state().config,
                room: &snapshot,
                seats: ledger_seats,
                rated: self.rated,
                open,
            });
            if let Err(e) = written {
                self.game_slots.clear();
                if e.is_paused() {
                    return Err(paused_error(
                        self.services.quiesce.retry_after_ms().unwrap_or(1000),
                    ));
                }
                tracing::error!("room {}: saving the new game failed: {e}", self.code);
                return Err(storage_error());
            }
            *self.persisted_room.borrow_mut() = snapshot;
        } else if self.rated {
            self.game_slots.clear();
            return Err(RoomError::new(
                "RatedUnavailable",
                "Rated games need the server's game log",
            ));
        }

        self.game = Some(game);
        self.game_id = Some(game_id.to_string());
        self.started_at = store::now();
        self.human_moved = false;
        self.annotations.clear();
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
        let first = !self.human_moved;
        self.human_moved = true;
        let committed = self.commit(actor, action, None);
        if committed.is_err() && first {
            self.human_moved = false;
        } else if first && self.phase == RoomPhase::Playing {
            self.persist_room();
        }
        committed
    }

    /// Apply, log durably, then broadcast. If the log write fails the game is
    /// left as it was and nobody hears of the action.
    fn commit(
        &mut self,
        actor: PlayerId,
        action: PlayerAction,
        annotation: Option<Annotation>,
    ) -> Result<(), RoomError> {
        let store = self.store.clone();
        if self.rated && matches!(action, PlayerAction::Undo | PlayerAction::Reset) {
            return Err(RoomError::new(
                "RatedNoUndo",
                "Undo and Reset are off in rated games",
            ));
        }
        self.check_paused()?;
        let game = self
            .game
            .as_mut()
            .ok_or_else(|| RoomError::wrong_phase("No game in progress"))?;
        let before = store.as_ref().map(|_| game.clone());
        let events = game.apply(actor, action.clone())?;
        self.annotations.push(annotation);
        let game = self.game.as_ref().expect("checked above");
        let outcome = game.state().outcome;

        if let (Some(store), Some(game_id)) = (&store, &self.game_id) {
            let idx = game.revision() - 1;
            let finish = outcome.and_then(|outcome| {
                let bundle = self.replay_bundle()?;
                Some(Finish {
                    local_ref: game_id.clone(),
                    bundle_json: serde_json::to_vec(&bundle).ok()?,
                    result: self.rated_result(matches!(outcome, Outcome::Won)),
                    history: self.history_report(history::Ending::Finished(outcome)),
                })
            });
            let written = store.append_action(
                game_id,
                idx,
                actor,
                &action,
                self.annotations.last().and_then(Option::as_ref),
                &game.state_hash(),
                finish,
            );
            if let Err(e) = written {
                self.game = before;
                self.annotations.pop();
                if e.is_paused() {
                    return Err(paused_error(
                        self.services.quiesce.retry_after_ms().unwrap_or(1000),
                    ));
                }
                tracing::error!("room {}: logging action {idx} failed: {e}", self.code);
                return Err(storage_error());
            }
        }

        let rev = self.rev().expect("game exists");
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
            self.last_replay = self.game_id.clone();
            self.broadcast_lobby_state();
        }
        Ok(())
    }

    /// The replay of the current game, once it has finished.
    pub fn replay_bundle(&self) -> Option<ReplayBundle> {
        self.game.as_ref()?.state().outcome?;
        self.partial_bundle()
    }

    /// Each engine seat as it is being played, for the history report.
    fn seat_infos(&self) -> Vec<history::SeatInfo> {
        let game = self.game.as_ref();
        seat_infos(
            self.game_slots
                .iter()
                .map(|slot| self.slots[*slot].as_ref().map(seat_snapshot)),
            game.map(|g| g.state()),
            self.services.accounts.as_deref(),
        )
    }

    /// The history report of the current game, when accounts is configured
    /// and the game qualifies.
    fn history_report(&self, ending: history::Ending) -> Option<game_accounts::HistoryReport> {
        self.services.accounts.as_ref()?;
        let game = self.game.as_ref()?;
        history::build(history::Input {
            seats: self.seat_infos(),
            rated: self.rated,
            difficulty: self.difficulty,
            started_at: self.started_at,
            moves: game.revision(),
            human_moved: self.human_moved,
            ending,
            state: Some(game.state()),
        })
    }

    /// The replay of the current game so far; deck orders stay hidden
    /// unless it has finished.
    fn partial_bundle(&self) -> Option<ReplayBundle> {
        let game = self.game.as_ref()?;
        let seats = self
            .game_slots
            .iter()
            .enumerate()
            .map(|(seat, slot)| {
                let m = self.slots[*slot].as_ref();
                let bot = m.and_then(|m| m.bot.filter(|_| m.is_bot_seat()));
                ReplaySeat {
                    seat,
                    display_name: m.map(|m| m.name.clone()).unwrap_or_default(),
                    account_id: m.and_then(|m| m.account_id).map(|a| a.to_string()),
                    bot_strategy: bot.map(|s| s.id().to_string()),
                    bot_strategy_version: bot.map(Strategy::version),
                }
            })
            .collect();
        ReplayBundle::build(&game.history(), seats, &self.annotations).ok()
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

    fn end_stored_game(&self, status: &str, terminal: Option<Terminal>) {
        let (Some(store), Some(game_id)) = (&self.store, &self.game_id) else {
            return;
        };
        // A game ended early keeps a partial replay and counts as a team
        // forfeit in its history.
        let playing = self.phase == RoomPhase::Playing;
        let bundle_json = self
            .game
            .as_ref()
            .filter(|g| playing && g.revision() > 0)
            .and_then(|_| self.partial_bundle())
            .and_then(|b| serde_json::to_vec(&b).ok());
        let history = playing
            .then(|| self.history_report(history::Ending::Forfeit))
            .flatten();
        if let Err(e) = store.end_game(game_id, status, terminal, bundle_json, history) {
            tracing::error!("room {}: closing the stored game failed: {e}", self.code);
        }
    }

    /// What ending the live game early reports for a rated game: a team loss
    /// (§7.7). `None` for casual games and games already finished.
    fn forfeit_terminal(&self) -> Option<Terminal> {
        if self.phase != RoomPhase::Playing {
            return None;
        }
        let result = self.rated_result(false)?;

        Some(Terminal::Result(result))
    }

    fn back_to_lobby(&mut self) {
        let terminal = self.forfeit_terminal();
        self.end_stored_game(store::status::ABANDONED, terminal);
        if let Some(game) = self.game.take() {
            self.rev_base += game.revision() + 1;
        }
        self.game_id = None;
        self.annotations.clear();
        self.game_slots.clear();
        self.phase = RoomPhase::Lobby;
        for m in self.slots.iter_mut().flatten() {
            // Bots that stood in for someone leave with the game.
            if m.takeover {
                m.takeover = false;
                m.bot = None;
            }
            // Seats that were waited for during the game get a fresh lobby grace period.
            if m.conn.is_none() && !m.is_bot_seat() {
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
                    connected: m.connected() || m.is_bot_seat(),
                    disconnect_secs: m.disconnect_secs(),
                    bot: m.bot.map(|s| s.id().to_string()),
                    bot_takeover: m.takeover,
                    role_preferences: m.role_preferences.clone(),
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
            replay_ref: self.replay_ref(),
            replay_accounts_only: self.phase == RoomPhase::Finished
                && !crate::seated_accounts(&self.snapshot()).is_empty(),
            rated: self.rated,
            role_choice: self.role_choice,
        }
    }

    /// A finished game's replay can be fetched while it is on screen, and
    /// from the store for as long as it is kept.
    pub fn replay_ref(&self) -> Option<String> {
        if self.phase == RoomPhase::Finished {
            return self.game_id.clone();
        }
        self.store.as_ref().and(self.last_replay.clone())
    }

    pub fn broadcast_lobby_state(&self) {
        self.broadcast_lobby_state_except(None);
    }

    fn broadcast_lobby_state_except(&self, except: Option<u64>) {
        self.persist_room();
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

/// Whether a person made a move, by the snapshot's flag or, for snapshots
/// written before it existed, by whether any move came from a seat that is
/// not a bot seat.
pub fn human_moved_in(snapshot: &RoomSnapshot, history: &GameHistory) -> bool {
    snapshot.human_moved.unwrap_or_else(|| {
        history.actions.iter().any(|a| {
            snapshot
                .game_slots
                .get(a.actor)
                .and_then(|slot| snapshot.slots.get(*slot))
                .and_then(Option::as_ref)
                .is_some_and(|m| m.bot.is_none() || m.takeover)
        })
    })
}

/// [`history::SeatInfo`] for each engine seat, from the room's seats.
pub fn seat_infos(
    seats: impl Iterator<Item = Option<SeatSnapshot>>,
    state: Option<&GameState>,
    accounts: Option<&Accounts>,
) -> Vec<history::SeatInfo> {
    seats
        .enumerate()
        .map(|(seat, m)| {
            let role = state.and_then(|s| s.players.get(seat)).map(|p| p.role);
            let Some(m) = m else {
                return history::SeatInfo {
                    name: String::new(),
                    account_id: None,
                    guest: false,
                    bot: None,
                    bot_account: None,
                    role,
                };
            };
            let bot = m.bot.filter(|_| !m.takeover);
            history::SeatInfo {
                name: m.name,
                account_id: if bot.is_some() { None } else { m.account_id },
                guest: m.guest,
                bot,
                bot_account: bot.and_then(|s| accounts.and_then(|a| a.bot_account(s))),
                role,
            }
        })
        .collect()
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
            party_grace: Duration::ZERO,
            host_handoff: Duration::ZERO,
            spectator_grace: Duration::ZERO,
            bot_delay: Duration::ZERO,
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

    fn names(room: &Room) -> Vec<String> {
        room.slots
            .iter()
            .flatten()
            .map(|m| m.name.clone())
            .collect()
    }

    #[test]
    fn bots_get_distinct_names_that_avoid_the_people_in_the_room() {
        let (mut room, tokens) = room_with(&["mia"], Timings::default());
        room.add_spectator("ZOE".into(), SessionToken::new())
            .unwrap();
        for _ in 0..3 {
            room.add_bot(&tokens[0], None, Some("heuristic")).unwrap();
        }
        assert_eq!(names(&room), ["mia", "Leo", "Max", "Eva"]);
        let bots: Vec<_> = room.slots[1..4].iter().flatten().map(|m| m.bot).collect();
        assert_eq!(bots, [Some(Strategy::Heuristic); 3]);
    }

    #[test]
    fn a_bot_yields_its_name_in_the_lobby_and_keeps_it_during_a_game() {
        let (mut room, tokens) = room_with(&["Host"], Timings::default());
        room.add_bot(&tokens[0], None, None).unwrap();
        room.add_bot(&tokens[0], None, None).unwrap();
        room.join_player("MIA".into(), SessionToken::new()).unwrap();
        assert_eq!(names(&room), ["Host", "Zoe", "Leo", "MIA"]);
        room.add_spectator("leo".into(), SessionToken::new())
            .unwrap();
        assert_eq!(names(&room), ["Host", "Zoe", "Max", "MIA"]);

        room.start_game(&tokens[0]).unwrap();
        assert!(
            room.add_spectator("zoe".into(), SessionToken::new())
                .is_err()
        );
        room.return_to_lobby(&tokens[0]).unwrap();
        assert_eq!(names(&room), ["Host", "Zoe", "Max", "MIA"]);
    }

    #[test]
    fn a_refused_join_leaves_the_bots_alone() {
        let (mut room, tokens) = room_with(&["A", "B", "C", "D", "E"], Timings::default());
        room.add_bot(&tokens[0], None, None).unwrap();
        assert!(room.join_player("Mia".into(), SessionToken::new()).is_err());
        assert_eq!(names(&room)[5], "Mia");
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
