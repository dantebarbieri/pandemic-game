mod common;

use std::time::Duration;

use common::TestServer;

#[tokio::test]
async fn cleanup_drops_abandoned_rooms_and_their_sessions() {
    let server = TestServer::start().await;
    let (code, token) = server.create_room("Alice").await;
    let (spectator, _) = server.spectate(&code, "Watcher").await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    let lobby = &server.state.lobby;
    lobby.cleanup_stale_rooms(Duration::from_secs(1800), Duration::from_secs(600));
    assert!(lobby.get_room(&code).is_some(), "recent room must survive");

    lobby.cleanup_stale_rooms(Duration::ZERO, Duration::ZERO);
    assert!(lobby.get_room(&code).is_none());
    assert!(lobby.get_session(&token).is_none());
    assert!(lobby.get_session(&spectator).is_none());
}

#[tokio::test]
async fn cleanup_keeps_rooms_with_a_connected_player() {
    let server = TestServer::start().await;
    let (code, token) = server.create_room("Alice").await;
    let mut client = server.connect(&code, &token).await;
    client.recv_until("RoomState").await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    server
        .state
        .lobby
        .cleanup_stale_rooms(Duration::from_secs(1800), Duration::ZERO);
    assert!(server.state.lobby.get_room(&code).is_some());
}

#[tokio::test]
async fn closing_a_room_kicks_connected_clients() {
    let server = TestServer::start().await;
    let (code, token) = server.create_room("Alice").await;
    let mut client = server.connect(&code, &token).await;
    client.recv_until("RoomState").await;

    let room = server.state.lobby.get_room(&code).unwrap();
    room.lock()
        .await
        .close("This room was closed due to inactivity");
    let kicked = client.recv_until("Kicked").await;
    assert!(kicked["reason"].as_str().unwrap().contains("inactivity"));
    client.expect_closed().await;
}
