//! The public copy of a finished game, for anyone who has a link to it
//! (`docs/replay-links.md` in `game-accounts`).
//!
//! Every struct is taken apart field by field, so a field added to a replay
//! later does not compile here until someone decides whether to publish it.

use game_accounts::AccountId;
use game_accounts::share::{SharedSeat, shared_names};
use pandemic_core::action::PlayerAction;
use pandemic_core::bot::{Annotation, Scored, Strategy};
use pandemic_core::config::{Difficulty, PlayerCountPolicy};
use pandemic_core::replay::{
    REPLAY_FORMAT, ReplayBundle, ReplayHeader, ReplaySeat, ReplayStep, RevealedView,
};
use pandemic_core::view::{PlayerSummary, PlayerView};
use pandemic_core::{GameConfig, Outcome, PlayerId, Role};
use serde::Serialize;

use crate::bot_names;
use crate::room::{RoomSnapshot, SeatSnapshot};

/// The same shape as a [`ReplayBundle`], so the replay viewer can open it.
/// A game ended early has no seed: it would give away the hidden draw piles.
#[derive(Debug, Serialize)]
pub struct PublicReplay {
    pub replay_format: u32,
    pub game: String,
    pub rules_rev: u32,
    pub engine_build: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    pub revealed: bool,
    /// The seat of whoever made the link.
    pub shared_by: PlayerId,
    pub header: PublicHeader,
    pub steps: Vec<ReplayStep>,
}

#[derive(Debug, Serialize)]
pub struct PublicHeader {
    pub seats: Vec<PublicSeat>,
    pub config: PublicConfig,
    /// `None` if the game was ended early.
    pub outcome: Option<Outcome>,
}

#[derive(Debug, Serialize)]
pub struct PublicConfig {
    pub players: usize,
    pub difficulty: Difficulty,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    pub roles: Option<Vec<Role>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_preferences: Option<Vec<Vec<Role>>>,
    pub policy: PlayerCountPolicy,
}

#[derive(Debug, Serialize)]
pub struct PublicSeat {
    pub seat: PlayerId,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot_strategy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot_strategy_version: Option<u32>,
}

/// A seat a bot stood in for is still that person's.
fn is_person(seat: &SeatSnapshot) -> bool {
    seat.bot.is_none() || seat.takeover
}

/// What to call a computer player. In a game played `on_device` the browser
/// sent the name, so only one of our own is kept.
fn bot_name(seat: &SeatSnapshot, on_device: bool) -> String {
    match seat.bot {
        Some(bot) if on_device && !bot_names::NAMES.contains(&seat.name.as_str()) => {
            format!("{} bot", bot.label())
        }
        _ => seat.name.clone(),
    }
}

/// `None` if `sharer` was not a person in this game, or if this version cannot
/// read the stored replay. Who sat where comes from the stored `room`. In a
/// game played `on_device` the browser sent the names of the people too, and
/// nobody checked them, so there even the sharer is only a number.
pub fn build(
    bundle: &[u8],
    room: &RoomSnapshot,
    on_device: bool,
    sharer: AccountId,
) -> Option<PublicReplay> {
    let ReplayBundle {
        replay_format,
        game,
        rules_rev,
        engine_build,
        seed,
        revealed,
        header,
        steps,
    } = serde_json::from_slice(bundle).ok()?;
    let ReplayHeader {
        seats,
        config,
        outcome,
    } = header;
    let seated: Vec<&SeatSnapshot> = room
        .game_slots
        .iter()
        .map(|slot| room.slots.get(*slot)?.as_ref())
        .collect::<Option<_>>()?;
    if replay_format != REPLAY_FORMAT
        || revealed != outcome.is_some()
        || seats.len() != seated.len()
        || seats.iter().enumerate().any(|(i, s)| s.seat != i)
    {
        return None;
    }
    let shared_by = seated
        .iter()
        .position(|s| is_person(s) && s.account_id == Some(sharer))?;
    let names: Vec<String> = seated.iter().map(|s| bot_name(s, on_device)).collect();
    let visible: Vec<SharedSeat> = seated
        .iter()
        .zip(&names)
        .enumerate()
        .map(|(i, (s, name))| SharedSeat {
            name,
            public: !is_person(s) || (i == shared_by && !on_device),
        })
        .collect();
    let seats = seats
        .into_iter()
        .zip(shared_names(&visible))
        .map(|(seat, name)| {
            let ReplaySeat {
                seat,
                display_name: _,
                account_id: _,
                bot_strategy,
                bot_strategy_version,
            } = seat;
            PublicSeat {
                seat,
                display_name: name,
                bot_strategy: bot_strategy
                    .and_then(|id| Strategy::from_id(&id))
                    .map(|s| s.id().to_string()),
                bot_strategy_version,
            }
        })
        .collect();
    let GameConfig {
        players,
        difficulty,
        seed: config_seed,
        roles,
        role_preferences,
        policy,
    } = config;
    let public_seed = |seed: u64| revealed.then(|| seed.to_string());
    Some(PublicReplay {
        replay_format,
        game,
        rules_rev,
        engine_build,
        seed: public_seed(seed),
        revealed,
        shared_by,
        header: PublicHeader {
            seats,
            config: PublicConfig {
                players,
                difficulty,
                seed: public_seed(config_seed),
                roles,
                role_preferences,
                policy,
            },
            outcome,
        },
        steps: steps
            .into_iter()
            .map(|step| public_step(step, revealed))
            .collect(),
    })
}

/// `label`, `note` and the events are the engine's own words: it knows seats
/// by number and role, and never learns a name. Unless the game is `revealed`,
/// the copy keeps the secrets the game kept from spectators.
fn public_step(step: ReplayStep, revealed: bool) -> ReplayStep {
    let ReplayStep {
        idx,
        actor_seat,
        action,
        label,
        annotation,
        events,
        view_after,
    } = step;
    let RevealedView {
        view,
        infection_deck,
        player_deck,
        forecast_cards,
    } = view_after;
    ReplayStep {
        idx,
        actor_seat,
        action: action.map(|a| public_action(a, revealed)),
        label,
        annotation: annotation.map(|a| public_annotation(a, revealed)),
        events,
        view_after: RevealedView {
            view: public_view(view),
            infection_deck: if revealed { infection_deck } else { Vec::new() },
            player_deck: if revealed { player_deck } else { Vec::new() },
            forecast_cards: forecast_cards.filter(|_| revealed),
        },
    }
}

/// A Forecast order says what is on top of the infection deck.
fn public_action(action: PlayerAction, revealed: bool) -> PlayerAction {
    match action {
        PlayerAction::ForecastOrder { .. } if !revealed => {
            PlayerAction::ForecastOrder { order: Vec::new() }
        }
        action => action,
    }
}

fn public_annotation(annotation: Annotation, revealed: bool) -> Annotation {
    let Annotation { candidates, note } = annotation;
    let candidates = candidates
        .into_iter()
        .map(|Scored { action, score }| Scored {
            action: public_action(action, revealed),
            score,
        })
        .collect();
    Annotation { candidates, note }
}

fn public_player(player: PlayerSummary) -> PlayerSummary {
    let PlayerSummary {
        role,
        location,
        hand,
        hand_size,
        stored_event,
        role_preferences,
    } = player;
    PlayerSummary {
        role,
        location,
        hand,
        hand_size,
        stored_event,
        role_preferences,
    }
}

fn public_view(view: PlayerView) -> PlayerView {
    let PlayerView {
        viewer,
        difficulty,
        cities,
        supply,
        cures,
        outbreaks,
        infection_rate_index,
        infection_rate,
        infection_deck_size,
        infection_discard,
        infection_removed,
        player_deck_size,
        player_discard,
        events_removed,
        epidemics_total,
        epidemics_drawn,
        players,
        first_player,
        first_player_random,
        turn,
        turn_number,
        actions_left,
        skip_infect,
        waiting,
        pending,
        forecast,
        outcome,
        legal,
        event_offers,
        plan,
        victory_pending,
    } = view;
    PlayerView {
        viewer,
        difficulty,
        cities,
        supply,
        cures,
        outbreaks,
        infection_rate_index,
        infection_rate,
        infection_deck_size,
        infection_discard,
        infection_removed,
        player_deck_size,
        player_discard,
        events_removed,
        epidemics_total,
        epidemics_drawn,
        players: players.into_iter().map(public_player).collect(),
        first_player,
        first_player_random,
        turn,
        turn_number,
        actions_left,
        skip_infect,
        waiting,
        pending,
        forecast,
        outcome,
        legal,
        event_offers,
        plan,
        victory_pending,
    }
}

#[cfg(test)]
mod tests {
    use pandemic_core::GameHistory;
    use pandemic_core::bot::play_game;
    use serde_json::{Value, json};
    use uuid::Uuid;

    use super::*;

    fn seat(name: &str, account_id: Option<Uuid>, bot: Option<Strategy>) -> SeatSnapshot {
        SeatSnapshot {
            name: name.into(),
            token: Uuid::new_v4().to_string(),
            bot,
            takeover: false,
            account_id,
            guest: false,
            role_preferences: Vec::new(),
        }
    }

    /// Ann shares; Ben was away and a bot stood in; Mia is a bot; Zebulon has no account.
    fn table(ann: Uuid, ben: Uuid, bot: Uuid) -> RoomSnapshot {
        let mut away = seat("Benedict", Some(ben), Some(Strategy::Planner));
        away.takeover = true;
        RoomSnapshot {
            difficulty: Difficulty::Introductory,
            creator: Some(0),
            slots: vec![
                Some(seat("Player 2", Some(ann), None)),
                None,
                Some(away),
                Some(seat("Mia", Some(bot), Some(Strategy::Heuristic))),
                Some(seat("Zebulon", None, None)),
                None,
            ],
            spectators: vec![seat("Wanda", Some(Uuid::new_v4()), None)],
            game_slots: vec![0, 2, 3, 4],
            last_replay: Some(Uuid::new_v4().to_string()),
            rated: false,
            role_choice: false,
            party: Some(Uuid::new_v4()),
            started_at: 1,
            human_moved: Some(true),
        }
    }

    fn history() -> GameHistory {
        let mut config = GameConfig::new(4, Difficulty::Introductory, 7);
        config.role_preferences = Some(vec![Vec::new(); 4]);
        play_game(config, &[Strategy::Heuristic; 4], 5000).history()
    }

    fn bundle(room: &RoomSnapshot, history: &GameHistory) -> ReplayBundle {
        let seats = room
            .game_slots
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                let s = room.slots[*slot].as_ref().unwrap();
                let bot = s.bot.filter(|_| !s.takeover);
                ReplaySeat {
                    seat: i,
                    display_name: s.name.clone(),
                    account_id: s.account_id.map(|a| a.to_string()),
                    bot_strategy: bot.map(|b| b.id().into()),
                    bot_strategy_version: bot.map(Strategy::version),
                }
            })
            .collect();
        ReplayBundle::build(history, seats, &[]).unwrap()
    }

    #[test]
    fn the_copy_plays_the_same_game_without_the_people() {
        let (ann, ben, bot) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let room = table(ann, ben, bot);
        let original = bundle(&room, &history());
        let mut stored = serde_json::to_value(&original).unwrap();
        // Whatever another version may add is not published.
        stored["header"]["seats"][1]["email"] = json!("ben@example.com");
        stored["room_code"] = json!("SECRETROOM");
        stored["steps"][0]["view_after"]["chat"] = json!("SECRETCHAT");
        let stored = serde_json::to_vec(&stored).unwrap();

        let copy = build(&stored, &room, false, ann).unwrap();
        assert_eq!(copy.shared_by, 0);
        let names: Vec<_> = copy.header.seats.iter().map(|s| &s.display_name).collect();
        assert_eq!(names, ["Player 2", "Player 2 (1)", "Mia", "Player 4"]);
        assert_eq!(copy.header.seats[1].bot_strategy, None);
        assert_eq!(
            copy.header.seats[2].bot_strategy.as_deref(),
            Some("heuristic")
        );
        assert_eq!(copy.steps, original.steps);

        let text = serde_json::to_string(&copy).unwrap();
        let mut secrets: Vec<String> = [
            "Benedict",
            "Zebulon",
            "Wanda",
            "account",
            "example.com",
            "SECRET",
        ]
        .map(String::from)
        .into();
        secrets.extend([ann, ben, bot].map(|id| id.to_string()));
        secrets.extend(room.slots.iter().flatten().map(|s| s.token.clone()));
        for secret in secrets {
            assert!(!text.contains(&secret), "{secret} is in the public copy");
        }
        // The viewer, and every tool that reads bundles, can open it.
        let back: ReplayBundle = serde_json::from_str(&text).unwrap();
        assert_eq!(back.steps, original.steps);

        let bens: Value = serde_json::to_value(build(&stored, &room, false, ben).unwrap()).unwrap();
        assert_eq!(bens["header"]["seats"][0]["display_name"], "Player 1");
        assert_eq!(bens["header"]["seats"][1]["display_name"], "Benedict");
    }

    #[test]
    fn only_a_readable_finished_game_of_the_sharer_gets_a_copy() {
        let (ann, ben, bot) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let room = table(ann, ben, bot);
        let history = history();
        let good = bundle(&room, &history);
        let bytes = |b: &ReplayBundle| serde_json::to_vec(b).unwrap();
        assert!(build(&bytes(&good), &room, false, ann).is_some());
        assert!(build(&bytes(&good), &room, false, bot).is_none(), "a bot");
        assert!(build(&bytes(&good), &room, false, Uuid::new_v4()).is_none());

        let mut newer = good.clone();
        newer.replay_format += 1;
        assert!(build(&bytes(&newer), &room, false, ann).is_none());
        let mut fewer = room.clone();
        fewer.game_slots.pop();
        assert!(build(&bytes(&good), &fewer, false, ann).is_none());
        let mut claims = good.clone();
        claims.revealed = false;
        assert!(build(&bytes(&claims), &room, false, ann).is_none());
        assert!(build(b"{}", &room, false, ann).is_none());
    }

    #[test]
    fn a_game_ended_early_keeps_its_draw_piles_secret() {
        let (ann, ben, bot) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let room = table(ann, ben, bot);
        let forecast = |a: &PlayerAction| matches!(a, PlayerAction::ForecastOrder { .. });
        // A game in which someone played Forecast, stopped right after it.
        let history = (1..200)
            .find_map(|seed| {
                let config = GameConfig::new(4, Difficulty::Introductory, seed);
                let mut history = play_game(config, &[Strategy::Heuristic; 4], 5000).history();
                let at = history.actions.iter().position(|l| forecast(&l.action))?;
                history.actions.truncate(at + 1);
                Some(history)
            })
            .unwrap();
        let mut stored = bundle(&room, &history);
        let order = stored.steps.last().unwrap().action.clone().unwrap();
        stored.steps[1].annotation = Some(Annotation {
            candidates: vec![Scored {
                action: order,
                score: 1.0,
            }],
            note: String::new(),
        });
        let copy = build(&serde_json::to_vec(&stored).unwrap(), &room, false, ann).unwrap();
        assert!(!copy.revealed);
        let text = serde_json::to_string(&copy).unwrap();
        assert!(!text.contains("\"seed\""));
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["header"]["outcome"], Value::Null);
        for step in json["steps"].as_array().unwrap() {
            assert_eq!(step["view_after"]["player_deck"], json!([]));
            assert_eq!(step["view_after"]["infection_deck"], json!([]));
            assert!(step["view_after"].get("forecast_cards").is_none());
        }
        let hidden = json!({ "type": "ForecastOrder", "order": [] });
        let steps = json["steps"].as_array().unwrap();
        assert_eq!(steps.last().unwrap()["action"], hidden);
        assert_eq!(steps[1]["annotation"]["candidates"][0]["action"], hidden);
    }

    #[test]
    fn names_a_browser_sent_are_replaced() {
        let (ann, ben, bot) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut room = table(ann, ben, bot);
        let stored = serde_json::to_vec(&bundle(&room, &history())).unwrap();
        let names = |room: &RoomSnapshot| -> Vec<String> {
            let copy = build(&stored, room, true, ann).unwrap();
            let seats = copy.header.seats.into_iter();
            seats.map(|s| s.display_name).collect()
        };
        assert_eq!(names(&room), ["Player 1", "Player 2", "Mia", "Player 4"]);
        room.slots[3].as_mut().unwrap().name = "Grandma".into();
        assert_eq!(names(&room)[2], "Heuristic bot");
    }

    /// Replays stored before the American spelling and with the old hand option.
    #[test]
    fn a_replay_from_an_older_version_can_be_shared() {
        let (ann, ben, bot) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let room = table(ann, ben, bot);
        let mut old = serde_json::to_value(bundle(&room, &history())).unwrap();
        old["rules_rev"] = json!(1);
        old["header"]["config"]["open_hands"] = json!(true);
        old["steps"][1]["events"] = json!([{ "type": "RequestCancelled" }]);
        let copy = build(&serde_json::to_vec(&old).unwrap(), &room, false, ann).unwrap();
        assert_eq!(copy.rules_rev, 1);
    }
}
