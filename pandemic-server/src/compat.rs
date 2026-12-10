//! Offline deploy checks run by a candidate build against a copy of the live
//! store (design doc §8.5, §8.6): `game-admin check-compat` and
//! `game-admin export-replays`.

use std::path::Path;

use pandemic_core::replay::ReplayBundle;
use pandemic_core::{Game, GameHistory, LoggedAction};
use serde::Serialize;

use crate::room::{Room, RoomSnapshot, Timings};
use crate::store::{Store, StoreError, StoredGame, status};

/// What this build thinks of one active game.
#[derive(Debug, Clone, Serialize)]
pub struct GameCompat {
    pub game_id: String,
    pub room_code: String,
    pub rules_rev: u32,
    pub actions: usize,
    pub compatible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Replays `stored` and checks the state hash after every logged action.
pub fn check_game(stored: &StoredGame) -> Result<Game, String> {
    if stored.rules_rev != GameHistory::RULES_REV {
        return Err(format!(
            "rules_rev {} differs from this build's {}",
            stored.rules_rev,
            GameHistory::RULES_REV
        ));
    }
    let mut game = Game::new(stored.config.clone()).map_err(|e| format!("config: {e}"))?;
    for (index, row) in stored.actions.iter().enumerate() {
        game.apply(row.actor, row.action.clone())
            .map_err(|e| format!("action {index} no longer applies: {e}"))?;
        let hash = game.state_hash();
        if hash != row.state_hash {
            return Err(format!(
                "state hash after action {index} is {hash}, the log has {}",
                row.state_hash
            ));
        }
    }
    Ok(game)
}

/// `check-compat`: every active game, and whether this build can resume it.
pub fn check_compat(store: &Store) -> Result<Vec<GameCompat>, StoreError> {
    Ok(store
        .live_games()?
        .iter()
        .map(|stored| {
            let reason = check_game(stored).err();
            GameCompat {
                game_id: stored.game_id.clone(),
                room_code: stored.room_code.clone(),
                rules_rev: stored.rules_rev,
                actions: stored.actions.len(),
                compatible: reason.is_none(),
                reason,
            }
        })
        .collect())
}

/// What `export-replays` wrote.
#[derive(Debug, Default, Serialize)]
pub struct Exported {
    /// Bundles copied from the store.
    pub stored: usize,
    /// Finished games without a stored bundle, built now.
    pub rebuilt: usize,
    /// Finished games whose bundle could not be built, with the reason.
    pub failed: Vec<(String, String)>,
}

/// `export-replays`: write every stored replay bundle to `out/<game_id>.json`,
/// plus the bundle this build would write for each finished game missing one.
pub fn export_replays(store: &Store, out: &Path) -> Result<Exported, StoreError> {
    std::fs::create_dir_all(out)?;
    let mut report = Exported::default();
    for stored in store.all_games()? {
        if let Some(json) = store.replay(&stored.game_id)? {
            std::fs::write(out.join(format!("{}.json", stored.game_id)), json)?;
            report.stored += 1;
        } else if stored.status == status::FINISHED {
            let id = stored.game_id.clone();
            match rebuild_bundle(stored) {
                Ok(bundle) => {
                    std::fs::write(out.join(format!("{id}.json")), serde_json::to_vec(&bundle)?)?;
                    report.rebuilt += 1;
                }
                Err(reason) => report.failed.push((id, reason)),
            }
        }
    }
    Ok(report)
}

fn rebuild_bundle(stored: StoredGame) -> Result<ReplayBundle, String> {
    let history = GameHistory {
        rules: stored.rules_rev,
        config: stored.config.clone(),
        actions: stored
            .actions
            .iter()
            .map(|r| LoggedAction {
                actor: r.actor,
                action: r.action.clone(),
            })
            .collect(),
    };
    let game = Game::replay(&history).map_err(|e| e.to_string())?;
    let snapshot: RoomSnapshot =
        serde_json::from_str(&stored.room).map_err(|e| format!("room snapshot: {e}"))?;
    let annotations = stored.actions.into_iter().map(|r| r.annotation).collect();
    Room::restore(
        stored.room_code,
        snapshot,
        game,
        stored.game_id,
        stored.rev_base,
        annotations,
        Timings::default(),
        None,
    )
    .replay_bundle()
    .ok_or_else(|| "the game has no outcome".to_string())
}
