//! Browser-played games submitted to `POST /api/history/local`, against the
//! in-process fake accounts service.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::TestServer;
use game_accounts::client::unix_now;
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{AccessClaims, AccountKind};
use game_accounts::{AccountId, AccountsClient, BotProfile, HistoryReport, HistorySeatKind};
use pandemic_core::bot::{self, BotContext, Strategy};
use pandemic_core::{Difficulty, Game, GameConfig, GameHistory};
use pandemic_server::AppStateInner;
use pandemic_server::accounts::Accounts;
use pandemic_server::lobby::Lobby;
use pandemic_server::local::{RATE_LIMIT, local_ref};
use pandemic_server::room::Services;
use pandemic_server::store::Store;
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";
const BOT_ACCOUNT: u128 = 7;

struct Env {
    server: TestServer,
    fake: Arc<FakeAccounts>,
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let store = Arc::new(Store::open(dir.path()).unwrap());
    fake.set_bots(vec![BotProfile {
        strategy: "heuristic".into(),
        strategy_version: "1".into(),
        account_id: Uuid::from_u128(BOT_ACCOUNT),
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
    let accounts = Accounts::new(client, ISSUER.into(), false);
    accounts.start().await;
    let probe = token(&fake, Uuid::new_v4(), false);
    for _ in 0..100 {
        if accounts.rated_available() && accounts.verify(&probe).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(accounts.bot_account(Strategy::Heuristic).is_some());
    let state = Arc::new(AppStateInner {
        lobby: Lobby::new(100)
            .with_store(Some(store))
            .with_services(Services {
                accounts: Some(accounts),
                ..Services::default()
            }),
    });
    Env {
        server: TestServer::serve(state, None).await,
        fake,
        _dir: dir,
    }
}

fn token(fake: &FakeAccounts, sub: AccountId, guest: bool) -> String {
    let now = unix_now();
    fake.issuer.issue(&AccessClaims {
        iss: ISSUER.into(),
        sub,
        sid: Uuid::new_v4(),
        aud: "pandemic".into(),
        kind: if guest {
            AccountKind::Guest
        } else {
            AccountKind::Full
        },
        name: if guest { "Guest-1" } else { "Ada" }.into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    })
}

/// A finished two-seat game, every move chosen at random.
fn finished_history(seed: u64) -> GameHistory {
    finished_game(2, seed)
}

/// A finished game with `players` seats, every move chosen at random.
fn finished_game(players: usize, seed: u64) -> GameHistory {
    let mut game = Game::new(GameConfig::new(players, Difficulty::Introductory, seed)).unwrap();
    let all = vec![true; players];
    while game.state().outcome.is_none() {
        let seat = bot::seat_to_act(game.state(), &all).unwrap();
        let ctx = BotContext {
            seat,
            strategy: Strategy::Random,
            action_idx: game.revision(),
            bot_seats: all.clone(),
        };
        let decision = bot::decide(game.state(), &ctx).unwrap();
        game.apply(seat, decision.action).unwrap();
    }
    game.history()
}

fn submission(history: &GameHistory, client_game_id: Uuid) -> Value {
    json!({
        "schema": 1,
        "client_game_id": client_game_id,
        "rules_rev": GameHistory::RULES_REV,
        "engine_build": "test",
        "started_at": "2026-01-01T00:00:00Z",
        "ended_at": "2999-01-01T00:00:00Z",
        "human_seat": 0,
        "record": {
            "history": history,
            "seats": [{ "name": "Ada", "bot": null }, { "name": "Heuristic", "bot": "heuristic" }],
        },
    })
}

impl Env {
    async fn submit(&self, bearer: Option<&str>, body: &Value) -> (u16, Value) {
        let mut req = self
            .server
            .http()
            .post(self.server.url("/history/local"))
            .json(body);
        if let Some(bearer) = bearer {
            req = req.bearer_auth(bearer);
        }
        let resp = req.send().await.unwrap();
        let status = resp.status().as_u16();
        (status, resp.json().await.unwrap_or(Value::Null))
    }

    async fn history(&self, id: Uuid) -> HistoryReport {
        for _ in 0..200 {
            if let Some(report) = self.fake.history(id) {
                return report;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("no history report for {id}");
    }

    async fn replay(&self, id: &str, bearer: Option<&str>) -> u16 {
        let mut req = self
            .server
            .http()
            .get(self.server.url(&format!("/replays/{id}")));
        if let Some(bearer) = bearer {
            req = req.bearer_auth(bearer);
        }
        req.send().await.unwrap().status().as_u16()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_game_is_stored_once_and_reported_with_its_bot() {
    let env = env().await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let history = finished_history(11);
    let game_id = Uuid::new_v4();
    let body = submission(&history, game_id);

    let (status, reply) = env.submit(Some(&bearer), &body).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["status"], "stored");
    let id = local_ref(ada, &game_id.to_string());
    assert_eq!(reply["local_ref"], id.to_string());
    assert_eq!(reply["replay_url"], format!("/replay/{id}"));

    let report = env.history(id).await;
    assert!(!report.rated);
    assert_eq!(report.pool, "pandemic:casual");
    assert_eq!(report.facets["mode"], "local");
    assert_eq!(report.facets["humans_on_device"], 1);
    assert!(report.replay.available);
    assert!(report.ended_at <= unix_now(), "ended_at is clamped");
    assert_eq!(report.seats[0].kind, HistorySeatKind::Full);
    assert_eq!(report.seats[0].account_id, Some(ada));
    assert_eq!(report.seats[1].kind, HistorySeatKind::Bot);
    assert_eq!(
        report.seats[1].account_id,
        Some(Uuid::from_u128(BOT_ACCOUNT))
    );
    assert_eq!(report.seats[1].bot.as_ref().unwrap().strategy, "heuristic");

    // Only the submitter sees the replay.
    assert_eq!(env.replay(&id.to_string(), Some(&bearer)).await, 200);
    assert_eq!(env.replay(&id.to_string(), None).await, 404);
    let other = token(&env.fake, Uuid::new_v4(), false);
    assert_eq!(env.replay(&id.to_string(), Some(&other)).await, 404);

    // Nor can anyone else share it.
    let link = env.server.url(&format!("/replays/{id}/share"));
    let req = env.server.http().post(&link).bearer_auth(&other);
    assert_eq!(req.send().await.unwrap().status(), 404);

    let (status, reply) = env.submit(Some(&bearer), &body).await;
    assert_eq!(status, 200);
    assert_eq!(reply["status"], "duplicate");
    assert_eq!(reply["local_ref"], id.to_string());

    let mut changed = body.clone();
    changed["record"]["seats"][0]["name"] = json!("Someone else");
    let (status, _) = env.submit(Some(&bearer), &changed).await;
    assert_eq!(status, 409);

    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(env.fake.history_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn guests_are_ignored_and_missing_tokens_rejected() {
    let env = env().await;
    let body = submission(&finished_history(12), Uuid::new_v4());
    let guest = token(&env.fake, Uuid::new_v4(), true);
    let (status, reply) = env.submit(Some(&guest), &body).await;
    assert_eq!((status, reply), (200, json!({ "status": "ignored" })));
    assert_eq!(env.submit(None, &body).await.0, 401);
    assert_eq!(env.submit(Some("nonsense"), &body).await.0, 401);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(env.fake.history_count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn illegal_unfinished_and_bot_submitter_games_are_refused() {
    let env = env().await;
    let bearer = token(&env.fake, Uuid::new_v4(), false);
    let history = finished_history(13);
    let invalid = json!({ "error": "invalid_record" });

    let mut unfinished = history.clone();
    unfinished.actions.truncate(unfinished.actions.len() / 2);
    let (status, reply) = env
        .submit(Some(&bearer), &submission(&unfinished, Uuid::new_v4()))
        .await;
    assert_eq!((status, reply), (422, invalid.clone()));

    let mut illegal = history.clone();
    illegal.actions.swap(0, 3);
    let (status, reply) = env
        .submit(Some(&bearer), &submission(&illegal, Uuid::new_v4()))
        .await;
    assert_eq!((status, reply), (422, invalid.clone()));

    let mut bot_submitter = submission(&history, Uuid::new_v4());
    bot_submitter["human_seat"] = json!(1);
    let (status, reply) = env.submit(Some(&bearer), &bot_submitter).await;
    assert_eq!((status, reply), (422, invalid.clone()));

    let mut future = submission(&history, Uuid::new_v4());
    future["rules_rev"] = json!(GameHistory::RULES_REV + 1);
    let (status, reply) = env.submit(Some(&bearer), &future).await;
    assert_eq!(
        (status, reply),
        (422, json!({ "error": "unsupported_rules" }))
    );

    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(env.fake.history_count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn submissions_are_rate_limited_per_account() {
    let env = env().await;
    let bearer = token(&env.fake, Uuid::new_v4(), false);
    let junk = json!({ "schema": 1 });
    for _ in 0..RATE_LIMIT {
        assert_eq!(env.submit(Some(&bearer), &junk).await.0, 422);
    }
    assert_eq!(env.submit(Some(&bearer), &junk).await.0, 429);
    let other = token(&env.fake, Uuid::new_v4(), false);
    assert_eq!(env.submit(Some(&other), &junk).await.0, 422);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_person_playing_several_roles_is_recorded() {
    let env = env().await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let history = finished_game(3, 21);
    let game_id = Uuid::new_v4();
    let mut body = submission(&history, game_id);
    body["human_seat"] = json!(1);
    body["record"]["seats"] = json!([
        { "name": "Ada", "bot": null },
        { "name": "Ada", "bot": null },
        { "name": "Heuristic", "bot": "heuristic" },
    ]);
    let (status, reply) = env.submit(Some(&bearer), &body).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["status"], "stored");
    let id = local_ref(ada, &game_id.to_string());
    let report = env.history(id).await;
    assert_eq!(report.facets["humans_on_device"], 2);
    let kinds: Vec<_> = report.seats.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        vec![
            HistorySeatKind::Anonymous,
            HistorySeatKind::Full,
            HistorySeatKind::Bot
        ]
    );
    assert_eq!(report.seats[0].account_id, None);
    assert_eq!(report.seats[0].display_name, report.seats[0].side);
    assert_eq!(report.seats[1].account_id, Some(ada));
    assert_eq!(
        report.seats[2].account_id,
        Some(Uuid::from_u128(BOT_ACCOUNT))
    );
    assert!(
        report
            .seats
            .iter()
            .all(|s| s.result == report.seats[0].result)
    );
    assert_eq!(env.replay(&id.to_string(), Some(&bearer)).await, 200);
    let other = token(&env.fake, Uuid::new_v4(), false);
    assert_eq!(env.replay(&id.to_string(), Some(&other)).await, 404);
}

/// The browser wrote everything in a submission, so none of its text may
/// reach the public copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_device_game_has_no_text_from_the_browser() {
    let env = env().await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let game_id = Uuid::new_v4();
    let mut body = submission(&finished_game(4, 21), game_id);
    body["engine_build"] = json!("EVIL build");
    body["note"] = json!("EVIL note");
    body["record"]["label"] = json!("EVIL label");
    body["record"]["seats"] = json!([
        { "name": "EVIL <b>Ann</b>", "bot": null, "bot_strategy": "EVIL" },
        { "name": "EVIL Ben", "bot": null, "account_id": "EVIL" },
        { "name": "EVIL bot", "bot": "heuristic", "note": "EVIL" },
        { "name": "Mia", "bot": "planner" },
    ]);
    body["record"]["history"]["config"]["name"] = json!("EVIL");
    for action in body["record"]["history"]["actions"].as_array_mut().unwrap() {
        action["label"] = json!("EVIL");
        action["annotation"] = json!({ "candidates": [], "note": "EVIL" });
        action["action"]["note"] = json!("EVIL");
    }
    let (status, reply) = env.submit(Some(&bearer), &body).await;
    assert_eq!(status, 200, "{reply}");
    let id = local_ref(ada, &game_id.to_string());

    let link = env.server.url(&format!("/replays/{id}/share"));
    let req = env.server.http().post(&link).bearer_auth(&bearer);
    let state: Value = req.send().await.unwrap().json().await.unwrap();
    let url = env.server.url(state["url"].as_str().unwrap());
    let shared = env.server.http().get(&url).send().await.unwrap();
    assert_eq!(shared.status(), 200);
    let text = shared.text().await.unwrap();
    for secret in [
        "EVIL",
        "LOCAL",
        "account",
        &ada.to_string(),
        &id.to_string(),
        &game_id.to_string(),
        &Uuid::from_u128(BOT_ACCOUNT).to_string(),
    ] {
        assert!(!text.contains(secret), "{secret} is in the public copy");
    }
    let copy: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(copy["revealed"], true);
    let seats = copy["header"]["seats"].as_array().unwrap();
    let names: Vec<_> = seats.iter().map(|s| &s["display_name"]).collect();
    assert_eq!(names, ["Player 1", "Player 2", "Heuristic bot", "Mia"]);
    assert_eq!(seats[2]["bot_strategy"], "heuristic");
    assert_eq!(seats[3]["bot_strategy"], "planner");

    // An unknown strategy never gets as far as being stored.
    body["client_game_id"] = json!(Uuid::new_v4());
    body["record"]["seats"][2]["bot"] = json!("EVIL");
    assert_eq!(env.submit(Some(&bearer), &body).await.0, 422);

    let req = env.server.http().delete(&link).bearer_auth(&bearer);
    assert_eq!(req.send().await.unwrap().status(), 200);
    let gone = env.server.http().get(&url).send().await.unwrap();
    assert_eq!(gone.status(), 404);
}
