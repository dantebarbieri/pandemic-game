mod common;

use std::time::Duration;

use common::{Client, Game, Seat, TestServer, start_game, visible_hands};
use pandemic_server::room::Timings;
use serde_json::{Value, json};

const QUIET: Duration = Duration::from_millis(150);

fn short_timings() -> Timings {
    Timings {
        disconnect_grace: Duration::from_millis(150),
        party_grace: Duration::from_millis(150),
        host_handoff: Duration::from_millis(80),
        spectator_grace: Duration::from_millis(150),
        bot_delay: Duration::ZERO,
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

/// Hands are public: every `CardDrawn` shows its card to every recipient.
fn assert_draws_public(events: &Value) -> usize {
    let mut draws = 0;
    for event in events.as_array().unwrap() {
        if event["type"] == "CardDrawn" {
            draws += 1;
            assert!(event["card"].is_object(), "draws are public: {event}");
        }
    }
    draws
}

/// Non-hand secrets never reach a client, whoever is watching.
fn assert_no_hidden_state(view: &Value) {
    for key in ["seed", "rng", "player_deck", "infection_deck", "open_hands"] {
        assert!(view.get(key).is_none(), "view leaks {key}");
    }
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
    assert_eq!(state["open_hands"], true, "hands are always public");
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
    let game = start_game(&server, 2, "Standard").await;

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
async fn every_seat_sees_every_hand() {
    let server = TestServer::start().await;
    let game = start_game(&server, 4, "Standard").await;

    for seat in &game.seats {
        let viewer = viewer_of(seat);
        assert_eq!(viewer as usize, seat.slot);
        assert!(visible_hands(&seat.view).iter().all(|shown| *shown));
        for player in seat.view["players"].as_array().unwrap() {
            assert_eq!(player["hand"].as_array().unwrap().len(), 2, "6 - players");
        }
        assert!(seat.view["forecast"].is_null());
        assert!(!seat.view["legal"].is_null());
        assert_no_hidden_state(&seat.view);
        assert_draws_public(&seat.events);
    }
    for seat in &game.seats[1..] {
        assert_eq!(seat.view["players"], game.seats[0].view["players"]);
    }
}

#[tokio::test]
async fn legacy_private_hand_requests_are_refused_and_hands_stay_public() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;
    host.drain(QUIET).await;
    bob.drain(QUIET).await;

    for open_hands in [json!(false), Value::Null] {
        host.send(json!({ "type": "SetOpenHands", "open_hands": open_hands }))
            .await;
        let err = host.recv_until("Error").await;
        assert_eq!(err["code"], "BadRequest");
        assert!(err["message"].as_str().unwrap().contains("always public"));
    }
    host.send(json!({ "type": "SetOpenHands", "open_hands": true }))
        .await;
    host.send(json!({ "type": "Ping" })).await;
    assert_eq!(host.recv_until("Pong").await["type"], "Pong");
    assert!(bob.drain(QUIET).await.iter().all(|m| m["type"] != "Error"));

    host.send(json!({ "type": "StartGame" })).await;
    let state = room_state_where(&mut bob, |s| s["phase"] == "playing").await;
    assert_eq!(state["open_hands"], true);
    let started = bob.recv_until("GameStarted").await;
    assert!(visible_hands(&started["state"]).iter().all(|shown| *shown));
}

#[tokio::test]
async fn role_choice_deals_each_player_a_role_they_marked() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Alice").await;
    let (bob_token, _) = server.join(&code, "Bob").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut bob = server.connect(&code, &bob_token).await;

    // Only the host turns the rule on.
    bob.send(json!({ "type": "SetRoleChoice", "enabled": true }))
        .await;
    assert_eq!(bob.recv_until("Error").await["code"], "NotHost");
    host.send(json!({ "type": "SetRoleChoice", "enabled": true }))
        .await;
    room_state_where(&mut bob, |s| s["role_choice"] == true).await;

    host.send(json!({ "type": "SetRolePreferences", "roles": ["Scientist", "Medic", "Medic"] }))
        .await;
    bob.send(json!({ "type": "SetRolePreferences", "roles": ["Medic"] }))
        .await;
    // Everyone in the room sees the marks, in a fixed order without repeats.
    let state = room_state_where(&mut host, |s| {
        s["players"][0]["role_preferences"] == json!(["Medic", "Scientist"])
            && s["players"][1]["role_preferences"] == json!(["Medic"])
    })
    .await;
    assert_eq!(state["role_choice"], true);

    host.send(json!({ "type": "StartGame" })).await;
    let started = bob.recv_until("GameStarted").await;
    let players = &started["state"]["players"];
    assert_eq!(players[0]["role"], "Scientist");
    assert_eq!(players[1]["role"], "Medic");
    assert_eq!(players[1]["role_preferences"], json!(["Medic"]));

    bob.send(json!({ "type": "SetRolePreferences", "roles": [] }))
        .await;
    assert_eq!(bob.recv_until("Error").await["code"], "WrongPhase");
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
    let mut game = start_game(&server, 2, "Standard").await;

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
    let Game { code, mut seats } = start_game(&server, 3, "Standard").await;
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
async fn legal_action_is_broadcast_with_per_recipient_views() {
    let server = TestServer::start().await;

    for _ in 0..5 {
        let Game { mut seats, .. } = start_game(&server, 3, "Standard").await;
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
            assert!(visible_hands(&applied["state"]).iter().all(|s| *s));
            assert_no_hidden_state(&applied["state"]);
            draws_seen += assert_draws_public(&applied["events"]);
            assert_ne!(applied["state"], seat.view);
        }
        if draws_seen > 0 {
            return;
        }
    }
    panic!("no card was drawn in five games");
}

#[tokio::test]
async fn spectators_see_every_hand_but_cannot_act() {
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
    assert!(visible_hands(&started["state"]).iter().all(|shown| *shown));
    assert!(started["state"]["forecast"].is_null());
    assert_no_hidden_state(&started["state"]);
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
    assert!(visible_hands(&applied["state"]).iter().all(|shown| *shown));
    assert_draws_public(&applied["events"]);

    let (late_token, _) = server.spectate(&code, "Late").await;
    let mut late = server.connect(&code, &late_token).await;
    late.recv_until("RoomState").await;
    let state = late.recv_until("GameState").await;
    assert!(state["state"]["viewer"].is_null());
    assert!(visible_hands(&state["state"]).iter().all(|shown| *shown));
    assert_no_hidden_state(&state["state"]);
}

#[tokio::test]
async fn reconnecting_with_the_same_token_replaces_the_old_socket_and_restores_the_game() {
    let server = TestServer::start().await;
    let Game { code, mut seats } = start_game(&server, 2, "Standard").await;
    let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
    let idle = 1 - turn;

    seats[turn]
        .client
        .send(action_message(json!({ "type": "EndActions" })))
        .await;
    let applied = seats[idle].client.recv_until("ActionApplied").await;
    let expected_view = applied["state"].clone();

    let mut replacement = server.connect(&code, &seats[idle].token).await;
    let notice = seats[idle].client.recv_until("Replaced").await;
    assert_eq!(notice, json!({ "type": "Replaced" }));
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
    let Game { code, mut seats } = start_game(&server, 2, "Standard").await;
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
    let Game { code, mut seats } = start_game(&server, 2, "Standard").await;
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
async fn a_game_with_everyone_offline_survives_cleanup_until_the_abandon_timeout() {
    // The production timeouts from `main.rs`: finished rooms 30 min, abandoned rooms 10 min.
    const FINISHED: Duration = Duration::from_secs(30 * 60);
    const ABANDONED: Duration = Duration::from_secs(10 * 60);
    let server = TestServer::start_with(short_timings(), None).await;
    let Game { code, seats } = start_game(&server, 2, "Standard").await;
    let before: Vec<Value> = seats.iter().map(|s| s.view.clone()).collect();
    let tokens: Vec<String> = seats.iter().map(|s| s.token.clone()).collect();
    for seat in seats {
        seat.client.close().await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Even with zero seat grace, cleanup keeps the game and its seats while nobody is
    // connected, as long as the abandon timeout has not passed.
    server.state.lobby.cleanup_stale_rooms(FINISHED, ABANDONED);
    for (seat, token) in tokens.iter().enumerate() {
        let mut back = server.connect(&code, token).await;
        let room = back.recv_until("RoomState").await;
        assert_eq!(room["state"]["phase"], "playing");
        let game = back.recv_until("GameState").await;
        assert_eq!(
            game["state"], before[seat],
            "seat {seat} resumes the same game"
        );
        back.close().await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Past the abandon timeout with nobody connected, the room and its sessions go.
    server
        .state
        .lobby
        .cleanup_stale_rooms(FINISHED, Duration::ZERO);
    assert!(server.state.lobby.get_room(&code).is_none());
    assert!(server.state.lobby.get_session(&tokens[0]).is_none());
}

#[tokio::test]
async fn return_to_lobby_keeps_seats_and_allows_a_new_game() {
    let server = TestServer::start().await;
    let Game { mut seats, .. } = start_game(&server, 3, "Standard").await;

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
    let Game { mut seats, .. } = start_game(&server, 2, "Heroic").await;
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
    // The viewer's own pawn only: moving a teammate's pawn (Dispatcher) needs their consent
    // and is staged rather than planned.
    let me = &view["viewer"];
    view["legal"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| {
            a["type"] == "Drive"
                || (a["type"] == "Move" && (a["target"].is_null() || a["target"] == *me))
        })
        .expect("a drive is legal at the start of a turn")
        .clone()
}

#[tokio::test]
async fn undo_is_serialized_authorized_and_keeps_revisions_monotonic() {
    let server = TestServer::start().await;
    let Game { code, mut seats } = start_game(&server, 2, "Standard").await;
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

// ───────────────── Forecast privacy through planning, barriers and resends ─────────────────

/// True when `msg` shows a revealed Forecast: a non-null `forecast` field, an integer array
/// equal to one of the `secrets`, or a compact JSON rendering of one inside any text.
fn shows_forecast(msg: &Value, secrets: &[Vec<u64>]) -> bool {
    fn walk(value: &Value, secrets: &[Vec<u64>]) -> bool {
        match value {
            Value::Object(map) => map
                .iter()
                .any(|(k, v)| (k == "forecast" && !v.is_null()) || walk(v, secrets)),
            Value::Array(items) => {
                let ints: Option<Vec<u64>> = items.iter().map(Value::as_u64).collect();
                ints.is_some_and(|ints| secrets.contains(&ints))
                    || items.iter().any(|item| walk(item, secrets))
            }
            _ => false,
        }
    }
    let text = msg.to_string();
    walk(msg, secrets)
        || secrets
            .iter()
            .any(|s| text.contains(&serde_json::to_string(s).unwrap()))
}

/// Receive until a `ty` message arrives, keeping everything that came in on the way.
async fn recv_logged(client: &mut Client, ty: &str, log: &mut Vec<Value>) -> Value {
    loop {
        let msg = client.recv().await;
        log.push(msg.clone());
        if msg["type"] == ty {
            return msg;
        }
    }
}

/// Every seat of a started game plus a spectator, each with a log of all it has received.
struct Table {
    seats: Vec<Seat>,
    logs: Vec<Vec<Value>>,
    watcher: Client,
    watcher_log: Vec<Value>,
}

impl Table {
    /// The `ActionApplied` broadcast to every seat (in seat order) and to the spectator.
    async fn applied(&mut self) -> (Vec<Value>, Value) {
        let mut per_seat = Vec::new();
        for (seat, log) in self.seats.iter_mut().zip(&mut self.logs) {
            per_seat.push(recv_logged(&mut seat.client, "ActionApplied", log).await);
        }
        let watcher = recv_logged(&mut self.watcher, "ActionApplied", &mut self.watcher_log).await;
        (per_seat, watcher)
    }

    async fn quiet_except(&mut self, who: usize) {
        for (i, seat) in self.seats.iter_mut().enumerate() {
            if i != who {
                seat.client.expect_no_message(QUIET).await;
            }
        }
        self.watcher.expect_no_message(QUIET).await;
    }

    /// An action the server refuses: only the sender hears about it.
    async fn rejected(&mut self, who: usize, message: Value) -> Value {
        self.seats[who].client.send(message).await;
        let error = recv_logged(&mut self.seats[who].client, "Error", &mut self.logs[who]).await;
        self.quiet_except(who).await;
        error
    }

    /// An action sent with an out-of-date revision: the sender alone gets `StaleState` and a
    /// fresh `GameState`.
    async fn stale(&mut self, who: usize, rev: u64, action: Value) -> Value {
        let message = json!({ "type": "Action", "rev": rev, "action": action });
        self.seats[who].client.send(message).await;
        let error = recv_logged(&mut self.seats[who].client, "Error", &mut self.logs[who]).await;
        assert_eq!(error["code"], "StaleState");
        let resend = recv_logged(
            &mut self.seats[who].client,
            "GameState",
            &mut self.logs[who],
        )
        .await;
        self.quiet_except(who).await;
        resend
    }

    async fn reconnect(&mut self, who: usize, server: &TestServer, code: &str) -> Value {
        let mut back = server.connect(code, &self.seats[who].token).await;
        self.seats[who].client.expect_closed().await;
        let state = recv_logged(&mut back, "GameState", &mut self.logs[who]).await;
        self.seats[who].client = back;
        state
    }

    /// Collect whatever is still in flight (joins, reconnect notices) so it is logged too.
    async fn settle(&mut self) {
        for (seat, log) in self.seats.iter_mut().zip(&mut self.logs) {
            log.extend(seat.client.drain(QUIET).await);
        }
        self.watcher_log.extend(self.watcher.drain(QUIET).await);
    }
}

fn forecast_cards(view: &Value) -> Vec<u64> {
    view["forecast"]
        .as_array()
        .expect("the player rearranging the cards sees them")
        .iter()
        .map(|c| c.as_u64().unwrap())
        .collect()
}

#[tokio::test]
async fn forecast_cards_stay_private_through_undo_reset_stale_and_reconnect_paths() {
    let server = TestServer::start().await;

    // Seeds come from the OS RNG, so deal fresh games until a seat holds Forecast.
    let mut found = None;
    for _ in 0..80 {
        let game = start_game(&server, 3, "Standard").await;
        let holder = game.seats.iter().position(|s| {
            s.view["event_offers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["event"] == "Forecast")
        });
        if let Some(holder) = holder {
            found = Some((game, holder));
            break;
        }
    }
    let (Game { code, seats }, holder) = found.expect("a Forecast was dealt within 80 games");
    assert_eq!(viewer_of(&seats[holder]) as usize, holder);
    let turn = seats[0].view["turn"].as_u64().unwrap() as usize;
    let other = (0..3).find(|i| *i != holder).unwrap();
    let bystander = (0..3).find(|i| *i != holder && *i != other).unwrap();

    let (spectator_token, _) = server.spectate(&code, "Watcher").await;
    let mut watcher = server.connect(&code, &spectator_token).await;
    let mut watcher_log = Vec::new();
    recv_logged(&mut watcher, "GameState", &mut watcher_log).await;
    let drive = drive_of(&seats[turn].view);
    let mut table = Table {
        logs: vec![Vec::new(); seats.len()],
        seats,
        watcher,
        watcher_log,
    };

    // A plain planned step first, so the Forecast has something to lock.
    table.seats[turn].client.send(action_message(drive)).await;
    let (applied, _) = table.applied().await;
    assert_eq!(applied[0]["rev"], 1);
    assert_eq!(applied[turn]["state"]["plan"]["undoable"], 1);

    // The Forecast holder (the active player or a teammate) reveals the top six cards.
    let play = json!({ "type": "PlayEvent", "play": { "type": "Forecast" }, "source": "Hand" });
    table.seats[holder].client.send(action_message(play)).await;
    let (applied, watcher_applied) = table.applied().await;
    assert_eq!(applied[0]["rev"], 2);
    let cards = forecast_cards(&applied[holder]["state"]);
    assert_eq!(cards.len(), 6);
    let mut reversed = cards.clone();
    reversed.reverse();
    let secrets = vec![cards.clone(), reversed.clone()];
    assert!(
        shows_forecast(&applied[holder], &secrets),
        "the detector must see the holder's own cards"
    );
    for (i, msg) in applied.iter().chain([&watcher_applied]).enumerate() {
        assert_eq!(
            msg["state"]["plan"]["undoable"], 0,
            "the reveal locks earlier steps"
        );
        assert_eq!(
            msg["state"]["plan"]["barrier"],
            json!({ "actor": holder, "kind": "Forecast" }),
            "the barrier is public and carries no cards"
        );
        if i == holder {
            continue;
        }
        assert!(msg["state"]["forecast"].is_null(), "recipient {i}");
        assert_eq!(msg["state"]["legal"], json!([]), "recipient {i} cannot act");
        assert_eq!(msg["state"]["event_offers"], json!([]), "recipient {i}");
        assert!(!shows_forecast(msg, &secrets), "recipient {i}: {msg}");
    }

    // Stale revisions are resent the sender's own view only.
    let resend = table.stale(other, 1, json!({ "type": "Undo" })).await;
    assert_eq!(resend["rev"], 2);
    assert!(resend["state"]["forecast"].is_null());
    let resend = table
        .stale(holder, 1, json!({ "type": "EndActions" }))
        .await;
    assert_eq!(resend["rev"], 2);
    assert_eq!(
        forecast_cards(&resend["state"]),
        cards,
        "the holder keeps their cards"
    );

    // Nothing else can be done while the cards are being rearranged, and refusals are private.
    let undo = table
        .rejected(turn, action_message(json!({ "type": "Undo" })))
        .await;
    assert_eq!(undo["code"], "WrongPhase");
    let reset = table
        .rejected(turn, action_message(json!({ "type": "Reset" })))
        .await;
    assert_eq!(reset["code"], "WrongPhase");
    let forged = table
        .rejected(
            other,
            action_message(json!({ "type": "ForecastOrder", "order": reversed })),
        )
        .await;
    assert_eq!(forged["code"], "NotYourTurn");
    let spectator_undo = {
        table
            .watcher
            .send(action_message(json!({ "type": "Undo" })))
            .await;
        recv_logged(&mut table.watcher, "Error", &mut table.watcher_log).await
    };
    assert_eq!(spectator_undo["code"], "NotSeated");
    let short = cards[1..].to_vec();
    let bad = table
        .rejected(
            holder,
            action_message(json!({ "type": "ForecastOrder", "order": short })),
        )
        .await;
    assert_eq!(bad["code"], "IllegalAction");

    // Reconnecting mid-Forecast restores each seat's own view, and a late spectator sees none.
    let back = table.reconnect(other, &server, &code).await;
    assert_eq!(back["rev"], 2);
    assert!(back["state"]["forecast"].is_null());
    let back = table.reconnect(holder, &server, &code).await;
    assert_eq!(forecast_cards(&back["state"]), cards);
    let (late_token, _) = server.spectate(&code, "Late").await;
    let mut late = server.connect(&code, &late_token).await;
    let mut late_log = Vec::new();
    let joined = recv_logged(&mut late, "GameState", &mut late_log).await;
    assert_eq!(joined["rev"], 2);
    assert!(joined["state"]["forecast"].is_null());
    table.settle().await;

    // The holder commits an order; everyone else only learns that it happened.
    let order = json!({ "type": "ForecastOrder", "order": reversed });
    table.seats[holder].client.send(action_message(order)).await;
    let (applied, watcher_applied) = table.applied().await;
    assert_eq!(applied[0]["rev"], 3);
    assert_eq!(applied[holder]["action"]["order"], json!(reversed));
    for (i, msg) in applied.iter().chain([&watcher_applied]).enumerate() {
        assert!(msg["state"]["forecast"].is_null(), "recipient {i}");
        assert_eq!(
            msg["state"]["plan"]["undoable"], 0,
            "the order is never a step"
        );
        if i != holder {
            assert_eq!(msg["action"]["order"], json!([]), "recipient {i}");
            assert!(!shows_forecast(msg, &secrets), "recipient {i}: {msg}");
        }
    }

    // After the barrier only later work can be taken back, and the reveal is never rewound.
    let next_drive = drive_of(&applied[turn]["state"]);
    table.seats[turn]
        .client
        .send(action_message(next_drive.clone()))
        .await;
    let (applied, _) = table.applied().await;
    assert_eq!(applied[0]["rev"], 4);
    assert_eq!(applied[turn]["state"]["plan"]["undoable"], 1);
    table.seats[turn]
        .client
        .send(action_message(json!({ "type": "Undo" })))
        .await;
    let (applied, _) = table.applied().await;
    assert_eq!(applied[0]["rev"], 5, "undo moves the revision forward");
    assert_eq!(applied[0]["events"][0]["type"], "PlanUndone");
    assert_eq!(applied[turn]["state"]["plan"]["undoable"], 0);
    let nothing = table
        .rejected(turn, action_message(json!({ "type": "Undo" })))
        .await;
    assert_eq!(
        nothing["code"], "IllegalAction",
        "undo cannot cross the reveal"
    );

    table.seats[turn]
        .client
        .send(action_message(next_drive))
        .await;
    table.applied().await;
    table.seats[turn]
        .client
        .send(action_message(json!({ "type": "Reset" })))
        .await;
    let (applied, watcher_applied) = table.applied().await;
    assert_eq!(applied[0]["rev"], 7);
    assert_eq!(applied[0]["events"][0]["type"], "PlanReset");
    assert_eq!(applied[0]["events"][0]["steps"], 1);
    assert_eq!(applied[0]["events"][0]["barrier"]["kind"], "Forecast");
    for (i, msg) in applied.iter().chain([&watcher_applied]).enumerate() {
        assert!(
            msg["state"]["forecast"].is_null(),
            "no pre-reveal state returns ({i})"
        );
        assert!(
            msg["state"]["player_discard"]
                .to_string()
                .contains("Forecast"),
            "the played Forecast stays spent after Reset ({i})"
        );
    }
    assert!(
        !applied[holder]["state"]["players"][holder]["hand"]
            .to_string()
            .contains("Forecast"),
        "Reset does not hand the Forecast card back"
    );

    // A very old revision after the reset still resends only the sender's own, current view.
    let resend = table.stale(bystander, 2, json!({ "type": "Reset" })).await;
    assert_eq!(resend["rev"], 7);
    assert!(resend["state"]["forecast"].is_null());
    assert_eq!(resend["state"]["plan"]["undoable"], 0);
    let resend = table.stale(holder, 2, json!({ "type": "Reset" })).await;
    assert!(
        resend["state"]["forecast"].is_null(),
        "the holder is not handed the cards again"
    );
    table.settle().await;
    late_log.extend(late.drain(QUIET).await);

    // Everything every non-holder received over the whole scenario stays free of the cards,
    // and revisions never move backwards.
    let watching: Vec<(String, &Vec<Value>)> = (0..table.seats.len())
        .filter(|i| *i != holder)
        .map(|i| (format!("seat {i}"), &table.logs[i]))
        .chain([
            ("spectator".to_string(), &table.watcher_log),
            ("late spectator".to_string(), &late_log),
        ])
        .collect();
    for (who, log) in &watching {
        assert!(
            log.len() >= 4,
            "{who} received too little to prove anything"
        );
        for msg in log.iter() {
            assert!(
                !shows_forecast(msg, &secrets),
                "{who} saw the Forecast: {msg}"
            );
        }
    }
    for (who, log) in table
        .logs
        .iter()
        .enumerate()
        .map(|(i, l)| (format!("seat {i}"), l))
        .chain([("spectator".to_string(), &table.watcher_log)])
    {
        let mut last = 0;
        for msg in log {
            if let Some(rev) = msg["rev"].as_u64() {
                assert!(rev >= last, "{who}: revision went backwards: {msg}");
                if msg["type"] == "ActionApplied" {
                    assert!(rev > last, "{who}: revision repeated: {msg}");
                }
                last = rev;
            }
        }
    }
    let holder_proofs = table.logs[holder]
        .iter()
        .filter(|m| shows_forecast(m, &secrets))
        .count();
    assert!(
        holder_proofs >= 3,
        "the holder did receive their cards ({holder_proofs})"
    );
}
