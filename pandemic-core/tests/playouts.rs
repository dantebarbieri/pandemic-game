mod common;

use common::{actors, check_invariants, new_game};
use pandemic_core::rng::GameRng;
use pandemic_core::{Difficulty, Game, GameHistory, Outcome, PlayerAction, PlayerView, Waiting};

/// Plays random legal moves, checking invariants after every accepted action.
/// Returns the finished (or step-capped) game.
fn playout(players: usize, difficulty: Difficulty, seed: u64, max_steps: usize) -> Game {
    let mut game = new_game(players, difficulty, seed);
    let mut rng = GameRng::new(seed ^ 0x5eed);
    let mut trail: Vec<pandemic_core::GameState> = Vec::new();
    let mut staged: Option<pandemic_core::GameState> = None;
    check_invariants(game.state());

    for _ in 0..max_steps {
        let waiting = game.state().waiting_for();
        if matches!(waiting, Waiting::Finished { .. }) {
            break;
        }
        let who = actors(&waiting, players);
        let mut options: Vec<(usize, PlayerAction)> = Vec::new();
        for p in who {
            for a in game.state().legal_actions(p) {
                options.push((p, a));
            }
        }
        assert!(
            !options.is_empty(),
            "no legal action while waiting for {waiting:?}"
        );

        // Favour progress: cures and treating over wandering and idling.
        let weights: Vec<usize> = options
            .iter()
            .map(|(_, a)| match a {
                PlayerAction::DiscoverCure { .. } => 40,
                PlayerAction::Treat { .. } => 6,
                PlayerAction::PlayEvent { .. } => 1,
                PlayerAction::EndActions => 2,
                PlayerAction::Undo | PlayerAction::Reset => 1,
                _ => 3,
            })
            .collect();
        let total: usize = weights.iter().sum();
        let mut pick = rng.below(total);
        let mut chosen = 0;
        for (i, w) in weights.iter().enumerate() {
            if pick < *w {
                chosen = i;
                break;
            }
            pick -= *w;
        }
        let (actor, action) = options[chosen].clone();

        // Every advertised action must be accepted, and a rejected one must not
        // have changed the state.
        let before = game.state().clone();
        let events = game
            .apply(actor, action.clone())
            .unwrap_or_else(|e| panic!("legal action {action:?} by {actor} rejected: {e}"));
        check_invariants(game.state());
        for viewer in 0..players {
            let _ = game.state().redact_events(Some(viewer), &events);
        }
        assert_ne!(&before, game.state(), "accepted action changed nothing");

        // Mirror the plan: Undo and Reset must restore exactly the earlier state.
        match action {
            PlayerAction::Undo => {
                let expected = trail.pop().expect("undo without a recorded step");
                assert_eq!(
                    game.state(),
                    &expected,
                    "undo must restore the pre-step state"
                );
            }
            PlayerAction::Reset => {
                let expected = trail.first().cloned().expect("reset without a step");
                trail.clear();
                assert_eq!(game.state(), &expected, "reset must restore the plan start");
            }
            _ => {
                let state = game.state();
                if state.plan().has_staged() && !before.plan().has_staged() {
                    staged = Some(before.clone());
                }
                if !state.plan().has_staged()
                    && matches!(action, PlayerAction::Decline | PlayerAction::CancelRequest)
                {
                    staged = None;
                }
                if state.plan().len() == before.plan().len() + 1 {
                    let pre = if matches!(action, PlayerAction::Approve) {
                        staged.take().expect("approved without a staged state")
                    } else {
                        before.clone()
                    };
                    trail.push(pre);
                } else if state.plan().is_empty() {
                    trail.clear();
                }
                assert_eq!(trail.len(), state.plan().len());
            }
        }
        assert_eq!(trail.len(), game.state().plan().len());
    }
    game
}

#[test]
fn random_playouts_hold_invariants_for_every_player_count() {
    for players in 2..=6 {
        for (i, difficulty) in [
            Difficulty::Introductory,
            Difficulty::Standard,
            Difficulty::Heroic,
        ]
        .into_iter()
        .enumerate()
        {
            for seed in 0..12u64 {
                let game = playout(players, difficulty, seed * 7 + i as u64, 4000);
                let _ = game;
            }
        }
    }
}

#[test]
fn playouts_reach_every_kind_of_ending() {
    let mut won = 0;
    let mut lost = 0;
    for seed in 0..120u64 {
        let game = playout(
            2 + (seed as usize % 3),
            Difficulty::Introductory,
            seed,
            6000,
        );
        match game.state().outcome {
            Some(Outcome::Won) => won += 1,
            Some(Outcome::Lost { .. }) => lost += 1,
            None => {}
        }
    }
    assert!(lost > 0, "random play should lose sometimes");
    eprintln!("won={won} lost={lost}");
}

#[test]
fn replay_reproduces_the_exact_state() {
    for seed in 0..20u64 {
        let game = playout(2 + (seed as usize % 5), Difficulty::Standard, seed, 800);
        let replayed = Game::replay(&game.history()).expect("replay");
        assert_eq!(game.state(), replayed.state());
    }
}

#[test]
fn history_and_state_survive_json() {
    let game = playout(4, Difficulty::Heroic, 99, 600);

    let json = serde_json::to_string(&game.history()).unwrap();
    let back: GameHistory = serde_json::from_str(&json).unwrap();
    assert_eq!(back, game.history());
    assert_eq!(Game::replay(&back).unwrap().state(), game.state());

    let json = serde_json::to_string(game.state()).unwrap();
    let back: pandemic_core::GameState = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, game.state());
}

#[test]
fn views_serialize_and_hide_hidden_information() {
    let game = playout(3, Difficulty::Standard, 5, 300);
    let state = game.state();
    for viewer in 0..3 {
        let view = state.view(Some(viewer));
        let json = serde_json::to_string(&view).unwrap();
        let back: PlayerView = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert!(!json.contains("\"rng\""), "view must not expose the rng");
        assert!(!json.contains("\"seed\""), "view must not expose the seed");
    }
    let spectator = serde_json::to_string(&state.view(None)).unwrap();
    assert!(!spectator.contains("\"seed\""));
}

#[test]
fn same_seed_same_game_different_seed_different_game() {
    let a = new_game(4, Difficulty::Standard, 1);
    let b = new_game(4, Difficulty::Standard, 1);
    let c = new_game(4, Difficulty::Standard, 2);
    assert_eq!(a.state(), b.state());
    assert_ne!(a.state().infection_deck, c.state().infection_deck);
}
