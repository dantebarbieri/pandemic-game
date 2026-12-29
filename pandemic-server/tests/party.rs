//! Party links: `POST /api/party/{party_id}`.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::TestServer;
use pandemic_server::lobby::Lobby;
use pandemic_server::room::Timings;
use pandemic_server::store::Store;
use pandemic_server::{AppStateInner, resume_games};
use serde_json::{Value, json};
use uuid::Uuid;

async fn open(server: &TestServer, party: &str, name: &str) -> reqwest::Response {
    server
        .post(&format!("/party/{party}"), json!({ "player_name": name }))
        .await
}

async fn opened(server: &TestServer, party: &str, name: &str) -> Value {
    let resp = open(server, party, name).await;
    assert_eq!(resp.status(), 200, "{name} could not open the party");
    resp.json().await.unwrap()
}

fn party() -> String {
    Uuid::new_v4().to_string()
}

fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body[key].as_str().unwrap()
}

#[tokio::test]
async fn the_first_person_opens_a_casual_room_and_the_next_joins_it() {
    let server = TestServer::start().await;
    let id = party();
    let host = opened(&server, &id, "  Mom ").await;
    assert_eq!(host["created"], true);
    assert_eq!(host["player_index"], 0);

    let guest = opened(&server, &id, "Dad").await;
    assert_eq!(guest["created"], false);
    assert_eq!(guest["player_index"], 1);
    assert_eq!(guest["room_code"], host["room_code"]);

    let code = text(&host, "room_code");
    let mut client = server.connect(code, text(&host, "session_token")).await;
    let state = client.recv_until("RoomState").await["state"].clone();
    assert_eq!(state["creator"], 0);
    assert_eq!(state["rated"], false);
    assert_eq!(state["role_choice"], false);
    assert_eq!(state["difficulty"], "Standard");
    assert_eq!(state["players"][0]["name"], "Mom");
    assert_eq!(state["players"][1]["name"], "Dad");

    let other = opened(&server, &party(), "Mom").await;
    assert_ne!(other["room_code"], host["room_code"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn opening_at_the_same_moment_gives_one_room() {
    let server = TestServer::start().await;
    for _ in 0..20 {
        let id = party();
        let names: Vec<String> = (0..6).map(|i| format!("P{i}")).collect();
        let all =
            futures::future::join_all(names.iter().map(|name| opened(&server, &id, name))).await;
        assert_eq!(all.iter().filter(|r| r["created"] == true).count(), 1);
        assert!(all.iter().all(|r| r["room_code"] == all[0]["room_code"]));
    }
    assert_eq!(server.state.lobby.rooms.len(), 20);
}

#[tokio::test]
async fn bad_ids_and_names_open_nothing() {
    let server = TestServer::start().await;
    let id = "6f9619ff-8b86-4d01-b42d-00cf4fc964ff";
    for bad in ["party", &id.to_uppercase(), &id.replace('-', ""), &id[1..]] {
        assert_eq!(open(&server, bad, "Mom").await.status(), 400, "{bad}");
    }
    let blank = open(&server, id, "  ").await;
    assert_eq!(blank.status(), 400);
    assert!(blank.headers().get("x-room-code").is_none());
    assert!(server.state.lobby.rooms.is_empty());
}

#[tokio::test]
async fn a_full_room_refuses_and_can_be_watched() {
    let server = TestServer::start().await;
    let id = party();
    let host = opened(&server, &id, "P0").await;
    for i in 1..6 {
        opened(&server, &id, &format!("P{i}")).await;
    }
    let refused = open(&server, &id, "Late").await;
    assert_eq!(refused.status(), 400);
    assert_eq!(refused.headers()["x-room-code"], text(&host, "room_code"));
    assert_eq!(refused.text().await.unwrap(), "Room is full");
    server.spectate(text(&host, "room_code"), "Late").await;
}

#[tokio::test]
async fn a_new_room_opens_once_the_old_one_is_gone() {
    let server = TestServer::start().await;
    let id = party();
    let first = opened(&server, &id, "Mom").await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    server
        .state
        .lobby
        .cleanup_stale_rooms(Duration::ZERO, Duration::ZERO);

    let again = opened(&server, &id, "Mom").await;
    assert_eq!(again["created"], true);
    assert_ne!(again["session_token"], first["session_token"]);
    let joined = opened(&server, &id, "Dad").await;
    assert_eq!(joined["room_code"], again["room_code"]);
}

async fn server_on(dir: &Path) -> TestServer {
    let store = Arc::new(Store::open(dir).unwrap());
    let state = Arc::new(AppStateInner {
        lobby: Lobby::new(100).with_store(Some(store)),
    });
    resume_games(&state).await;
    TestServer::serve(state, None).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_started_room_refuses_also_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let id = party();
    let host = opened(&server, &id, "Mom").await;
    let code = text(&host, "room_code");
    opened(&server, &id, "Dad").await;
    let mut client = server.connect(code, text(&host, "session_token")).await;
    client.send(json!({ "type": "StartGame" })).await;
    client.recv_until("GameStarted").await;

    let refused = open(&server, &id, "Late").await;
    assert_eq!(refused.status(), 400);
    assert_eq!(refused.headers()["x-room-code"], code);
    assert_eq!(refused.text().await.unwrap(), "Game already started");

    server.state.lobby.begin_shutdown();
    client.expect_closed().await;
    drop(server);

    let server = server_on(dir.path()).await;
    let refused = open(&server, &id, "Late").await;
    assert_eq!(refused.status(), 400);
    assert_eq!(refused.headers()["x-room-code"], code);
}

fn short_timings() -> Timings {
    Timings {
        disconnect_grace: Duration::from_millis(50),
        party_grace: Duration::from_millis(600),
        host_handoff: Duration::from_millis(50),
        ..Timings::default()
    }
}

async fn seated(server: &TestServer, code: &str) -> usize {
    let room = server.state.lobby.get_room(code).unwrap();
    let mut room = room.lock().await;
    room.reap();
    room.seated_count()
}

#[tokio::test]
async fn an_away_party_seat_is_kept_longer_and_then_released() {
    let server = TestServer::start_with(short_timings(), None).await;
    let id = party();
    let host = opened(&server, &id, "Mom").await;
    let code = text(&host, "room_code");
    let _host = server.connect(code, text(&host, "session_token")).await;
    let dad = opened(&server, &id, "Dad").await;
    let token = text(&dad, "session_token");
    server.connect(code, token).await.close().await;
    let (normal, token_a) = server.create_room("Ann").await;
    let _ann = server.connect(&normal, &token_a).await;
    server.join(&normal, "Bob").await;

    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(seated(&server, code).await, 2);
    assert_eq!(seated(&server, &normal).await, 1);

    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(server.state.lobby.get_session(token).is_none());
    let back = opened(&server, &id, "Dad").await;
    assert_eq!(back["room_code"], code);
    assert_eq!(back["player_index"], 1);
}

#[tokio::test]
async fn an_absent_player_or_host_does_not_hold_up_the_start() {
    let server = TestServer::start_with(short_timings(), None).await;
    let id = party();
    let host = opened(&server, &id, "Mom").await;
    let code = text(&host, "room_code");
    let first = server.connect(code, text(&host, "session_token")).await;
    let dad = opened(&server, &id, "Dad").await;
    let mut dad = server.connect(code, text(&dad, "session_token")).await;
    opened(&server, &id, "Kid").await;

    first.close().await;
    while dad.recv_until("RoomState").await["state"]["creator"] != 1 {}
    dad.send(json!({ "type": "KickPlayer", "slot": 2 })).await;
    while dad.recv_until("RoomState").await["state"]["players"]
        .as_array()
        .unwrap()
        .len()
        != 2
    {}
    dad.send(json!({ "type": "StartGame" })).await;
    dad.recv_until("GameStarted").await;
}

#[tokio::test]
async fn leaving_frees_a_party_seat_at_once_but_not_a_normal_one() {
    let server = TestServer::start().await;
    let id = party();
    let host = opened(&server, &id, "Mom").await;
    let code = text(&host, "room_code");
    let mut mom = server.connect(code, text(&host, "session_token")).await;
    let dad = opened(&server, &id, "Dad").await;
    let dad = server.connect(code, text(&dad, "session_token")).await;
    while mom.recv_until("RoomState").await["state"]["players"][1]["connected"] != true {}
    dad.close_with(4000).await;
    while mom.recv_until("RoomState").await["state"]["players"]
        .as_array()
        .unwrap()
        .len()
        != 1
    {}
    opened(&server, &id, "Dad").await;

    let (normal, token) = server.create_room("Ann").await;
    server.connect(&normal, &token).await.close_with(4000).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(seated(&server, &normal).await, 1);
}
