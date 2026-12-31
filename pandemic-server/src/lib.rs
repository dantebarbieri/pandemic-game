//! Multiplayer server for online Pandemic: REST for lobby management and a
//! WebSocket per player for everything that happens inside a room.

pub mod accounts;
pub mod admin;
pub mod bot_names;
pub mod bots;
pub mod compat;
pub mod history;
pub mod limits;
pub mod lobby;
pub mod local;
pub mod messages;
pub mod quiesce;
pub mod room;
pub mod session;
pub mod shared;
pub mod store;
pub mod ws;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::connect_info::IntoMakeServiceWithConnectInfo;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use game_accounts::client::unix_now;
use game_accounts::share::{ReplayShare, SHARED_HEADERS, ShareList, ShareState};
use pandemic_core::Difficulty;
use pandemic_core::bot::Strategy;
use serde::Deserialize;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

use crate::lobby::{Lobby, LobbyError};
use crate::messages::{
    AccountsMeta, BotInfo, CreateRoomRequest, CreateRoomResponse, JoinRoomRequest,
    JoinRoomResponse, MetaResponse, MyRoom, PartyResponse, RoomInfoResponse, SpectateRoomRequest,
    SpectateRoomResponse,
};
use crate::room::{Identity, MAX_PLAYERS, MIN_PLAYERS};

pub struct AppStateInner {
    pub lobby: Lobby,
}

pub type AppState = Arc<AppStateInner>;

const MAX_WS_MESSAGE_BYTES: usize = 64 * 1024;
const MAX_REST_BODY_BYTES: usize = 4 * 1024;

/// Sent with a refused party join: the room to watch instead.
const ROOM_CODE_HEADER: HeaderName = HeaderName::from_static("x-room-code");

pub fn build_app(state: AppState, cors_origin: Option<HeaderValue>) -> Router {
    let api = Router::new()
        .route("/rooms", post(create_room))
        .route("/rooms/{code}", get(get_room_info))
        .route("/rooms/{code}/join", post(join_room))
        .route("/rooms/{code}/spectate", post(spectate_room))
        .route("/rooms/{code}/ws", get(ws_upgrade))
        .route("/party/{party_id}", post(open_party))
        .route("/replays/{local_ref}", get(get_replay))
        .route(
            "/replays/{local_ref}/share",
            get(share_state).post(start_sharing).delete(stop_sharing),
        )
        .route("/shares", get(my_shares))
        .route("/shared/{token}", get(shared_replay))
        .route(
            "/history/local",
            post(local::submit).layer(DefaultBodyLimit::max(local::MAX_BODY_BYTES)),
        )
        .route("/me/rooms", get(my_rooms))
        .route("/meta", get(meta))
        .route("/health", get(health));

    let mut app = Router::new()
        .nest("/api", api)
        .layer(DefaultBodyLimit::max(MAX_REST_BODY_BYTES))
        .layer(CompressionLayer::new())
        .with_state(state);

    if let Some(origin) = cors_origin {
        app = app.layer(
            CorsLayer::new()
                .allow_origin(origin)
                .allow_methods([Method::GET, Method::POST])
                .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
                .expose_headers([ROOM_CODE_HEADER]),
        );
    }
    app
}

/// Serve `app` with each client's address, which the replay links are limited by.
pub fn with_client_address(app: Router) -> IntoMakeServiceWithConnectInfo<Router, SocketAddr> {
    app.into_make_service_with_connect_info()
}

async fn health() -> &'static str {
    "ok"
}

/// Resume every live game from the store and restart its bots.
pub async fn resume_games(state: &AppState) -> usize {
    let rooms = state.lobby.resume();
    for room in &rooms {
        let mut guard = room.lock().await;
        bots::kick(room, &mut guard);
    }
    rooms.len()
}

/// A finished game's replay bundle (design doc §8.6). Games still in play are
/// not found, so a bundle can never leak the decks of a live game. A game
/// with a signed-in person in a seat is only shown to those people (a game
/// token for one of them); anyone else gets the same 404 as a missing game,
/// or for both the same 503 while their token cannot be checked.
async fn get_replay(
    State(state): State<AppState>,
    Path(local_ref): Path<String>,
    headers: HeaderMap,
) -> Response {
    let not_found = || match caller(&state, &headers) {
        Err(e @ LobbyError::Unchecked) => e.into_response(),
        _ => no_replay(),
    };
    // The seated people's accounts come from the room, never from the
    // bundle: `None` (unknown seats) is never served.
    let mut found: Option<(Vec<u8>, Option<Vec<String>>)> = None;
    if let Some(store) = &state.lobby.store {
        match store.replay_with_room(&local_ref) {
            Ok(Some((body, room))) => {
                let seated = room
                    .and_then(|r| serde_json::from_str::<room::RoomSnapshot>(&r).ok())
                    .map(|s| seated_accounts(&s));
                found = Some((body, seated));
            }
            Ok(None) => {}
            Err(e) => {
                tracing::error!("reading replay {local_ref} failed: {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }
    if found.is_none() {
        let rooms: Vec<_> = state
            .lobby
            .rooms
            .iter()
            .map(|e| e.value().clone())
            .collect();
        for room in rooms {
            let room = room.lock().await;
            if room.game_id.as_deref() == Some(local_ref.as_str())
                && let Some(bundle) = room.replay_bundle()
            {
                match serde_json::to_vec(&bundle) {
                    Ok(json) => found = Some((json, Some(seated_accounts(&room.snapshot())))),
                    Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
                break;
            }
        }
    }
    let Some((body, seated)) = found else {
        return not_found();
    };
    let Some(seated) = seated else {
        tracing::warn!("replay {local_ref}: seats unknown, not serving it");
        return not_found();
    };
    if !seated.is_empty() {
        let allowed = matches!(
            caller(&state, &headers),
            Ok(Some(player)) if seated.contains(&player.id.to_string())
        );
        if !allowed {
            return not_found();
        }
    }
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn no_replay() -> Response {
    (
        StatusCode::NOT_FOUND,
        "No finished game with that reference",
    )
        .into_response()
}

fn too_many() -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        "Too many tries. Please wait a few minutes.",
    )
        .into_response()
}

fn share_failed(e: impl std::fmt::Display) -> Response {
    tracing::error!("replay link failed: {e}");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// A game that is over, as it is stored.
struct EndedGame {
    bundle: Vec<u8>,
    room: room::RoomSnapshot,
    on_device: bool,
}

async fn ended_game(state: &AppState, id: Uuid) -> Result<Option<EndedGame>, Response> {
    let Some(store) = state.lobby.store.clone() else {
        return Ok(None);
    };
    let found = tokio::task::spawn_blocking(move || store.ended_replay(id))
        .await
        .map_err(share_failed)?
        .map_err(share_failed)?;
    Ok(found.and_then(|((bundle, room), on_device)| {
        let room = serde_json::from_str(&room?).ok()?;
        Some(EndedGame {
            bundle,
            room,
            on_device,
        })
    }))
}

/// The public copy, or `None` if this version cannot make one.
async fn public_copy(
    game: EndedGame,
    sharer: Uuid,
) -> Result<Option<shared::PublicReplay>, Response> {
    tokio::task::spawn_blocking(move || {
        shared::build(&game.bundle, &game.room, game.on_device, sharer)
    })
    .await
    .map_err(share_failed)
}

/// Someone who played in a game that is over with an account, and may
/// share it.
struct Participant {
    accounts: Arc<accounts::Accounts>,
    game: EndedGame,
    local_ref: Uuid,
    account: Uuid,
}

/// Everyone else gets the 404 of a game that does not exist, or a 503 while
/// tokens cannot be checked.
async fn participant(
    state: &AppState,
    local_ref: &str,
    headers: &HeaderMap,
) -> Result<Participant, Response> {
    let account = match caller(state, headers) {
        Ok(Some(player)) => player.id,
        Err(e @ LobbyError::Unchecked) => return Err(e.into_response()),
        _ => return Err(no_replay()),
    };
    let accounts = state.lobby.services.accounts.clone();
    let accounts = accounts.ok_or_else(no_replay)?;
    let local_ref = Uuid::try_parse(local_ref).map_err(|_| no_replay())?;
    let game = ended_game(state, local_ref).await?;
    let game = game
        .filter(|g| seated_accounts(&g.room).contains(&account.to_string()))
        .ok_or_else(no_replay)?;
    Ok(Participant {
        accounts,
        game,
        local_ref,
        account,
    })
}

const PRIVATE: [(HeaderName, &str); 1] = [(header::CACHE_CONTROL, "private, no-store")];

type ShareAnswer = Result<Option<ReplayShare>, Response>;

fn share_answer(answer: ShareAnswer) -> Response {
    let body = answer.map(|share| Json(ShareState::from(share)));
    (PRIVATE, body).into_response()
}

async fn share_state(
    State(state): State<AppState>,
    Path(local_ref): Path<String>,
    headers: HeaderMap,
) -> Response {
    let answer = async {
        let p = participant(&state, &local_ref, &headers).await?;
        let store = p.accounts.client.store();
        let share = store.replay_share(p.local_ref, p.account).await;
        let share = share.map_err(share_failed)?;
        // A link that is on can always be turned off.
        if share.is_none() && public_copy(p.game, p.account).await?.is_none() {
            return Err(no_replay());
        }
        Ok(share)
    };
    share_answer(answer.await)
}

async fn start_sharing(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(local_ref): Path<String>,
    headers: HeaderMap,
) -> Response {
    let answer = async {
        let ip = limits::client_ip(&headers, peer);
        if !state.lobby.share_limit.allow(ip) {
            return Err(too_many());
        }
        let p = participant(&state, &local_ref, &headers).await?;
        if public_copy(p.game, p.account).await?.is_none() {
            return Err(no_replay());
        }
        let store = p.accounts.client.store();
        let share = store.share_replay(p.local_ref, p.account, unix_now()).await;
        share.map(Some).map_err(share_failed)
    };
    share_answer(answer.await)
}

async fn stop_sharing(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(local_ref): Path<String>,
    headers: HeaderMap,
) -> Response {
    let answer = async {
        let ip = limits::client_ip(&headers, peer);
        if !state.lobby.share_limit.allow(ip) {
            return Err(too_many());
        }
        let p = participant(&state, &local_ref, &headers).await?;
        let store = p.accounts.client.store();
        let stopped = store.stop_sharing_replay(p.local_ref, p.account).await;
        stopped.map(|()| None).map_err(share_failed)
    };
    share_answer(answer.await)
}

/// The caller's links. Without accounts, replays cannot be shared at all.
async fn my_shares(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let answer = async {
        let Some(accounts) = &state.lobby.services.accounts else {
            return Err(StatusCode::NOT_FOUND.into_response());
        };
        let player = caller(&state, &headers)
            .and_then(|p| p.ok_or(LobbyError::Unauthorized))
            .map_err(IntoResponse::into_response)?;
        let shares = accounts.client.store().replay_shares(player.id).await;
        shares
            .map(|s| Json(ShareList::from(s)))
            .map_err(share_failed)
    };
    (PRIVATE, answer.await).into_response()
}

/// A replay someone made public, for anyone.
async fn shared_replay(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Response {
    let ip = limits::client_ip(&headers, peer);
    let mut response = if state.lobby.shared_view_limit.allow(ip) {
        find_shared(&state, &token).await.into_response()
    } else {
        too_many()
    };
    for (name, value) in SHARED_HEADERS {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn find_shared(
    state: &AppState,
    token: &str,
) -> Result<Json<shared::PublicReplay>, Response> {
    let stopped = || (StatusCode::NOT_FOUND, "This replay is not shared").into_response();
    let accounts = state.lobby.services.accounts.as_ref();
    let accounts = accounts.ok_or_else(stopped)?;
    let share = accounts.client.shared_replay(token).await;
    let share = share.map_err(share_failed)?.ok_or_else(stopped)?;
    let game = ended_game(state, share.local_ref).await?;
    let copy = public_copy(game.ok_or_else(stopped)?, share.account_id).await?;
    copy.map(Json).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "This replay was recorded by another version of the game",
        )
            .into_response()
    })
}

/// The accounts of the people (not bots) seated in a game.
pub(crate) fn seated_accounts(snapshot: &room::RoomSnapshot) -> Vec<String> {
    snapshot
        .game_slots
        .iter()
        .filter_map(|slot| snapshot.slots.get(*slot).cloned().flatten())
        .filter(|m| m.bot.is_none() || m.takeover)
        .filter_map(|m| m.account_id.map(|a| a.to_string()))
        .collect()
}

/// The signed-in caller, from an optional `Authorization: Bearer` header.
/// Without accounts configured the header is ignored, as before.
pub(crate) fn caller(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<game_accounts::Player>, LobbyError> {
    let Some(accounts) = &state.lobby.services.accounts else {
        return Ok(None);
    };
    let Some(value) = headers.get(header::AUTHORIZATION) else {
        return Ok(None);
    };
    let token = value
        .to_str()
        .ok()
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or(LobbyError::Unauthorized)?;
    accounts
        .verify(token)
        .map(Some)
        .map_err(|e| match accounts::cannot_check(&e) {
            true => LobbyError::Unchecked,
            false => LobbyError::Unauthorized,
        })
}

/// The seat's room token, for an anonymous seat only: an account's seat is
/// opened by signing in.
fn seat_token(token: session::SessionToken, identity: Option<Identity>) -> Option<String> {
    identity.is_none().then(|| token.to_string())
}

/// The display name and identity to use for a REST lobby call. Only a missing
/// header is anonymous; one that does not check out is refused.
fn who_is_calling(
    state: &AppState,
    headers: &HeaderMap,
    player_name: &str,
) -> Result<(String, Option<Identity>), LobbyError> {
    Ok(match caller(state, headers)? {
        Some(player) => {
            let name = if player_name.trim().is_empty() {
                player.name.clone()
            } else {
                player_name.to_string()
            };
            (
                name,
                Some(Identity {
                    account_id: player.id,
                    guest: player.guest,
                }),
            )
        }
        None => (player_name.to_string(), None),
    })
}

async fn my_rooms(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<MyRoom>>, LobbyError> {
    let player = caller(&state, &headers)?.ok_or(LobbyError::Unauthorized)?;
    Ok(Json(
        state
            .lobby
            .rooms_of(player.id)
            .await
            .into_iter()
            .map(|r| MyRoom {
                room_code: r.code,
                phase: r.phase,
                spectator: r.spectator,
                rated: r.rated,
            })
            .collect(),
    ))
}

async fn meta(State(state): State<AppState>) -> Json<MetaResponse> {
    let accounts = state
        .lobby
        .services
        .accounts
        .as_ref()
        .map(|a| AccountsMeta {
            public_url: a.public_url.clone(),
            rated_rooms: a.rated_rooms,
        });
    Json(MetaResponse {
        accounts,
        min_players: MIN_PLAYERS,
        max_players: MAX_PLAYERS,
        difficulties: vec![
            Difficulty::Introductory,
            Difficulty::Standard,
            Difficulty::Heroic,
        ],
        bots: Strategy::OFFERED
            .iter()
            .map(|s| BotInfo {
                strategy: s.id(),
                version: s.version(),
                label: s.label(),
                account: s.account_name(),
                description: s.description(),
                default: *s == Strategy::DEFAULT,
            })
            .collect(),
    })
}

async fn create_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateRoomRequest>,
) -> Result<Json<CreateRoomResponse>, LobbyError> {
    let (name, identity) = who_is_calling(&state, &headers, &req.player_name)?;
    let (room_code, token, player_index) =
        state.lobby.create_room_as(&name, identity, req.rated)?;
    schedule_initial_reap(&state, &room_code, state.lobby.timings.disconnect_grace);
    Ok(Json(CreateRoomResponse {
        room_code,
        session_token: seat_token(token, identity),
        player_index,
    }))
}

async fn get_room_info(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<RoomInfoResponse>, LobbyError> {
    let room = state.lobby.get_room(&code).ok_or(LobbyError::NotFound)?;
    let room = room.lock().await;
    Ok(Json(RoomInfoResponse {
        room_code: room.code.clone(),
        players_joined: room.seated_count(),
        max_players: MAX_PLAYERS,
        difficulty: room.difficulty,
        phase: room.phase,
        rated: room.rated,
    }))
}

async fn join_room(
    State(state): State<AppState>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Json(req): Json<JoinRoomRequest>,
) -> Result<Json<JoinRoomResponse>, LobbyError> {
    let (name, identity) = who_is_calling(&state, &headers, &req.player_name)?;
    let (token, player_index) = state.lobby.join_room_as(&code, &name, identity).await?;
    schedule_initial_reap(&state, &code, state.lobby.timings.disconnect_grace);
    Ok(Json(JoinRoomResponse {
        session_token: seat_token(token, identity),
        player_index,
    }))
}

async fn open_party(
    State(state): State<AppState>,
    Path(party_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<JoinRoomRequest>,
) -> Result<Json<PartyResponse>, Response> {
    let party = Uuid::try_parse(&party_id)
        .ok()
        .filter(|id| id.to_string() == party_id)
        .ok_or_else(|| {
            LobbyError::BadRequest("That party link is not valid".to_string()).into_response()
        })?;
    let (name, identity) =
        who_is_calling(&state, &headers, &req.player_name).map_err(IntoResponse::into_response)?;
    match state.lobby.open_party_as(party, &name, identity).await {
        Ok((room_code, token, player_index, created)) => {
            schedule_initial_reap(&state, &room_code, state.lobby.timings.party_grace);
            Ok(Json(PartyResponse {
                room_code,
                session_token: seat_token(token, identity),
                player_index,
                created,
            }))
        }
        Err(e) => {
            let mut resp = e.into_response();
            if let Some(code) = state.lobby.party_room(party)
                && let Ok(code) = HeaderValue::from_str(&code)
            {
                resp.headers_mut().insert(ROOM_CODE_HEADER, code);
            }
            Err(resp)
        }
    }
}

async fn spectate_room(
    State(state): State<AppState>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SpectateRoomRequest>,
) -> Result<Json<SpectateRoomResponse>, LobbyError> {
    let (name, identity) = who_is_calling(&state, &headers, &req.player_name)?;
    let (token, spectator_index) = state.lobby.spectate_room_as(&code, &name, identity).await?;
    schedule_initial_reap(&state, &code, state.lobby.timings.spectator_grace);
    Ok(Json(SpectateRoomResponse {
        session_token: seat_token(token, identity),
        spectator_index,
    }))
}

/// A seat created over REST that never opens its socket must still time out.
fn schedule_initial_reap(state: &AppState, code: &str, delay: Duration) {
    let Some(room) = state.lobby.get_room(code) else {
        return;
    };
    ws::schedule_reap(state, &room, delay);
}

#[derive(Debug, Deserialize)]
struct WsQuery {
    token: Option<String>,
}

/// The upgrade extractor is last so that 401/403/404 are decided first and are
/// reported as plain HTTP errors.
async fn ws_upgrade(
    State(state): State<AppState>,
    Path(code): Path<String>,
    Query(query): Query<WsQuery>,
    ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let Some(room) = state.lobby.get_room(&code) else {
        return LobbyError::NotFound.into_response();
    };
    let Some(token) = query.token.filter(|t| !t.is_empty()) else {
        // Signed-in clients send no token and authenticate with a Hello frame.
        if let Some(accounts) = state.lobby.services.accounts.clone() {
            return match ws {
                Ok(ws) => ws
                    .max_message_size(MAX_WS_MESSAGE_BYTES)
                    .max_frame_size(MAX_WS_MESSAGE_BYTES)
                    .on_upgrade(move |socket| {
                        ws::handle_hello_socket(socket, state, room, accounts)
                    }),
                Err(rejection) => rejection.into_response(),
            };
        }
        return (StatusCode::UNAUTHORIZED, "Missing session token").into_response();
    };
    let Some(session) = state.lobby.get_session(&token) else {
        return (StatusCode::UNAUTHORIZED, "Invalid session token").into_response();
    };
    if session.code != lobby::normalize_code(&code) {
        return (StatusCode::FORBIDDEN, "Session belongs to a different room").into_response();
    }
    if room.lock().await.is_account_seat(&token) {
        return (StatusCode::UNAUTHORIZED, "Sign in to open this seat").into_response();
    }

    match ws {
        Ok(ws) => ws
            .max_message_size(MAX_WS_MESSAGE_BYTES)
            .max_frame_size(MAX_WS_MESSAGE_BYTES)
            .on_upgrade(move |socket| ws::handle_socket(socket, state, room, token)),
        Err(rejection) => rejection.into_response(),
    }
}
