//! The game server with accounts that exist only in memory, for the browser
//! tests of shared replays (`frontend/e2e/share.spec.ts`). `POST /api/test/game`
//! plays a whole game and says how to sign in.
//!
//!   cargo run -p pandemic-server --example share-server -- 3185

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::routing::post;
use axum::{Json, Router};
use game_accounts::client::unix_now;
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{AccessClaims, AccountKind, AccountsEvent};
use game_accounts::{AccountsClient, BotProfile};
use pandemic_core::bot::{self, BotContext, Strategy};
use pandemic_server::accounts::Accounts;
use pandemic_server::lobby::Lobby;
use pandemic_server::room::{Identity, Services, Timings};
use pandemic_server::store::Store;
use pandemic_server::{AppState, AppStateInner, bots, build_app, with_client_address};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";

struct Table {
    state: AppState,
    fake: Arc<FakeAccounts>,
}

#[derive(Deserialize)]
struct Asked {
    /// Return to the lobby after the first moves, before anyone can lose.
    #[serde(default)]
    early: bool,
}

/// Robin with an account, Benedict without one, and a bot.
async fn finished_game(State(table): State<Arc<Table>>, Query(asked): Query<Asked>) -> Json<Value> {
    let now = unix_now();
    let robin = Uuid::new_v4();
    let token = table.fake.issuer.issue(&AccessClaims {
        iss: ISSUER.into(),
        sub: robin,
        sid: Uuid::new_v4(),
        aud: "pandemic".into(),
        kind: AccountKind::Full,
        name: "Robin".into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    });
    let lobby = &table.state.lobby;
    let identity = Identity {
        account_id: robin,
        guest: false,
    };
    let (code, host, _) = lobby
        .create_room_as("Robin", Some(identity), false)
        .unwrap();
    let (guest, _) = lobby.join_room_as(&code, "Benedict", None).await.unwrap();
    let shared = lobby.get_room(&code).unwrap();
    let id = {
        let mut room = shared.lock().await;
        room.add_bot(host.as_str(), None, None).unwrap();
        room.start_game(host.as_str()).unwrap();
        room.game_id.clone()
    };
    loop {
        let mut room = shared.lock().await;
        let game = room.game.as_ref().unwrap();
        if game.state().outcome.is_some() {
            break;
        }
        if asked.early && game.revision() > 0 {
            room.return_to_lobby(host.as_str()).unwrap();
            break;
        }
        let people = [true, true, false];
        if let Some(seat) = bot::seat_to_act(game.state(), &people) {
            let ctx = BotContext {
                seat,
                strategy: Strategy::Random,
                action_idx: game.revision(),
                bot_seats: vec![false; 3],
            };
            let action = bot::decide(game.state(), &ctx).unwrap().action;
            let rev = room.rev().unwrap();
            let token = [&host, &guest][seat].as_str();
            room.apply_action(token, rev, action).unwrap();
        }
        bots::kick(&shared, &mut room);
        drop(room);
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Json(json!({ "id": id, "code": code, "account": robin, "token": token }))
}

/// What a deleted account looks like to a game.
async fn suspend(State(table): State<Arc<Table>>, Path(account_id): Path<Uuid>) {
    table.fake.publish(AccountsEvent::Suspended { account_id });
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::args().nth(1).unwrap().parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(dir.path()).unwrap());
    let fake = Arc::new(FakeAccounts::default());
    fake.set_bots(vec![BotProfile {
        strategy: "heuristic".into(),
        strategy_version: "1".into(),
        account_id: Uuid::new_v4(),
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

    let timings = Timings {
        bot_delay: Duration::ZERO,
        ..Timings::default()
    };
    let services = Services {
        accounts: Some(accounts),
        ..Services::default()
    };
    let state: AppState = Arc::new(AppStateInner {
        lobby: Lobby::with_timings(1000, timings)
            .with_store(Some(store))
            .with_services(services),
    });
    let table = Arc::new(Table {
        state: state.clone(),
        fake,
    });
    let test = Router::new()
        .route("/api/test/game", post(finished_game))
        .route("/api/test/suspend/{account}", post(suspend))
        .with_state(table);
    let app = build_app(state, None).merge(test);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap();
    axum::serve(listener, with_client_address(app))
        .await
        .unwrap();
}
