//! Saves and accounts' own transactions share one database file, and may have
//! one worker thread between them, as in a small container.

mod common;

use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::TestServer;
use game_accounts::client::unix_now;
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{AccessClaims, AccountKind};
use game_accounts::{AccountsClient, MatchRef};
use pandemic_core::bot::{self, BotContext, Strategy};
use pandemic_core::{Difficulty, Game, GameConfig, GameHistory, PlayerAction};
use pandemic_server::accounts::Accounts;
use pandemic_server::lobby::Lobby;
use pandemic_server::messages::ServerMessage;
use pandemic_server::room::{Identity, Services, SharedRoom};
use pandemic_server::store::{Store, status};
use pandemic_server::{AppStateInner, resume_games};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";
/// How long accounts holds the database.
const HELD: Duration = Duration::from_millis(400);
/// SQLite gives up on a busy database after five seconds.
const PROMPT: Duration = Duration::from_secs(3);

struct Env {
    server: TestServer,
    store: Arc<Store>,
    accounts: Arc<Accounts>,
    account: Uuid,
    bearer: String,
}

async fn env_on(dir: &Path) -> Env {
    let fake = Arc::new(FakeAccounts::default());
    let store = Arc::new(Store::open(dir).unwrap());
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
    let (now, account) = (unix_now(), Uuid::new_v4());
    let bearer = fake.issuer.issue(&AccessClaims {
        iss: ISSUER.into(),
        sub: account,
        sid: Uuid::new_v4(),
        aud: "pandemic".into(),
        kind: AccountKind::Full,
        name: "Ada".into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    });
    for _ in 0..100 {
        if accounts.verify(&bearer).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let state = Arc::new(AppStateInner {
        lobby: Lobby::new(100)
            .with_store(Some(store.clone()))
            .with_services(Services {
                accounts: Some(accounts.clone()),
                ..Services::default()
            }),
    });
    resume_games(&state).await;
    Env {
        server: TestServer::serve(state, None).await,
        store,
        accounts,
        account,
        bearer,
    }
}

struct Table {
    code: String,
    room: SharedRoom,
    tokens: [String; 2],
}

/// The next move of a game between two people, chosen at random.
fn next_move(game: &Game) -> (usize, PlayerAction) {
    let seat = bot::seat_to_act(game.state(), &[true; 2]).unwrap();
    let ctx = BotContext {
        seat,
        strategy: Strategy::Random,
        action_idx: game.revision(),
        bot_seats: vec![false; 2],
    };
    (seat, bot::decide(game.state(), &ctx).unwrap().action)
}

impl Table {
    async fn play(&self) {
        let mut room = self.room.lock().await;
        let (seat, action) = next_move(room.game.as_ref().unwrap());
        let rev = room.rev().unwrap();
        room.apply_action(&self.tokens[seat], rev, action).unwrap();
    }

    async fn id(&self) -> MatchRef {
        let room = self.room.lock().await;
        room.game_id.as_ref().unwrap().parse().unwrap()
    }

    async fn hash(&self) -> String {
        self.room.lock().await.game.as_ref().unwrap().state_hash()
    }
}

impl Env {
    /// Ada and someone without an account, in the lobby.
    async fn table(&self) -> Table {
        let lobby = &self.server.state.lobby;
        let ada = Identity {
            account_id: self.account,
            guest: false,
        };
        let (code, host, _) = lobby.create_room_as("Ada", Some(ada), false).unwrap();
        let (guest, _) = lobby.join_room(&code, "Ben").await.unwrap();
        Table {
            room: lobby.get_room(&code).unwrap(),
            code,
            tokens: [host.to_string(), guest.to_string()],
        }
    }

    async fn game(&self) -> Arc<Table> {
        let table = self.table().await;
        let host = &table.tokens[0];
        table.room.lock().await.start_game(host).unwrap();
        Arc::new(table)
    }

    /// Holds the database's write lock for a while, as a report being
    /// delivered does, on the runtime's worker. Returns once it is held.
    async fn hold_database(&self) -> JoinHandle<()> {
        let store = self.store.accounts_store();
        let (held, wait) = oneshot::channel();
        let task = tokio::spawn(async move {
            let mut tx = store.begin().await.unwrap();
            held.send(()).unwrap();
            tokio::time::sleep(HELD).await;
            tx.cache_put("test", &1).await.unwrap();
            tx.commit().await.unwrap();
        });
        wait.await.unwrap();
        task
    }

    /// Runs `work` on the worker while accounts holds the database.
    async fn meanwhile<T: Send + 'static>(
        &self,
        what: &str,
        work: impl Future<Output = T> + Send + 'static,
    ) -> T {
        let report = self.hold_database().await;
        let started = Instant::now();
        let done = tokio::spawn(work).await.unwrap();
        report.await.unwrap();
        let took = started.elapsed();
        assert!(took < PROMPT, "{what}: the server stood still for {took:?}");
        done
    }

    async fn logged(&self, id: MatchRef) -> usize {
        // Straight from the file: reading does not wait for a writer.
        self.store.accounts_store().actions(id).await.unwrap().len()
    }

    async fn ask(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let url = self.server.url(path);
        let http = self.server.http();
        let mut req = http.request(method.parse().unwrap(), url);
        req = req.bearer_auth(&self.bearer);
        if let Some(body) = body {
            req = req.json(&body);
        }
        let res = req.send().await.unwrap();
        let status = res.status().as_u16();
        (status, res.json().await.unwrap_or(Value::Null))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_move_waits_for_the_database_without_stopping_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let table = env.game().await;
    table.play().await;
    let id = table.id().await;
    let before = env.logged(id).await;
    let (tx, mut heard) = mpsc::unbounded_channel();
    table.room.lock().await.attach(&table.tokens[1], tx);
    while heard.try_recv().is_ok() {}

    let report = env.hold_database().await;
    let started = Instant::now();
    let moving = tokio::spawn({
        let table = table.clone();
        async move { table.play().await }
    });
    let path = format!("/rooms/{}", table.code);
    let later = |ms| tokio::time::sleep(Duration::from_millis(ms));
    tokio::join!(
        async { moving.await.unwrap() },
        // These wait for the room that is saving, or need only the worker.
        async {
            later(50).await;
            assert_eq!(env.ask("GET", &path, None).await.0, 200);
        },
        async {
            later(50).await;
            let name = json!({ "player_name": "Cat" });
            assert_eq!(env.ask("POST", "/rooms", Some(name)).await.0, 200);
            assert!(started.elapsed() < HELD, "a new room waited for the save");
        },
        async {
            later(100).await;
            assert_eq!(env.logged(id).await, before);
            assert!(heard.try_recv().is_err(), "heard of an unsaved move");
        },
    );
    report.await.unwrap();
    let took = started.elapsed();
    assert!(took < PROMPT, "the server stood still for {took:?}");
    let news = heard.try_recv().unwrap();
    assert!(matches!(news, ServerMessage::ActionApplied { .. }));
    assert_eq!(env.logged(id).await, before + 1);

    // The moves are stored in order: a restart replays them.
    for _ in 0..4 {
        table.play().await;
    }
    assert_eq!(env.logged(id).await, before + 5);
    let hash = table.hash().await;
    env.accounts.shutdown().await;
    drop(env.server);
    let env = env_on(dir.path()).await;
    let room = env.server.state.lobby.get_room(&table.code).unwrap();
    assert_eq!(room.lock().await.game.as_ref().unwrap().state_hash(), hash);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_game_starts_changes_seats_and_ends_while_accounts_writes() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let table = Arc::new(env.table().await);
    let t = table.clone();
    env.meanwhile("start", async move {
        t.room.lock().await.start_game(&t.tokens[0]).unwrap();
    })
    .await;
    let id = table.id().await;

    let t = table.clone();
    env.meanwhile("seats", async move {
        t.room.lock().await.hand_to_bot(&t.tokens[0], 1).unwrap();
        // Ben takes the seat back.
        let (tx, _) = mpsc::unbounded_channel();
        t.room.lock().await.attach(&t.tokens[1], tx).unwrap();
    })
    .await;

    // The last move also stores the replay and the history report.
    loop {
        let last = {
            let room = table.room.lock().await;
            let mut game = room.game.clone().unwrap();
            let (seat, action) = next_move(&game);
            game.apply(seat, action).unwrap();
            game.state().outcome.is_some()
        };
        if last {
            break;
        }
        table.play().await;
    }
    let t = table.clone();
    env.meanwhile("last move", async move { t.play().await })
        .await;
    let status_of = |id: MatchRef| env.store.status(&id.to_string()).unwrap().unwrap();
    assert_eq!(status_of(id), status::FINISHED);

    // Reading and sharing that replay.
    let report = env.hold_database().await;
    let started = Instant::now();
    let replay = format!("/replays/{id}");
    assert_eq!(env.ask("GET", &replay, None).await.0, 200);
    report.await.unwrap();
    let report = env.hold_database().await;
    let share = format!("{replay}/share");
    let (code, link) = env.ask("POST", &share, None).await;
    assert_eq!(code, 200);
    let url = link["url"].as_str().unwrap();
    assert_eq!(env.ask("GET", url, None).await.0, 200);
    report.await.unwrap();
    assert!(started.elapsed() < PROMPT, "replay");

    // A game ended early.
    let early = env.game().await;
    early.play().await;
    let id = early.id().await;
    env.meanwhile("ended early", async move {
        let mut room = early.room.lock().await;
        room.return_to_lobby(&early.tokens[0]).unwrap();
    })
    .await;
    assert_eq!(status_of(id), status::ABANDONED);
    assert!(env.store.replay(&id.to_string()).unwrap().is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_game_from_a_browser_is_stored_while_accounts_writes() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let mut game = Game::new(GameConfig::new(2, Difficulty::Introductory, 11)).unwrap();
    while game.state().outcome.is_none() {
        let (seat, action) = next_move(&game);
        game.apply(seat, action).unwrap();
    }
    let body = json!({
        "schema": 1,
        "client_game_id": Uuid::new_v4(),
        "rules_rev": GameHistory::RULES_REV,
        "engine_build": "test",
        "started_at": "2026-01-01T00:00:00Z",
        "ended_at": "2026-01-01T01:00:00Z",
        "human_seat": 0,
        "record": {
            "history": game.history(),
            "seats": [{ "name": "Ada" }, { "name": "Mia", "bot": "heuristic" }],
        },
    });
    let report = env.hold_database().await;
    let started = Instant::now();
    let (status, reply) = env.ask("POST", "/history/local", Some(body)).await;
    report.await.unwrap();
    assert_eq!((status, &reply["status"]), (200, &json!("stored")));
    assert!(started.elapsed() < PROMPT);
}

/// The cleanup closes an abandoned game, which is a save, while others use
/// the list of rooms.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn closing_an_abandoned_room_leaves_the_list_of_rooms_free() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let table = env.game().await;
    table.play().await;
    let id = table.id().await;
    let (state, code) = (env.server.state.clone(), table.code.clone());
    env.meanwhile("cleanup", async move {
        let cleaner = state.clone();
        let cleanup = tokio::spawn(async move {
            let now = Duration::ZERO;
            cleaner.lobby.cleanup_stale_rooms(now, now);
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        // What adding a room takes: the lock on its part of the list.
        let started = Instant::now();
        drop(state.lobby.rooms.entry(code));
        assert!(started.elapsed() < HELD / 2, "the list was locked");
        cleanup.await.unwrap();
    })
    .await;
    assert!(env.server.state.lobby.get_room(&table.code).is_none());
    let stored = env.store.status(&id.to_string()).unwrap();
    assert_eq!(stored.as_deref(), Some(status::ABANDONED));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_shutdown_lets_a_move_finish() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_on(dir.path()).await;
    let table = env.game().await;
    table.play().await;
    let id = table.id().await;
    let before = env.logged(id).await;
    let (state, accounts) = (env.server.state.clone(), env.accounts.clone());
    let t = table.clone();
    env.meanwhile("shutdown", async move {
        let moving = tokio::spawn(async move { t.play().await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        state.lobby.begin_shutdown();
        accounts.shutdown().await;
        moving.await.unwrap();
    })
    .await;
    assert_eq!(env.logged(id).await, before + 1);
    let hash = table.hash().await;
    drop(env.server);
    let env = env_on(dir.path()).await;
    let room = env.server.state.lobby.get_room(&table.code).unwrap();
    assert_eq!(room.lock().await.game.as_ref().unwrap().state_hash(), hash);
}
