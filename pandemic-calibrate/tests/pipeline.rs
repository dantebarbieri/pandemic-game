//! The calibration pipeline, end to end, on a synthetic simulator with known
//! strengths, plus a short run on the real engine.

use game_ratings::calibrate::{ParameterKind, SeededLineups, validate_import};
use game_ratings::glicko_expectation;
use pandemic_calibrate::{
    EngineSimulator, Options, Setup, Simulator, calibrate, difficulty_label, plan_game, report,
    run_games, setups,
};
use pandemic_core::bot::Strategy;

/// Outcomes drawn from the Pandemic model with fixed true strengths.
struct Synthetic;

const BOTS: [f64; 2] = [1500.0, 1580.0];

fn opponent(setup: Setup) -> f64 {
    let base = match difficulty_label(setup.difficulty) {
        "introductory" => 1650.0,
        "standard" => 1800.0,
        _ => 1950.0,
    };
    base + 25.0 * setup.players as f64
}

impl Simulator for Synthetic {
    fn bots(&self) -> Vec<String> {
        vec!["heuristic".into(), "rollout".into()]
    }
    fn excluded(&self) -> Vec<String> {
        vec!["random".into()]
    }
    fn play(&self, setup: Setup, lineup: &[usize], game_seed: u64) -> bool {
        if lineup.contains(&2) {
            return false;
        }
        let team = lineup.iter().map(|b| BOTS[*b]).sum::<f64>() / lineup.len() as f64;
        let p = glicko_expectation(team - opponent(setup));
        let u = (SeededLineups::new(game_seed).next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        u < p
    }
}

fn options(games_per_seed: u64) -> Options {
    Options {
        games_per_seed,
        held_out_games: 4_000,
        // The live-path probe is a two-sigma check, so about one probe seed in twenty
        // fails by chance; this one is fixed so the test is deterministic.
        probe_seed: 708,
        verbose: false,
        ..Options::standard("test-build".into(), "2".into(), 4)
    }
}

#[test]
fn synthetic_strengths_are_recovered_and_pass_import() {
    let opts = options(12_000);
    let (file, summary) = calibrate(&Synthetic, &opts);
    assert_eq!(summary.import_check, Ok(()), "{}", report(&file, &summary));
    validate_import(&file, "test-build", "2").unwrap();
    assert_eq!(file.pool, "pandemic:coop");
    assert_eq!(file.excluded_strategies, ["random"]);

    let est = |id: &str| file.fit.estimates.iter().find(|e| e.id == id).unwrap();
    assert_eq!(est("heuristic").latent, 1500.0);
    let rollout = est("rollout");
    assert!((rollout.latent - BOTS[1]).abs() < 3.0 * rollout.standard_error);
    for setup in setups() {
        let e = est(&setup.id());
        assert_eq!(e.kind, ParameterKind::Opponent);
        assert!(
            (e.latent - opponent(setup)).abs() < 4.0 * e.standard_error,
            "{}: {} vs {}",
            setup.id(),
            e.latent,
            opponent(setup)
        );
    }
    let text = report(&file, &summary);
    assert!(text.contains("Import self-check: **passed**"));
    assert!(text.contains("| standard |"));
}

#[test]
fn runs_are_deterministic_and_extend_by_prefix() {
    let full = run_games(&Synthetic, 9, 0..300, 4, "");
    let again = run_games(&Synthetic, 9, 0..300, 3, "");
    assert_eq!(full, again);
    let mut split = run_games(&Synthetic, 9, 0..120, 2, "");
    split.extend(run_games(&Synthetic, 9, 120..300, 5, ""));
    assert_eq!(full, split);
    assert_ne!(full, run_games(&Synthetic, 10, 0..300, 4, ""));
}

#[test]
fn lineups_cover_every_mix() {
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..3_000 {
        let (setup, lineup, _) = plan_game(1, i, 2);
        assert_eq!(lineup.len(), setups()[setup].players);
        seen.insert((setup, lineup.iter().filter(|b| **b == 1).count()));
    }
    let expected: usize = setups().iter().map(|s| s.players + 1).sum();
    assert_eq!(seen.len(), expected);
}

#[test]
fn three_bot_pairs_share_a_deck_and_one_challenger() {
    let mut challengers = std::collections::BTreeSet::new();
    for pair in 0..600 {
        let (s0, even, g0) = plan_game(3, 2 * pair, 3);
        let (s1, odd, g1) = plan_game(3, 2 * pair + 1, 3);
        assert_eq!((s0, g0), (s1, g1));
        assert!(even.iter().all(|b| *b == 0));
        let seated: std::collections::BTreeSet<usize> =
            odd.iter().copied().filter(|b| *b != 0).collect();
        assert_eq!(seated.len(), 1, "{odd:?}");
        challengers.extend(seated);
    }
    assert_eq!(challengers, [1, 2].into());
}

#[test]
fn engine_games_finish() {
    let sim = EngineSimulator {
        bots: vec![Strategy::Heuristic, Strategy::Random],
        excluded: vec![],
    };
    let games = run_games(&sim, 1, 0..6, 4, "");
    assert_eq!(games.len(), 6);
    assert_eq!(
        sim.bots(),
        [Strategy::Heuristic.id(), Strategy::Random.id()]
    );
}
