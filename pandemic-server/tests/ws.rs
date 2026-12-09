mod common;

use std::time::Duration;

use common::{Client, Game, Seat, TestServer, start_game, visible_hands};
use pandemic_server::room::Timings;
use serde_json::{Value, json};

const QUIET: Duration = Duration::from_millis(150);

fn short_timings() -> Timings {
    Timings {
        disconnect_grace: Duration::from_millis(150),
        host_handoff: Duration::from_millis(80),
        spectator_grace: Duration::from_millis(150),
    }
}

fn types(messages: &[Value]) -> Vec<&str> {
    messages
        .iter()
        .map(|m| m["type"].as_str().unwrap())
        .collect()
}

async fn room_state_where(client: &mut Client, pred: impl Fn(&Value) -> bool) -> Value {
    loop {
        let msg = client.recv_until("RoomState").await;
        if pred(&msg["state"]) {
            return msg["state"].clone();
        }
    }
}

fn action_message(action: Value) -> Value {
    json!({ "type": "Action", "action": action })
}

/// Every `CardDrawn` must hide its card from everyone but the drawer.
fn assert_draws_redacted(events: &Value, viewer: Option<u64>) -> usize {
    let mut draws = 0;
    for event in events.as_array().unwrap() {
        if event["type"] == "CardDrawn" {
            draws += 1;
            if event["player"].as_u64() == viewer {
                assert!(!event["card"].is_null(), "drawer must see the card");
            } else {
                assert!(event["card"].is_null(), "other players must not: {event}");
            }
        }
    }
    draws
}

fn viewer_of(seat: &Seat) -> u64 {
    seat.view["viewer"].as_u64().unwrap()
}

// ───────────────────────────── lobby ─────────────────────────────

#[tokio::test]
async fn lobby_flow_broadcasts_joins_and_settings() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let mut host = server.connect(&code, &host_token).await;

    let first = host.recv().await;
    assert_eq!(first["type"], "RoomState");
    let state = &first["state"];
    assert_eq!(state["room_code"], code.as_str());
    assert_eq!(state["phase"], "lobby");
    assert_eq!(state["players"].as_array().unwrap().len(), 1);
    assert_eq!(state["players"][0]["name"], "Alice");
    assert_eq!(state["players"][0]["connected"], true);
    assert!(state["players"][0]["player_id"].is_null());
    assert!(state["players"][0]["disconnect_secs"].is_null());
    assert_eq!(state["creator"], 0);
    assert_eq!(state["min_players"], 2);
    assert_eq!(state["max_players"], 6);
    assert_eq!(state["difficulty"], "Standard");
    assert!(state["open_hands"].is_null());
    assert!(state["idle_timeout_secs"].is_u64());
    assert!(state["last_outcome"].is_null());

    let (bob_token, bob_slot) = server.join(&code, "Bob").await;
    assert_eq!(bob_slot, 1);
    let joined = host.recv_until("PlayerJoined").await;
    assert_eq!(joined["player_index"], 1);
    assert_eq!(joined["name"], "Bob");
    let state = room_state_where(&mut host, |s| s["players"].as_array().unwrap().len() == 2).await;
    assert_eq!(state["players"][1]["connected"], false);

    let mut bob = server.connect(&code, &bob_token).await;
    host.recv_until("PlayerReconnected").await;
    host.send(json!({ "type": "SetDifficulty", "difficulty": "Heroic" }))
        .await;
    host.send(json!({ "type": "SetOpenHands", "open_hands": true }))
        .await;

    let state = room_state_where(&mut bob, |s| {
        s["difficulty"] == "Heroic" && s["open_hands"] == true
    })
    .await;
    assert_eq!(state["players"][1]["connected"], true);
}

#[tokio::test]
async fn starting_needs_two_players() {
    let server = TestServer::start().await;
    let (code, token) = server.create_room("Alice").await;
    let mut host = server.connect(&code, &token).await;
    host.recv_until("RoomState").await;

    host.send(json!({ "type": "StartGame" })).await;
    let err = host.recv_until("Error").await;
    assert_eq!(err["code"], "NeedPlayers");
}

#[tokio::test]
async fn host_only_commands_are_rejected_for_other_players() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;
    host.drain(QUIET).await;
    bob.drain(QUIET).await;

    let commands = [
        json!({ "type": "SetDifficulty", "difficulty": "Heroic" }),
        json!({ "type": "SetOpenHands", "open_hands": true }),
        json!({ "type": "StartGame" }),
        json!({ "type": "KickPlayer", "slot": 0 }),
        json!({ "type": "KickSpectator", "idx": 0 }),
        json!({ "type": "PromoteHost", "slot": 1 }),
        json!({ "type": "PlayAgain" }),
        json!({ "type": "ReturnToLobby" }),
    ];
    for command in commands {
        bob.send(command.clone()).await;
        let err = bob.recv_until("Error").await;
        assert_eq!(err["code"], "NotHost", "{command}");
    }

    let host_traffic = host.drain(QUIET).await;
    assert!(host_traffic.is_empty(), "errors must go to the sender only");
}

#[tokio::test]
async fn seats_can_be_moved_and_given_up() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;

    bob.send(json!({ "type": "TakeSlot", "slot": 4 })).await;
    let state = room_state_where(&mut host, |s| s["players"][1]["slot"] == 4).await;
    assert_eq!(state["players"].as_array().unwrap().len(), 2);

    bob.send(json!({ "type": "TakeSlot", "slot": 0 })).await;
    assert_eq!(bob.recv_until("Error").await["code"], "BadRequest");
    bob.send(json!({ "type": "TakeSlot", "slot": 9 })).await;
    assert_eq!(bob.recv_until("Error").await["code"], "BadRequest");

    bob.send(json!({ "type": "BecomeSpectator" })).await;
    let state = room_state_where(&mut host, |s| s["players"].as_array().unwrap().len() == 1).await;
    assert_eq!(state["spectators"][0]["name"], "Bob");

    bob.send(json!({ "type": "TakeSlot", "slot": 3 })).await;
    let state = room_state_where(&mut host, |s| s["players"].as_array().unwrap().len() == 2).await;
    assert_eq!(state["players"][1]["slot"], 3);
    assert!(state["spectators"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn promote_and_kick_work_for_the_host() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let (cara_token, _) = server.join(&code, "Cara").await;
    let (watcher_token, _) = server.spectate(&code, "Watcher").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;
    let mut cara = server.connect(&code, &cara_token).await;
    let mut watcher = server.connect(&code, &watcher_token).await;

    host.send(json!({ "type": "KickPlayer", "slot": 2 })).await;
    let kicked = cara.recv_until("Kicked").await;
    assert!(kicked["reason"].as_str().unwrap().contains("kicked"));
    cara.expect_closed().await;
    room_state_where(&mut host, |s| s["players"].as_array().unwrap().len() == 2).await;

    host.send(json!({ "type": "KickSpectator", "idx": 0 }))
        .await;
    watcher.recv_until("Kicked").await;
    watcher.expect_closed().await;

    let rejoin = tokio_tungstenite::connect_async(server.ws_url(&code, &cara_token)).await;
    assert!(rejoin.is_err(), "a kicked session token is invalid");

    host.send(json!({ "type": "PromoteHost", "slot": 1 })).await;
    room_state_where(&mut bob, |s| s["creator"] == 1).await;
    host.send(json!({ "type": "SetDifficulty", "difficulty": "Heroic" }))
        .await;
    assert_eq!(host.recv_until("Error").await["code"], "NotHost");
    bob.send(json!({ "type": "SetDifficulty", "difficulty": "Heroic" }))
        .await;
    room_state_where(&mut host, |s| s["difficulty"] == "Heroic").await;
}

#[tokio::test]
async fn bad_messages_get_an_error_and_keep_the_socket_open() {
    let server = TestServer::start().await;
    let (code, token) = server.create_room("Alice").await;
    let mut host = server.connect(&code, &token).await;
    host.recv_until("RoomState").await;

    for raw in [
        "not json",
        r#"{"type":"Nope"}"#,
        r#"{"type":"Ping","extra":1}"#,
        r#"{"type":"SetDifficulty","difficulty":"Impossible"}"#,
        r#"{"type":"Action","action":{"type":"Nope"}}"#,
    ] {
        host.send_raw(raw).await;
        let err = host.recv().await;
        assert_eq!(err["type"], "Error", "{raw}");
        assert_eq!(err["code"], "BadRequest", "{raw}");
    }

    host.send(json!({ "type": "Ping" })).await;
    assert_eq!(host.recv().await["type"], "Pong");
}

#[tokio::test]
async fn never_connected_and_disconnected_lobby_seats_are_released() {
    let server = TestServer::start_with(short_timings(), None).await;
    let (code, host_token) = server.create_room("Alice").await;
    let (ghost_token, _) = server.join(&code, "Ghost").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let mut host = server.connect(&code, &host_token).await;
    let bob = server.connect(&code, &bob_token).await;

    bob.close().await;
    let state = room_state_where(&mut host, |s| s["players"].as_array().unwrap().len() == 1).await;
    assert_eq!(state["players"][0]["name"], "Alice");

    for token in [ghost_token, bob_token] {
        let res = tokio_tungstenite::connect_async(server.ws_url(&code, &token)).await;
        assert!(res.is_err(), "released seats lose their session");
    }
}

#[tokio::test]
async fn host_leaving_the_lobby_passes_host_to_the_next_player() {
    let server = TestServer::start_with(short_timings(), None).await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;
    bob.drain(QUIET).await;

    host.close().await;
    let state = room_state_where(&mut bob, |s| s["creator"] == 1).await;
    assert_eq!(state["players"][0]["connected"], false);
    assert!(state["players"][0]["disconnect_secs"].is_u64());

    let state = room_state_where(&mut bob, |s| s["players"].as_array().unwrap().len() == 1).await;
    assert_eq!(state["players"][0]["name"], "Bob");
    assert_eq!(state["creator"], 1);
}

// ───────────────────────────── game start ─────────────────────────────

#[tokio::test]
async fn join_after_the_game_started_is_rejected_but_spectating_works() {
    let server = TestServer::start().await;
    let game = start_game(&server, 2, "Standard", Value::Null).await;

    let resp = server
        .post(
            &format!("/rooms/{}/join", game.code),
            json!({ "player_name": "Late" }),
        )
        .await;
    assert_eq!(resp.status(), 400);
    server.spectate(&game.code, "Late").await;

    let info: Value = server
        .http()
        .get(server.url(&format!("/rooms/{}", game.code)))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["phase"], "playing");
}

#[tokio::test]
async fn private_mode_sends_each_player_only_their_own_hand() {
    let server = TestServer::start().await;
    let game = start_game(&server, 4, "Standard", Value::Null).await;

    for seat in &game.seats {
        let viewer = viewer_of(seat);
        assert_eq!(viewer as usize, seat.slot);
        assert_eq!(seat.view["open_hands"], false);
        let visible = visible_hands(&seat.view);
        for (pid, shown) in visible.iter().enumerate() {
            assert_eq!(
                *shown,
                pid as u64 == viewer,
                "seat {viewer} sees hand {pid}"
            );
        }
        let own = seat.view["players"][viewer as usize]["hand"]
            .as_array()
            .unwrap();
        assert_eq!(own.len(), 2, "hand size is 6 - players");
        assert!(!seat.view["legal"].is_null());
        assert_draws_redacted(&seat.events, Some(viewer));
    }
}

#[tokio::test]
async fn introductory_difficulty_opens_all_hands_and_override_wins() {
    let server = TestServer::start().await;

    let open = start_game(&server, 3, "Introductory", Value::Null).await;
    for seat in &open.seats {
        assert_eq!(seat.view["open_hands"], true);
        assert!(visible_hands(&seat.view).iter().all(|shown| *shown));
    }

    let forced_private = start_game(&server, 3, "Introductory", json!(false)).await;
    for seat in &forced_private.seats {
        let viewer = viewer_of(seat);
        let visible = visible_hands(&seat.view);
        assert_eq!(visible.iter().filter(|s| **s).count(), 1);
        assert!(visible[viewer as usize]);
    }

    let forced_open = start_game(&server, 3, "Standard", json!(true)).await;
    for seat in &forced_open.seats {
        assert!(visible_hands(&seat.view).iter().all(|shown| *shown));
    }
}

#[tokio::test]
async fn slots_map_to_player_ids_in_ascending_slot_order() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let (cara_token, _) = server.join(&code, "Cara").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;
    let mut cara = server.connect(&code, &cara_token).await;

    bob.send(json!({ "type": "TakeSlot", "slot": 5 })).await;
    room_state_where(&mut host, |s| s["players"][2]["slot"] == 5).await;
    host.send(json!({ "type": "StartGame" })).await;

    let state = room_state_where(&mut host, |s| s["phase"] == "playing").await;
    let ids: Vec<(u64, u64)> = state["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["slot"].as_u64().unwrap(),
                p["player_id"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(ids, vec![(0, 0), (2, 1), (5, 2)]);

    for (client, expected) in [(&mut host, 0), (&mut cara, 1), (&mut bob, 2)] {
        let started = client.recv_until("GameStarted").await;
        assert_eq!(started["state"]["viewer"], expected);
    }
}

#[tokio::test]
async fn game_cannot_start_twice_or_be_restarted_by_non_hosts() {
    let server = TestServer::start().await;
    let mut game = start_game(&server, 2, "Standard", Value::Null).await;

    game.seats[0]
        .client
        .send(json!({ "type": "StartGame" }))
        .await;
    let err = game.seats[0].client.recv_until("Error").await;
    assert_eq!(err["code"], "WrongPhase");
    game.seats[0]
        .client
        .send(json!({ "type": "PlayAgain" }))
        .await;
    assert_eq!(
        game.seats[0].client.recv_until("Error").await["code"],
        "WrongPhase"
    );
    game.seats[0]
        .client
        .send(json!({ "type": "SetDifficulty", "difficulty": "Heroic" }))
        .await;
    assert_eq!(
        game.seats[0].client.recv_until("Error").await["code"],
        "WrongPhase"
    );
}

// ───────────────────────────── gameplay ─────────────────────────────

#[tokio::test]
async fn illegal_actions_error_only_the_sender_and_change_nothing() {
    let server = TestServer::start().await;
    let Game { code, mut seats } = start_game(&server, 3, "Standard", Value::Null).await;
    for seat in &mut seats {
        seat.client.drain(QUIET).await;
    }

    let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
    let other = (turn + 1) % 3;

    seats[other]
        .client
        .send(action_message(json!({ "type": "EndActions" })))
        .await;
    let err = seats[other].client.recv_until("Error").await;
    assert_eq!(err["code"], "NotYourTurn");

    seats[turn]
        .client
        .send(action_message(json!({ "type": "Approve" })))
        .await;
    let err = seats[turn].client.recv_until("Error").await;
    assert!(!["BadRequest", "NotHost"].contains(&err["code"].as_str().unwrap()));

    for (i, seat) in seats.iter_mut().enumerate() {
        let extra = seat.client.drain(QUIET).await;
        let applied = extra
            .iter()
            .filter(|m| m["type"] == "ActionApplied")
            .count();
        assert_eq!(applied, 0, "seat {i} saw a rejected action");
    }

    let rejoined = seats.remove(other);
    rejoined.client.close().await;
    let mut again = server.connect(&code, &rejoined.token).await;
    again.recv_until("RoomState").await;
    let state = again.recv_until("GameState").await;
    assert_eq!(state["state"], rejoined.view, "state must be unchanged");
}

#[tokio::test]
async fn legal_action_is_broadcast_with_per_recipient_redaction() {
    let server = TestServer::start().await;

    for _ in 0..5 {
        let Game { mut seats, .. } = start_game(&server, 3, "Standard", Value::Null).await;
        let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
        assert!(
            seats[turn].view["legal"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["type"] == "EndActions")
        );

        seats[turn]
            .client
            .send(action_message(json!({ "type": "EndActions" })))
            .await;

        let mut draws_seen = 0;
        for seat in &mut seats {
            let viewer = viewer_of(seat);
            let applied = seat.client.recv_until("ActionApplied").await;
            assert_eq!(applied["player"], turn);
            assert_eq!(applied["action"], json!({ "type": "EndActions" }));
            assert_eq!(applied["state"]["viewer"], viewer);
            assert_eq!(
                visible_hands(&applied["state"])
                    .iter()
                    .filter(|s| **s)
                    .count(),
                1
            );
            draws_seen += assert_draws_redacted(&applied["events"], Some(viewer));
            assert_ne!(applied["state"], seat.view);
        }
        if draws_seen > 0 {
            return;
        }
    }
    panic!("no card was drawn in five games");
}

#[tokio::test]
async fn introductory_games_broadcast_open_draws() {
    let server = TestServer::start().await;
    let Game { mut seats, .. } = start_game(&server, 2, "Introductory", Value::Null).await;
    let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
    seats[turn]
        .client
        .send(action_message(json!({ "type": "EndActions" })))
        .await;

    for seat in &mut seats {
        let applied = seat.client.recv_until("ActionApplied").await;
        for event in applied["events"].as_array().unwrap() {
            if event["type"] == "CardDrawn" {
                assert!(!event["card"].is_null(), "open hands show every draw");
            }
        }
    }
}

#[tokio::test]
async fn spectators_see_no_hands_and_cannot_act() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let (spectator_token, _) = server.spectate(&code, "Watcher").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;
    let mut watcher = server.connect(&code, &spectator_token).await;

    host.send(json!({ "type": "StartGame" })).await;
    let started = watcher.recv_until("GameStarted").await;
    assert!(started["state"]["viewer"].is_null());
    assert!(visible_hands(&started["state"]).iter().all(|shown| !shown));
    assert!(started["state"]["legal"].as_array().unwrap().is_empty());
    let host_started = host.recv_until("GameStarted").await;
    bob.recv_until("GameStarted").await;

    watcher
        .send(action_message(json!({ "type": "EndActions" })))
        .await;
    assert_eq!(watcher.recv_until("Error").await["code"], "NotSeated");
    watcher.send(json!({ "type": "StartGame" })).await;
    assert_eq!(watcher.recv_until("Error").await["code"], "NotHost");

    let turn = host_started["state"]["turn"].as_u64().unwrap();
    let actor = if turn == 0 { &mut host } else { &mut bob };
    actor
        .send(action_message(json!({ "type": "EndActions" })))
        .await;
    let applied = watcher.recv_until("ActionApplied").await;
    assert!(applied["state"]["viewer"].is_null());
    assert!(visible_hands(&applied["state"]).iter().all(|shown| !shown));
    assert_draws_redacted(&applied["events"], None);

    let (late_token, _) = server.spectate(&code, "Late").await;
    let mut late = server.connect(&code, &late_token).await;
    late.recv_until("RoomState").await;
    let state = late.recv_until("GameState").await;
    assert!(state["state"]["viewer"].is_null());
    assert!(visible_hands(&state["state"]).iter().all(|shown| !shown));
}

#[tokio::test]
async fn reconnecting_with_the_same_token_replaces_the_old_socket_and_restores_the_game() {
    let server = TestServer::start().await;
    let Game { code, mut seats } = start_game(&server, 2, "Standard", Value::Null).await;
    let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
    let idle = 1 - turn;

    seats[turn]
        .client
        .send(action_message(json!({ "type": "EndActions" })))
        .await;
    let applied = seats[idle].client.recv_until("ActionApplied").await;
    let expected_view = applied["state"].clone();

    let mut replacement = server.connect(&code, &seats[idle].token).await;
    seats[idle].client.expect_closed().await;

    let first = replacement.recv().await;
    assert_eq!(first["type"], "RoomState");
    assert_eq!(first["state"]["phase"], "playing");
    let second = replacement.recv().await;
    assert_eq!(second["type"], "GameState");
    assert_eq!(second["state"], expected_view);

    let others = seats[turn].client.drain(QUIET).await;
    let kinds = types(&others);
    assert!(kinds.contains(&"PlayerReconnected"), "{kinds:?}");
    assert!(!kinds.contains(&"PlayerLeft"), "{kinds:?}");
}

#[tokio::test]
async fn a_dropped_player_is_marked_disconnected_and_can_return() {
    let server = TestServer::start().await;
    let Game { code, mut seats } = start_game(&server, 2, "Standard", Value::Null).await;
    let seat1 = seats.pop().unwrap();
    let mut seat0 = seats.pop().unwrap();
    seat0.client.drain(QUIET).await;

    seat1.client.close().await;
    let left = seat0.client.recv_until("PlayerLeft").await;
    assert_eq!(left["player_index"], 1);
    let state =
        room_state_where(&mut seat0.client, |s| s["players"][1]["connected"] == false).await;
    assert!(state["players"][1]["disconnect_secs"].is_u64());
    assert_eq!(state["players"][1]["player_id"], 1);

    let mut back = server.connect(&code, &seat1.token).await;
    assert_eq!(back.recv().await["type"], "RoomState");
    let game_state = back.recv().await;
    assert_eq!(game_state["type"], "GameState");
    assert_eq!(game_state["state"]["viewer"], 1);
    seat0.client.recv_until("PlayerReconnected").await;
}

#[tokio::test]
async fn seats_are_kept_while_a_game_is_running() {
    let server = TestServer::start_with(short_timings(), None).await;
    let Game { code, mut seats } = start_game(&server, 2, "Standard", Value::Null).await;
    let seat1 = seats.pop().unwrap();
    let mut seat0 = seats.pop().unwrap();

    seat1.client.close().await;
    seat0.client.recv_until("PlayerLeft").await;
    tokio::time::sleep(Duration::from_millis(400)).await;

    let info: Value = server
        .http()
        .get(server.url(&format!("/rooms/{code}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["players_joined"], 2);
    assert_eq!(info["phase"], "playing");

    let mut back = server.connect(&code, &seat1.token).await;
    back.recv_until("RoomState").await;
    assert_eq!(back.recv_until("GameState").await["state"]["viewer"], 1);
}

#[tokio::test]
async fn return_to_lobby_keeps_seats_and_allows_a_new_game() {
    let server = TestServer::start().await;
    let Game { mut seats, .. } = start_game(&server, 3, "Standard", Value::Null).await;

    seats[1]
        .client
        .send(json!({ "type": "ReturnToLobby" }))
        .await;
    assert_eq!(seats[1].client.recv_until("Error").await["code"], "NotHost");

    seats[0]
        .client
        .send(json!({ "type": "ReturnToLobby" }))
        .await;
    for seat in &mut seats {
        let state = room_state_where(&mut seat.client, |s| s["phase"] == "lobby").await;
        let players = state["players"].as_array().unwrap();
        assert_eq!(players.len(), 3);
        assert!(players.iter().all(|p| p["player_id"].is_null()));
        assert!(state["last_outcome"].is_null());
    }

    seats[0].client.send(json!({ "type": "StartGame" })).await;
    for seat in &mut seats {
        let started = seat.client.recv_until("GameStarted").await;
        assert_eq!(started["state"]["viewer"], seat.slot);
    }
}

#[tokio::test]
async fn finished_game_reports_the_outcome_and_play_again_returns_to_the_lobby() {
    let server = TestServer::start().await;
    let Game { mut seats, .. } = start_game(&server, 2, "Heroic", Value::Null).await;
    let mut views: Vec<Value> = seats.iter().map(|s| s.view.clone()).collect();

    let mut outcome = Value::Null;
    for _ in 0..3000 {
        let pick = |pred: &dyn Fn(&Value) -> bool| {
            views.iter().enumerate().find_map(|(i, v)| {
                v["legal"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|a| pred(a))
                    .map(|a| (i, a.clone()))
            })
        };
        let (actor, action) = pick(&|a| a["type"] == "EndActions")
            .or_else(|| pick(&|a| a["type"] == "PassWindow"))
            .or_else(|| pick(&|a| a["type"] == "Discard"))
            .or_else(|| pick(&|_| true))
            .expect("someone can act while the game runs");

        seats[actor].client.send(action_message(action)).await;
        for (i, seat) in seats.iter_mut().enumerate() {
            views[i] = seat.client.recv_until("ActionApplied").await["state"].clone();
        }
        if !views[0]["outcome"].is_null() {
            outcome = views[0]["outcome"].clone();
            break;
        }
    }
    assert!(!outcome.is_null(), "the game should reach an outcome");

    for seat in &mut seats {
        let state = room_state_where(&mut seat.client, |s| s["phase"] == "finished").await;
        assert_eq!(state["last_outcome"], outcome);
    }

    seats[0]
        .client
        .send(action_message(json!({ "type": "EndActions" })))
        .await;
    assert_eq!(
        seats[0].client.recv_until("Error").await["code"],
        "GameOver"
    );

    seats[1].client.send(json!({ "type": "PlayAgain" })).await;
    assert_eq!(seats[1].client.recv_until("Error").await["code"], "NotHost");
    seats[0].client.send(json!({ "type": "PlayAgain" })).await;
    for seat in &mut seats {
        let state = room_state_where(&mut seat.client, |s| s["phase"] == "lobby").await;
        assert_eq!(state["players"].as_array().unwrap().len(), 2);
        assert_eq!(
            state["last_outcome"], outcome,
            "the lobby shows the last result"
        );
    }

    seats[0].client.send(json!({ "type": "StartGame" })).await;
    for seat in &mut seats {
        let state = room_state_where(&mut seat.client, |s| s["phase"] == "playing").await;
        assert!(state["last_outcome"].is_null());
    }
}

// ───────────────────────────── turn planning ─────────────────────────────

fn drive_of(view: &Value) -> Value {
    view["legal"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["type"] == "Drive" || a["type"] == "Move")
        .expect("a drive is legal at the start of a turn")
        .clone()
}

#[tokio::test]
async fn undo_is_serialized_authorized_and_keeps_revisions_monotonic() {
    let server = TestServer::start().await;
    let Game { code, mut seats } = start_game(&server, 2, "Standard", Value::Null).await;
    let (spectator_token, _) = server.spectate(&code, "Watcher").await;
    let mut watcher = server.connect(&code, &spectator_token).await;
    let first = watcher.recv_until("GameState").await;
    assert_eq!(first["rev"], 0);

    let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
    let idle = 1 - turn;
    let drive = drive_of(&seats[turn].view);
    let fresh_view = seats[turn].view.clone();

    seats[turn].client.send(action_message(drive)).await;
    let applied = seats[idle].client.recv_until("ActionApplied").await;
    assert_eq!(applied["rev"], 1);
    assert_eq!(applied["state"]["plan"]["undoable"], 1);
    seats[turn].client.recv_until("ActionApplied").await;
    watcher.recv_until("ActionApplied").await;

    // The other seat and the spectator may not undo someone else's step.
    seats[idle]
        .client
        .send(action_message(json!({ "type": "Undo" })))
        .await;
    assert_eq!(
        seats[idle].client.recv_until("Error").await["code"],
        "NotYourTurn"
    );
    watcher
        .send(action_message(json!({ "type": "Undo" })))
        .await;
    assert_eq!(watcher.recv_until("Error").await["code"], "NotSeated");

    seats[turn]
        .client
        .send(action_message(json!({ "type": "Undo" })))
        .await;
    let mut undone = Value::Null;
    for (i, seat) in seats.iter_mut().enumerate() {
        let applied = seat.client.recv_until("ActionApplied").await;
        assert_eq!(applied["rev"], 2, "undo advances the revision");
        assert_eq!(applied["action"], json!({ "type": "Undo" }));
        assert_eq!(applied["events"][0]["type"], "PlanUndone");
        assert_eq!(applied["state"]["plan"]["undoable"], 0);
        let text = applied.to_string();
        for forbidden in ["snapshots", "staged", "before", "\"seed\"", "deck_order"] {
            assert!(!text.contains(forbidden), "{forbidden} leaked to seat {i}");
        }
        if i == turn {
            undone = applied["state"].clone();
        }
    }
    let spectator_applied = watcher.recv_until("ActionApplied").await;
    assert_eq!(spectator_applied["rev"], 2);
    assert_eq!(undone["actions_left"], fresh_view["actions_left"]);
    assert_eq!(undone["players"], fresh_view["players"]);

    // A stale revision is refused and the sender is resent the current state.
    seats[turn]
        .client
        .send(json!({ "type": "Action", "rev": 1, "action": { "type": "EndActions" } }))
        .await;
    let error = seats[turn].client.recv_until("Error").await;
    assert_eq!(error["code"], "StaleState");
    let resent = seats[turn].client.recv_until("GameState").await;
    assert_eq!(resent["rev"], 2);
    assert_eq!(resent["state"]["viewer"], turn);
    seats[idle].client.expect_no_message(QUIET).await;

    // A missing revision is a malformed message.
    seats[turn]
        .client
        .send_raw(r#"{"type":"Action","action":{"type":"EndActions"}}"#)
        .await;
    assert_eq!(
        seats[turn].client.recv_until("Error").await["code"],
        "BadRequest"
    );

    // Revisions keep growing across a rematch in the same room.
    seats[0]
        .client
        .send(json!({ "type": "ReturnToLobby" }))
        .await;
    seats[0].client.send(json!({ "type": "StartGame" })).await;
    let restarted = seats[0].client.recv_until("GameStarted").await;
    assert!(restarted["rev"].as_u64().unwrap() > 2);
}
