//! Durable game log (design doc §8.4) in `STATE_DIR/game.db`, kept in the
//! shared `game-accounts` schema so the accounts ledger can be staged in the
//! same transaction as the game write it belongs to (§8.2).
//!
//! Every accepted action is committed here before it is broadcast, so a
//! restarted server can rebuild each live game with `Game::replay` and check
//! the result against the logged `state_hash`. A finished game's replay bundle
//! (and, for rated games, its result) is written in the same transaction as
//! its final action.
//!
//! Rooms call this from inside their lock, synchronously. All database work
//! runs on one dedicated thread, one job at a time, which also makes
//! [`Store::barrier`] wait for every commit already queued (§8.5 quiesce).

use std::future::Future;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use game_accounts::{
    AbandonReason, GameRoom, HistoryReport, LoggedAction, MatchRef, MatchResult, OpenMatch,
    RecordError, ReplayBundle, ReplayRef, Seat,
};
use pandemic_core::bot::Annotation;
use pandemic_core::replay::REPLAY_FORMAT;
use pandemic_core::{GameConfig, PlayerAction, PlayerId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;
use tokio::runtime::{Handle, RuntimeFlavor};
use tokio::sync::{mpsc, oneshot};
use tokio::task::block_in_place;
use uuid::Uuid;

use crate::quiesce::Quiesce;

/// Status values of a stored room, as the shared schema spells them.
pub mod status {
    pub const LIVE: &str = "active";
    pub const FINISHED: &str = "finished";
    pub const ABANDONED: &str = "abandoned";
    /// Replay failed or did not reproduce the logged hash; never resumed.
    pub const BROKEN: &str = "unrecoverable";
}

/// Room code of every stored browser-played game.
pub const LOCAL_ROOM_CODE: &str = "LOCAL";

/// Identifies this server build in stored rooms and replays.
pub const ENGINE_BUILD: &str = concat!("pandemic-server/", env!("CARGO_PKG_VERSION"));

#[derive(Debug)]
pub struct StoreError(pub String);

const PAUSED: &str = "the server is quiesced for an update";

impl StoreError {
    /// The write reached the database thread while a quiesce was active.
    pub fn is_paused(&self) -> bool {
        self.0 == PAUSED
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

impl From<RecordError> for StoreError {
    fn from(e: RecordError) -> Self {
        Self(e.to_string())
    }
}

impl From<sqlx::Error> for StoreError {
    fn from(e: sqlx::Error) -> Self {
        Self(e.to_string())
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        Self(e.to_string())
    }
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        Self(e.to_string())
    }
}

pub struct LoggedRow {
    pub actor: PlayerId,
    pub action: PlayerAction,
    pub annotation: Option<Annotation>,
    pub state_hash: String,
}

/// One live game as it was last committed.
pub struct StoredGame {
    pub game_id: String,
    /// One of [`status`].
    pub status: String,
    pub room_code: String,
    pub rev_base: u64,
    pub rules_rev: u32,
    pub config: GameConfig,
    /// The room's [`crate::room::RoomSnapshot`] as JSON.
    pub room: String,
    pub rated: bool,
    pub created_at: i64,
    pub actions: Vec<LoggedRow>,
}

/// The finishing write: the replay bundle stored with the last action, and
/// the rated result staged with it.
pub struct Finish {
    pub local_ref: String,
    pub bundle_json: Vec<u8>,
    pub result: Option<MatchResult>,
    /// The history report, staged with the bundle's replay reference.
    pub history: Option<HistoryReport>,
}

/// What a new game writes besides its room row.
pub struct NewGame<'a> {
    pub game_id: &'a str,
    pub room_code: &'a str,
    pub rev_base: u64,
    pub rules_rev: u32,
    pub config: &'a GameConfig,
    pub room: &'a str,
    pub seats: Vec<Seat>,
    pub rated: bool,
    /// Staged in the same transaction for rated games.
    pub open: Option<OpenMatch>,
}

/// The game-specific part of a stored room (`GameRoom::config`).
#[derive(Serialize, Deserialize)]
struct RoomBody {
    config: GameConfig,
    rev_base: u64,
    room: String,
    created_at: i64,
    #[serde(default)]
    rated: bool,
    /// SHA-256 of a browser-played game's submission, for idempotency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    submission: Option<String>,
}

/// A verified browser-played game, ready to store (`POST /api/history/local`).
pub struct LocalGame {
    pub local_ref: MatchRef,
    pub submission: String,
    pub config: GameConfig,
    /// The [`crate::room::RoomSnapshot`] JSON naming the submitter's seat.
    pub room: String,
    pub seats: Vec<Seat>,
    pub created_at: i64,
    pub ended_at: i64,
    /// `(actor, action, state hash after it)`, in order.
    pub actions: Vec<(PlayerId, PlayerAction, String)>,
    pub bundle_json: Vec<u8>,
    pub history: HistoryReport,
}

/// What storing a browser-played game did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalStored {
    Stored,
    /// The same submission was stored before.
    Duplicate,
    /// A different submission already holds this reference.
    Conflict,
}

/// The game-specific part of a logged action (`LoggedAction::action`).
#[derive(Serialize, Deserialize)]
struct ActionBody {
    actor: PlayerId,
    action: PlayerAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    annotation: Option<Annotation>,
}

type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;
type Job = Box<dyn FnOnce(game_accounts::Store) -> BoxFuture + Send>;

pub struct Store {
    jobs: mpsc::UnboundedSender<Job>,
    inner: game_accounts::Store,
    /// Checked on the database thread right before a game write, so no write
    /// queued behind [`Store::barrier`] can commit while quiesced.
    gate: OnceLock<Arc<Quiesce>>,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn check_gate(gate: &Option<Arc<Quiesce>>) -> Result<(), StoreError> {
    if gate.as_ref().is_some_and(|q| q.active()) {
        return Err(StoreError(PAUSED.into()));
    }
    Ok(())
}

fn parse_ref(game_id: &str) -> Result<MatchRef, StoreError> {
    Uuid::parse_str(game_id).map_err(|_| StoreError(format!("bad game id {game_id:?}")))
}

/// Runs `wait` on this thread after handing the runtime's other tasks to
/// another one. The accounts client writes to the same file from the main
/// runtime, in transactions that need a worker between their statements: if
/// every worker waited for the database, they could never finish.
///
/// There is no `await` here, so a room stays locked while it saves. A
/// current-thread runtime, which only tests use, has no thread to hand over to.
fn blocking<T>(wait: impl FnOnce() -> T) -> T {
    match Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(RuntimeFlavor::MultiThread) => block_in_place(wait),
        _ => wait(),
    }
}

impl Store {
    /// Open (creating if needed) `dir/game.db`, migrating a log written by an
    /// older build of this server.
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("game.db");
        // `sqlite:PATH`, not `sqlite://PATH`, which reads a Windows drive
        // letter as a URL host.
        let url = format!(
            "sqlite:{}?mode=rwc",
            path.display().to_string().replace('\\', "/")
        );
        let (jobs, mut rx) = mpsc::unbounded_channel::<Job>();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("game-db".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(StoreError::from(e)));
                        return;
                    }
                };
                rt.block_on(async move {
                    let opened = async {
                        migrate_legacy_schema(&url).await?;
                        let store = game_accounts::Store::connect(&url).await?;
                        copy_legacy_rows(&store).await?;
                        Ok::<_, StoreError>(store)
                    }
                    .await;
                    let store = match opened {
                        Ok(store) => {
                            let _ = ready_tx.send(Ok(store.clone()));
                            store
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                            return;
                        }
                    };
                    while let Some(job) = rx.recv().await {
                        job(store.clone()).await;
                    }
                });
            })?;
        let inner = ready_rx
            .recv()
            .map_err(|_| StoreError("the database thread stopped".into()))??;
        Ok(Self {
            jobs,
            inner,
            gate: OnceLock::new(),
        })
    }

    /// Refuse game writes while `quiesce` is active.
    pub fn set_gate(&self, quiesce: Arc<Quiesce>) {
        let _ = self.gate.set(quiesce);
    }

    fn gate(&self) -> Option<Arc<Quiesce>> {
        self.gate.get().cloned()
    }

    /// The shared store, for the accounts client (which runs its own tasks).
    pub fn accounts_store(&self) -> game_accounts::Store {
        self.inner.clone()
    }

    /// Run `f` on the database thread and wait for its result.
    fn run<T, F, Fut>(&self, f: F) -> Result<T, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(game_accounts::Store) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, StoreError>> + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let job: Job = Box::new(move |store| {
            Box::pin(async move {
                let _ = tx.send(f(store).await);
            })
        });
        self.jobs
            .send(job)
            .map_err(|_| StoreError("the database thread stopped".into()))?;
        blocking(|| rx.recv()).map_err(|_| StoreError("the database thread stopped".into()))?
    }

    /// Resolves once every write queued before it has committed.
    pub async fn barrier(&self) {
        let (tx, rx) = oneshot::channel();
        let job: Job = Box::new(move |_| {
            Box::pin(async move {
                let _ = tx.send(());
            })
        });
        if self.jobs.send(job).is_ok() {
            let _ = rx.await;
        }
    }

    pub fn start_game(&self, game: NewGame<'_>) -> Result<(), StoreError> {
        let local_ref = parse_ref(game.game_id)?;
        let t = now();
        let room = GameRoom {
            local_ref,
            room_code: game.room_code.to_string(),
            seats: game.seats,
            config: serde_json::to_value(RoomBody {
                config: game.config.clone(),
                rev_base: game.rev_base,
                room: game.room.to_string(),
                created_at: t,
                rated: game.rated,
                submission: None,
            })?,
            rules_rev: game.rules_rev,
            engine_build: ENGINE_BUILD.to_string(),
            status: status::LIVE.to_string(),
            updated_at: t,
        };
        let open = game.open;
        let gate = self.gate();
        self.run(move |store| async move {
            check_gate(&gate)?;
            let mut tx = store.begin().await?;
            tx.put_room(&room).await?;
            if let Some(open) = open {
                let _ = tx.open_match(open).await?;
            }
            tx.commit().await?;
            Ok(())
        })
    }

    /// Commit action `idx` (0-based). With `finish`, the game is marked
    /// finished and its replay bundle (and result) stored in the same
    /// transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn append_action(
        &self,
        game_id: &str,
        idx: u64,
        actor: PlayerId,
        action: &PlayerAction,
        annotation: Option<&Annotation>,
        state_hash: &str,
        finish: Option<Finish>,
    ) -> Result<(), StoreError> {
        let local_ref = parse_ref(game_id)?;
        let t = now();
        let logged = LoggedAction {
            idx: idx + 1,
            actor_seat: Some(actor as u16),
            action: serde_json::to_value(ActionBody {
                actor,
                action: action.clone(),
                annotation: annotation.cloned(),
            })?,
            state_hash: state_hash.to_string(),
            at: t,
        };
        let finish = finish
            .map(|f| -> Result<_, StoreError> {
                Ok((pack_bundle(&f.bundle_json, t)?, f.result, f.history))
            })
            .transpose()?;
        let gate = self.gate();
        self.run(move |store| async move {
            check_gate(&gate)?;
            let mut tx = store.begin().await?;
            tx.append_action(local_ref, &logged).await?;
            if let Some((bundle, result, history)) = finish {
                if let Some(mut room) = load_room(&mut tx, local_ref).await? {
                    room.status = status::FINISHED.to_string();
                    room.updated_at = t;
                    tx.put_room(&room).await?;
                }
                tx.write_replay(local_ref, &bundle).await?;
                if let Some(result) = result {
                    let _ = tx.report_result(local_ref, result).await?;
                }
                stage_history(&mut tx, local_ref, history, Some(&bundle)).await;
            }
            tx.commit().await?;
            Ok(())
        })
    }

    /// Store a verified browser-played game as a finished room with its
    /// actions, replay bundle and history report, all in one transaction.
    /// A reference already stored is never overwritten.
    pub fn store_local(&self, game: LocalGame) -> Result<LocalStored, StoreError> {
        let local_ref = game.local_ref;
        let bundle = pack_bundle(&game.bundle_json, game.ended_at)?;
        let room = GameRoom {
            local_ref,
            room_code: LOCAL_ROOM_CODE.to_string(),
            seats: game.seats,
            config: serde_json::to_value(RoomBody {
                config: game.config,
                rev_base: 0,
                room: game.room,
                created_at: game.created_at,
                rated: false,
                submission: Some(game.submission.clone()),
            })?,
            rules_rev: pandemic_core::GameHistory::RULES_REV,
            engine_build: ENGINE_BUILD.to_string(),
            status: status::FINISHED.to_string(),
            updated_at: game.ended_at,
        };
        let actions = game
            .actions
            .into_iter()
            .enumerate()
            .map(|(i, (actor, action, state_hash))| {
                Ok(LoggedAction {
                    idx: i as u64 + 1,
                    actor_seat: Some(actor as u16),
                    action: serde_json::to_value(ActionBody {
                        actor,
                        action,
                        annotation: None,
                    })?,
                    state_hash,
                    at: game.ended_at,
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        let mut report = game.history;
        report.replay = ReplayRef::for_bundle(&bundle);
        let submission = game.submission;
        let gate = self.gate();
        self.run(move |store| async move {
            check_gate(&gate)?;
            let mut tx = store.begin().await?;
            if let Some(existing) = load_room(&mut tx, local_ref).await? {
                let same = serde_json::from_value::<RoomBody>(existing.config)
                    .ok()
                    .and_then(|b| b.submission)
                    .is_some_and(|s| s == submission);
                tx.commit().await?;
                return Ok(if same {
                    LocalStored::Duplicate
                } else {
                    LocalStored::Conflict
                });
            }
            tx.put_room(&room).await?;
            for action in &actions {
                tx.append_action(local_ref, action).await?;
            }
            tx.write_replay(local_ref, &bundle).await?;
            let _ = tx.report_history(local_ref, &report).await?;
            tx.commit().await?;
            Ok(LocalStored::Stored)
        })
    }

    pub fn update_room(&self, game_id: &str, room_json: &str) -> Result<(), StoreError> {
        let local_ref = parse_ref(game_id)?;
        let room_json = room_json.to_string();
        self.run(move |store| async move {
            let mut tx = store.begin().await?;
            if let Some(mut room) = load_room(&mut tx, local_ref).await? {
                let mut body: RoomBody = serde_json::from_value(room.config)?;
                body.room = room_json;
                room.config = serde_json::to_value(body)?;
                room.updated_at = now();
                tx.put_room(&room).await?;
            }
            tx.commit().await?;
            Ok(())
        })
    }

    /// Set the status of a game that is still live; finished games keep
    /// theirs. `abandon` is staged with it when the game had a ledger entry,
    /// and the (partial) replay bundle and history report with them.
    pub fn end_game(
        &self,
        game_id: &str,
        new_status: &str,
        terminal: Option<Terminal>,
        bundle_json: Option<Vec<u8>>,
        history: Option<HistoryReport>,
    ) -> Result<(), StoreError> {
        let local_ref = parse_ref(game_id)?;
        let new_status = new_status.to_string();
        let t = now();
        let bundle = bundle_json.map(|b| pack_bundle(&b, t)).transpose()?;
        self.run(move |store| async move {
            let mut tx = store.begin().await?;
            if let Some(mut room) = load_room(&mut tx, local_ref).await?
                && room.status == status::LIVE
            {
                room.status = new_status;
                room.updated_at = now();
                tx.put_room(&room).await?;
                match terminal {
                    Some(Terminal::Abandon(reason)) => {
                        let _ = tx.abandon(local_ref, reason).await?;
                    }
                    Some(Terminal::Result(result)) => {
                        let _ = tx.report_result(local_ref, result).await?;
                    }
                    None => {}
                }
                if let Some(bundle) = &bundle {
                    tx.write_replay(local_ref, bundle).await?;
                }
                stage_history(&mut tx, local_ref, history, bundle.as_ref()).await;
            }
            tx.commit().await?;
            Ok(())
        })
    }

    /// Never resume this game; a rated one is reported as unrecoverable.
    /// `history` (an abandoned game) is staged with the status change.
    pub fn mark_broken(
        &self,
        game_id: &str,
        history: Option<HistoryReport>,
    ) -> Result<(), StoreError> {
        let local_ref = parse_ref(game_id)?;
        self.run(move |store| async move {
            let mut tx = store.begin().await?;
            if let Some(mut room) = load_room(&mut tx, local_ref).await? {
                room.status = status::BROKEN.to_string();
                room.updated_at = now();
                tx.put_room(&room).await?;
                stage_history(&mut tx, local_ref, history, None).await;
            }
            tx.commit().await?;
            if store.ledger(local_ref).await?.is_some() {
                store.recover(local_ref, false).await?;
            }
            Ok(())
        })
    }

    /// Startup recovery for a game that resumed normally (§8.3).
    pub fn mark_resumed(&self, game_id: &str) -> Result<(), StoreError> {
        let local_ref = parse_ref(game_id)?;
        self.run(move |store| async move {
            if store.ledger(local_ref).await?.is_some() {
                store.recover(local_ref, true).await?;
            }
            Ok(())
        })
    }

    pub fn status(&self, game_id: &str) -> Result<Option<String>, StoreError> {
        let Ok(local_ref) = parse_ref(game_id) else {
            return Ok(None);
        };
        self.run(move |store| async move {
            let mut tx = store.begin().await?;
            let room = load_room(&mut tx, local_ref).await?;
            tx.commit().await?;
            Ok(room.map(|r| r.status))
        })
    }

    /// Every game still marked live, with its logged actions in order.
    pub fn live_games(&self) -> Result<Vec<StoredGame>, StoreError> {
        self.games(true)
    }

    /// Every stored game, live or not, oldest first.
    pub fn all_games(&self) -> Result<Vec<StoredGame>, StoreError> {
        self.games(false)
    }

    fn games(&self, live_only: bool) -> Result<Vec<StoredGame>, StoreError> {
        self.run(move |store| async move {
            let mut rooms = if live_only {
                store.active_rooms().await?
            } else {
                let rows = sqlx::query("SELECT body FROM game_rooms")
                    .fetch_all(store.pool())
                    .await?;
                rows.into_iter()
                    .map(|r| {
                        let body: String = r.try_get("body")?;
                        Ok(serde_json::from_str::<GameRoom>(&body)?)
                    })
                    .collect::<Result<Vec<_>, StoreError>>()?
            };
            rooms.sort_by_key(|r| {
                serde_json::from_value::<RoomBody>(r.config.clone())
                    .map(|b| b.created_at)
                    .unwrap_or(0)
            });
            let mut games = Vec::with_capacity(rooms.len());
            for room in rooms {
                let game_id = room.local_ref.to_string();
                let body: RoomBody = match serde_json::from_value(room.config) {
                    Ok(body) => body,
                    Err(e) => {
                        tracing::error!("game {game_id}: unreadable room row: {e}");
                        continue;
                    }
                };
                let actions = store
                    .actions(room.local_ref)
                    .await?
                    .into_iter()
                    .map(|a| {
                        let body: ActionBody = serde_json::from_value(a.action)?;
                        Ok(LoggedRow {
                            actor: body.actor,
                            action: body.action,
                            annotation: body.annotation,
                            state_hash: a.state_hash,
                        })
                    })
                    .collect::<Result<Vec<_>, StoreError>>();
                // A row that does not parse still yields a game, with no
                // actions and a hash that cannot match, so it is marked broken.
                let actions = actions.unwrap_or_else(|e| {
                    tracing::error!("game {game_id}: unreadable action log: {e}");
                    vec![LoggedRow {
                        actor: 0,
                        action: PlayerAction::EndActions,
                        annotation: None,
                        state_hash: String::new(),
                    }]
                });
                games.push(StoredGame {
                    game_id,
                    status: room.status,
                    room_code: room.room_code,
                    rev_base: body.rev_base,
                    rules_rev: room.rules_rev,
                    config: body.config,
                    room: body.room,
                    rated: body.rated,
                    created_at: body.created_at,
                    actions,
                });
            }
            Ok(games)
        })
    }

    /// The replay bundle JSON for `local_ref`, decompressed, with the stored
    /// room snapshot (`None` when the game has no room row).
    pub fn replay_with_room(&self, local_ref: &str) -> Result<Option<StoredReplay>, StoreError> {
        let Ok(id) = parse_ref(local_ref) else {
            return Ok(None);
        };
        let Some(body) = self.replay(local_ref)? else {
            return Ok(None);
        };
        let room = self.run(move |store| async move {
            let mut tx = store.begin().await?;
            let room = load_room(&mut tx, id).await?;
            tx.commit().await?;
            Ok(room)
        })?;
        let snapshot = room.and_then(|r| {
            serde_json::from_value::<RoomBody>(r.config)
                .ok()
                .map(|b| b.room)
        });
        Ok(Some((body, snapshot)))
    }

    /// A game that is over, with its replay and whether it was played on a
    /// single device. `None` if it is in play, missing or has no replay.
    pub fn ended_replay(&self, id: MatchRef) -> Result<Option<(StoredReplay, bool)>, StoreError> {
        let room = self.run(move |store| async move {
            let mut tx = store.begin().await?;
            let room = load_room(&mut tx, id).await?;
            tx.commit().await?;
            Ok(room)
        })?;
        let Some(room) = room.filter(|r| r.status != status::LIVE) else {
            return Ok(None);
        };
        let replay = self.replay_with_room(&id.to_string())?;
        Ok(replay.map(|r| (r, room.room_code == LOCAL_ROOM_CODE)))
    }

    /// The replay bundle JSON for `local_ref`, decompressed.
    pub fn replay(&self, local_ref: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let Ok(local_ref) = parse_ref(local_ref) else {
            return Ok(None);
        };
        let bundle = self.run(move |store| async move { Ok(store.replay(local_ref).await?) })?;
        bundle
            .map(|b| {
                let compressed = BASE64
                    .decode(b.bundle)
                    .map_err(|e| StoreError(e.to_string()))?;
                Ok(zstd::decode_all(compressed.as_slice())?)
            })
            .transpose()
    }
}

/// Copy the live `dir/game.db` into `into/game.db` without writing to it
/// (`VACUUM INTO` over a read-only connection gives a consistent snapshot even
/// while the server is running). The copy can then be opened with
/// [`Store::open`], which may migrate it.
pub async fn snapshot(dir: &Path, into: &Path) -> Result<(), StoreError> {
    use sqlx::Connection;
    let path = dir.join("game.db");
    if !path.exists() {
        return Err(StoreError(format!("{} does not exist", path.display())));
    }
    std::fs::create_dir_all(into)?;
    let target = into.join("game.db");
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    let url = format!(
        "sqlite:{}?mode=ro",
        path.display().to_string().replace('\\', "/")
    );
    let mut conn = sqlx::SqliteConnection::connect(&url).await?;
    sqlx::query("VACUUM INTO ?")
        .bind(target.display().to_string())
        .execute(&mut conn)
        .await?;
    conn.close().await?;
    Ok(())
}

/// A replay bundle's JSON and its game's room snapshot JSON, if stored.
pub type StoredReplay = (Vec<u8>, Option<String>);

/// A terminal ledger item staged when a live game ends without a final move.
pub enum Terminal {
    Abandon(AbandonReason),
    Result(MatchResult),
}

fn pack_bundle(json: &[u8], t: i64) -> Result<ReplayBundle, StoreError> {
    let compressed = zstd::encode_all(json, 9)?;
    Ok(ReplayBundle {
        replay_format: REPLAY_FORMAT,
        rules_rev: pandemic_core::GameHistory::RULES_REV,
        engine_build: ENGINE_BUILD.to_string(),
        bundle: BASE64.encode(compressed),
        finished_at: t,
    })
}

/// Stage a history report in the game's own transaction. A report that
/// cannot be staged is logged and dropped; it never blocks the game.
async fn stage_history(
    tx: &mut game_accounts::StoreTx<'_>,
    local_ref: MatchRef,
    report: Option<HistoryReport>,
    bundle: Option<&ReplayBundle>,
) {
    let Some(mut report) = report else {
        return;
    };
    report.replay = bundle.map_or_else(ReplayRef::unavailable, ReplayRef::for_bundle);
    if let Err(e) = tx.report_history(local_ref, &report).await {
        tracing::error!("game {local_ref}: staging the history report failed: {e}");
    }
}

async fn load_room(
    tx: &mut game_accounts::StoreTx<'_>,
    local_ref: MatchRef,
) -> Result<Option<GameRoom>, StoreError> {
    let sql = tx.sql("SELECT body FROM game_rooms WHERE local_ref=?");
    let row = sqlx::query(&sql)
        .bind(local_ref.to_string())
        .fetch_optional(tx.connection())
        .await?;
    row.map(|r| {
        let body: String = r.try_get("body")?;
        Ok(serde_json::from_str(&body)?)
    })
    .transpose()
}

// ─── Migration from the first durable-log schema ────────────────────

/// The first release of this log used the same table names with a
/// `game_id` column. Move those tables aside before the shared schema is
/// created; [`copy_legacy_rows`] then converts their rows.
async fn migrate_legacy_schema(url: &str) -> Result<(), StoreError> {
    use sqlx::Connection;
    let mut conn = sqlx::SqliteConnection::connect(url).await?;
    let legacy: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('game_rooms') WHERE name = 'game_id'",
    )
    .fetch_one(&mut conn)
    .await?;
    if legacy > 0 {
        tracing::info!("migrating the game log to the shared accounts schema");
        let mut tx = conn.begin().await?;
        for sql in [
            "DROP INDEX IF EXISTS game_rooms_status",
            "ALTER TABLE game_rooms RENAME TO legacy_v1_rooms",
            "ALTER TABLE game_actions RENAME TO legacy_v1_actions",
            "ALTER TABLE game_replays RENAME TO legacy_v1_replays",
        ] {
            sqlx::query(sql).execute(&mut *tx).await?;
        }
        tx.commit().await?;
    }
    conn.close().await?;
    Ok(())
}

async fn copy_legacy_rows(store: &game_accounts::Store) -> Result<(), StoreError> {
    let present: i64 = sqlx::query(
        "SELECT COUNT(*) AS n FROM sqlite_master WHERE type='table' AND name='legacy_v1_rooms'",
    )
    .fetch_one(store.pool())
    .await?
    .try_get("n")?;
    if present == 0 {
        return Ok(());
    }
    let mut tx = store.begin().await?;
    let rooms = sqlx::query(
        "SELECT game_id, room_code, status, rev_base, rules_rev, config, room, created_at, updated_at
         FROM legacy_v1_rooms",
    )
    .fetch_all(tx.connection())
    .await?;
    for row in rooms {
        let game_id: String = row.try_get("game_id")?;
        let Ok(local_ref) = Uuid::parse_str(&game_id) else {
            continue;
        };
        let legacy_status: String = row.try_get("status")?;
        let status = match legacy_status.as_str() {
            "live" => status::LIVE,
            "finished" => status::FINISHED,
            "broken" => status::BROKEN,
            _ => status::ABANDONED,
        };
        let config: String = row.try_get("config")?;
        let body = RoomBody {
            config: serde_json::from_str(&config)?,
            rev_base: row.try_get::<i64, _>("rev_base")? as u64,
            room: row.try_get("room")?,
            created_at: row.try_get("created_at")?,
            rated: false,
            submission: None,
        };
        tx.put_room(&GameRoom {
            local_ref,
            room_code: row.try_get("room_code")?,
            seats: Vec::new(),
            config: serde_json::to_value(body)?,
            rules_rev: row.try_get::<i64, _>("rules_rev")? as u32,
            engine_build: ENGINE_BUILD.to_string(),
            status: status.to_string(),
            updated_at: row.try_get("updated_at")?,
        })
        .await?;
        let actions = sqlx::query(
            "SELECT idx, actor, action, annotation, state_hash, created_at
             FROM legacy_v1_actions WHERE game_id = ? ORDER BY idx",
        )
        .bind(&game_id)
        .fetch_all(tx.connection())
        .await?;
        for a in actions {
            let actor = a.try_get::<i64, _>("actor")? as PlayerId;
            let action: String = a.try_get("action")?;
            let annotation: Option<String> = a.try_get("annotation")?;
            let body = json!({
                "actor": actor,
                "action": serde_json::from_str::<Value>(&action)?,
                "annotation": annotation.map(|s| serde_json::from_str::<Value>(&s)).transpose()?,
            });
            tx.append_action(
                local_ref,
                &LoggedAction {
                    idx: a.try_get::<i64, _>("idx")? as u64 + 1,
                    actor_seat: Some(actor as u16),
                    action: body,
                    state_hash: a.try_get("state_hash")?,
                    at: a.try_get("created_at")?,
                },
            )
            .await?;
        }
        let replay =
            sqlx::query("SELECT bundle, created_at FROM legacy_v1_replays WHERE local_ref = ?")
                .bind(&game_id)
                .fetch_optional(tx.connection())
                .await?;
        if let Some(r) = replay {
            let blob: Vec<u8> = r.try_get("bundle")?;
            tx.write_replay(
                local_ref,
                &ReplayBundle {
                    replay_format: REPLAY_FORMAT,
                    rules_rev: row.try_get::<i64, _>("rules_rev")? as u32,
                    engine_build: ENGINE_BUILD.to_string(),
                    bundle: BASE64.encode(blob),
                    finished_at: r.try_get("created_at")?,
                },
            )
            .await?;
        }
    }
    for sql in [
        "DROP TABLE legacy_v1_replays",
        "DROP TABLE legacy_v1_actions",
        "DROP TABLE legacy_v1_rooms",
    ] {
        sqlx::query(sql).execute(tx.connection()).await?;
    }
    tx.commit().await?;
    Ok(())
}
