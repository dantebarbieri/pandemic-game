//! Matched seed seat-game samples for the postgame estimator.
use pandemic_core::{
    Difficulty, GameConfig,
    bot::{Strategy, play_game, review::analyze},
};

fn main() {
    for bot in [Strategy::Heuristic, Strategy::Planner, Strategy::Rollout] {
        let mut samples = vec![];
        for seed in 0..60 {
            let n = 2 + seed % 5;
            let difficulty = [
                Difficulty::Introductory,
                Difficulty::Standard,
                Difficulty::Heroic,
            ][seed % 3];
            let game = play_game(
                GameConfig::new(n, difficulty, seed as u64),
                &vec![bot; n],
                5000,
            );
            let review = analyze(&game.history()).unwrap();
            for seat in 0..n {
                let moves: Vec<_> = review.moves.iter().filter(|m| m.seat == seat).collect();
                if moves.len() >= 12 && moves.last().unwrap().turn - moves[0].turn >= 3 * (n as u32)
                {
                    samples.push(
                        moves.iter().map(|m| m.gap.clamp(0., 150.)).sum::<f64>()
                            / moves.len() as f64,
                    );
                }
            }
        }
        let n = samples.len() as f64;
        let avg = samples.iter().sum::<f64>() / n;
        let sd = (samples.iter().map(|x| (x - avg).powi(2)).sum::<f64>() / (n - 1.)).sqrt();
        println!("{bot:?}: {n} seats, mean {avg:.3}, sd {sd:.3}");
    }
}
