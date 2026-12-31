//! `POST /api/history/local`: finished games played entirely in the browser
//! (`/play?mode=local`), verified by replaying them with this server's engine
//! and then stored and reported like a finished room (`docs/history.md` in
//! `game-accounts`, "Browser-played games").
//!
//! The local mode is pass-and-play: every seat is a person at this device or
//! a computer teammate. Pandemic is cooperative and every seat shares the
//! team result, so a game with several person-controlled seats is recorded
//! too: the signed-in account is credited on `human_seat` (`full`), the other
//! person-controlled seats are `anonymous` with their role as the name, and
//! computer teammates are `bot`. `human_seat` must be person-controlled.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use game_accounts::{AccountId, Seat};
use pandemic_core::bot::Strategy;
use pandemic_core::config::PlayerCountPolicy;
use pandemic_core::replay::{ReplayBundle, ReplaySeat};
use pandemic_core::{Game, GameHistory, PlayerId};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::history::{self, Ending, SeatInfo};
use crate::lobby::LobbyError;
use crate::room::{RoomSnapshot, SeatSnapshot};
use crate::store::{self, LocalGame, LocalStored};
use crate::{AppState, caller};

/// Namespace of `local_ref` (shared by every game; `docs/history.md`).
pub const LOCAL_NAMESPACE: Uuid = Uuid::from_u128(0x9d3b5c1e_2f4a_4b8e_9a61_6c0d7e2f4a10);
pub const SUBMISSION_SCHEMA: u32 = 1;
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
pub const RATE_LIMIT: usize = 120;
const RATE_WINDOW_SECS: i64 = 3600;
const MAX_START_AGE_SECS: i64 = 7 * 24 * 3600;

/// Submissions per account in the last hour.
#[derive(Default)]
pub struct RateLimiter {
    seen: Mutex<HashMap<AccountId, VecDeque<i64>>>,
}

impl RateLimiter {
    /// Count one submission at `now`; `false` once the hourly limit is used.
    pub fn allow(&self, account: AccountId, now: i64) -> bool {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.retain(|_, q| q.back().is_some_and(|&t| now - t < RATE_WINDOW_SECS));
        let q = seen.entry(account).or_default();
        while q.front().is_some_and(|&t| now - t >= RATE_WINDOW_SECS) {
            q.pop_front();
        }
        if q.len() >= RATE_LIMIT {
            return false;
        }
        q.push_back(now);
        true
    }
}

pub fn local_ref(account: AccountId, client_game_id: &str) -> Uuid {
    Uuid::new_v5(
        &LOCAL_NAMESPACE,
        format!("pandemic:{account}:{client_game_id}").as_bytes(),
    )
}

#[derive(Deserialize)]
struct Submission {
    schema: u32,
    client_game_id: Uuid,
    rules_rev: u32,
    #[allow(dead_code)]
    engine_build: String,
    started_at: String,
    ended_at: String,
    human_seat: usize,
    record: Record,
}

/// Pandemic's `record`: the engine history (config with seed, and every
/// accepted action) plus who played each seat.
#[derive(Deserialize)]
struct Record {
    history: GameHistory,
    seats: Vec<RecordSeat>,
}

#[derive(Deserialize)]
struct RecordSeat {
    #[serde(default)]
    name: String,
    /// The computer strategy playing this seat; `None` for a person.
    #[serde(default)]
    bot: Option<String>,
}

fn invalid(why: impl std::fmt::Display) -> Response {
    tracing::info!("local game refused: {why}");
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "error": "invalid_record" })),
    )
        .into_response()
}

fn unsupported() -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "error": "unsupported_rules" })),
    )
        .into_response()
}

fn parse_time(s: &str) -> Option<i64> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(|t| t.unix_timestamp())
}

pub async fn submit(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let player = match caller(&state, &headers) {
        Ok(Some(player)) => player,
        Err(e @ LobbyError::Unchecked) => return e.into_response(),
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    if player.guest {
        return Json(json!({ "status": "ignored" })).into_response();
    }
    let received = store::now();
    if !state.lobby.local_limits.allow(player.id, received) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let Some(store) = state.lobby.store.clone() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let Some(accounts) = state.lobby.services.accounts.clone() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(raw) = serde_json::from_slice::<Value>(&body) else {
        return invalid("not JSON");
    };
    let sub: Submission = match serde_json::from_value(raw.clone()) {
        Ok(sub) => sub,
        Err(e) => {
            // An unknown rules revision may not even parse as a history.
            if raw["rules_rev"].as_u64() != Some(u64::from(GameHistory::RULES_REV)) {
                return unsupported();
            }
            return invalid(e);
        }
    };
    if sub.rules_rev != GameHistory::RULES_REV || sub.record.history.rules != GameHistory::RULES_REV
    {
        return unsupported();
    }
    if sub.schema != SUBMISSION_SCHEMA {
        return invalid(format!("schema {}", sub.schema));
    }
    let local_ref = local_ref(player.id, &sub.client_game_id.to_string());
    let submission = hex(&Sha256::digest(
        serde_json::to_vec(&raw).unwrap_or_default(),
    ));

    let history = &sub.record.history;
    let players = history.config.players;
    if sub.record.seats.len() != players || sub.human_seat >= players {
        return invalid("seats do not match the game");
    }
    if history.config.policy != PlayerCountPolicy::default() {
        return invalid("house-rule policy changed");
    }
    let mut bots = Vec::with_capacity(players);
    for (seat, s) in sub.record.seats.iter().enumerate() {
        match (&s.bot, seat == sub.human_seat) {
            (None, true) => bots.push(None),
            (Some(id), false) => match Strategy::from_id(id) {
                Some(strategy) => bots.push(Some(strategy)),
                None => return invalid(format!("unknown strategy {id:?}")),
            },
            // Another person-controlled seat: reported as anonymous.
            (None, false) => bots.push(None),
            (Some(_), true) => return invalid("the submitter's seat is a bot"),
        }
    }

    // Replay every action with this server's engine.
    let mut game = match Game::new(history.config.clone()) {
        Ok(game) => game,
        Err(e) => return invalid(e),
    };
    let mut actions = Vec::with_capacity(history.actions.len());
    let mut human_moved = false;
    for (i, logged) in history.actions.iter().enumerate() {
        if game.state().outcome.is_some() {
            return invalid(format!("action {i} after the game ended"));
        }
        if let Err(e) = game.apply(logged.actor, logged.action.clone()) {
            return invalid(format!("action {i}: {e}"));
        }
        human_moved |= bots.get(logged.actor).is_some_and(Option::is_none);
        actions.push((
            logged.actor as PlayerId,
            logged.action.clone(),
            game.state_hash(),
        ));
    }
    let Some(outcome) = game.state().outcome else {
        return invalid("the game did not end");
    };
    if !human_moved {
        return invalid("no person-controlled seat moved");
    }

    let ended_at = parse_time(&sub.ended_at).unwrap_or(received).min(received);
    let started_at = parse_time(&sub.started_at)
        .filter(|&t| t < ended_at && ended_at - t <= MAX_START_AGE_SECS)
        .unwrap_or(ended_at);

    let display = |seat: usize| {
        let name = sub.record.seats[seat].name.trim();
        if name.is_empty() {
            player.name.clone()
        } else {
            name.chars().take(40).collect()
        }
    };
    let roles: Vec<_> = game.state().players.iter().map(|p| p.role).collect();
    let submitter = |seat: usize| seat == sub.human_seat;
    let humans_on_device = bots.iter().filter(|b| b.is_none()).count();
    let infos: Vec<SeatInfo> = (0..players)
        .map(|seat| SeatInfo {
            name: if bots[seat].is_none() && !submitter(seat) {
                roles
                    .get(seat)
                    .map_or_else(|| display(seat), |r| r.name().to_string())
            } else {
                display(seat)
            },
            account_id: submitter(seat).then_some(player.id),
            guest: false,
            bot: bots[seat],
            bot_account: bots[seat].and_then(|s| accounts.bot_account(s)),
            role: roles.get(seat).copied(),
        })
        .collect();
    let Some(mut report) = history::build(history::Input {
        seats: infos.clone(),
        rated: false,
        difficulty: history.config.difficulty,
        started_at,
        moves: game.revision(),
        human_moved,
        ending: Ending::Finished(outcome),
        state: Some(game.state()),
    }) else {
        return invalid("not reportable");
    };
    report.ended_at = ended_at;
    report.started_at = Some(started_at);
    report.duration_secs = (ended_at - started_at).max(0) as u64;
    report.facets.insert("mode".into(), json!("local"));
    report
        .facets
        .insert("humans_on_device".into(), json!(humans_on_device));
    if let Some(meta) = report.metadata.as_object_mut() {
        meta.insert("mode".into(), json!("local"));
    }

    let replay_seats = infos
        .iter()
        .enumerate()
        .map(|(seat, s)| ReplaySeat {
            seat,
            display_name: s.name.clone(),
            account_id: s.account_id.map(|a| a.to_string()),
            bot_strategy: s.bot.map(|b| b.id().to_string()),
            bot_strategy_version: s.bot.map(Strategy::version),
        })
        .collect();
    let bundle = match ReplayBundle::build(&game.history(), replay_seats, &[]) {
        Ok(bundle) => bundle,
        Err(e) => return invalid(e),
    };
    let Ok(bundle_json) = serde_json::to_vec(&bundle) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let snapshot = RoomSnapshot {
        difficulty: history.config.difficulty,
        creator: Some(sub.human_seat),
        slots: infos
            .iter()
            .map(|s| {
                Some(SeatSnapshot {
                    name: s.name.clone(),
                    token: String::new(),
                    bot: s.bot,
                    takeover: false,
                    account_id: s.account_id.or(s.bot_account),
                    guest: false,
                    role_preferences: Vec::new(),
                })
            })
            .collect(),
        spectators: Vec::new(),
        game_slots: (0..players).collect(),
        last_replay: None,
        rated: false,
        role_choice: history.config.role_preferences.is_some(),
        party: None,
        started_at,
        human_moved: Some(true),
    };
    let Ok(room) = serde_json::to_string(&snapshot) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let seats = infos
        .iter()
        .enumerate()
        .filter_map(|(seat, s)| {
            Some(Seat {
                seat: seat as u16,
                account_id: s.account_id.or(s.bot_account)?,
                bot: s.bot.is_some(),
            })
        })
        .collect();

    let local = LocalGame {
        local_ref,
        submission,
        config: history.config.clone(),
        room,
        seats,
        created_at: started_at,
        ended_at,
        actions,
        bundle_json,
        history: report,
    };
    let stored = tokio::task::spawn_blocking(move || store.store_local(local)).await;
    let replay_url = format!("/replay/{local_ref}");
    match stored {
        Ok(Ok(LocalStored::Stored)) => Json(json!({
            "status": "stored",
            "local_ref": local_ref,
            "replay_url": replay_url,
        }))
        .into_response(),
        Ok(Ok(LocalStored::Duplicate)) => Json(json!({
            "status": "duplicate",
            "local_ref": local_ref,
            "replay_url": replay_url,
        }))
        .into_response(),
        Ok(Ok(LocalStored::Conflict)) => {
            (StatusCode::CONFLICT, Json(json!({ "error": "conflict" }))).into_response()
        }
        Ok(Err(e)) if e.is_paused() => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        Ok(Err(e)) => {
            tracing::error!("storing local game {local_ref} failed: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(e) => {
            tracing::error!("storing local game {local_ref} failed: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
