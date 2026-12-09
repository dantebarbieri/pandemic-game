mod common;

use common::{Client, TestServer};
use pandemic_server::room::Timings;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Error as WsError;

async fn handshake_status(url: &str) -> u16 {
    match tokio_tungstenite::connect_async(url).await {
        Err(WsError::Http(resp)) => resp.status().as_u16(),
        Ok(_) => 101,
        Err(e) => panic!("unexpected handshake error: {e}"),
    }
}

#[tokio::test]
async fn health_returns_ok() {
    let server = TestServer::start().await;
    let resp = server
        .http()
        .get(server.url("/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn meta_lists_player_range_and_difficulties() {
    let server = TestServer::start().await;
    let resp = server.http().get(server.url("/meta")).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["min_players"], 2);
    assert_eq!(body["max_players"], 6);
    assert_eq!(
        body["difficulties"],
        json!(["Introductory", "Standard", "Heroic"])
    );
}

#[tokio::test]
async fn create_room_returns_code_token_and_slot_zero() {
    let server = TestServer::start().await;
    let resp = server
        .post("/rooms", json!({ "player_name": "  Alice  " }))
        .await;
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["room_code"].as_str().unwrap().len(), 4);
    assert!(!body["session_token"].as_str().unwrap().is_empty());
    assert_eq!(body["player_index"], 0);
}

#[tokio::test]
async fn create_room_rejects_blank_names() {
    let server = TestServer::start().await;
    let resp = server.post("/rooms", json!({ "player_name": "   " })).await;
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn room_info_reflects_players_and_ignores_code_case() {
    let server = TestServer::start().await;
    let (code, _) = server.create_room("Alice").await;
    server.join(&code, "Bob").await;

    let resp = server
        .http()
        .get(server.url(&format!("/rooms/{}", code.to_lowercase())))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["room_code"], code.as_str());
    assert_eq!(body["players_joined"], 2);
    assert_eq!(body["max_players"], 6);
    assert_eq!(body["difficulty"], "Standard");
    assert_eq!(body["phase"], "lobby");
}

#[tokio::test]
async fn unknown_room_is_404() {
    let server = TestServer::start().await;
    let resp = server
        .http()
        .get(server.url("/rooms/????"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
    let resp = server
        .post("/rooms/ZZZZ/join", json!({ "player_name": "Bob" }))
        .await;
    assert_eq!(resp.status(), 404);
    let resp = server
        .post("/rooms/ZZZZ/spectate", json!({ "player_name": "Bob" }))
        .await;
    assert_eq!(resp.status(), 404);
}

#[tokio::test]
async fn join_assigns_ascending_slots_and_rejects_bad_names() {
    let server = TestServer::start().await;
    let (code, _) = server.create_room("Alice").await;
    assert_eq!(server.join(&code, "Bob").await.1, 1);
    assert_eq!(server.join(&code, "Cara").await.1, 2);

    let blank = server
        .post(
            &format!("/rooms/{code}/join"),
            json!({ "player_name": " " }),
        )
        .await;
    assert_eq!(blank.status(), 400);
    let duplicate = server
        .post(
            &format!("/rooms/{code}/join"),
            json!({ "player_name": "bob" }),
        )
        .await;
    assert_eq!(duplicate.status(), 400);
}

#[tokio::test]
async fn seventh_player_is_rejected() {
    let server = TestServer::start().await;
    let (code, _) = server.create_room("P0").await;
    for i in 1..6 {
        server.join(&code, &format!("P{i}")).await;
    }
    let resp = server
        .post(
            &format!("/rooms/{code}/join"),
            json!({ "player_name": "Late" }),
        )
        .await;
    assert_eq!(resp.status(), 400);
    assert!(resp.text().await.unwrap().to_lowercase().contains("full"));
}

#[tokio::test]
async fn spectate_returns_an_index_and_rejects_duplicates() {
    let server = TestServer::start().await;
    let (code, _) = server.create_room("Alice").await;
    assert_eq!(server.spectate(&code, "Watcher").await.1, 0);
    assert_eq!(server.spectate(&code, "Second").await.1, 1);

    let duplicate = server
        .post(
            &format!("/rooms/{code}/spectate"),
            json!({ "player_name": "Alice" }),
        )
        .await;
    assert_eq!(duplicate.status(), 400);
}

#[tokio::test]
async fn websocket_handshake_checks_room_and_token() {
    let server = TestServer::start().await;
    let (code_a, token_a) = server.create_room("Alice").await;
    let (code_b, _) = server.create_room("Bob").await;

    assert_eq!(
        handshake_status(&server.ws_url("ZZZZ", &token_a)).await,
        404
    );
    assert_eq!(
        handshake_status(&format!("ws://{}/api/rooms/{code_a}/ws", server.addr)).await,
        401
    );
    assert_eq!(
        handshake_status(&server.ws_url(&code_a, "not-a-token")).await,
        401
    );
    assert_eq!(
        handshake_status(&server.ws_url(&code_b, &token_a)).await,
        403
    );
    assert_eq!(
        handshake_status(&server.ws_url(&code_a, &token_a)).await,
        101
    );
}

#[tokio::test]
async fn websocket_handshake_ignores_room_code_case() {
    let server = TestServer::start().await;
    let (code, token) = server.create_room("Alice").await;
    let mut client = Client::connect(&server.ws_url(&code.to_lowercase(), &token)).await;
    assert_eq!(client.recv().await["type"], "RoomState");
}

#[tokio::test]
async fn cors_header_is_sent_only_when_configured() {
    let with_cors = TestServer::start_with(Timings::default(), Some("http://localhost:5173")).await;
    let resp = with_cors
        .http()
        .get(with_cors.url("/health"))
        .header("Origin", "http://localhost:5173")
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.headers()["access-control-allow-origin"],
        "http://localhost:5173"
    );

    let without = TestServer::start().await;
    let resp = without
        .http()
        .get(without.url("/health"))
        .header("Origin", "http://localhost:5173")
        .send()
        .await
        .unwrap();
    assert!(resp.headers().get("access-control-allow-origin").is_none());
}
