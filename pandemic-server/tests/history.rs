//! Game history reports to the shared accounts service and the replay deep
//! link's access rules, against the in-process fake accounts service.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::TestServer;
use game_accounts::client::unix_now;
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{AccessClaims, AccountKind};
use game_accounts::{
    AccountId, AccountsClient, BotProfile, HistoryEnd, HistoryReport, HistorySeatKind, ScoreOrder,
    SeatEnd, SeatResult,
};
use pandemic_core::bot::{self, BotContext, Strategy};
use pandemic_core::{Outcome, PlayerId};
use pandemic_server::accounts::Accounts;
use pandemic_server::lobby::Lobby;
use pandemic_server::quiesce::Quiesce;
use pandemic_server::room::{Services, Timings};
use pandemic_server::store::Store;
use pandemic_server::{AppStateInner, bots, resume_games};
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";
const BOT_ACCOUNT: u128 = 7;

struct Env {
    server: TestServer,
    fake: Arc<FakeAccounts>,
    accounts: Arc<Accounts>,
    store: Arc<Store>,
}

async fn env_on(dir: &Path) -> Env {
    let fake = Arc::new(FakeAccounts::default());
    let store = Arc::new(Store::open(dir).unwrap());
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
    let quiesce = Arc::new(Quiesce::default());
    store.set_gate(quiesce.clone());
    let state = Arc::new(AppStateInner {
        lobby: Lobby::with_timings(
            100,
            Timings {
                bot_delay: Duration::ZERO,
                ..Timings::default()
            },
        )
        .with_store(Some(store.clone()))
        .with_services(Services {
            accounts: Some(accounts.clone()),
            quiesce: quiesce.clone(),
            ..Services::default()
        }),
    });
    resume_games(&state).await;
    Env {
        server: TestServer::serve(state, None).await,
        fake,
        accounts,
        store,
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

impl Env {
    /// Create a room, signed in with `bearer` when given; returns
    /// `(code, room token)`.
    async fn create(&self, bearer: Option<&str>) -> (String, String) {
        let mut req = self
            .server
            .http()
            .post(self.server.url("/rooms"))
            .json(&json!({ "player_name": "Host" }));
        if let Some(bearer) = bearer {
            req = req.bearer_auth(bearer);
        }
        let body: Value = req.send().await.unwrap().json().await.unwrap();
        let code = body["room_code"].as_str().unwrap().to_string();
        let token = self.server.room_token(&code, 0).await;
        (code, token)
    }

    async fn join(&self, code: &str, name: &str, bearer: Option<&str>) -> String {
        let mut req = self
            .server
            .http()
            .post(self.server.url(&format!("/rooms/{code}/join")))
            .json(&json!({ "player_name": name }));
        if let Some(bearer) = bearer {
            req = req.bearer_auth(bearer);
        }
        let body: Value = req.send().await.unwrap().json().await.unwrap();
        let slot = body["player_index"].as_u64().unwrap() as usize;
        self.server.room_token(code, slot).await
    }

    async fn start(&self, code: &str, host: &str) -> Uuid {
        let room = self.server.state.lobby.get_room(code).unwrap();
        let mut room = room.lock().await;
        room.start_game(host).unwrap();
        room.game_id.clone().unwrap().parse().unwrap()
    }

    /// One legal move by a person, if a person is to act.
    async fn human_move(&self, code: &str, tokens: &[Option<&str>]) -> bool {
        let shared = self.server.state.lobby.get_room(code).unwrap();
        let mut room = shared.lock().await;
        let game = room.game.as_ref().unwrap();
        if game.state().outcome.is_some() {
            return false;
        }
        let humans: Vec<bool> = tokens.iter().map(Option::is_some).collect();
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
            room.apply_action(tokens[seat].unwrap(), rev, decision.action)
                .unwrap();
        }
        bots::kick(&shared, &mut room);
        true
    }

    /// Play people's seats randomly (bots play their own) until the game ends.
    async fn play_out(&self, code: &str, tokens: &[Option<&str>]) -> Outcome {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
        while self.human_move(code, tokens).await {
            assert!(tokio::time::Instant::now() < deadline, "game did not end");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let room = self.server.state.lobby.get_room(code).unwrap();
        let room = room.lock().await;
        room.game.as_ref().unwrap().state().outcome.unwrap()
    }

    /// Make one move per person until someone has moved.
    async fn first_human_move(&self, code: &str, tokens: &[Option<&str>]) {
        for _ in 0..200 {
            let room = self.server.state.lobby.get_room(code).unwrap();
            if room.lock().await.game.as_ref().unwrap().revision() > 0 {
                return;
            }
            self.human_move(code, tokens).await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("nobody moved");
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

    async fn replay(&self, id: Uuid, bearer: Option<&str>) -> reqwest::StatusCode {
        let mut req = self
            .server
            .http()
            .get(self.server.url(&format!("/replays/{id}")));
        if let Some(bearer) = bearer {
            req = req.bearer_auth(bearer);
        }
        req.send().await.unwrap().status()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_casual_game_reports_the_team_result_for_every_kind_of_seat() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let (code, host) = env.create(Some(&bearer)).await;
    let anon = env.join(&code, "Anon", None).await;
    {
        let room = env.server.state.lobby.get_room(&code).unwrap();
        room.lock()
            .await
            .add_bot(&host, None, Some("heuristic"))
            .unwrap();
    }
    let id = env.start(&code, &host).await;
    // Live games are never served.
    assert_eq!(env.replay(id, Some(&bearer)).await, 404);

    let outcome = env.play_out(&code, &[Some(&host), Some(&anon), None]).await;
    let report = env.history(id).await;
    assert!(!report.rated);
    assert_eq!(report.end, HistoryEnd::Completed);
    assert_eq!(report.pool, "pandemic:casual");
    assert_eq!(report.score_order, Some(ScoreOrder::Desc));
    assert!(report.moves > 0);
    assert!(report.replay.available);
    assert_eq!(report.facets["difficulty"], "standard");
    assert_eq!(report.facets["players"], 3);
    let team = match outcome {
        Outcome::Won => {
            assert_eq!(report.facets["outcome"], "won");
            SeatResult::Win
        }
        Outcome::Lost { .. } => {
            assert_eq!(report.facets["outcome"], "lost");
            let reason = report.facets["loss_reason"].as_str().unwrap();
            assert!(["outbreaks", "cubes", "player_deck"].contains(&reason));
            assert_eq!(report.metadata["loss_reason"], reason);
            SeatResult::Loss
        }
    };
    let kinds: Vec<_> = report.seats.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        vec![
            HistorySeatKind::Full,
            HistorySeatKind::Anonymous,
            HistorySeatKind::Bot
        ]
    );
    assert_eq!(report.seats[0].account_id, Some(ada));
    assert_eq!(report.seats[1].account_id, None);
    assert_eq!(
        report.seats[2].account_id,
        Some(Uuid::from_u128(BOT_ACCOUNT))
    );
    assert_eq!(report.seats[2].bot.as_ref().unwrap().strategy, "heuristic");
    assert_eq!(
        report.seats[2].display_name.as_deref(),
        Some("Heuristic-PA")
    );
    for seat in &report.seats {
        assert_eq!(seat.result, team);
        assert_eq!(seat.end, SeatEnd::Completed);
        assert_eq!(seat.place, None);
        assert!(seat.side.is_some());
        let cures = seat.scores["cures"];
        assert_eq!(seat.score, Some(cures));
        for key in [
            "outbreaks",
            "player_cards_left",
            "epidemics",
            "infection_rate",
        ] {
            assert!(seat.scores.contains_key(key), "{key}");
        }
    }
    assert_eq!(env.fake.history_count(), 1);

    // Ada sees the replay; another account and logged-out callers get 404,
    // and the room says so, so that nobody else is offered it.
    let lobby = env.server.state.lobby.get_room(&code).unwrap();
    assert!(lobby.lock().await.lobby_state().replay_accounts_only);
    assert_eq!(env.replay(id, Some(&bearer)).await, 200);
    assert_eq!(env.replay(id, None).await, 404);
    let other = token(&env.fake, Uuid::new_v4(), false);
    assert_eq!(env.replay(id, Some(&other)).await, 404);
    drop(env.accounts);
}

#[tokio::test(flavor = "multi_thread")]
async fn returning_to_the_lobby_mid_game_is_a_team_forfeit_with_a_partial_replay() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let (code, host) = env.create(Some(&bearer)).await;
    let anon = env.join(&code, "Anon", None).await;
    let id = env.start(&code, &host).await;
    env.first_human_move(&code, &[Some(&host), Some(&anon)])
        .await;
    {
        let room = env.server.state.lobby.get_room(&code).unwrap();
        room.lock().await.return_to_lobby(&host).unwrap();
    }
    let report = env.history(id).await;
    assert_eq!(report.end, HistoryEnd::Completed);
    assert_eq!(report.facets["outcome"], "lost");
    for seat in &report.seats {
        assert_eq!(seat.result, SeatResult::Loss);
        assert_eq!(seat.end, SeatEnd::Forfeit);
    }
    assert!(report.replay.available, "forfeited games keep a replay");
    assert_eq!(env.replay(id, Some(&bearer)).await, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn guest_and_anonymous_games_are_not_reported_and_stay_open() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let guest_id = Uuid::new_v4();
    let guest = token(&env.fake, guest_id, true);
    let (code, host) = env.create(Some(&guest)).await;
    let anon = env.join(&code, "Anon", None).await;
    let id = env.start(&code, &host).await;
    env.play_out(&code, &[Some(&host), Some(&anon)]).await;

    // A guest seat is still a seated account: only that guest sees the replay.
    assert_eq!(env.replay(id, None).await, 404);
    assert_eq!(env.replay(id, Some(&guest)).await, 200);

    let (code, host) = env.create(None).await;
    let anon = env.join(&code, "Anon", None).await;
    let open_id = env.start(&code, &host).await;
    env.play_out(&code, &[Some(&host), Some(&anon)]).await;
    assert_eq!(
        env.replay(open_id, None).await,
        200,
        "all-anonymous is open"
    );
    let lobby = env.server.state.lobby.get_room(&code).unwrap();
    assert!(!lobby.lock().await.lobby_state().replay_accounts_only);

    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(env.fake.history_count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_without_a_human_move_is_not_reported() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let bearer = token(&env.fake, Uuid::new_v4(), false);
    let (code, host) = env.create(Some(&bearer)).await;
    env.join(&code, "Anon", None).await;
    let id = env.start(&code, &host).await;
    {
        let room = env.server.state.lobby.get_room(&code).unwrap();
        room.lock().await.return_to_lobby(&host).unwrap();
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(env.fake.history(id).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rolled_back_transaction_stages_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let (code, host) = env.create(Some(&bearer)).await;
    let anon = env.join(&code, "Anon", None).await;
    let id = env.start(&code, &host).await;
    env.play_out(&code, &[Some(&host), Some(&anon)]).await;
    let mut report = env.history(id).await;

    // The same report for another game, staged in a transaction that is
    // dropped instead of committed, is never stored or delivered.
    let other = Uuid::new_v4();
    report.moves += 1;
    let store = env.store.accounts_store();
    {
        let mut tx = store.begin().await.unwrap();
        let _ = env
            .accounts
            .client
            .report_history(&mut tx, other, &report)
            .await
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(store.history_report(other).await.unwrap().is_none());
    assert!(env.fake.history(other).is_none());
    assert_eq!(env.fake.history_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unrecoverable_game_is_reported_abandoned_without_a_result() {
    let dir = tempfile::tempdir().unwrap();
    let id = {
        let env = env_on(dir.path()).await;
        let bearer = token(&env.fake, Uuid::new_v4(), false);
        let (code, host) = env.create(Some(&bearer)).await;
        let anon = env.join(&code, "Anon", None).await;
        let id = env.start(&code, &host).await;
        env.first_human_move(&code, &[Some(&host), Some(&anon)])
            .await;
        env.store.barrier().await;
        // Corrupt the logged state so the game cannot be resumed.
        sqlx::query("UPDATE game_actions SET body = json_set(body, '$.state_hash', 'bad')")
            .execute(env.store.accounts_store().pool())
            .await
            .unwrap();
        env.accounts.shutdown().await;
        id
    };
    let env = env_on(dir.path()).await;
    let report = env.history(id).await;
    assert_eq!(report.end, HistoryEnd::Abandoned);
    assert!(!report.replay.available);
    for seat in &report.seats {
        assert_eq!(seat.result, SeatResult::None);
        assert_eq!(seat.end, SeatEnd::Abandoned);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreadable_bundle_still_checks_the_seated_accounts() {
    use base64::Engine;
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let ada = Uuid::new_v4();
    let bearer = token(&env.fake, ada, false);
    let (code, host) = env.create(Some(&bearer)).await;
    let anon = env.join(&code, "Anon", None).await;
    let id = env.start(&code, &host).await;
    env.play_out(&code, &[Some(&host), Some(&anon)]).await;
    env.store.barrier().await;
    // The bundle no longer parses, so its seat list cannot be read.
    let garbage = base64::engine::general_purpose::STANDARD
        .encode(zstd::encode_all(&b"not json"[..], 3).unwrap());
    sqlx::query("UPDATE game_replays SET body = json_set(body, '$.bundle', ?)")
        .bind(garbage)
        .execute(env.store.accounts_store().pool())
        .await
        .unwrap();
    assert_eq!(env.replay(id, Some(&bearer)).await, 200);
    assert_eq!(env.replay(id, None).await, 404);
    let other = token(&env.fake, Uuid::new_v4(), false);
    assert_eq!(env.replay(id, Some(&other)).await, 404);
}
