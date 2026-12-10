//! Durable game log (design doc §8.4): one SQLite file under `STATE_DIR`.
//!
//! Every accepted action is committed here before it is broadcast, so a
//! restarted server can rebuild each live game with `Game::replay` and check
//! the result against the logged `state_hash`. A finished game's replay bundle
//! is written in the same transaction as its final action.

use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use pandemic_core::bot::Annotation;
use pandemic_core::{GameConfig, PlayerAction, PlayerId};
use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS game_rooms (
    game_id    TEXT PRIMARY KEY,
    room_code  TEXT NOT NULL,
    status     TEXT NOT NULL,
    rev_base   INTEGER NOT NULL,
    rules_rev  INTEGER NOT NULL,
    config     TEXT NOT NULL,
    room       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS game_rooms_status ON game_rooms(status);
CREATE TABLE IF NOT EXISTS game_actions (
    game_id    TEXT NOT NULL REFERENCES game_rooms(game_id),
    idx        INTEGER NOT NULL,
    actor      INTEGER NOT NULL,
    action     TEXT NOT NULL,
    annotation TEXT,
    state_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (game_id, idx)
);
CREATE TABLE IF NOT EXISTS game_replays (
    local_ref  TEXT PRIMARY KEY,
    game_id    TEXT NOT NULL,
    bundle     BLOB NOT NULL,
    created_at INTEGER NOT NULL
);
";

/// Status values of `game_rooms.status`.
pub mod status {
    pub const LIVE: &str = "live";
    pub const FINISHED: &str = "finished";
    pub const ABANDONED: &str = "abandoned";
    /// Replay failed or did not reproduce the logged hash; never resumed.
    pub const BROKEN: &str = "broken";
}

#[derive(Debug)]
pub struct StoreError(pub String);

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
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
    pub room_code: String,
    pub rev_base: u64,
    pub rules_rev: u32,
    pub config: GameConfig,
    /// The room's [`crate::room::RoomSnapshot`] as JSON.
    pub room: String,
    pub actions: Vec<LoggedRow>,
}

/// The finishing write: the replay bundle stored with the last action.
pub struct Finish {
    pub local_ref: String,
    pub bundle_json: Vec<u8>,
}

pub struct Store {
    conn: Mutex<Connection>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Store {
    /// Open (creating if needed) `dir/game.db`.
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join("game.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn start_game(
        &self,
        game_id: &str,
        room_code: &str,
        rev_base: u64,
        rules_rev: u32,
        config: &GameConfig,
        room: &str,
    ) -> Result<(), StoreError> {
        let config = serde_json::to_string(config)?;
        let t = now();
        self.conn().execute(
            "INSERT INTO game_rooms
                (game_id, room_code, status, rev_base, rules_rev, config, room, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                game_id,
                room_code,
                status::LIVE,
                rev_base as i64,
                rules_rev,
                config,
                room,
                t
            ],
        )?;
        Ok(())
    }

    /// Commit action `idx`. With `finish`, the game is marked finished and its
    /// replay bundle stored in the same transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn append_action(
        &self,
        game_id: &str,
        idx: u64,
        actor: PlayerId,
        action: &PlayerAction,
        annotation: Option<&Annotation>,
        state_hash: &str,
        finish: Option<&Finish>,
    ) -> Result<(), StoreError> {
        let action = serde_json::to_string(action)?;
        let annotation = annotation.map(serde_json::to_string).transpose()?;
        let bundle = finish
            .map(|f| zstd::encode_all(f.bundle_json.as_slice(), 9))
            .transpose()?;
        let t = now();
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO game_actions (game_id, idx, actor, action, annotation, state_hash, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![game_id, idx as i64, actor as i64, action, annotation, state_hash, t],
        )?;
        let status = if finish.is_some() {
            status::FINISHED
        } else {
            status::LIVE
        };
        tx.execute(
            "UPDATE game_rooms SET status = ?2, updated_at = ?3 WHERE game_id = ?1",
            params![game_id, status, t],
        )?;
        if let (Some(f), Some(bundle)) = (finish, bundle) {
            tx.execute(
                "INSERT OR REPLACE INTO game_replays (local_ref, game_id, bundle, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![f.local_ref, game_id, bundle, t],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn update_room(&self, game_id: &str, room: &str) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE game_rooms SET room = ?2, updated_at = ?3 WHERE game_id = ?1",
            params![game_id, room, now()],
        )?;
        Ok(())
    }

    /// Set the status of a game that is still live; finished games keep theirs.
    pub fn end_game(&self, game_id: &str, new_status: &str) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE game_rooms SET status = ?2, updated_at = ?3
             WHERE game_id = ?1 AND status = ?4",
            params![game_id, new_status, now(), status::LIVE],
        )?;
        Ok(())
    }

    pub fn mark_broken(&self, game_id: &str) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE game_rooms SET status = ?2, updated_at = ?3 WHERE game_id = ?1",
            params![game_id, status::BROKEN, now()],
        )?;
        Ok(())
    }

    pub fn status(&self, game_id: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT status FROM game_rooms WHERE game_id = ?1",
                params![game_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Every game still marked live, with its logged actions in order.
    pub fn live_games(&self) -> Result<Vec<StoredGame>, StoreError> {
        let conn = self.conn();
        let mut games = Vec::new();
        let mut rooms = conn.prepare(
            "SELECT game_id, room_code, rev_base, rules_rev, config, room
             FROM game_rooms WHERE status = ?1 ORDER BY created_at",
        )?;
        let rows = rooms.query_map(params![status::LIVE], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, u32>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?;
        let mut actions = conn.prepare(
            "SELECT actor, action, annotation, state_hash FROM game_actions
             WHERE game_id = ?1 ORDER BY idx",
        )?;
        for row in rows {
            let (game_id, room_code, rev_base, rules_rev, config, room) = row?;
            let logged = actions
                .query_map(params![game_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                })?
                .map(|r| {
                    let (actor, action, annotation, state_hash) = r?;
                    Ok(LoggedRow {
                        actor: actor as PlayerId,
                        action: serde_json::from_str(&action)?,
                        annotation: annotation
                            .map(|a| serde_json::from_str(&a))
                            .transpose()?,
                        state_hash,
                    })
                })
                .collect::<Result<Vec<_>, StoreError>>()?;
            games.push(StoredGame {
                game_id,
                room_code,
                rev_base: rev_base as u64,
                rules_rev,
                config: serde_json::from_str(&config)?,
                room,
                actions: logged,
            });
        }
        Ok(games)
    }

    /// The replay bundle JSON for `local_ref`, decompressed.
    pub fn replay(&self, local_ref: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let blob: Option<Vec<u8>> = self
            .conn()
            .query_row(
                "SELECT bundle FROM game_replays WHERE local_ref = ?1",
                params![local_ref],
                |row| row.get(0),
            )
            .optional()?;
        blob.map(|b| zstd::decode_all(b.as_slice()).map_err(StoreError::from))
            .transpose()
    }
}
