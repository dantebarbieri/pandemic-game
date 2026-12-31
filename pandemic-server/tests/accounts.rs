//! Shared accounts (design doc §8) against the in-process fake accounts
//! service: Hello sign-in, revocation, bearer REST calls, rated rooms and
//! their ledger, and the deploy quiesce barrier.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use common::{Client, TestServer};
use game_accounts::client::unix_now;
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{AccessClaims, AccountKind, AccountsEvent, Terminal};
use game_accounts::{AccountId, AccountsClient, BotProfile};
use pandemic_core::PlayerId;
use pandemic_core::bot::{self, BotContext, Strategy};
use pandemic_server::accounts::Accounts;
use pandemic_server::lobby::Lobby;
use pandemic_server::room::{Services, Timings};
use pandemic_server::store::Store;
use pandemic_server::{AppStateInner, admin, bots, resume_games};
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";

struct Env {
    server: TestServer,
    fake: Arc<FakeAccounts>,
    accounts: Arc<Accounts>,
    admin: String,
}

async fn env_on(dir: &Path, rated_rooms: bool, fake: Arc<FakeAccounts>) -> Env {
    let store = Arc::new(Store::open(dir).unwrap());
    fake.set_bots(vec![BotProfile {
        strategy: "heuristic".into(),
        strategy_version: "1".into(),
        account_id: Uuid::from_u128(7),
        name: "Heuristic-PA".into(),
    }]);
    let client = AccountsClient::with_transport(
        ISSUER,
        "pandemic",
        store.accounts_store(),
        fake.clone(),
        unix_now(),
    )
    .await
    .unwrap();
    let accounts = Accounts::new(client, ISSUER.into(), rated_rooms);
    accounts.start().await;
    // Wait for the health poll and the admission snapshot.
    let probe = token(&fake, Uuid::new_v4(), Uuid::new_v4(), false);
    for _ in 0..100 {
        if accounts.rated_available() && accounts.verify(&probe).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(accounts.rated_available(), "fake accounts never came up");
    assert!(accounts.bot_account(Strategy::Heuristic).is_some());

    let state = Arc::new(AppStateInner {
        lobby: Lobby::with_timings(
            100,
            Timings {
                bot_delay: Duration::ZERO,
                ..Timings::default()
            },
        )
        .with_store(Some(store))
        .with_services(Services {
            accounts: Some(accounts.clone()),
            ..Services::default()
        }),
    });
    resume_games(&state).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let admin = format!("http://{}", listener.local_addr().unwrap());
    let router = admin::router(state.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Env {
        server: TestServer::serve(state, None).await,
        fake,
        accounts,
        admin,
    }
}

fn token(fake: &FakeAccounts, sub: AccountId, sid: Uuid, guest: bool) -> String {
    let name = if guest { "Guest-1" } else { "Ada" };
    token_named(fake, sub, sid, guest, name)
}

fn token_named(fake: &FakeAccounts, sub: AccountId, sid: Uuid, guest: bool, name: &str) -> String {
    let now = unix_now();
    fake.issuer.issue(&AccessClaims {
        iss: ISSUER.into(),
        sub,
        sid,
        aud: "pandemic".into(),
        kind: if guest {
            AccountKind::Guest
        } else {
            AccountKind::Full
        },
        name: name.into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    })
}

impl Env {
    async fn post_as(&self, path: &str, bearer: Option<&str>, body: Value) -> reqwest::Response {
        let mut req = self.server.http().post(self.server.url(path)).json(&body);
        if let Some(bearer) = bearer {
            req = req.bearer_auth(bearer);
        }
        req.send().await.unwrap()
    }

    /// A second full account, Bo, takes a seat in `code`; returns Bo's
    /// account and room token.
    async fn join_bo(&self, code: &str) -> (AccountId, String) {
        let bo = Uuid::new_v4();
        let bearer = token_named(&self.fake, bo, Uuid::new_v4(), false, "Bo");
        let joined: Value = self
            .post_as(&format!("/rooms/{code}/join"), Some(&bearer), json!({}))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(joined["player_index"], 1, "{joined}");
        (bo, self.server.room_token(code, 1).await)
    }

    /// Connect without a room token and sign in with `Hello`.
    async fn hello(&self, code: &str, bearer: &str) -> (Client, Value) {
        let url = format!("ws://{}/api/rooms/{code}/ws", self.server.addr);
        let mut client = Client::connect(&url).await;
        client
            .send(json!({ "type": "Hello", "token": bearer }))
            .await;
        let welcome = client.recv().await;
        (client, welcome)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn hello_signs_in_and_a_revoked_session_is_closed_with_4401() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let (ada, sid) = (Uuid::new_v4(), Uuid::new_v4());
    let bearer = token(&env.fake, ada, sid, false);

    let resp = env.post_as("/rooms", Some(&bearer), json!({})).await;
    assert_eq!(resp.status(), 200);
    let code = resp.json::<Value>().await.unwrap()["room_code"]
        .as_str()
        .unwrap()
        .to_string();

    let (mut client, welcome) = env.hello(&code, &bearer).await;
    assert_eq!(welcome["type"], "Welcome");
    assert_eq!(welcome["player_index"], 0);
    let state = client.recv_until("RoomState").await;
    assert_eq!(state["state"]["players"][0]["name"], "Ada");

    // An account with no place in the room is turned away.
    let stranger = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let (_, kicked) = env.hello(&code, &stranger).await;
    assert_eq!(kicked["type"], "Kicked");

    // A bad first frame fails the sign-in.
    let url = format!("ws://{}/api/rooms/{code}/ws", env.server.addr);
    let mut bad = Client::connect(&url).await;
    bad.send(json!({ "type": "Ping" })).await;
    assert_eq!(bad.recv().await["code"], "Unauthorized");
    assert_eq!(bad.close_code().await, Some(4401));

    env.fake.publish(AccountsEvent::Revoked {
        sid,
        until: unix_now() + 600,
    });
    assert_eq!(client.close_code().await, Some(4401));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_in_player_gets_their_seat_back_and_can_list_their_rooms() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let host = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let guest_id = Uuid::new_v4();
    let guest = token(&env.fake, guest_id, Uuid::new_v4(), true);

    let created: Value = env
        .post_as("/rooms", Some(&host), json!({ "player_name": "" }))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap();

    let first: Value = env
        .post_as(&format!("/rooms/{code}/join"), Some(&guest), json!({}))
        .await
        .json()
        .await
        .unwrap();
    let again: Value = env
        .post_as(&format!("/rooms/{code}/join"), Some(&guest), json!({}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(first["player_index"], 1);
    assert_eq!(first, again, "a second join returns the same seat");

    let mine: Value = env
        .server
        .http()
        .get(env.server.url("/me/rooms"))
        .bearer_auth(&guest)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(mine[0]["room_code"], code);
    assert_eq!(mine[0]["spectator"], false);

    let anonymous = env
        .server
        .http()
        .get(env.server.url("/me/rooms"))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);

    let meta: Value = env
        .server
        .http()
        .get(env.server.url("/meta"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(meta["accounts"]["public_url"], ISSUER);
    assert_eq!(meta["accounts"]["rated_rooms"], false);
}

/// The status a WebSocket upgrade is refused with.
async fn refused(url: &str) -> u16 {
    use tokio_tungstenite::tungstenite::Error;
    match tokio_tungstenite::connect_async(url).await {
        Err(Error::Http(resp)) => resp.status().as_u16(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn casual_rooms_need_only_a_name() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let (code, host) = env.server.create_room("Ann").await;
    let (bo, _) = env.server.join(&code, "Bo").await;
    let (watcher, _) = env.server.spectate(&code, "Cy").await;
    let mut ann = env.server.connect(&code, &host).await;
    let mut bo = env.server.connect(&code, &bo).await;
    env.server.connect(&code, &watcher).await;
    ann.send(json!({ "type": "StartGame" })).await;
    ann.recv_until("GameStarted").await;
    bo.recv_until("GameStarted").await;

    // Mixed with an account's seat it is the same.
    let ada = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let created: Value = env
        .post_as("/rooms", Some(&ada), json!({}))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap();
    let (di, slot) = env.server.join(code, "Di").await;
    assert_eq!(slot, 1);
    env.server
        .connect(code, &di)
        .await
        .recv_until("RoomState")
        .await;

    // A name is still needed, and rated rooms need an account.
    let nameless = env.post_as("/rooms", None, json!({})).await;
    assert_eq!(nameless.status(), 400);
    let rated: Value = env
        .post_as("/rooms", Some(&ada), json!({ "rated": true }))
        .await
        .json()
        .await
        .unwrap();
    let path = format!("/rooms/{}/join", rated["room_code"].as_str().unwrap());
    let anonymous = env
        .post_as(&path, None, json!({ "player_name": "Di" }))
        .await;
    assert_eq!(anonymous.status(), 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_header_that_does_not_check_out_is_never_anonymous() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let (code, _) = env.server.create_room("Ann").await;
    let now = unix_now();
    let claims = |aud: &str, exp| AccessClaims {
        iss: ISSUER.into(),
        sub: Uuid::new_v4(),
        sid: Uuid::new_v4(),
        aud: aud.into(),
        kind: AccountKind::Full,
        name: "Ada".into(),
        flag: None,
        iat: now - 7200,
        exp,
        kv: 1,
    };
    let expired = env.fake.issuer.issue(&claims("pandemic", now - 3600));
    let other_game = env.fake.issuer.issue(&claims("skyjo", now + 600));
    for path in [
        "/rooms".to_string(),
        format!("/rooms/{code}/join"),
        format!("/rooms/{code}/spectate"),
        format!("/party/{}", Uuid::new_v4()),
    ] {
        for header in [
            "",
            "Bearer",
            "Bearer nope",
            "Basic QTpC",
            &format!("Bearer {expired}"),
            &format!("Bearer {other_game}"),
        ] {
            let resp = env
                .server
                .http()
                .post(env.server.url(&path))
                .header("authorization", header)
                .json(&json!({ "player_name": "Eve" }))
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), 401, "{path} with {header:?}");
        }
    }
    assert_eq!(env.server.state.lobby.rooms.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_accounts_seat_opens_only_for_that_account() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let (code, _) = env.server.create_room("Ann").await;
    let ada = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), true);
    for (path, slot) in [
        (format!("/rooms/{code}/join"), 1),
        (format!("/party/{}", Uuid::new_v4()), 0),
    ] {
        let seat: Value = env
            .post_as(&path, Some(&ada), json!({}))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(seat["player_index"], slot);
        assert!(seat.get("session_token").is_none(), "{seat}");
    }
    let watching: Value = env
        .post_as(
            &format!("/rooms/{code}/spectate"),
            Some(&token_named(
                &env.fake,
                Uuid::new_v4(),
                Uuid::new_v4(),
                false,
                "Bo",
            )),
            json!({}),
        )
        .await
        .json()
        .await
        .unwrap();
    assert!(watching.get("session_token").is_none(), "{watching}");

    let leaked = env.server.room_token(&code, 1).await;
    assert_eq!(refused(&env.server.ws_url(&code, &leaked)).await, 401);
    let taken = env
        .post_as(
            &format!("/rooms/{code}/join"),
            None,
            json!({ "player_name": "Guest-1" }),
        )
        .await;
    assert_eq!(taken.status(), 400, "nobody takes a seat over by its name");
    let (_, welcome) = env.hello(&code, &ada).await;
    assert_eq!(welcome["type"], "Welcome");
    assert_eq!(welcome["player_index"], 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_cannot_be_checked_is_asked_to_try_again() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let ada = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let room: Value = env
        .post_as("/rooms", Some(&ada), json!({}))
        .await
        .json()
        .await
        .unwrap();
    let code = room["room_code"].as_str().unwrap().to_string();
    // Signed with a key the server has not heard of yet.
    let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"EdDSA","kid":"new-key"}"#);
    let new_key = format!("{header}.{}", ada.split_once('.').unwrap().1);

    let unchecked = async |bearer: &str| {
        for path in [
            "/rooms".to_string(),
            format!("/rooms/{code}/join"),
            format!("/rooms/{code}/spectate"),
            format!("/party/{}", Uuid::new_v4()),
            "/history/local".to_string(),
        ] {
            let resp = env.post_as(&path, Some(bearer), json!({})).await;
            assert_eq!(resp.status(), 503, "{path}");
            assert_eq!(resp.headers()["retry-after"], "2", "{path}");
        }
        for path in ["/me/rooms", "/replays/missing"] {
            let url = env.server.url(path);
            let resp = env.server.http().get(url).bearer_auth(bearer).send();
            assert_eq!(resp.await.unwrap().status(), 503, "{path}");
        }
        let url = env.server.ws_url(&code, "");
        let mut ws = Client::connect(url.split('?').next().unwrap()).await;
        ws.send(json!({ "type": "Hello", "token": bearer })).await;
        assert_eq!(ws.close_code().await, Some(1013));
    };
    unchecked(&new_key).await;
    env.accounts.client.verifier().require_snapshot().unwrap();
    unchecked(&ada).await;
    env.server.create_room("Ann").await;

    // The seat was kept, and opens once accounts is back.
    let mut state = env.accounts.client.verifier().state().unwrap();
    state.needs_snapshot = false;
    let snapshot = game_accounts::EventEnvelope {
        seq: state.seq.unwrap_or(0),
        event: AccountsEvent::Snapshot {
            revoked_sids: vec![],
            suspended_accounts: vec![],
            keys: state.jwks,
        },
    };
    env.accounts
        .client
        .verifier()
        .apply_event(&snapshot, unix_now())
        .unwrap();
    let (_, welcome) = env.hello(&code, &ada).await;
    assert_eq!(welcome["type"], "Welcome");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_in_player_opening_a_party_twice_keeps_one_seat() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let ada = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let path = format!("/party/{}", Uuid::new_v4());
    let first: Value = env
        .post_as(&path, Some(&ada), json!({}))
        .await
        .json()
        .await
        .unwrap();
    let again: Value = env
        .post_as(&path, Some(&ada), json!({ "player_name": "Ada" }))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(first["created"], true);
    assert_eq!(again["created"], false);
    assert_eq!(again["room_code"], first["room_code"]);
    assert_eq!(again["player_index"], first["player_index"]);

    let bad = env
        .post_as(&path, Some("nope"), json!({ "player_name": "Eve" }))
        .await;
    assert_eq!(bad.status(), 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn rated_rooms_need_the_flag_and_a_full_account() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let host = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let resp = env
        .post_as("/rooms", Some(&host), json!({ "rated": true }))
        .await;
    assert_eq!(resp.status(), 400);

    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let guest = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), true);
    let resp = env
        .post_as("/rooms", Some(&guest), json!({ "rated": true }))
        .await;
    assert_eq!(resp.status(), 400);
    let anonymous = env
        .post_as(
            "/rooms",
            None,
            json!({ "player_name": "Bo", "rated": true }),
        )
        .await;
    assert_eq!(anonymous.status(), 400);
}

/// Play every seat with random legal moves through the room until the game
/// ends; `tokens[i]` is the room token of engine seat `i`.
async fn play_out(env: &Env, code: &str, tokens: &[&str]) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    loop {
        assert!(tokio::time::Instant::now() < deadline, "game did not end");
        let shared = env.server.state.lobby.get_room(code).unwrap();
        let mut room = shared.lock().await;
        let game = room.game.as_ref().unwrap();
        if game.state().outcome.is_some() {
            return;
        }
        let humans = vec![true; tokens.len()];
        let next = bot::seat_to_act(game.state(), &humans).and_then(|seat: PlayerId| {
            let ctx = BotContext {
                seat,
                strategy: Strategy::Random,
                action_idx: game.revision(),
                bot_seats: vec![false; tokens.len()],
            };
            bot::decide(game.state(), &ctx).map(|d| (seat, d))
        });
        if let Some((seat, decision)) = next {
            let rev = room.rev().unwrap();
            room.apply_action(tokens[seat], rev, decision.action)
                .unwrap();
            bots::kick(&shared, &mut room);
        }
        drop(room);
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rated_game_has_no_undo_and_reports_one_team_result() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let ada = Uuid::new_v4();
    let host = token(&env.fake, ada, Uuid::new_v4(), false);
    let created: Value = env
        .post_as("/rooms", Some(&host), json!({ "rated": true }))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap().to_string();
    let room_token = env.server.room_token(&code, 0).await;

    let (bo, bo_token) = env.join_bo(&code).await;
    let (mut client, _) = env.hello(&code, &host).await;
    client.send(json!({ "type": "StartGame" })).await;
    client.recv_until("GameStarted").await;

    let game_id = {
        let room = env.server.state.lobby.get_room(&code).unwrap();
        let room = room.lock().await;
        assert!(room.rated);
        room.game_id.clone().unwrap()
    };
    let match_ref: Uuid = game_id.parse().unwrap();
    let opened = env.fake.match_state(match_ref);
    let opened = match opened {
        Some(m) => m,
        None => {
            // The open is delivered in the background.
            let mut found = None;
            for _ in 0..100 {
                tokio::time::sleep(Duration::from_millis(50)).await;
                found = env.fake.match_state(match_ref);
                if found.is_some() {
                    break;
                }
            }
            found.expect("match was opened")
        }
    };
    assert_eq!(opened.open.pool, "pandemic:coop");
    assert!(opened.open.rated);
    let seats: Vec<_> = opened
        .open
        .seats
        .iter()
        .map(|s| (s.seat, s.account_id, s.bot))
        .collect();
    assert_eq!(seats, vec![(0, ada, false), (1, bo, false)]);

    // Bo's seat may act between reading the rev and sending, so retry stale sends.
    let mut code_seen = String::new();
    for _ in 0..50 {
        let rev = {
            let room = env.server.state.lobby.get_room(&code).unwrap();
            let room = room.lock().await;
            room.rev().unwrap()
        };
        client
            .send(json!({ "type": "Action", "rev": rev, "action": { "type": "Undo" } }))
            .await;
        code_seen = client.recv_until("Error").await["code"]
            .as_str()
            .unwrap()
            .to_string();
        if code_seen != "StaleState" {
            break;
        }
    }
    assert_eq!(code_seen, "RatedNoUndo");

    play_out(&env, &code, &[&room_token, &bo_token]).await;
    let mut terminal = None;
    for _ in 0..400 {
        terminal = env.fake.match_state(match_ref).and_then(|m| m.terminal);
        if terminal.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let Some(Terminal::Result(result)) = terminal else {
        panic!("no result delivered: {terminal:?}");
    };
    assert!(result.placements.iter().all(|p| p.place == 1));
    assert_eq!(result.extra["difficulty"], "standard");
    assert!(result.extra["won"].is_boolean());
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(env.fake.result_count(), 1);
    let results = env
        .fake
        .calls()
        .iter()
        .filter(|(_, path, _)| path.ends_with("/result"))
        .count();
    assert_eq!(results, 1, "the result is sent once");
    drop(env.accounts);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rated_game_cannot_start_while_accounts_is_failing() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let host = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let created: Value = env
        .post_as("/rooms", Some(&host), json!({ "rated": true }))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap().to_string();
    let (mut client, _) = env.hello(&code, &host).await;
    env.join_bo(&code).await;

    env.fake.fail_next(503);
    env.accounts.client.poll_health().await;
    assert!(!env.accounts.rated_available());
    client.send(json!({ "type": "StartGame" })).await;
    assert_eq!(client.recv_until("Error").await["code"], "RatedUnavailable");

    env.accounts.client.poll_health().await;
    client.send(json!({ "type": "StartGame" })).await;
    client.recv_until("GameStarted").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rated_rooms_refuse_role_choice_and_deal_random_roles() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let host = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let created: Value = env
        .post_as("/rooms", Some(&host), json!({ "rated": true }))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap().to_string();
    let (mut client, _) = env.hello(&code, &host).await;
    env.join_bo(&code).await;

    client
        .send(json!({ "type": "SetRoleChoice", "enabled": true }))
        .await;
    let err = client.recv_until("Error").await;
    assert_eq!(err["code"], "BadRequest");
    assert!(err["message"].as_str().unwrap().contains("casual"));

    client
        .send(json!({ "type": "SetRolePreferences", "roles": ["Medic"] }))
        .await;
    client.send(json!({ "type": "StartGame" })).await;
    let started = client.recv_until("GameStarted").await;
    assert!(started["state"]["players"][0]["role_preferences"].is_null());
    let room = env.server.state.lobby.get_room(&code).unwrap();
    let room = room.lock().await;
    assert!(room.rated && !room.role_choice);
    let config = &room.game.as_ref().unwrap().state().config;
    assert!(config.role_preferences.is_none());
}
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_teammate_makes_a_rated_room_casual() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let host = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let created: Value = env
        .post_as("/rooms", Some(&host), json!({ "rated": true }))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap().to_string();
    let (mut client, _) = env.hello(&code, &host).await;
    assert_eq!(client.recv_until("RoomState").await["state"]["rated"], true);

    client
        .send(json!({ "type": "AddBot", "strategy": "heuristic" }))
        .await;
    let state = loop {
        let state = client.recv_until("RoomState").await;
        if state["state"]["players"][1]["bot"].is_string() {
            break state;
        }
    };
    assert_eq!(state["state"]["rated"], false);
    let info: Value = env
        .server
        .http()
        .get(env.server.url(&format!("/rooms/{code}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(info["rated"], true);

    // Removing the bot does not make the room rated again.
    client
        .send(json!({ "type": "KickPlayer", "slot": 1 }))
        .await;
    loop {
        let state = client.recv_until("RoomState").await;
        if state["state"]["players"].as_array().unwrap().len() == 1 {
            break;
        }
    }
    env.join_bo(&code).await;
    client.send(json!({ "type": "StartGame" })).await;
    client.recv_until("GameStarted").await;
    let room = env.server.state.lobby.get_room(&code).unwrap();
    let room = room.lock().await;
    assert!(!room.rated);
    let game_id: Uuid = room.game_id.clone().unwrap().parse().unwrap();
    drop(room);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        env.fake.match_state(game_id).is_none(),
        "no rated match opened"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn quiesce_pauses_new_work_until_released() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let (code, host) = env.server.create_room("Ada").await;
    let (_, _) = env.server.join(&code, "Bo").await;
    let mut client = env.server.connect(&code, &host).await;
    client.recv_until("RoomState").await;

    let http = reqwest::Client::new();
    let quiesced: Value = http
        .post(format!("{}/admin/quiesce", env.admin))
        .json(&json!({ "ttl_secs": 60 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(quiesced["quiesced"], true);

    let resp = env
        .post_as("/rooms", None, json!({ "player_name": "Cy" }))
        .await;
    assert_eq!(resp.status(), 503);
    assert!(resp.headers().contains_key("retry-after"));

    client.send(json!({ "type": "StartGame" })).await;
    let error = client.recv_until("Error").await;
    assert_eq!(error["code"], "paused");
    assert!(error["retry_after_ms"].as_u64().unwrap() > 0);

    let released: Value = http
        .post(format!("{}/admin/release", env.admin))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(released["quiesced"], false);
    assert!(released["paused_ms"].is_u64());

    client.send(json!({ "type": "StartGame" })).await;
    client.recv_until("GameStarted").await;
    let resp = env
        .post_as("/rooms", None, json!({ "player_name": "Cy" }))
        .await;
    assert_eq!(resp.status(), 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn drain_stops_new_rooms_and_games_but_not_games_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), false, Arc::default()).await;
    let (playing, host) = env.server.create_room("Ada").await;
    let (bo, _) = env.server.join(&playing, "Bo").await;
    let mut players = [
        env.server.connect(&playing, &host).await,
        env.server.connect(&playing, &bo).await,
    ];
    players[0].send(json!({ "type": "StartGame" })).await;
    let started = players[0].recv_until("GameStarted").await;
    let turn = started["state"]["turn"].as_u64().unwrap() as usize;
    let rev = started["rev"].as_u64().unwrap();
    let (waiting, waiting_host) = env.server.create_room("Cy").await;
    env.server.join(&waiting, "Di").await;
    let mut waiter = env.server.connect(&waiting, &waiting_host).await;
    waiter.recv_until("RoomState").await;

    let http = reqwest::Client::new();
    let drain = |on: bool| {
        http.post(format!("{}/admin/drain", env.admin))
            .json(&json!({ "on": on }))
            .send()
    };
    let drained: Value = drain(true).await.unwrap().json().await.unwrap();
    assert_eq!(drained["draining"], true);
    assert_eq!(drained["games_in_progress"], 1);

    let resp = env
        .post_as("/rooms", None, json!({ "player_name": "Ed" }))
        .await;
    assert_eq!(resp.status(), 503);
    assert!(resp.headers().contains_key("retry-after"));
    let resp = env
        .post_as(
            &format!("/party/{}", Uuid::new_v4()),
            None,
            json!({ "player_name": "Ed" }),
        )
        .await;
    assert_eq!(resp.status(), 503);
    waiter.send(json!({ "type": "StartGame" })).await;
    assert_eq!(waiter.recv_until("Error").await["code"], "Draining");

    // The game in progress carries on.
    players[turn]
        .send(json!({ "type": "Action", "rev": rev, "action": { "type": "EndActions" } }))
        .await;
    let applied = players[turn].recv_until("ActionApplied").await;
    assert_eq!(applied["rev"], rev + 1);

    let released: Value = drain(false).await.unwrap().json().await.unwrap();
    assert_eq!(released["draining"], false);
    waiter.send(json!({ "type": "StartGame" })).await;
    waiter.recv_until("GameStarted").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rated_result_waits_out_an_outage_and_is_delivered_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path(), true, Arc::default()).await;
    let host = token(&env.fake, Uuid::new_v4(), Uuid::new_v4(), false);
    let created: Value = env
        .post_as("/rooms", Some(&host), json!({ "rated": true }))
        .await
        .json()
        .await
        .unwrap();
    let code = created["room_code"].as_str().unwrap().to_string();
    let room_token = env.server.room_token(&code, 0).await;
    let (_, bo_token) = env.join_bo(&code).await;
    let (mut client, _) = env.hello(&code, &host).await;
    // Accounts goes away right after the game opens.
    for _ in 0..100_000 {
        env.fake.fail_next(503);
    }
    client.send(json!({ "type": "StartGame" })).await;
    client.recv_until("GameStarted").await;
    let game_id = {
        let room = env.server.state.lobby.get_room(&code).unwrap();
        room.lock().await.game_id.clone().unwrap()
    };

    // A stale rated game is kept while penalties cannot be applied.
    env.accounts.client.poll_health().await;
    assert!(!env.accounts.penalties_allowed());
    env.server
        .state
        .lobby
        .cleanup_stale_rooms(Duration::ZERO, Duration::ZERO);
    assert!(env.server.state.lobby.get_room(&code).is_some());

    play_out(&env, &code, &[&room_token, &bo_token]).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(env.fake.result_count(), 0);
    env.accounts.shutdown().await;

    // The next server process delivers the open and the result from the outbox.
    let fake = Arc::new(FakeAccounts::default());
    let env = env_on(dir.path(), true, fake).await;
    let match_ref: Uuid = game_id.parse().unwrap();
    let mut terminal = None;
    for _ in 0..400 {
        terminal = env.fake.match_state(match_ref).and_then(|m| m.terminal);
        if terminal.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        matches!(terminal, Some(Terminal::Result(_))),
        "{terminal:?}"
    );
}
