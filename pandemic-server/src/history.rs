//! Game history reports for the shared accounts service (`docs/history.md`
//! in `game-accounts`). Pandemic is cooperative: every seat gets the team
//! result, and the seat score is the number of cures discovered.

use game_accounts::{
    AccountId, HISTORY_SCHEMA, HistoryBot, HistoryEnd, HistoryReport, HistorySeat, HistorySeatKind,
    ReplayRef, ScoreOrder, SeatEnd, SeatResult,
};
use pandemic_core::action::LossReason;
use pandemic_core::bot::Strategy;
use pandemic_core::{Difficulty, GameHistory, GameState, Outcome, Role};
use serde_json::{Map, Value, json};

use crate::accounts;
use crate::room::difficulty_label;
use crate::store::{self, ENGINE_BUILD};

/// One engine seat as it was played.
#[derive(Debug, Clone)]
pub struct SeatInfo {
    pub name: String,
    /// The signed-in account of the person in this seat.
    pub account_id: Option<AccountId>,
    pub guest: bool,
    /// Set for seats only a bot ever played (not a takeover).
    pub bot: Option<Strategy>,
    pub bot_account: Option<AccountId>,
    pub role: Option<Role>,
}

/// How the game ended.
#[derive(Debug, Clone, Copy)]
pub enum Ending {
    Finished(Outcome),
    /// The host returned to the lobby or the room closed mid-game: a team loss.
    Forfeit,
    /// No result: the game could not be resumed.
    Abandoned,
}

pub struct Input<'a> {
    pub seats: Vec<SeatInfo>,
    pub rated: bool,
    pub difficulty: Difficulty,
    pub started_at: i64,
    pub moves: u64,
    pub human_moved: bool,
    pub ending: Ending,
    /// The final state, when the game could be rebuilt.
    pub state: Option<&'a GameState>,
}

/// Whether this game is reported at all: it had a human action and at least
/// one seat is a signed-in full account.
pub fn reportable(seats: &[SeatInfo], human_moved: bool) -> bool {
    human_moved
        && seats
            .iter()
            .any(|s| s.bot.is_none() && s.account_id.is_some() && !s.guest)
}

fn loss_reason(reason: LossReason) -> &'static str {
    match reason {
        LossReason::OutbreaksReached8 => "outbreaks",
        LossReason::CubesExhausted { .. } => "cubes",
        LossReason::PlayerDeckExhausted => "player_deck",
    }
}

/// The report for a game, or `None` when it must not be reported. The
/// replay reference is filled in by the store next to the bundle.
pub fn build(input: Input<'_>) -> Option<HistoryReport> {
    if !reportable(&input.seats, input.human_moved) {
        return None;
    }
    let ended_at = store::now();
    let started_at = (input.started_at > 0).then_some(input.started_at);
    let difficulty = difficulty_label(input.difficulty);
    let players = input.seats.len();

    let (end, result, seat_end) = match input.ending {
        Ending::Finished(Outcome::Won) => {
            (HistoryEnd::Completed, SeatResult::Win, SeatEnd::Completed)
        }
        Ending::Finished(Outcome::Lost { .. }) => {
            (HistoryEnd::Completed, SeatResult::Loss, SeatEnd::Completed)
        }
        Ending::Forfeit => (HistoryEnd::Completed, SeatResult::Loss, SeatEnd::Forfeit),
        Ending::Abandoned => (HistoryEnd::Abandoned, SeatResult::None, SeatEnd::Abandoned),
    };

    let mut facets = Map::new();
    facets.insert("difficulty".into(), json!(difficulty));
    facets.insert("players".into(), json!(players));
    let mut metadata = Map::new();
    metadata.insert("difficulty".into(), json!(difficulty));
    metadata.insert("players".into(), json!(players));
    metadata.insert(
        "roles".into(),
        json!(
            input
                .seats
                .iter()
                .map(|s| s.role.map(Role::name))
                .collect::<Vec<_>>()
        ),
    );
    let end_reason = match input.ending {
        Ending::Finished(Outcome::Won) => "won",
        Ending::Finished(Outcome::Lost { .. }) => "lost",
        Ending::Forfeit => "forfeit",
        Ending::Abandoned => "abandoned",
    };
    metadata.insert("end_reason".into(), json!(end_reason));
    match input.ending {
        Ending::Finished(Outcome::Won) => {
            facets.insert("outcome".into(), json!("won"));
        }
        Ending::Finished(Outcome::Lost { reason }) => {
            facets.insert("outcome".into(), json!("lost"));
            facets.insert("loss_reason".into(), json!(loss_reason(reason)));
            metadata.insert("loss_reason".into(), json!(loss_reason(reason)));
            if let LossReason::CubesExhausted { color } = reason {
                metadata.insert("cube_color".into(), json!(color.name()));
            }
        }
        Ending::Forfeit => {
            facets.insert("outcome".into(), json!("lost"));
        }
        Ending::Abandoned => {}
    }

    let mut scores = std::collections::BTreeMap::new();
    let mut cures = None;
    if let Some(state) = input.state {
        let cured = state.cures.iter().filter(|c| c.is_cured()).count();
        cures = Some(cured as f64);
        scores.insert("cures".to_string(), cured as f64);
        scores.insert("outbreaks".to_string(), f64::from(state.outbreaks));
        scores.insert(
            "player_cards_left".to_string(),
            state.player_deck.len() as f64,
        );
        scores.insert("epidemics".to_string(), f64::from(state.epidemics_drawn));
        scores.insert(
            "infection_rate".to_string(),
            f64::from(state.infection_rate()),
        );
        scores.insert("turns".to_string(), f64::from(state.turn_number));
        scores.insert(
            "cubes_left".to_string(),
            state.supply.iter().map(|&n| f64::from(n)).sum(),
        );
        metadata.insert("cures".into(), json!(cured));
        metadata.insert(
            "cured_colors".into(),
            json!(
                pandemic_core::Color::ALL
                    .iter()
                    .filter(|c| state.cures[c.index()].is_cured())
                    .map(|c| c.name())
                    .collect::<Vec<_>>()
            ),
        );
        metadata.insert("outbreaks".into(), json!(state.outbreaks));
        metadata.insert("epidemics".into(), json!(state.epidemics_drawn));
        metadata.insert("infection_rate".into(), json!(state.infection_rate()));
        metadata.insert("player_cards_left".into(), json!(state.player_deck.len()));
        metadata.insert("turns".into(), json!(state.turn_number));
    }

    let seats = input
        .seats
        .iter()
        .enumerate()
        .map(|(seat, s)| {
            let (kind, account_id, bot) = match s.bot {
                Some(strategy) => (
                    HistorySeatKind::Bot,
                    s.bot_account,
                    Some(HistoryBot {
                        strategy: strategy.id().to_string(),
                        version: Some(strategy.version().to_string()),
                        difficulty: None,
                    }),
                ),
                None => match s.account_id {
                    Some(id) if s.guest => (HistorySeatKind::Guest, Some(id), None),
                    Some(id) => (HistorySeatKind::Full, Some(id), None),
                    None => (HistorySeatKind::Anonymous, None, None),
                },
            };
            let side = s.role.map(|r| r.name().to_string());
            let mut seat_facets = Map::new();
            if let Some(side) = &side {
                seat_facets.insert("role".into(), Value::String(side.clone()));
            }
            // Bots are recorded by account, not by their name at the table.
            let display_name = match s.bot {
                Some(strategy) => Some(
                    strategy
                        .account_name()
                        .unwrap_or(strategy.label())
                        .to_string(),
                ),
                None => (!s.name.is_empty()).then(|| s.name.clone()),
            };
            HistorySeat {
                seat: seat as u16,
                account_id,
                kind,
                display_name,
                bot,
                result,
                place: None,
                end: seat_end,
                score: cures,
                scores: scores.clone(),
                side,
                facets: seat_facets,
            }
        })
        .collect();

    Some(HistoryReport {
        schema: HISTORY_SCHEMA,
        started_at,
        ended_at,
        duration_secs: started_at.map_or(0, |t| (ended_at - t).max(0) as u64),
        moves: input.moves,
        end,
        rated: input.rated,
        pool: if input.rated {
            accounts::POOL.to_string()
        } else {
            "pandemic:casual".to_string()
        },
        variant: difficulty.to_string(),
        rules_version: GameHistory::RULES_REV.to_string(),
        engine_build: ENGINE_BUILD.to_string(),
        score_order: Some(ScoreOrder::Desc),
        seats,
        metadata: Value::Object(metadata),
        facets,
        replay: ReplayRef::unavailable(),
    })
}

#[cfg(test)]
mod tests {
    use pandemic_core::{Color, CureStatus, Game, GameConfig};
    use uuid::Uuid;

    use super::*;

    fn seats() -> Vec<SeatInfo> {
        vec![
            SeatInfo {
                name: "Ada".into(),
                account_id: Some(Uuid::new_v4()),
                guest: false,
                bot: None,
                bot_account: None,
                role: Some(Role::Medic),
            },
            SeatInfo {
                name: "Heuristic".into(),
                account_id: None,
                guest: false,
                bot: Some(Strategy::Heuristic),
                bot_account: None,
                role: Some(Role::Scientist),
            },
        ]
    }

    fn input(state: &GameState, ending: Ending) -> Input<'_> {
        Input {
            seats: seats(),
            rated: false,
            difficulty: Difficulty::Heroic,
            started_at: store::now() - 60,
            moves: 10,
            human_moved: true,
            ending,
            state: Some(state),
        }
    }

    #[test]
    fn a_win_scores_cures_for_every_seat() {
        let game = Game::new(GameConfig::new(2, Difficulty::Heroic, 1)).unwrap();
        let mut state = game.state().clone();
        state.cures = [CureStatus::Cured; 4];
        let report = build(input(&state, Ending::Finished(Outcome::Won))).unwrap();
        assert_eq!(report.facets["outcome"], "won");
        assert_eq!(report.facets["difficulty"], "heroic");
        assert!(!report.facets.contains_key("loss_reason"));
        assert!(report.duration_secs >= 60);
        for seat in &report.seats {
            assert_eq!(seat.result, SeatResult::Win);
            assert_eq!(seat.score, Some(4.0));
        }
        assert_eq!(report.seats[0].side.as_deref(), Some("Medic"));
        assert_eq!(report.seats[1].kind, HistorySeatKind::Bot);
        assert!(serde_json::to_vec(&report.metadata).unwrap().len() <= 16 * 1024);
    }

    #[test]
    fn a_loss_names_its_reason_and_cube_color() {
        let game = Game::new(GameConfig::new(2, Difficulty::Standard, 1)).unwrap();
        let reason = LossReason::CubesExhausted { color: Color::Red };
        let report = build(input(
            game.state(),
            Ending::Finished(Outcome::Lost { reason }),
        ))
        .unwrap();
        assert_eq!(report.facets["loss_reason"], "cubes");
        assert_eq!(report.metadata["cube_color"], "Red");
        assert!(report.seats.iter().all(|s| s.result == SeatResult::Loss));
    }

    #[test]
    fn games_without_a_full_account_or_a_human_move_are_skipped() {
        let game = Game::new(GameConfig::new(2, Difficulty::Standard, 1)).unwrap();
        let mut guest = input(game.state(), Ending::Forfeit);
        guest.seats[0].guest = true;
        assert!(build(guest).is_none());
        let mut idle = input(game.state(), Ending::Forfeit);
        idle.human_moved = false;
        assert!(build(idle).is_none());
    }
}
