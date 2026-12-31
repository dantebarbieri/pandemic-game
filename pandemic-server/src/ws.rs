use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures::stream::{SplitSink, SplitStream};
use futures::{SinkExt, StreamExt};
use game_accounts::auth::REVOKED_CLOSE_CODE;
use game_accounts::client::unix_now;
use game_accounts::{EventEnvelope, HelloAuth, Player, TokenVerifier};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::mpsc;

use crate::AppState;
use crate::accounts::{Accounts, cannot_check};
use crate::messages::{ClientMessage, ServerMessage};
use crate::room::{RoomError, SharedRoom, Who};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(90);

/// Close code for a `Hello` that cannot be checked until accounts is reachable.
const CLOSE_TRY_AGAIN: u16 = 1013;

type WsSink = SplitSink<WebSocket, Message>;

/// Serve one authenticated socket until it closes or is replaced by a newer
/// socket for the same token.
pub async fn handle_socket(socket: WebSocket, state: AppState, room: SharedRoom, token: String) {
    let (ws_tx, ws_rx) = socket.split();
    serve(ws_tx, ws_rx, state, room, token, None).await;
}

/// A socket that signs in with a `Hello` frame instead of a session token:
/// the account must already hold a place in the room (join over REST first).
pub async fn handle_hello_socket(
    socket: WebSocket,
    state: AppState,
    room: SharedRoom,
    accounts: Arc<Accounts>,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut hello = HelloAuth::new(std::time::Instant::now());
    let first_frame = async {
        loop {
            match ws_rx.next().await {
                Some(Ok(Message::Text(text))) => return Some(text.to_string()),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                _ => return None,
            }
        }
    };
    let player = match hello
        .wait(first_frame, accounts.client.verifier(), unix_now())
        .await
    {
        Ok(player) => player,
        Err(e) if cannot_check(&e) => {
            close_with(&mut ws_tx, CLOSE_TRY_AGAIN, "Try again").await;
            return;
        }
        Err(e) => {
            send_msg(
                &mut ws_tx,
                &ServerMessage::Error {
                    code: "Unauthorized".to_string(),
                    message: e.to_string(),
                    retry_after_ms: None,
                },
            )
            .await;
            close_with(&mut ws_tx, REVOKED_CLOSE_CODE, "Sign in again").await;
            return;
        }
    };
    let seat = room.lock().await.token_of_account(player.id);
    let Some((who, token)) = seat else {
        send_msg(
            &mut ws_tx,
            &ServerMessage::Kicked {
                reason: "This account has no place in this room".to_string(),
            },
        )
        .await;
        let _ = ws_tx.close().await;
        return;
    };
    let welcome = match who {
        Who::Player(slot) => ServerMessage::Welcome {
            player_index: Some(slot),
            spectator_index: None,
        },
        Who::Spectator(idx) => ServerMessage::Welcome {
            player_index: None,
            spectator_index: Some(idx),
        },
    };
    if !send_msg(&mut ws_tx, &welcome).await {
        return;
    }
    serve(ws_tx, ws_rx, state, room, token, Some((accounts, player))).await;
}

/// The next accounts event, or never without a signed-in player.
async fn next_event(
    events: &mut Option<broadcast::Receiver<EventEnvelope>>,
) -> Result<EventEnvelope, RecvError> {
    match events {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

async fn serve(
    mut ws_tx: WsSink,
    mut ws_rx: SplitStream<WebSocket>,
    state: AppState,
    room: SharedRoom,
    token: String,
    signed_in: Option<(Arc<Accounts>, Player)>,
) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut events = signed_in.as_ref().map(|(a, _)| a.client.events());

    let attached = room.lock().await.attach(&token, tx);
    let Some((_, conn_id)) = attached else {
        send_msg(
            &mut ws_tx,
            &ServerMessage::Kicked {
                reason: "Session is no longer part of this room".to_string(),
            },
        )
        .await;
        let _ = ws_tx.close().await;
        return;
    };

    let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
    heartbeat.tick().await;
    let mut last_heard = tokio::time::Instant::now();
    let mut shutdown = state.lobby.shutdown.subscribe();
    let restarting = *shutdown.borrow_and_update();
    let mut left = false;

    loop {
        if restarting {
            close_for_restart(&mut ws_tx, &mut ws_rx).await;
            break;
        }
        tokio::select! {
            _ = shutdown.changed() => {
                close_for_restart(&mut ws_tx, &mut ws_rx).await;
                break;
            }
            event = next_event(&mut events) => {
                let Some((accounts, player)) = &signed_in else { continue };
                let now = unix_now();
                let revoked = match event {
                    Ok(env) => TokenVerifier::closes_player(&env.event, player, now),
                    Err(RecvError::Lagged(_)) => {
                        !accounts.client.verifier().admitted_player_allowed(player, now)
                    }
                    Err(RecvError::Closed) => {
                        events = None;
                        false
                    }
                };
                if revoked {
                    close_with(&mut ws_tx, REVOKED_CLOSE_CODE, "Signed out").await;
                    break;
                }
            }
            incoming = ws_rx.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    last_heard = tokio::time::Instant::now();
                    if let Some(reply) = handle_text(text.as_str(), &state, &room, &token).await
                        && !send_msg(&mut ws_tx, &reply).await
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    left = frame.is_some_and(|f| f.code == CLOSE_LEFT);
                    break;
                }
                Some(Err(_)) | None => break,
                Some(Ok(_)) => last_heard = tokio::time::Instant::now(),
            },
            outgoing = rx.recv() => match outgoing {
                Some(msg) => {
                    if !send_msg(&mut ws_tx, &msg).await {
                        break;
                    }
                }
                // Replaced by a newer connection, kicked, or the room closed.
                None => break,
            },
            _ = heartbeat.tick() => {
                if last_heard.elapsed() > HEARTBEAT_TIMEOUT
                    || ws_tx.send(Message::Ping(Vec::new().into())).await.is_err()
                {
                    break;
                }
            }
        }
    }

    let (detached, timings, lobby_grace) = {
        let mut room_guard = room.lock().await;
        let detached = room_guard.detach(&token, conn_id);
        if left
            && let Some(Who::Player(slot)) = detached.as_ref().map(|d| d.who)
            && let Some(released) = room_guard.leave(slot)
        {
            state.lobby.sessions.remove(&released);
        }
        (detached, room_guard.timings, room_guard.lobby_grace())
    };
    if let Some(detached) = detached {
        match detached.who {
            Who::Player(_) => {
                if detached.was_host {
                    schedule_reap(&state, &room, timings.host_handoff);
                }
                schedule_reap(&state, &room, lobby_grace);
            }
            Who::Spectator(_) => schedule_reap(&state, &room, timings.spectator_grace),
        }
    }
    let _ = ws_tx.close().await;
}

async fn handle_text(
    text: &str,
    state: &AppState,
    room: &SharedRoom,
    token: &str,
) -> Option<ServerMessage> {
    let msg: ClientMessage = match serde_json::from_str(text) {
        Ok(m) => m,
        Err(e) => {
            return Some(error_msg(RoomError::new(
                "BadRequest",
                format!("Failed to parse message: {e}"),
            )));
        }
    };
    if matches!(msg, ClientMessage::Ping {}) {
        return Some(ServerMessage::Pong);
    }

    let back_to_lobby = matches!(
        msg,
        ClientMessage::PlayAgain {} | ClientMessage::ReturnToLobby {}
    );
    let mut room_guard = room.lock().await;
    let result = match msg {
        ClientMessage::Ping {} => Ok(()),
        ClientMessage::SetDifficulty { difficulty } => room_guard.set_difficulty(token, difficulty),
        ClientMessage::SetRoleChoice { enabled } => room_guard.set_role_choice(token, enabled),
        ClientMessage::SetRolePreferences { roles } => {
            room_guard.set_role_preferences(token, roles)
        }
        ClientMessage::SetOpenHands { open_hands } => room_guard.set_open_hands(open_hands),
        ClientMessage::TakeSlot { slot } => room_guard.take_slot(token, slot),
        ClientMessage::BecomeSpectator {} => room_guard.become_spectator(token),
        ClientMessage::KickPlayer { slot } => room_guard.kick_player(token, slot).map(|kicked| {
            state.lobby.sessions.remove(&kicked);
        }),
        ClientMessage::KickSpectator { idx } => {
            room_guard.kick_spectator(token, idx).map(|kicked| {
                state.lobby.sessions.remove(&kicked);
            })
        }
        ClientMessage::PromoteHost { slot } => room_guard.promote_host(token, slot),
        ClientMessage::AddBot { slot, strategy } => room_guard
            .add_bot(token, slot, strategy.as_deref())
            .map(|_| ()),
        ClientMessage::HandToBot { slot } => room_guard.hand_to_bot(token, slot),
        ClientMessage::StartGame {} => room_guard.start_game(token),
        ClientMessage::Action { rev, action } => room_guard.apply_action(token, rev, action),
        ClientMessage::PlayAgain {} => room_guard.play_again(token),
        ClientMessage::ReturnToLobby {} => room_guard.return_to_lobby(token),
    };

    match result {
        Ok(()) => {
            crate::bots::kick(room, &mut room_guard);
            if back_to_lobby {
                // Seats that were waited for during the game get a fresh grace period.
                schedule_reap(state, room, room_guard.lobby_grace());
            }
            None
        }
        Err(e) => Some(error_msg(e)),
    }
}

fn error_msg(e: RoomError) -> ServerMessage {
    ServerMessage::Error {
        code: e.code.to_string(),
        message: e.message,
        retry_after_ms: e.retry_after_ms,
    }
}

async fn close_with(ws_tx: &mut WsSink, code: u16, reason: &str) {
    let _ = ws_tx
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.to_string().into(),
        })))
        .await;
}

/// Run `Room::reap` once `delay` has passed, dropping the sessions it releases.
pub fn schedule_reap(state: &AppState, room: &SharedRoom, delay: Duration) {
    let state = state.clone();
    let room = room.clone();
    tokio::spawn(async move {
        tokio::time::sleep(delay + Duration::from_millis(10)).await;
        let removed = room.lock().await.reap();
        for token in removed {
            state.lobby.sessions.remove(&token);
        }
    });
}

/// Close code sent by a client whose player pressed Leave.
pub const CLOSE_LEFT: u16 = 4000;

/// Close code 1012 "Service Restart": clients reconnect once the server is back.
pub const CLOSE_RESTART: u16 = 1012;

async fn close_for_restart(ws_tx: &mut WsSink, ws_rx: &mut SplitStream<WebSocket>) {
    let reason = "Server updating".to_string();
    send_msg(
        ws_tx,
        &ServerMessage::Restarting {
            reason: reason.clone(),
        },
    )
    .await;
    let _ = ws_tx
        .send(Message::Close(Some(CloseFrame {
            code: CLOSE_RESTART,
            reason: reason.into(),
        })))
        .await;
    // Finish the closing handshake: closing with unread input resets the
    // connection, and a reset can drop the frames above before the client reads them.
    let _ = tokio::time::timeout(CLOSE_HANDSHAKE, async {
        while let Some(Ok(msg)) = ws_rx.next().await {
            if matches!(msg, Message::Close(_)) {
                break;
            }
        }
    })
    .await;
}

const CLOSE_HANDSHAKE: Duration = Duration::from_millis(400);

async fn send_msg(ws_tx: &mut WsSink, msg: &ServerMessage) -> bool {
    match serde_json::to_string(msg) {
        Ok(json) => ws_tx.send(Message::Text(json.into())).await.is_ok(),
        Err(e) => {
            tracing::error!("Failed to serialize server message: {e}");
            true
        }
    }
}
