//! Tunes the Planner's evaluation weights by coordinate descent on its fast
//! greedy mode (one turn plan, no sampling), on all cores.
//!
//! `cargo run --release -p pandemic-core --example planner_tune -- [games per player count] [passes] [first_seed]`
//!
//! Prints the best weights found as a Rust array.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use pandemic_core::bot::planner_eval::{N, NAMES, Weights};
use pandemic_core::bot::{BotContext, PlannerBudget, Strategy, decide_planner, seat_to_act};
use pandemic_core::{Color, Difficulty, Game, GameConfig, Outcome};

const GREEDY: PlannerBudget = PlannerBudget {
    beam: 8,
    plans: 1,
    samples: 0,
    extra_turns: 0,
    policy_beam: 1,
};

/// 3 points per win plus 1 per cure.
fn play(config: GameConfig, w: &Weights) -> f64 {
    let players = config.players;
    let mut game = Game::new(config).expect("valid config");
    let bots = vec![true; players];
    for _ in 0..5_000 {
        let Some(seat) = seat_to_act(game.state(), &bots) else {
            break;
        };
        let ctx = BotContext {
            seat,
            strategy: Strategy::Planner,
            action_idx: game.revision(),
            bot_seats: bots.clone(),
        };
        let Some(d) = decide_planner(game.state(), &ctx, GREEDY, w) else {
            break;
        };
        game.apply(seat, d.action).expect("legal");
    }
    let s = game.state();
    let cures = Color::ALL.iter().filter(|c| s.cure(**c).is_cured()).count() as f64;
    cures
        + if s.outcome == Some(Outcome::Won) {
            3.0
        } else {
            0.0
        }
}

fn objective(w: &Weights, games: u64, first_seed: u64) -> f64 {
    let configs: Vec<GameConfig> = [2usize, 3, 4]
        .iter()
        .flat_map(|p| {
            (0..games).map(move |i| GameConfig::new(*p, Difficulty::Standard, first_seed + i))
        })
        .collect();
    let next = AtomicU64::new(0);
    let total = Mutex::new(0.0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed) as usize;
                    let Some(config) = configs.get(i) else {
                        break;
                    };
                    let v = play(config.clone(), w);
                    *total.lock().unwrap() += v;
                }
            });
        }
    });
    *total.lock().unwrap() / configs.len() as f64
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, d: &str| args.get(i).cloned().unwrap_or_else(|| d.to_string());
    let games: u64 = arg(0, "150").parse().unwrap();
    let passes: usize = arg(1, "2").parse().unwrap();
    let first_seed: u64 = arg(2, "5000000").parse().unwrap();
    let mut best = Weights::DEFAULT;
    let mut best_score = objective(&best, games, first_seed);
    println!("start {best_score:.3}");
    for pass in 0..passes {
        let factors: &[f64] = match pass {
            0 => &[2.0, 0.5],
            1 => &[1.4, 0.7],
            _ => &[1.2, 0.83],
        };
        for i in 0..N {
            for f in factors {
                let mut w = best;
                w.0[i] *= f;
                let score = objective(&w, games, first_seed);
                if score > best_score {
                    best_score = score;
                    best = w;
                    println!("pass {pass} {} x{f} -> {score:.3}", NAMES[i]);
                    break;
                }
            }
        }
    }
    let validation = objective(&best, games, first_seed + 1_000_000);
    let baseline = objective(&Weights::DEFAULT, games, first_seed + 1_000_000);
    println!("validation {validation:.3} (default {baseline:.3})");
    println!("{:?}", best.0);
}
