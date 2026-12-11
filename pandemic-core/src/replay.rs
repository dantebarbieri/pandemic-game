//! Replay bundles: a finished game as a self-contained, engine-independent
//! JSON document (design doc §8.6, `replay_format` 1).
//!
//! A bundle carries the all-revealed view after every step, so a viewer can
//! show an old game without running the engine that played it. Deck orders are
//! included only once the game has ended; a bundle built from a game in
//! progress (a local save, for instance) leaves them out.

use serde::{Deserialize, Serialize};

use crate::action::{EventPlay, GameEvent, MoveKind, Outcome, PlayerAction};
use crate::bot::Annotation;
use crate::config::GameConfig;
use crate::game::{Game, GameHistory, ReplayError};
use crate::state::GameState;
use crate::types::{CityId, PlayerCard, PlayerId, Role};
use crate::view::PlayerView;

pub const REPLAY_FORMAT: u32 = 1;

/// The engine build that wrote a bundle.
pub fn engine_build() -> String {
    match option_env!("PANDEMIC_BUILD") {
        Some(build) if !build.is_empty() => format!("{}+{build}", env!("CARGO_PKG_VERSION")),
        _ => env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaySeat {
    pub seat: PlayerId,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_strategy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_strategy_version: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayHeader {
    pub seats: Vec<ReplaySeat>,
    pub config: GameConfig,
    pub outcome: Option<Outcome>,
}

/// The all-revealed state: the spectator view plus everything hidden in play.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevealedView {
    #[serde(flatten)]
    pub view: PlayerView,
    /// Top first. Empty while the game is still running.
    pub infection_deck: Vec<CityId>,
    /// Top first. Empty while the game is still running.
    pub player_deck: Vec<PlayerCard>,
    /// Cards being rearranged by a Forecast, top first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forecast_cards: Option<Vec<CityId>>,
}

impl RevealedView {
    pub fn of(state: &GameState, reveal: bool) -> Self {
        Self {
            view: state.view(None),
            infection_deck: if reveal {
                state.infection_deck.clone()
            } else {
                Vec::new()
            },
            player_deck: if reveal {
                state.player_deck.clone()
            } else {
                Vec::new()
            },
            forecast_cards: if reveal {
                state.forecast.as_ref().map(|f| f.cards.clone())
            } else {
                None
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayStep {
    /// 0 is the initial state; step `n` follows the `n`-th logged action.
    pub idx: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_seat: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<PlayerAction>,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<Annotation>,
    pub events: Vec<GameEvent>,
    pub view_after: RevealedView,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayBundle {
    pub replay_format: u32,
    pub game: String,
    pub rules_rev: u32,
    pub engine_build: String,
    #[serde(with = "crate::rng::u64_str")]
    pub seed: u64,
    /// Whether deck orders are included (only for finished games).
    pub revealed: bool,
    pub header: ReplayHeader,
    pub steps: Vec<ReplayStep>,
}

impl ReplayBundle {
    /// Replay `history` and record every step. `annotations[i]`, when present,
    /// belongs to the `i`-th action. Deck orders are revealed only if the game
    /// has ended.
    pub fn build(
        history: &GameHistory,
        seats: Vec<ReplaySeat>,
        annotations: &[Option<Annotation>],
    ) -> Result<Self, ReplayError> {
        let finished = Game::replay(history)?.state().outcome.is_some();
        let mut game = Game::new(history.config.clone()).map_err(ReplayError::Config)?;
        let mut steps = vec![ReplayStep {
            idx: 0,
            actor_seat: None,
            action: None,
            label: "Setup".into(),
            annotation: None,
            events: game.start_events().to_vec(),
            view_after: RevealedView::of(game.state(), finished),
        }];
        for (index, logged) in history.actions.iter().enumerate() {
            let label = label(game.state(), logged.actor, &logged.action);
            let events = game
                .apply(logged.actor, logged.action.clone())
                .map_err(|error| ReplayError::Action { index, error })?;
            steps.push(ReplayStep {
                idx: index as u64 + 1,
                actor_seat: Some(logged.actor),
                action: Some(logged.action.clone()),
                label,
                annotation: annotations.get(index).cloned().flatten(),
                events,
                view_after: RevealedView::of(game.state(), finished),
            });
        }
        Ok(Self {
            replay_format: REPLAY_FORMAT,
            game: "pandemic".into(),
            rules_rev: history.rules,
            engine_build: engine_build(),
            seed: history.config.seed,
            revealed: finished,
            header: ReplayHeader {
                seats,
                config: history.config.clone(),
                outcome: game.state().outcome,
            },
            steps,
        })
    }
}

fn role_name(role: Role) -> String {
    let raw = format!("{role:?}");
    let mut out = String::new();
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn name(id: CityId) -> &'static str {
    id.data().name
}

fn card(c: &PlayerCard) -> String {
    match c {
        PlayerCard::City(id) => name(*id).to_string(),
        PlayerCard::Event(e) => format!("{e:?}"),
        PlayerCard::Epidemic => "Epidemic".into(),
    }
}

/// A short human-readable description of `action`, from the state before it.
pub fn label(state: &GameState, actor: PlayerId, action: &PlayerAction) -> String {
    let who = |p: PlayerId| {
        state
            .players
            .get(p)
            .map(|pl| role_name(pl.role))
            .unwrap_or_else(|| format!("Seat {p}"))
    };
    let me = who(actor);
    match action {
        PlayerAction::Move { target, mv } => {
            let pawn = if *target == actor {
                String::new()
            } else {
                format!(" the {}", who(*target))
            };
            match mv {
                MoveKind::Drive { to } => format!("{me} drives{pawn} to {}", name(*to)),
                MoveKind::Direct { to } => format!("{me} flies{pawn} directly to {}", name(*to)),
                MoveKind::Charter { to } => format!("{me} charters{pawn} to {}", name(*to)),
                MoveKind::Shuttle { to } => format!("{me} shuttles{pawn} to {}", name(*to)),
                MoveKind::OpsExpert { to, discard } => format!(
                    "{me} flies from a station to {} (discarding {})",
                    name(*to),
                    name(*discard)
                ),
                MoveKind::Join { to } => {
                    format!("{me} moves{pawn} to join a pawn in {}", name(*to))
                }
            }
        }
        PlayerAction::BuildStation { remove_from } => {
            let at = name(state.location(actor));
            match remove_from {
                Some(r) => format!(
                    "{me} builds a station in {at}, moving the one in {}",
                    name(*r)
                ),
                None => format!("{me} builds a station in {at}"),
            }
        }
        PlayerAction::Treat { color } => {
            format!("{me} treats {color:?} in {}", name(state.location(actor)))
        }
        PlayerAction::ShareKnowledge {
            giver,
            receiver,
            city,
        } => format!(
            "{me} asks to share {}: {} gives it to {}",
            name(*city),
            who(*giver),
            who(*receiver)
        ),
        PlayerAction::DiscoverCure { color, .. } => format!("{me} discovers the {color:?} cure"),
        PlayerAction::TakeEvent { event } => format!("{me} takes {event:?} from the discard"),
        PlayerAction::EndActions => format!("{me} ends their actions"),
        PlayerAction::PlayEvent { play, .. } => match play {
            EventPlay::Airlift { target, to } => {
                format!("{me} plays Airlift: {} to {}", who(*target), name(*to))
            }
            EventPlay::Forecast => format!("{me} plays Forecast"),
            EventPlay::GovernmentGrant { to, .. } => {
                format!("{me} plays Government Grant in {}", name(*to))
            }
            EventPlay::OneQuietNight => format!("{me} plays One Quiet Night"),
            EventPlay::ResilientPopulation { city } => {
                format!("{me} plays Resilient Population on {}", name(*city))
            }
        },
        PlayerAction::Discard { card: c } => format!("{me} discards {}", card(c)),
        PlayerAction::Approve => format!("{me} agrees"),
        PlayerAction::Decline => format!("{me} declines"),
        PlayerAction::CancelRequest => format!("{me} withdraws the request"),
        PlayerAction::ForecastOrder { .. } => format!("{me} rearranges the Forecast cards"),
        PlayerAction::PassWindow => format!("{me} passes"),
        PlayerAction::Undo => format!("{me} undoes the last action"),
        PlayerAction::Reset => format!("{me} resets the turn"),
    }
}

/// A short imperative phrase for one step of a bot's plan, or `None` for
/// steps not worth showing (such as ending the action phase).
fn plan_step(state: &GameState, actor: PlayerId, action: &PlayerAction) -> Option<String> {
    let who = |p: PlayerId| {
        state
            .players
            .get(p)
            .map(|pl| role_name(pl.role))
            .unwrap_or_else(|| format!("Seat {p}"))
    };
    Some(match action {
        PlayerAction::Move { target, mv } => {
            let pawn = if *target == actor {
                String::new()
            } else {
                format!(" the {}", who(*target))
            };
            match mv {
                MoveKind::Drive { to } => format!("Drive{pawn} to {}", name(*to)),
                MoveKind::Direct { to } => format!("Direct flight{pawn} to {}", name(*to)),
                MoveKind::Charter { to } => format!("Charter flight{pawn} to {}", name(*to)),
                MoveKind::Shuttle { to } => format!("Shuttle flight{pawn} to {}", name(*to)),
                MoveKind::OpsExpert { to, discard } => format!(
                    "Fly from a station to {} (discarding {})",
                    name(*to),
                    name(*discard)
                ),
                MoveKind::Join { to } => format!("Move{pawn} to join a pawn in {}", name(*to)),
            }
        }
        PlayerAction::BuildStation { .. } => "Build a station".into(),
        PlayerAction::Treat { color } => format!("Treat {}", color.name()),
        PlayerAction::ShareKnowledge {
            giver,
            receiver,
            city,
        } => format!(
            "Share {} ({} to {})",
            name(*city),
            who(*giver),
            who(*receiver)
        ),
        PlayerAction::DiscoverCure { color, .. } => format!("Discover the {} cure", color.name()),
        PlayerAction::TakeEvent { event } => format!("Take {}", event.name()),
        PlayerAction::PlayEvent { play, .. } => format!("Play {}", play.kind().name()),
        PlayerAction::Discard { card: c } => format!("Discard {}", card(c)),
        PlayerAction::EndActions
        | PlayerAction::Approve
        | PlayerAction::Decline
        | PlayerAction::CancelRequest
        | PlayerAction::ForecastOrder { .. }
        | PlayerAction::PassWindow
        | PlayerAction::Undo
        | PlayerAction::Reset => return None,
    })
}

/// A readable summary of a bot's plan, with repeated steps folded together,
/// for example "Drive to Washington, Treat Blue x2, Drive to New York".
pub fn plan_summary(state: &GameState, actor: PlayerId, plan: &[PlayerAction]) -> String {
    let mut runs: Vec<(String, usize)> = Vec::new();
    for step in plan.iter().filter_map(|a| plan_step(state, actor, a)) {
        match runs.last_mut() {
            Some((last, n)) if *last == step => *n += 1,
            _ => runs.push((step, 1)),
        }
    }
    if runs.is_empty() {
        return "end the turn".into();
    }
    runs.into_iter()
        .map(|(s, n)| if n > 1 { format!("{s} x{n}") } else { s })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_summary_folds_repeats_and_names_cities() {
        let game = Game::new(GameConfig::new(2, Difficulty::Introductory, 7)).unwrap();
        let s = game.state();
        let (a, b) = (CityId(0), CityId(1));
        let plan = vec![
            PlayerAction::Move {
                target: 0,
                mv: MoveKind::Drive { to: a },
            },
            PlayerAction::Treat {
                color: crate::types::Color::Blue,
            },
            PlayerAction::Treat {
                color: crate::types::Color::Blue,
            },
            PlayerAction::Move {
                target: 0,
                mv: MoveKind::Charter { to: b },
            },
            PlayerAction::EndActions,
        ];
        assert_eq!(
            plan_summary(s, 0, &plan),
            format!(
                "Drive to {}, Treat Blue x2, Charter flight to {}",
                a.name(),
                b.name()
            )
        );
    }
    use crate::bot::{Strategy, play_game};
    use crate::config::Difficulty;

    #[test]
    fn old_british_event_spelling_still_reads() {
        let old: GameEvent = serde_json::from_str(r#"{"type":"RequestCancelled"}"#).unwrap();
        assert_eq!(old, GameEvent::RequestCanceled);
        let new = serde_json::to_string(&GameEvent::RequestCanceled).unwrap();
        assert_eq!(new, r#"{"type":"RequestCanceled"}"#);
    }

    #[test]
    fn bundle_has_one_step_per_action_and_reveals_only_finished_games() {
        let game = play_game(
            GameConfig::new(2, Difficulty::Introductory, 7),
            &[Strategy::Heuristic; 2],
            5000,
        );
        let history = game.history();
        let seats = (0..2)
            .map(|seat| ReplaySeat {
                seat,
                display_name: format!("Bot {seat}"),
                account_id: None,
                bot_strategy: Some("heuristic".into()),
                bot_strategy_version: Some(1),
            })
            .collect();
        let bundle = ReplayBundle::build(&history, seats, &[]).unwrap();
        assert_eq!(bundle.steps.len(), history.actions.len() + 1);
        assert!(bundle.revealed);
        assert!(!bundle.steps[0].view_after.player_deck.is_empty());
        assert_eq!(bundle.header.outcome, game.state().outcome);
        let json = serde_json::to_string(&bundle).unwrap();
        let back: ReplayBundle = serde_json::from_str(&json).unwrap();
        assert_eq!(back, bundle);

        let mut partial = history.clone();
        partial.actions.truncate(10);
        let bundle = ReplayBundle::build(&partial, Vec::new(), &[]).unwrap();
        assert!(!bundle.revealed);
        assert!(
            bundle
                .steps
                .iter()
                .all(|s| s.view_after.player_deck.is_empty()
                    && s.view_after.infection_deck.is_empty())
        );
    }

    #[test]
    fn role_names_are_spaced() {
        assert_eq!(role_name(Role::OperationsExpert), "Operations Expert");
    }
}
