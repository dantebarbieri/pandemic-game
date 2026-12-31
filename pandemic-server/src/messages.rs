use pandemic_core::{Difficulty, GameEvent, Outcome, PlayerAction, PlayerId, PlayerView, Role};
use serde::{Deserialize, Serialize};

/// Client → server WebSocket messages. Tagged by `"type"` and reject unknown
/// fields so protocol drift surfaces loudly in development.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum ClientMessage {
    SetDifficulty {
        difficulty: Difficulty,
    },
    /// Role-preference house rule on or off (host, lobby). Refused in rated rooms.
    SetRoleChoice {
        enabled: bool,
    },
    /// The roles this seated player would accept; empty means any. Lobby only.
    SetRolePreferences {
        roles: Vec<Role>,
    },
    /// Legacy: hands are always public. Sent only by clients built before that;
    /// `true` is accepted as a no-op and anything else is refused.
    SetOpenHands {
        open_hands: Option<bool>,
    },
    /// Move to an empty slot. Seated players and spectators; lobby only.
    TakeSlot {
        slot: usize,
    },
    /// Give up the seat and watch instead. Lobby only.
    BecomeSpectator {},
    KickPlayer {
        slot: usize,
    },
    KickSpectator {
        idx: usize,
    },
    PromoteHost {
        slot: usize,
    },
    /// Seat a bot (host, lobby). `slot` defaults to the lowest free one and
    /// `strategy` to the default bot.
    AddBot {
        #[serde(default)]
        slot: Option<usize>,
        #[serde(default)]
        strategy: Option<String>,
    },
    /// Let a bot play an away player's seat until they reconnect (host, in game).
    HandToBot {
        slot: usize,
    },
    StartGame {},
    /// The actor is always the connection's own seat.
    /// `rev` is the revision of the last state the client saw; a mismatch is
    /// rejected with `StaleState`.
    Action {
        rev: u64,
        action: PlayerAction,
    },
    PlayAgain {},
    ReturnToLobby {},
    Ping {},
}

/// Server → client WebSocket messages.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum ServerMessage {
    RoomState {
        state: RoomLobbyState,
    },
    GameState {
        rev: u64,
        state: Box<PlayerView>,
    },
    GameStarted {
        rev: u64,
        events: Vec<GameEvent>,
        state: Box<PlayerView>,
    },
    ActionApplied {
        rev: u64,
        player: PlayerId,
        action: PlayerAction,
        events: Vec<GameEvent>,
        state: Box<PlayerView>,
    },
    PlayerJoined {
        player_index: usize,
        name: String,
    },
    PlayerLeft {
        player_index: usize,
    },
    PlayerReconnected {
        player_index: usize,
    },
    Kicked {
        reason: String,
    },
    /// Sent to a socket just before a newer socket with the same token takes its place, so the
    /// older tab stops instead of reconnecting and taking the seat back.
    Replaced,
    /// The server is restarting for an update; the socket then closes with
    /// code 1012. Reconnect with the same token: games resume where they were.
    Restarting {
        reason: String,
    },
    Error {
        code: String,
        message: String,
        /// With `paused`: resend the same message after this long.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_after_ms: Option<u64>,
    },
    /// The reply to a valid `Hello`: where the signed-in account sits.
    Welcome {
        #[serde(skip_serializing_if = "Option::is_none")]
        player_index: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        spectator_index: Option<usize>,
    },
    Pong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RoomPhase {
    Lobby,
    Playing,
    Finished,
}

impl RoomPhase {
    pub fn label(self) -> &'static str {
        match self {
            RoomPhase::Lobby => "lobby",
            RoomPhase::Playing => "playing",
            RoomPhase::Finished => "finished",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LobbyPlayer {
    pub slot: usize,
    /// The engine seat; `None` until a game exists.
    pub player_id: Option<PlayerId>,
    pub name: String,
    pub connected: bool,
    pub disconnect_secs: Option<u64>,
    /// Strategy id when a bot plays this seat.
    pub bot: Option<String>,
    /// The bot stands in for an away player until they reconnect.
    pub bot_takeover: bool,
    /// Roles this seat would accept under the role-preference house rule,
    /// visible to everyone in the room; empty means any.
    pub role_preferences: Vec<Role>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LobbySpectator {
    pub idx: usize,
    pub name: String,
    pub connected: bool,
    pub disconnect_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoomLobbyState {
    pub room_code: String,
    pub phase: RoomPhase,
    pub players: Vec<LobbyPlayer>,
    pub spectators: Vec<LobbySpectator>,
    pub min_players: usize,
    pub max_players: usize,
    pub difficulty: Difficulty,
    /// Always `true`: hands are public. Kept so clients built before that show
    /// the truth instead of a private-hands setting.
    pub open_hands: bool,
    /// Slot of the host.
    pub creator: usize,
    /// Seconds until an untouched lobby is dropped; `null` outside the lobby.
    pub idle_timeout_secs: Option<u64>,
    pub last_outcome: Option<Outcome>,
    /// Reference for `GET /api/replays/{ref}` of the last finished game.
    pub replay_ref: Option<String>,
    /// Only the accounts seated in the finished game may open that replay.
    pub replay_accounts_only: bool,
    /// Rated room (§7.7). Only humans play rated games: seating a bot makes
    /// the room casual for good.
    pub rated: bool,
    /// Role-preference house rule (casual rooms only).
    pub role_choice: bool,
}

// REST DTOs

#[derive(Debug, Deserialize)]
pub struct CreateRoomRequest {
    /// Ignored when signed in: the account's name is used.
    #[serde(default)]
    pub player_name: String,
    /// Ask for a rated room (signed-in full accounts only).
    #[serde(default)]
    pub rated: bool,
}

/// `session_token` is absent in this and the other seat responses when the
/// seat belongs to an account: only a `Hello` from that account opens it.
#[derive(Debug, Serialize)]
pub struct CreateRoomResponse {
    pub room_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
    pub player_index: usize,
}

#[derive(Debug, Deserialize)]
pub struct JoinRoomRequest {
    #[serde(default)]
    pub player_name: String,
}

#[derive(Debug, Serialize)]
pub struct JoinRoomResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
    pub player_index: usize,
}

#[derive(Debug, Serialize)]
pub struct PartyResponse {
    pub room_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
    pub player_index: usize,
    /// The caller opened a new room instead of joining the party's room.
    pub created: bool,
}

#[derive(Debug, Serialize)]
pub struct RoomInfoResponse {
    pub room_code: String,
    pub players_joined: usize,
    pub max_players: usize,
    pub difficulty: Difficulty,
    pub phase: RoomPhase,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rated: bool,
}

#[derive(Debug, Deserialize)]
pub struct SpectateRoomRequest {
    #[serde(default)]
    pub player_name: String,
}

#[derive(Debug, Serialize)]
pub struct SpectateRoomResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
    pub spectator_index: usize,
}

#[derive(Debug, Serialize)]
pub struct MetaResponse {
    pub min_players: usize,
    pub max_players: usize,
    pub difficulties: Vec<Difficulty>,
    pub bots: Vec<BotInfo>,
    /// Present when the server is connected to accounts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accounts: Option<AccountsMeta>,
}

#[derive(Debug, Serialize)]
pub struct AccountsMeta {
    /// Browser-facing accounts origin for sign-in.
    pub public_url: String,
    /// Whether rated rooms can be created.
    pub rated_rooms: bool,
}

/// `GET /api/me/rooms`: rooms the signed-in account holds a place in.
#[derive(Debug, Serialize)]
pub struct MyRoom {
    pub room_code: String,
    pub phase: &'static str,
    pub spectator: bool,
    pub rated: bool,
}

#[derive(Debug, Serialize)]
pub struct BotInfo {
    pub strategy: &'static str,
    pub version: u32,
    pub label: &'static str,
    pub account: Option<&'static str>,
    pub description: &'static str,
    pub default: bool,
}
