use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures::stream::{SplitSink, SplitStream};
use futures::{SinkExt, StreamExt};
use tokio::sync::mpsc;

use crate::AppState;
use crate::messages::{ClientMessage, ServerMessage};
use crate::room::{RoomError, SharedRoom, Who};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(90);

type WsSink = SplitSink<WebSocket, Message>;

/// Serve one authenticated socket until it closes or is replaced by a newer
/// socket for the same token.
pub async fn handle_socket(socket: WebSocket, state: AppState, room: SharedRoom, token: String) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel();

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
            incoming = ws_rx.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    last_heard = tokio::time::Instant::now();
                    if let Some(reply) = handle_text(text.as_str(), &state, &room, &token).await
                        && !send_msg(&mut ws_tx, &reply).await
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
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

    let (detached, timings) = {
        let mut room_guard = room.lock().await;
        (room_guard.detach(&token, conn_id), room_guard.timings)
    };
    if let Some(detached) = detached {
        match detached.who {
            Who::Player(_) => {
                if detached.was_host {
                    schedule_reap(&state, &room, timings.host_handoff);
                }
                schedule_reap(&state, &room, timings.disconnect_grace);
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
                schedule_reap(state, room, room_guard.timings.disconnect_grace);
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
    }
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
