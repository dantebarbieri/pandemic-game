//! Win rates, loss reasons and thinking time of the bot strategies, on all cores.
//!
//! `cargo run --release -p pandemic-core --example bot_bench -- [strategies] [players] [games] [difficulties] [first_seed]`
//!
//! e.g. `... -- heuristic,rollout,planner 2,4 200 introductory,standard,heroic`. Every
//! strategy plays the same seeds, so the comparison is paired.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use pandemic_core::bot::{BotContext, Strategy, decide, seat_to_act};
use pandemic_core::{Difficulty, Game, GameConfig, Outcome};

struct Run {
    outcome: Option<Outcome>,
    decisions: u64,
    secs: f64,
    max_secs: f64,
    cures: usize,
    turns: u32,
}

fn play(config: GameConfig, strategy: Strategy) -> Run {
    let players = config.players;
    let mut game = Game::new(config).expect("valid config");
    let bots = vec![true; players];
    let (mut decisions, mut secs, mut max_secs) = (0, 0.0, 0.0f64);
    for _ in 0..5_000 {
        let Some(seat) = seat_to_act(game.state(), &bots) else {
            break;
        };
        let ctx = BotContext {
            seat,
            strategy,
            action_idx: game.revision(),
            bot_seats: bots.clone(),
        };
        let start = Instant::now();
        let Some(d) = decide(game.state(), &ctx) else {
            break;
        };
        let t = start.elapsed().as_secs_f64();
        decisions += 1;
        secs += t;
        max_secs = max_secs.max(t);
        game.apply(seat, d.action).expect("bots play legal moves");
    }
    let s = game.state();
    Run {
        cures: pandemic_core::Color::ALL
            .iter()
            .filter(|c| s.cure(**c).is_cured())
            .count(),
        turns: s.turn_number,
        outcome: s.outcome,
        decisions,
        secs,
        max_secs,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, d: &str| args.get(i).cloned().unwrap_or_else(|| d.to_string());
    let strategies: Vec<Strategy> = arg(0, "heuristic,rollout")
        .split(',')
        .map(|s| Strategy::from_id(s).unwrap_or_else(|| panic!("unknown strategy {s}")))
        .collect();
    let players: Vec<usize> = arg(1, "2,4")
        .split(',')
        .map(|p| p.parse().unwrap())
        .collect();
    let games: u64 = arg(2, "100").parse().unwrap();
    let difficulties: Vec<Difficulty> = arg(3, "introductory,standard,heroic")
        .split(',')
        .map(|d| match d {
            "introductory" => Difficulty::Introductory,
            "standard" => Difficulty::Standard,
            "heroic" => Difficulty::Heroic,
            _ => panic!("unknown difficulty {d}"),
        })
        .collect();
    let first_seed: u64 = arg(4, "1000000").parse().unwrap();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());

    println!(
        "| Difficulty | Players | Strategy | Won | Win rate | Losses | Cures | Turns | ms/decision | max ms |"
    );
    println!("|---|---:|---|---:|---:|---|---:|---:|---:|---:|");
    for &difficulty in &difficulties {
        for &p in &players {
            for &strategy in &strategies {
                let next = AtomicU64::new(0);
                let runs = Mutex::new(Vec::new());
                std::thread::scope(|scope| {
                    for _ in 0..threads {
                        scope.spawn(|| {
                            loop {
                                let i = next.fetch_add(1, Ordering::Relaxed);
                                if i >= games {
                                    break;
                                }
                                let config = GameConfig::new(p, difficulty, first_seed + i);
                                let run = play(config, strategy);
                                runs.lock().unwrap().push(run);
                            }
                        });
                    }
                });
                let runs = runs.into_inner().unwrap();
                let won = runs
                    .iter()
                    .filter(|r| r.outcome == Some(Outcome::Won))
                    .count();
                let mut losses: BTreeMap<String, usize> = BTreeMap::new();
                for r in &runs {
                    let key = match r.outcome {
                        Some(Outcome::Won) => continue,
                        Some(Outcome::Lost { reason }) => {
                            let r = format!("{reason:?}");
                            if r.starts_with("Cubes") {
                                "cubes".into()
                            } else if r.starts_with("Outbreaks") {
                                "outbreaks".into()
                            } else {
                                "deck".into()
                            }
                        }
                        None => "Unfinished".into(),
                    };
                    *losses.entry(key).or_default() += 1;
                }
                let decisions: u64 = runs.iter().map(|r| r.decisions).sum();
                let secs: f64 = runs.iter().map(|r| r.secs).sum();
                let max = runs.iter().map(|r| r.max_secs).fold(0.0, f64::max);
                let losses: Vec<String> = losses.iter().map(|(k, v)| format!("{k} {v}")).collect();
                println!(
                    "| {difficulty:?} | {p} | {} | {won}/{games} | {:.1} % | {} | {:.2} | {:.1} | {:.2} | {:.0} |",
                    strategy.id(),
                    100.0 * won as f64 / games as f64,
                    losses.join(", "),
                    runs.iter().map(|r| r.cures).sum::<usize>() as f64 / games as f64,
                    runs.iter().map(|r| r.turns).sum::<u32>() as f64 / games as f64,
                    1000.0 * secs / decisions.max(1) as f64,
                    1000.0 * max,
                );
            }
        }
    }
}
