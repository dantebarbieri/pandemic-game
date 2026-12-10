mod common;

use std::time::Instant;

use common::check_invariants;
use pandemic_core::bot::{BotContext, Strategy, decide, play_game, seat_to_act};
use pandemic_core::{
    CityId, Difficulty, Game, GameConfig, MoveKind, Outcome, PlayerAction, Waiting,
};

fn config(players: usize, difficulty: Difficulty, seed: u64) -> GameConfig {
    GameConfig::new(players, difficulty, seed)
}

/// Plays a bot game, checking every invariant along the way.
fn checked_game(players: usize, difficulty: Difficulty, seed: u64, strategy: Strategy) -> Game {
    let mut game = Game::new(config(players, difficulty, seed)).unwrap();
    let bots = vec![true; players];
    for _ in 0..3000 {
        let Some(seat) = seat_to_act(game.state(), &bots) else {
            break;
        };
        let ctx = BotContext {
            seat,
            strategy,
            action_idx: game.revision(),
            bot_seats: bots.clone(),
        };
        let decision = decide(game.state(), &ctx).expect("a bot always has a move");
        game.apply(seat, decision.action.clone())
            .unwrap_or_else(|e| panic!("{strategy:?} played illegal {:?}: {e}", decision.action));
        check_invariants(game.state());
    }
    assert!(game.state().outcome.is_some(), "game did not finish");
    game
}

fn won(game: &Game) -> bool {
    game.state().outcome == Some(Outcome::Won)
}

#[test]
fn bots_only_play_legal_moves_to_the_end() {
    for seed in 0..6 {
        for strategy in [Strategy::Random, Strategy::Heuristic] {
            let players = 2 + (seed as usize % 3);
            let difficulty = [
                Difficulty::Introductory,
                Difficulty::Standard,
                Difficulty::Heroic,
            ][seed as usize % 3];
            checked_game(players, difficulty, seed, strategy);
        }
    }
}

#[test]
#[ignore = "slow: run with --release --ignored"]
fn bots_only_play_legal_moves_many_games() {
    for seed in 0..200 {
        let players = 2 + (seed as usize % 5);
        checked_game(players, Difficulty::Standard, seed, Strategy::Heuristic);
    }
}

#[test]
fn bot_games_are_reproducible_and_replayable() {
    let a = play_game(
        config(3, Difficulty::Standard, 42),
        &[Strategy::Heuristic; 3],
        3000,
    );
    let b = play_game(
        config(3, Difficulty::Standard, 42),
        &[Strategy::Heuristic; 3],
        3000,
    );
    assert_eq!(a.history(), b.history());
    let replayed = Game::replay(&a.history()).unwrap();
    assert_eq!(replayed.state(), a.state());
}

#[test]
fn heuristic_beats_random() {
    let games = 6;
    let heuristic = (0..games)
        .filter(|s| {
            won(&play_game(
                config(2, Difficulty::Introductory, *s),
                &[Strategy::Heuristic; 2],
                3000,
            ))
        })
        .count();
    let random = (0..games)
        .filter(|s| {
            won(&play_game(
                config(2, Difficulty::Introductory, *s),
                &[Strategy::Random; 2],
                3000,
            ))
        })
        .count();
    assert!(
        heuristic > random,
        "heuristic {heuristic} vs random {random}"
    );
}

/// A decision must not depend on the hidden order of either deck.
#[test]
fn decisions_ignore_hidden_deck_order() {
    for seed in 0..8 {
        let mut game = Game::new(config(3, Difficulty::Standard, seed)).unwrap();
        let bots = vec![true; 3];
        for step in 0..60 {
            let Some(seat) = seat_to_act(game.state(), &bots) else {
                break;
            };
            for strategy in [Strategy::Heuristic, Strategy::Rollout, Strategy::Planner] {
                if strategy != Strategy::Heuristic && step % 20 != 0 {
                    continue;
                }
                let ctx = BotContext {
                    seat,
                    strategy,
                    action_idx: game.revision(),
                    bot_seats: bots.clone(),
                };
                let real = decide(game.state(), &ctx).unwrap();
                let mut other = game.state().clone();
                other.player_deck.reverse();
                other.infection_deck.reverse();
                let swapped = decide(&other, &ctx).unwrap();
                assert_eq!(
                    real, swapped,
                    "seed {seed} step {step}: {strategy:?} peeked"
                );
            }
            let ctx = BotContext {
                seat,
                strategy: Strategy::Heuristic,
                action_idx: game.revision(),
                bot_seats: bots.clone(),
            };
            let d = decide(game.state(), &ctx).unwrap();
            game.apply(seat, d.action).unwrap();
        }
    }
}

#[test]
fn bots_wait_for_humans() {
    let game = Game::new(config(2, Difficulty::Standard, 1)).unwrap();
    let turn = match game.state().waiting_for() {
        Waiting::Actions { player } => player,
        w => panic!("{w:?}"),
    };
    let mut bots = vec![true; 2];
    bots[turn] = false;
    assert_eq!(seat_to_act(game.state(), &bots), None);
    let ctx = BotContext {
        seat: 1 - turn,
        strategy: Strategy::Heuristic,
        action_idx: 0,
        bot_seats: bots,
    };
    assert_eq!(decide(game.state(), &ctx), None);
}

#[test]
fn bots_manifest_matches_the_code() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../bots.json")).unwrap();
    assert_eq!(manifest["game"], "pandemic");
    let listed = manifest["bots"].as_array().unwrap();
    assert_eq!(listed.len(), Strategy::OFFERED.len());
    for (entry, strategy) in listed.iter().zip(Strategy::OFFERED) {
        assert_eq!(entry["strategy"], strategy.id());
        assert_eq!(entry["strategy_version"], strategy.version());
        // `version` and `name` are the fields `accounts-admin bots sync` reads.
        assert_eq!(entry["version"], strategy.version().to_string());
        assert_eq!(entry["account"], strategy.account_name().unwrap());
        assert_eq!(entry["name"], strategy.account_name().unwrap());
        assert_eq!(entry["default"], strategy == Strategy::DEFAULT);
    }
}

/// Prints win rates and timings, e.g.
/// `BOT_REPORT=heuristic,rollout BOT_PLAYERS=4 BOT_GAMES=20 cargo test --release
/// -p pandemic-core --test bots -- --ignored --nocapture strength_report`
#[test]
#[ignore = "benchmark"]
fn strength_report() {
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
    let strategies: Vec<Strategy> = env("BOT_REPORT", "random,heuristic,rollout")
        .split(',')
        .filter_map(Strategy::from_id)
        .collect();
    let players: usize = env("BOT_PLAYERS", "4").parse().unwrap();
    let games: u64 = env("BOT_GAMES", "20").parse().unwrap();
    let verbose = std::env::var("BOT_VERBOSE").is_ok();
    let only = env("BOT_DIFF", "");
    for difficulty in [
        Difficulty::Introductory,
        Difficulty::Standard,
        Difficulty::Heroic,
    ] {
        if !only.is_empty() && !format!("{difficulty:?}").eq_ignore_ascii_case(&only) {
            continue;
        }
        for &strategy in &strategies {
            let start = Instant::now();
            let mut wins = 0;
            let mut decisions = 0;
            for seed in 0..games {
                let g = play_game(
                    config(players, difficulty, seed),
                    &vec![strategy; players],
                    5000,
                );
                wins += usize::from(won(&g));
                decisions += g.revision();
                if verbose {
                    let s = g.state();
                    println!(
                        "  seed {seed}: {:?} turn {} outbreaks {} cures {:?}",
                        s.outcome, s.turn_number, s.outbreaks, s.cures
                    );
                }
            }
            let per = start.elapsed().as_secs_f64() * 1000.0 / decisions as f64;
            println!("{difficulty:?} {strategy:?}: {wins}/{games} won, {per:.3} ms per decision");
        }
    }
}

/// Worst-case Rollout thinking time. Run in release:
/// `cargo test --release -p pandemic-core --test bots -- --ignored --nocapture rollout_time`
#[test]
#[ignore = "benchmark"]
fn rollout_time() {
    thinking_time(Strategy::Rollout);
}

/// Worst-case Planner thinking time. Run in release:
/// `cargo test --release -p pandemic-core --test bots -- --ignored --nocapture planner_time`
#[test]
#[ignore = "benchmark"]
fn planner_time() {
    thinking_time(Strategy::Planner);
}

fn thinking_time(strategy: Strategy) {
    let mut times = Vec::new();
    for (seed, players) in [(1, 2), (2, 4), (3, 6)] {
        let mut game = Game::new(config(players, Difficulty::Standard, seed)).unwrap();
        let bots = vec![true; players];
        while let Some(seat) = seat_to_act(game.state(), &bots) {
            let ctx = BotContext {
                seat,
                strategy,
                action_idx: game.revision(),
                bot_seats: bots.clone(),
            };
            let start = Instant::now();
            let d = decide(game.state(), &ctx).unwrap();
            times.push(start.elapsed().as_secs_f64());
            game.apply(seat, d.action).unwrap();
        }
    }
    times.sort_by(f64::total_cmp);
    let p = |q: f64| times[((times.len() - 1) as f64 * q) as usize] * 1000.0;
    println!(
        "decisions {} median {:.1} ms p95 {:.1} ms max {:.1} ms",
        times.len(),
        p(0.5),
        p(0.95),
        p(1.0)
    );
    assert!(p(1.0) < 1000.0);
}

/// Fewest drives and shuttle flights from `from` to `to` on `s`'s board.
fn ground_distance(s: &pandemic_core::GameState, from: CityId, to: CityId) -> usize {
    let stations: Vec<CityId> = CityId::all().filter(|c| s.has_station(*c)).collect();
    let mut dist = vec![usize::MAX; CityId::all().count()];
    dist[from.index()] = 0;
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(c) = queue.pop_front() {
        let shuttles: &[CityId] = if s.has_station(c) { &stations } else { &[] };
        for &n in c.neighbors().iter().chain(shuttles) {
            if dist[n.index()] == usize::MAX {
                dist[n.index()] = dist[c.index()] + 1;
                queue.push_back(n);
            }
        }
    }
    dist[to.index()]
}

/// Every run of the Planner's own drives and shuttle flights, with nothing in
/// between, is a shortest route between where it started and where it ended.
fn wasted_routes(players: usize, seed: u64) -> (usize, usize) {
    let mut game = Game::new(config(players, Difficulty::Standard, seed)).unwrap();
    let bots = vec![true; players];
    let (mut runs, mut wasted) = (0, 0);
    let mut run: Option<(pandemic_core::GameState, CityId, usize)> = None;
    for _ in 0..3000 {
        let Some(seat) = seat_to_act(game.state(), &bots) else {
            break;
        };
        let ctx = BotContext {
            seat,
            strategy: Strategy::Planner,
            action_idx: game.revision(),
            bot_seats: bots.clone(),
        };
        let action = decide(game.state(), &ctx).unwrap().action;
        let ground = matches!(
            &action,
            PlayerAction::Move { target, mv: MoveKind::Drive { .. } | MoveKind::Shuttle { .. } }
                if *target == seat
        );
        if ground {
            let at = game.state().players[seat].location;
            run = match run.take() {
                Some((start, from, n)) => Some((start, from, n + 1)),
                None => Some((game.state().clone(), at, 1)),
            };
        }
        let before_turn = game.state().turn_number;
        let before = game.state().clone();
        game.apply(seat, action).unwrap();
        if (!ground || game.state().turn_number != before_turn)
            && let Some((start, from, n)) = run.take()
        {
            let mover = start.turn;
            // A non-ground action closes the run; it may move the pawn too.
            let end = if ground { game.state() } else { &before };
            let to = end.players[mover].location;
            runs += 1;
            let shortest = ground_distance(&start, from, to);
            if n > shortest {
                wasted += 1;
                eprintln!(
                    "seed {seed}: {n} moves from {} to {} where {shortest} would do",
                    from.name(),
                    to.name()
                );
            }
        }
    }
    (runs, wasted)
}

#[test]
fn planner_routes_are_shortest() {
    let (mut runs, mut wasted) = (0, 0);
    // Every drive and shuttle run, across decisions, is a shortest route.
    for seed in 0..3 {
        let (r, w) = wasted_routes(2 + seed as usize, 40 + seed);
        runs += r;
        wasted += w;
    }
    assert!(runs > 10, "only {runs} routes");
    assert_eq!(
        wasted, 0,
        "{wasted} of {runs} routes were longer than needed"
    );
}
