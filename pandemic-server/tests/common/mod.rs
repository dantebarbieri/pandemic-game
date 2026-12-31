#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use pandemic_server::lobby::Lobby;
use pandemic_server::room::{Timings, Who};
use pandemic_server::{AppState, AppStateInner, build_app, with_client_address};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const RECV_TIMEOUT: Duration = Duration::from_secs(5);

pub struct TestServer {
    pub addr: SocketAddr,
    pub state: AppState,
    http: reqwest::Client,
}

impl TestServer {
    pub async fn start() -> Self {
        Self::start_with(Timings::default(), None).await
    }

    pub async fn start_with(timings: Timings, cors_origin: Option<&str>) -> Self {
        let state = Arc::new(AppStateInner {
            lobby: Lobby::with_timings(100, timings),
        });
        Self::serve(state, cors_origin).await
    }

    /// Serve an existing state, e.g. a lobby with a game log.
    pub async fn serve(state: AppState, cors_origin: Option<&str>) -> Self {
        let origin = cors_origin.map(|o| o.parse().unwrap());
        let app = build_app(state.clone(), origin);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, with_client_address(app))
                .await
                .unwrap();
        });
        Self {
            addr,
            state,
            http: reqwest::Client::new(),
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}/api{}", self.addr, path)
    }

    pub fn ws_url(&self, code: &str, token: &str) -> String {
        format!("ws://{}/api/rooms/{}/ws?token={}", self.addr, code, token)
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub async fn post(&self, path: &str, body: Value) -> reqwest::Response {
        self.http
            .post(self.url(path))
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    /// Returns `(room_code, session_token)`.
    pub async fn create_room(&self, name: &str) -> (String, String) {
        let resp = self.post("/rooms", json!({ "player_name": name })).await;
        assert_eq!(resp.status(), 200);
        let body: Value = resp.json().await.unwrap();
        (
            body["room_code"].as_str().unwrap().to_string(),
            body["session_token"].as_str().unwrap().to_string(),
        )
    }

    /// Returns `(session_token, slot)`.
    pub async fn join(&self, code: &str, name: &str) -> (String, usize) {
        let resp = self
            .post(
                &format!("/rooms/{code}/join"),
                json!({ "player_name": name }),
            )
            .await;
        assert_eq!(resp.status(), 200, "join {name} failed");
        let body: Value = resp.json().await.unwrap();
        (
            body["session_token"].as_str().unwrap().to_string(),
            body["player_index"].as_u64().unwrap() as usize,
        )
    }

    /// Returns `(session_token, spectator_index)`.
    pub async fn spectate(&self, code: &str, name: &str) -> (String, usize) {
        let resp = self
            .post(
                &format!("/rooms/{code}/spectate"),
                json!({ "player_name": name }),
            )
            .await;
        assert_eq!(resp.status(), 200, "spectate {name} failed");
        let body: Value = resp.json().await.unwrap();
        (
            body["session_token"].as_str().unwrap().to_string(),
            body["spectator_index"].as_u64().unwrap() as usize,
        )
    }

    /// The token the room knows a seat by, which an account's browser never gets.
    pub async fn room_token(&self, code: &str, slot: usize) -> String {
        let room = self.state.lobby.get_room(code).unwrap();
        let room = room.lock().await;
        let mut tokens = room.human_tokens().into_iter();
        tokens
            .find_map(|(who, token)| (who == Who::Player(slot)).then_some(token))
            .expect("nobody sits there")
    }

    pub async fn connect(&self, code: &str, token: &str) -> Client {
        Client::connect(&self.ws_url(code, token)).await
    }
}

pub struct Client {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    /// Latest `rev` seen in any server message; added to `Action`s that omit one.
    pub rev: u64,
}

impl Client {
    pub async fn connect(url: &str) -> Self {
        let (ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .expect("websocket handshake");
        Self { ws, rev: 0 }
    }

    pub async fn send(&mut self, mut msg: Value) {
        if msg["type"] == "Action" && msg.get("rev").is_none() {
            msg["rev"] = json!(self.rev);
        }
        self.send_raw(&msg.to_string()).await;
    }

    pub async fn send_raw(&mut self, text: &str) {
        self.ws.send(Message::Text(text.to_string())).await.unwrap();
    }

    /// Next JSON text frame, or `None` on timeout or when the socket is closed.
    pub async fn recv_within(&mut self, wait: Duration) -> Option<Value> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let frame = tokio::time::timeout_at(deadline, self.ws.next())
                .await
                .ok()?;
            match frame? {
                Ok(Message::Text(text)) => {
                    let msg: Value = serde_json::from_str(&text).unwrap();
                    if let Some(rev) = msg["rev"].as_u64() {
                        self.rev = rev;
                    }
                    return Some(msg);
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => continue,
            }
        }
    }

    pub async fn recv(&mut self) -> Value {
        self.recv_within(RECV_TIMEOUT)
            .await
            .expect("expected a server message")
    }

    /// Skip messages until one of type `ty` arrives.
    pub async fn recv_until(&mut self, ty: &str) -> Value {
        loop {
            let msg = self
                .recv_within(RECV_TIMEOUT)
                .await
                .unwrap_or_else(|| panic!("no {ty} message arrived"));
            if msg["type"] == ty {
                return msg;
            }
        }
    }

    /// Everything that arrives until the socket stays quiet for `quiet`.
    pub async fn drain(&mut self, quiet: Duration) -> Vec<Value> {
        let mut out = Vec::new();
        while let Some(msg) = self.recv_within(quiet).await {
            out.push(msg);
        }
        out
    }

    pub async fn expect_no_message(&mut self, wait: Duration) {
        if let Some(msg) = self.recv_within(wait).await {
            panic!("unexpected message: {msg}");
        }
    }

    pub async fn expect_closed(&mut self) {
        let deadline = tokio::time::Instant::now() + RECV_TIMEOUT;
        loop {
            match tokio::time::timeout_at(deadline, self.ws.next()).await {
                Err(_) => panic!("socket was not closed"),
                Ok(None) | Ok(Some(Err(_))) | Ok(Some(Ok(Message::Close(_)))) => return,
                Ok(Some(Ok(_))) => continue,
            }
        }
    }

    pub async fn close(mut self) {
        let _ = self.ws.close(None).await;
    }

    pub async fn close_with(mut self, code: u16) {
        let frame = CloseFrame {
            code: code.into(),
            reason: "".into(),
        };
        let _ = self.ws.close(Some(frame)).await;
    }

    /// Wait for the server to close the socket and return its close code.
    pub async fn close_code(&mut self) -> Option<u16> {
        let deadline = tokio::time::Instant::now() + RECV_TIMEOUT;
        loop {
            match tokio::time::timeout_at(deadline, self.ws.next()).await {
                Err(_) => panic!("socket was not closed"),
                Ok(Some(Ok(Message::Close(frame)))) => return frame.map(|f| u16::from(f.code)),
                Ok(None) | Ok(Some(Err(_))) => return None,
                Ok(Some(Ok(_))) => continue,
            }
        }
    }
}

/// A seated, connected player after the game has started.
pub struct Seat {
    pub client: Client,
    pub token: String,
    pub slot: usize,
    /// The `PlayerView` from this player's own `GameStarted`.
    pub view: Value,
    pub events: Value,
}

pub struct Game {
    pub code: String,
    pub seats: Vec<Seat>,
}

/// Create a room with `n` connected players, apply the settings and start.
pub async fn start_game(server: &TestServer, n: usize, difficulty: &str) -> Game {
    assert!((2..=6).contains(&n));
    let (code, host_token) = server.create_room("P0").await;
    let mut joined = vec![(host_token, 0usize)];
    for i in 1..n {
        joined.push(server.join(&code, &format!("P{i}")).await);
    }

    let mut clients = Vec::new();
    for (token, _) in &joined {
        clients.push(server.connect(&code, token).await);
    }
    clients[0]
        .send(json!({ "type": "SetDifficulty", "difficulty": difficulty }))
        .await;
    clients[0].send(json!({ "type": "StartGame" })).await;

    let mut seats = Vec::new();
    for (mut client, (token, slot)) in clients.into_iter().zip(joined) {
        let started = client.recv_until("GameStarted").await;
        seats.push(Seat {
            client,
            token,
            slot,
            view: started["state"].clone(),
            events: started["events"].clone(),
        });
    }
    Game { code, seats }
}

/// Hands visible in a `PlayerView`; hands are public, so every entry is an array.
pub fn visible_hands(view: &Value) -> Vec<bool> {
    view["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["hand"].is_array())
        .collect()
}
