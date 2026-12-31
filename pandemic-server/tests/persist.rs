//! Bot seats, the durable game log, resume after a restart and replays.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, TestServer};
use pandemic_core::PlayerId;
use pandemic_core::bot::{self, BotContext, Strategy};
use pandemic_server::compat;
use pandemic_server::lobby::Lobby;
use pandemic_server::room::Timings;
use pandemic_server::store::{self, Store, status};
use pandemic_server::{AppStateInner, resume_games};
use serde_json::{Value, json};

const DEADLINE: Duration = Duration::from_secs(120);

fn timings() -> Timings {
    Timings {
        bot_delay: Duration::ZERO,
        ..Timings::default()
    }
}

async fn server_on(dir: &Path) -> TestServer {
    let store = Arc::new(Store::open(dir).unwrap());
    let state = Arc::new(AppStateInner {
        lobby: Lobby::with_timings(100, timings()).with_store(Some(store)),
    });
    resume_games(&state).await;
    TestServer::serve(state, None).await
}

struct Snapshot {
    rev: u64,
    hash: String,
    game_id: String,
    outcome: bool,
}

async fn snapshot(server: &TestServer, code: &str) -> Snapshot {
    let room = server.state.lobby.get_room(code).expect("room exists");
    let room = room.lock().await;
    let game = room.game.as_ref().expect("game exists");
    Snapshot {
        rev: room.rev().unwrap(),
        hash: game.state_hash(),
        game_id: room.game_id.clone().unwrap(),
        outcome: game.state().outcome.is_some(),
    }
}

/// Play random legal moves for the human seats in `clients` until `actions`
/// of their moves went through or the game ended. Bots play their own seats.
async fn play_humans(server: &TestServer, code: &str, clients: &mut [Client], actions: usize) {
    let humans: Vec<bool> = (0..6).map(|p| p < clients.len()).collect();
    let mut sent = 0;
    let deadline = tokio::time::Instant::now() + DEADLINE;
    while sent < actions {
        assert!(
            tokio::time::Instant::now() < deadline,
            "game did not progress"
        );
        let next = {
            let room = server.state.lobby.get_room(code).unwrap();
            let room = room.lock().await;
            let game = room.game.as_ref().unwrap();
            if game.state().outcome.is_some() {
                return;
            }
            bot::seat_to_act(game.state(), &humans).and_then(|seat: PlayerId| {
                let ctx = BotContext {
                    seat,
                    strategy: Strategy::Random,
                    action_idx: game.revision(),
                    bot_seats: vec![false; 6],
                };
                let decision = bot::decide(game.state(), &ctx)?;
                Some((seat, room.rev().unwrap(), decision.action))
            })
        };
        for client in clients.iter_mut() {
            while client.recv_within(Duration::from_millis(1)).await.is_some() {}
        }
        let Some((seat, rev, action)) = next else {
            tokio::time::sleep(Duration::from_millis(5)).await;
            continue;
        };
        clients[seat]
            .send(json!({ "type": "Action", "rev": rev, "action": action }))
            .await;
        // Wait until the move (or a bot's) changes the revision.
        while snapshot(server, code).await.rev == rev && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(2)).await;
            if let Some(msg) = clients[seat].recv_within(Duration::from_millis(1)).await
                && msg["type"] == "Error"
            {
                break;
            }
        }
        sent += 1;
    }
}

/// Room with `humans` connected players and `bots` Heuristic bots, started.
async fn room_with(
    server: &TestServer,
    humans: usize,
    bots: usize,
) -> (String, Vec<Client>, Vec<String>) {
    let (code, host_token) = server.create_room("P0").await;
    let mut tokens = vec![host_token];
    for i in 1..humans {
        tokens.push(server.join(&code, &format!("P{i}")).await.0);
    }
    let mut clients = Vec::new();
    for token in &tokens {
        clients.push(server.connect(&code, token).await);
    }
    for _ in 0..bots {
        clients[0]
            .send(json!({ "type": "AddBot", "strategy": "heuristic" }))
            .await;
    }
    clients[0]
        .send(json!({ "type": "SetDifficulty", "difficulty": "Introductory" }))
        .await;
    clients[0].send(json!({ "type": "StartGame" })).await;
    for client in &mut clients {
        client.recv_until("GameStarted").await;
    }
    (code, clients, tokens)
}

async fn replay_status(server: &TestServer, local_ref: &str) -> reqwest::Response {
    server
        .http()
        .get(server.url(&format!("/replays/{local_ref}")))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn bots_are_listed_in_meta() {
    let server = TestServer::start().await;
    let meta: Value = server
        .http()
        .get(server.url("/meta"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let bots = meta["bots"].as_array().unwrap();
    let accounts: Vec<&str> = bots
        .iter()
        .map(|b| b["account"].as_str().unwrap())
        .collect();
    assert_eq!(accounts, ["Heuristic-PA", "Rollout-PA", "Planner-PA"]);
    assert_eq!(bots.iter().filter(|b| b["default"] == true).count(), 1);
}

#[tokio::test]
async fn only_the_host_adds_bots_and_only_offered_strategies() {
    let server = TestServer::start().await;
    let (code, host_token) = server.create_room("Host").await;
    let (guest_token, _) = server.join(&code, "Guest").await;
    let mut host = server.connect(&code, &host_token).await;
    let mut guest = server.connect(&code, &guest_token).await;

    guest.send(json!({ "type": "AddBot" })).await;
    assert_eq!(guest.recv_until("Error").await["code"], "NotHost");
    host.send(json!({ "type": "AddBot", "strategy": "random" }))
        .await;
    assert_eq!(host.recv_until("Error").await["code"], "BadRequest");

    host.send(json!({ "type": "AddBot" })).await;
    host.send(json!({ "type": "AddBot", "strategy": "rollout" }))
        .await;
    loop {
        let state = host.recv_until("RoomState").await["state"].clone();
        let players = state["players"].as_array().unwrap();
        if players.len() == 4 {
            assert_eq!(players[2]["name"], "Mia");
            assert_eq!(players[2]["bot"], "heuristic");
            assert_eq!(players[2]["connected"], true);
            assert_eq!(players[3]["name"], "Leo");
            assert_eq!(players[3]["bot"], "rollout");
            assert!(players[0]["bot"].is_null());
            break;
        }
    }
}

#[tokio::test]
async fn a_bot_seat_plays_to_the_end_and_the_replay_appears() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let (code, mut clients, _) = room_with(&server, 1, 1).await;
    let game_id = snapshot(&server, &code).await.game_id;

    let live = replay_status(&server, &game_id).await;
    assert_eq!(live.status(), 404, "a live game has no replay");

    play_humans(&server, &code, &mut clients, usize::MAX).await;
    let end = snapshot(&server, &code).await;
    assert!(end.outcome);

    let store = server.state.lobby.store.as_ref().unwrap();
    assert_eq!(
        store.status(&game_id).unwrap().as_deref(),
        Some(status::FINISHED)
    );
    let resp = replay_status(&server, &game_id).await;
    assert_eq!(resp.status(), 200);
    let bundle: Value = resp.json().await.unwrap();
    assert_eq!(bundle["game"], "pandemic");
    assert_eq!(bundle["revealed"], true);
    assert!(bundle["seed"].is_string());
    let steps = bundle["steps"].as_array().unwrap();
    assert_eq!(
        steps.len() as u64,
        end.rev + 1,
        "setup plus one step per action"
    );
    assert_eq!(bundle["header"]["seats"][1]["bot_strategy"], "heuristic");
    assert_eq!(bundle["header"]["seats"][1]["display_name"], "Mia");
    assert!(
        steps.iter().any(|s| s["actor_seat"] == 1),
        "the bot played its seat"
    );
}

#[tokio::test]
async fn a_restart_resumes_live_games_and_old_tokens_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let (code, mut clients, tokens) = loop {
        let (code, mut clients, tokens) = room_with(&server, 2, 1).await;
        play_humans(&server, &code, &mut clients, 6).await;
        if !snapshot(&server, &code).await.outcome {
            break (code, clients, tokens);
        }
    };

    // A nightly update: every socket hears why it closes.
    server.state.lobby.begin_shutdown();
    for client in &mut clients {
        client.recv_until("Restarting").await;
        client.expect_closed().await;
    }
    // The bot finishes its moves (each is logged before anyone hears of it).
    let mut before = snapshot(&server, &code).await;
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let now = snapshot(&server, &code).await;
        if now.rev == before.rev {
            break;
        }
        before = now;
    }
    assert!(before.rev > 0);
    assert!(!before.outcome, "the bot ended the game; rerun");
    drop(server);

    let server = server_on(dir.path()).await;
    if server.state.lobby.get_room(&code).is_none() {
        let store = server.state.lobby.store.as_ref().unwrap();
        panic!(
            "not resumed: status {:?}, rev {}",
            store.status(&before.game_id).unwrap(),
            before.rev
        );
    }
    let after = snapshot(&server, &code).await;
    assert_eq!(after.rev, before.rev);
    assert_eq!(after.hash, before.hash);
    assert_eq!(after.game_id, before.game_id);

    let mut client = server.connect(&code, &tokens[1]).await;
    let state = client.recv_until("GameState").await;
    assert_eq!(state["rev"], before.rev);
    let host = server.connect(&code, &tokens[0]).await;
    let mut clients = vec![host, client];
    play_humans(&server, &code, &mut clients, 4).await;
    assert!(snapshot(&server, &code).await.rev > before.rev);
}

/// A second connection to the server's log, to damage it behind its back.
async fn open_db(dir: &std::path::Path) -> sqlx::SqlitePool {
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("game.db"));
    sqlx::SqlitePool::connect_with(options).await.unwrap()
}

#[tokio::test]
async fn a_tampered_log_is_not_resumed() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let (code, mut clients, _) = room_with(&server, 2, 0).await;
    play_humans(&server, &code, &mut clients, 5).await;
    let game_id = snapshot(&server, &code).await.game_id;
    drop(clients);
    drop(server);

    let db = open_db(dir.path()).await;
    sqlx::query(
        "UPDATE game_actions SET body = json_set(body, '$.state_hash', '0000000000000000')
         WHERE local_ref = ?1 AND idx = (SELECT MAX(idx) FROM game_actions WHERE local_ref = ?1)",
    )
    .bind(&game_id)
    .execute(&db)
    .await
    .unwrap();
    db.close().await;

    let server = server_on(dir.path()).await;
    assert!(server.state.lobby.get_room(&code).is_none());
    let store = server.state.lobby.store.as_ref().unwrap();
    assert_eq!(
        store.status(&game_id).unwrap().as_deref(),
        Some(status::BROKEN)
    );
}

#[tokio::test]
async fn an_action_that_cannot_be_logged_is_not_applied() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let (code, mut clients, _) = room_with(&server, 2, 0).await;
    let before = snapshot(&server, &code).await;

    let db = open_db(dir.path()).await;
    sqlx::query("DROP TABLE game_actions")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;

    let (seat, action) = {
        let room = server.state.lobby.get_room(&code).unwrap();
        let room = room.lock().await;
        let game = room.game.as_ref().unwrap();
        let seat = bot::seat_to_act(game.state(), &[true, true]).unwrap();
        let ctx = BotContext {
            seat,
            strategy: Strategy::Random,
            action_idx: game.revision(),
            bot_seats: vec![false; 2],
        };
        (seat, bot::decide(game.state(), &ctx).unwrap().action)
    };
    clients[seat]
        .send(json!({ "type": "Action", "rev": before.rev, "action": action }))
        .await;
    let err = clients[seat].recv_until("Error").await;
    assert_eq!(err["code"], "StorageError");
    let after = snapshot(&server, &code).await;
    assert_eq!(after.rev, before.rev);
    assert_eq!(after.hash, before.hash);
    let other = &mut clients[1 - seat];
    while let Some(msg) = other.recv_within(Duration::from_millis(100)).await {
        assert_ne!(
            msg["type"], "ActionApplied",
            "nobody hears of an unlogged action"
        );
    }
}

#[tokio::test]
async fn an_away_players_seat_goes_to_a_bot_until_they_return() {
    let server = TestServer::start_with(timings(), None).await;
    let (code, mut clients, tokens) = room_with(&server, 2, 0).await;
    let away = clients.pop().unwrap();
    away.close().await;
    let host = &mut clients[0];
    loop {
        let state = host.recv_until("RoomState").await["state"].clone();
        if state["players"][1]["connected"] == false {
            break;
        }
    }
    host.send(json!({ "type": "HandToBot", "slot": 0 })).await;
    assert_eq!(host.recv_until("Error").await["code"], "BadRequest");
    host.send(json!({ "type": "HandToBot", "slot": 1 })).await;
    loop {
        let state = host.recv_until("RoomState").await["state"].clone();
        if state["players"][1]["bot_takeover"] == true {
            assert_eq!(state["players"][1]["bot"], "heuristic");
            break;
        }
    }

    play_humans(&server, &code, &mut clients, 15).await;
    {
        let room = server.state.lobby.get_room(&code).unwrap();
        let room = room.lock().await;
        let history = room.game.as_ref().unwrap().history();
        assert!(
            history.actions.iter().any(|a| a.actor == 1),
            "the bot played the away seat"
        );
    }

    let mut back = server.connect(&code, &tokens[1]).await;
    loop {
        let state = back.recv_until("RoomState").await["state"].clone();
        if state["players"][1]["bot"].is_null() {
            assert_eq!(state["players"][1]["bot_takeover"], false);
            break;
        }
    }
}

#[tokio::test]
async fn without_a_state_dir_there_are_no_replays() {
    let server = TestServer::start().await;
    let (code, _clients, _) = room_with(&server, 2, 0).await;
    let room = server.state.lobby.get_room(&code).unwrap();
    assert!(room.lock().await.replay_ref().is_none());
    assert_eq!(replay_status(&server, "nope").await.status(), 404);
}

/// What a candidate build sees: a read-only snapshot of the live log.
async fn candidate_view(live: &Path, scratch: &Path) -> Store {
    store::snapshot(live, scratch).await.unwrap();
    Store::open(scratch).unwrap()
}

#[tokio::test]
async fn check_compat_replays_every_step_of_every_active_game() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let (code, mut clients, _) = room_with(&server, 2, 0).await;
    play_humans(&server, &code, &mut clients, 5).await;
    let game_id = snapshot(&server, &code).await.game_id;

    // While the server runs, against a snapshot.
    server.state.lobby.store.as_ref().unwrap().barrier().await;
    let scratch = tempfile::tempdir().unwrap();
    let games = compat::check_compat(&candidate_view(dir.path(), scratch.path()).await).unwrap();
    assert_eq!(games.len(), 1);
    assert!(games[0].compatible, "{:?}", games[0].reason);
    assert_eq!(games[0].game_id, game_id);
    drop(clients);
    drop(server);

    // A hash in the middle of the log: resume only checks the last one, the
    // deploy gate checks every step.
    let db = open_db(dir.path()).await;
    sqlx::query(
        "UPDATE game_actions SET body = json_set(body, '$.state_hash', '0000000000000000')
         WHERE local_ref = ?1 AND idx = (SELECT MIN(idx) FROM game_actions WHERE local_ref = ?1)",
    )
    .bind(&game_id)
    .execute(&db)
    .await
    .unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let games = compat::check_compat(&candidate_view(dir.path(), scratch.path()).await).unwrap();
    assert!(!games[0].compatible);
    assert!(
        games[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("after action 0"),
        "{:?}",
        games[0].reason
    );

    sqlx::query(
        "UPDATE game_rooms SET body = json_set(body, '$.rules_rev', 1) WHERE local_ref = ?1",
    )
    .bind(&game_id)
    .execute(&db)
    .await
    .unwrap();
    db.close().await;
    let scratch = tempfile::tempdir().unwrap();
    let games = compat::check_compat(&candidate_view(dir.path(), scratch.path()).await).unwrap();
    assert!(games[0].reason.as_deref().unwrap().contains("rules_rev 1"));
}

#[tokio::test]
async fn export_replays_writes_stored_bundles_and_rebuilds_missing_ones() {
    let dir = tempfile::tempdir().unwrap();
    let server = server_on(dir.path()).await;
    let (code, mut clients, _) = room_with(&server, 1, 1).await;
    play_humans(&server, &code, &mut clients, usize::MAX).await;
    let game_id = snapshot(&server, &code).await.game_id;
    let stored: Value = replay_status(&server, &game_id).await.json().await.unwrap();
    // A live game is not exported.
    let (live_code, mut live_clients, _) = room_with(&server, 2, 0).await;
    play_humans(&server, &live_code, &mut live_clients, 2).await;

    let scratch = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let report = compat::export_replays(
        &candidate_view(dir.path(), scratch.path()).await,
        out.path(),
    )
    .unwrap();
    assert_eq!((report.stored, report.rebuilt), (1, 0));
    let file = out.path().join(format!("{game_id}.json"));
    let exported: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(exported, stored);
    drop(live_clients);
    drop(clients);
    drop(server);

    let db = open_db(dir.path()).await;
    sqlx::query("DELETE FROM game_replays")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    let scratch = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let report = compat::export_replays(
        &candidate_view(dir.path(), scratch.path()).await,
        out.path(),
    )
    .unwrap();
    assert_eq!(
        (report.stored, report.rebuilt),
        (0, 1),
        "{:?}",
        report.failed
    );
    let file = out.path().join(format!("{game_id}.json"));
    let rebuilt: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(rebuilt["steps"], stored["steps"]);
    assert_eq!(rebuilt["seed"], stored["seed"]);
}
