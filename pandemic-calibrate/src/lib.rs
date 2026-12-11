//! Calibration of the `pandemic:coop` rating pool (design doc §7.6 and §7.7).
//!
//! Pandemic is co-operative, so a team plays against the game. Each
//! (difficulty, player count) pair is a fixed-rated *virtual opponent*, and
//! each bot strategy has a fixed rating. Both kinds of parameter are fitted
//! together from simulated bot games, with the Heuristic bot anchored at 1500.
//!
//! The pipeline is deterministic: every game is a pure function of its
//! calibration seed and index, games run in parallel but are collected in
//! index order, and the fit is `game_ratings::calibrate::fit`. Game play goes
//! through the [`Simulator`] trait, so the pipeline can be tested quickly with
//! synthetic outcomes as well as run for real on the engine.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use game_ratings::calibrate::{
    self, Acceptance, CalibrationFile, Estimate, Fit, FitSpec, HeldOutCell, Model, Observation,
    Parameter, ParameterKind, Probe, Recovery, SeedSpread, SeededLineups, StrategyWinRate,
};
use game_ratings::{GlickoRating, TeamPlayer, glicko_expectation, update_pandemic};
use pandemic_core::bot::Strategy;
use pandemic_core::{Difficulty, GameConfig, Outcome};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const POOL: &str = "pandemic:coop";
pub const DIFFICULTIES: [Difficulty; 3] = [
    Difficulty::Introductory,
    Difficulty::Standard,
    Difficulty::Heroic,
];
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 6;
/// Seed spread above which the game count doubles (display points).
pub const MAX_SPREAD: f64 = 25.0;

/// One virtual opponent: a difficulty and a player count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub difficulty: Difficulty,
    pub players: usize,
}

impl Setup {
    /// The id the accounts service expects: `<difficulty>:<players>`, with the
    /// difficulty spelled as rated results send it in `extra.difficulty`.
    pub fn id(self) -> String {
        format!("{}:{}", difficulty_label(self.difficulty), self.players)
    }
}

pub fn difficulty_label(d: Difficulty) -> &'static str {
    match d {
        Difficulty::Introductory => "introductory",
        Difficulty::Standard => "standard",
        Difficulty::Heroic => "heroic",
    }
}

/// Every configuration, in parameter order.
pub fn setups() -> Vec<Setup> {
    DIFFICULTIES
        .into_iter()
        .flat_map(|difficulty| {
            (MIN_PLAYERS..=MAX_PLAYERS).map(move |players| Setup {
                difficulty,
                players,
            })
        })
        .collect()
}

/// Plays one game. `lineup[seat]` indexes [`Simulator::bots`] followed by
/// [`Simulator::excluded`].
pub trait Simulator: Sync {
    /// Fitted strategies; the first is the anchor.
    fn bots(&self) -> Vec<String>;
    /// Strategies measured for the report but never fitted (below 1 % wins).
    fn excluded(&self) -> Vec<String> {
        Vec::new()
    }
    fn play(&self, setup: Setup, lineup: &[usize], game_seed: u64) -> bool;
}

/// The real engine and bots.
pub struct EngineSimulator {
    pub bots: Vec<Strategy>,
    pub excluded: Vec<Strategy>,
}

impl Default for EngineSimulator {
    fn default() -> Self {
        Self {
            bots: vec![Strategy::Heuristic, Strategy::Rollout, Strategy::Planner],
            excluded: vec![Strategy::Random],
        }
    }
}

impl EngineSimulator {
    fn strategy(&self, index: usize) -> Strategy {
        if index < self.bots.len() {
            self.bots[index]
        } else {
            self.excluded[index - self.bots.len()]
        }
    }
}

const MAX_ACTIONS: usize = 20_000;

impl Simulator for EngineSimulator {
    fn bots(&self) -> Vec<String> {
        self.bots.iter().map(|s| s.id().to_string()).collect()
    }
    fn excluded(&self) -> Vec<String> {
        self.excluded.iter().map(|s| s.id().to_string()).collect()
    }
    fn play(&self, setup: Setup, lineup: &[usize], game_seed: u64) -> bool {
        let strategies: Vec<Strategy> = lineup.iter().map(|i| self.strategy(*i)).collect();
        let config = GameConfig::new(setup.players, setup.difficulty, game_seed);
        let game = pandemic_core::bot::play_game(config, &strategies, MAX_ACTIONS);
        match game.state().outcome {
            Some(outcome) => outcome == Outcome::Won,
            None => panic!("bot game did not finish: {setup:?} {lineup:?} seed {game_seed}"),
        }
    }
}

/// One simulated game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    pub index: u64,
    /// Index into [`setups`].
    pub setup: usize,
    pub lineup: Vec<usize>,
    pub game_seed: String,
    pub won: bool,
}

fn below(rng: &mut SeededLineups, n: usize) -> usize {
    let bound = n as u64;
    let threshold = bound.wrapping_neg() % bound;
    loop {
        let x = rng.next_u64();
        if x >= threshold {
            return (x % bound) as usize;
        }
    }
}

/// The configuration, lineup and engine seed of game `index` of a run.
///
/// Configurations are uniform. With two fitted bots, games are paired on the
/// same configuration and engine seed: one all-first-bot game, and one with
/// the second bot on every seat (2/3) or on a shuffled proper subset (1/3), so
/// homogeneous teams of either bot and mixes appear in every configuration.
/// Otherwise seats are drawn with replacement.
pub fn plan_game(seed: u64, index: u64, bots: usize) -> (usize, Vec<usize>, u64) {
    let base = SeededLineups::new(seed).next_u64();
    let all = setups();
    if bots >= 2 {
        // Games come in pairs on the same setup and deck (common random
        // numbers): the even game is all bot 0, the odd one seats a
        // challenger (bot 1, or one of bots 1.. drawn per pair) on every seat
        // (two times in three) or on a random proper subset. Deck luck mostly
        // cancels in the bot-vs-bot comparison.
        let pair = index / 2;
        let mut rng = SeededLineups::new(base ^ pair.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let setup = below(&mut rng, all.len());
        let game_seed = rng.next_u64();
        let players = all[setup].players;
        // Drawn only with more than two bots, so two-bot runs are unchanged.
        let challenger = if bots > 2 {
            1 + below(&mut rng, bots - 1)
        } else {
            1
        };
        let lineup = if index.is_multiple_of(2) {
            vec![0; players]
        } else if below(&mut rng, 3) < 2 {
            vec![challenger; players]
        } else {
            let k = 1 + below(&mut rng, players - 1);
            let mut l: Vec<usize> = (0..players)
                .map(|seat| if seat < k { challenger } else { 0 })
                .collect();
            for i in (1..players).rev() {
                let j = below(&mut rng, i + 1);
                l.swap(i, j);
            }
            l
        };
        return (setup, lineup, game_seed);
    }
    let mut rng = SeededLineups::new(base ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let setup = below(&mut rng, all.len());
    let players = all[setup].players;
    let mut lineup = rng
        .lineup(bots.max(1), players, index as usize)
        .expect("valid lineup");
    if bots == 1 {
        lineup.iter_mut().for_each(|s| *s = 0);
    }
    (setup, lineup, rng.next_u64())
}

/// Plays games `range` of the run `seed` on `threads` threads, in index order.
pub fn run_games(
    sim: &dyn Simulator,
    seed: u64,
    range: std::ops::Range<u64>,
    threads: usize,
    label: &str,
) -> Vec<GameRecord> {
    let bots = sim.bots().len();
    let start = range.start;
    let count = (range.end - range.start) as usize;
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<GameRecord>>> = Mutex::new(vec![None; count]);
    let all = setups();
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        break;
                    }
                    let index = start + i as u64;
                    let (setup, lineup, game_seed) = plan_game(seed, index, bots);
                    let won = sim.play(all[setup], &lineup, game_seed);
                    out.lock().unwrap()[i] = Some(GameRecord {
                        index,
                        setup,
                        lineup,
                        game_seed: game_seed.to_string(),
                        won,
                    });
                    let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if !label.is_empty() && (d.is_multiple_of(1000) || d == count) {
                        eprintln!("  {label}: {d}/{count} games");
                    }
                }
            });
        }
    });
    out.into_inner()
        .unwrap()
        .into_iter()
        .map(|r| r.expect("every game ran"))
        .collect()
}

/// Bots first (the first is the anchor), then one opponent per setup.
pub fn spec(bots: &[String]) -> FitSpec {
    let parameters = bots
        .iter()
        .map(|id| Parameter {
            id: id.clone(),
            kind: ParameterKind::Bot,
        })
        .chain(setups().into_iter().map(|s| Parameter {
            id: s.id(),
            kind: ParameterKind::Opponent,
        }))
        .collect();
    FitSpec {
        model: Model::Pandemic,
        parameters,
        anchor: 0,
    }
}

fn observation(bots: usize, record: &GameRecord) -> Observation {
    calibrate::pandemic(&record.lineup, bots + record.setup, record.won)
        .expect("valid Pandemic observation")
}

/// Identical games are merged into one weighted observation, which leaves the
/// likelihood unchanged and keeps the fit fast. The order is canonical.
pub fn observations(bots: usize, records: &[GameRecord]) -> Vec<Observation> {
    let mut merged: BTreeMap<(Vec<usize>, usize, bool), f64> = BTreeMap::new();
    for r in records {
        let mut team = r.lineup.clone();
        team.sort_unstable();
        *merged.entry((team, r.setup, r.won)).or_default() += 1.0;
    }
    merged
        .into_iter()
        .map(|((team, setup, won), weight)| Observation {
            weight,
            ..calibrate::pandemic(&team, bots + setup, won).expect("valid Pandemic observation")
        })
        .collect()
}

pub fn fit(spec: &FitSpec, records: &[GameRecord]) -> Result<Fit, game_ratings::Error> {
    let bots = spec
        .parameters
        .iter()
        .filter(|p| p.kind == ParameterKind::Bot)
        .count();
    calibrate::fit(spec, &observations(bots, records))
}

/// Inputs of a calibration run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Options {
    /// Fitting games per seed in the first pass.
    pub games_per_seed: u64,
    pub held_out_games: u64,
    pub seeds: Vec<u64>,
    pub held_out_seed: u64,
    /// The game count doubles after a pass whose seed spread is too wide, at
    /// most this many passes in all.
    pub max_passes: u32,
    pub probe_games: u64,
    pub probe_seed: u64,
    pub golden_games: u64,
    pub golden_seed: u64,
    pub recovery_seed: u64,
    /// Games played by each excluded strategy, for its win rate.
    pub excluded_games: u64,
    pub engine_build: String,
    pub rules_version: String,
    pub threads: usize,
    /// Print progress to stderr.
    pub verbose: bool,
}

impl Options {
    /// The committed run: 10,000 games per seed, five seeds, up to three passes.
    pub fn standard(engine_build: String, rules_version: String, threads: usize) -> Self {
        Self {
            games_per_seed: 10_000,
            held_out_games: 2_000,
            seeds: vec![101, 202, 303, 404, 505],
            held_out_seed: 606,
            max_passes: 3,
            probe_games: 400,
            probe_seed: 707,
            golden_games: 500,
            golden_seed: 808,
            recovery_seed: 909,
            excluded_games: 1_500,
            engine_build,
            rules_version,
            threads,
            verbose: true,
        }
    }
}

/// Everything the report prints beyond the calibration file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub passes: u32,
    pub games_per_seed: u64,
    /// Per setup (in [`setups`] order): games and wins in the pooled fitting
    /// games, split by how many seats a non-anchor bot held.
    pub setup_stats: Vec<SetupStats>,
    pub probe_setup: String,
    /// The fit of each seed, in `seeds` order.
    pub seed_fits: Vec<Fit>,
    pub import_check: Result<(), String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SetupStats {
    pub id: String,
    pub games: u64,
    pub wins: u64,
    /// `[games, wins]` per number of seats held by a non-anchor bot (0..=players).
    pub by_mix: Vec<[u64; 2]>,
}

fn log(opts: &Options, message: impl AsRef<str>) {
    if opts.verbose {
        eprintln!("{}", message.as_ref());
    }
}

/// Runs the whole calibration and its acceptance tests.
pub fn calibrate(sim: &dyn Simulator, opts: &Options) -> (CalibrationFile, Summary) {
    let bot_ids = sim.bots();
    let nbots = bot_ids.len();
    let spec = spec(&bot_ids);
    let all = setups();

    // 1. Fitting games, doubling while any bot's seed spread is too wide.
    let mut per_seed: Vec<Vec<GameRecord>> = vec![Vec::new(); opts.seeds.len()];
    let mut games = opts.games_per_seed;
    let mut passes = 0;
    let seed_fits = loop {
        passes += 1;
        log(opts, format!("pass {passes}: {games} games per seed"));
        for (records, &seed) in per_seed.iter_mut().zip(&opts.seeds) {
            let have = records.len() as u64;
            if have < games {
                let more = run_games(
                    sim,
                    seed,
                    have..games,
                    opts.threads,
                    if opts.verbose { "fitting" } else { "" },
                );
                records.extend(more);
            }
        }
        let fits: Vec<Fit> = per_seed
            .iter()
            .map(|r| fit(&spec, r).expect("seed fit converges"))
            .collect();
        let spread = (0..nbots)
            .map(|b| spread_of(fits.iter().map(|f| f.estimates[b].latent)))
            .fold(0.0, f64::max);
        log(opts, format!("  widest bot seed spread {spread:.1}"));
        if spread <= MAX_SPREAD || passes >= opts.max_passes {
            break fits;
        }
        games *= 2;
    };
    let pooled: Vec<GameRecord> = per_seed.concat();
    let final_fit = fit(&spec, &pooled).expect("pooled fit converges");

    // 2. Held-out games from their own seed.
    log(opts, "held-out games");
    let held_out = run_games(
        sim,
        opts.held_out_seed,
        0..opts.held_out_games,
        opts.threads,
        "",
    );
    let held_obs: Vec<Observation> = held_out.iter().map(|r| observation(nbots, r)).collect();
    let (held_out_log_loss, equal_strength_log_loss) =
        calibrate::held_out_log_loss(&spec, &final_fit, &held_obs).expect("valid held-out games");
    let held_out_cells = cells(&spec, &final_fit, &held_out, nbots);

    // 3. Win rates; excluded strategies play homogeneous teams on their own.
    let mut win_rates: Vec<StrategyWinRate> = bot_ids
        .iter()
        .enumerate()
        .map(|(b, id)| {
            let with: Vec<&GameRecord> = pooled.iter().filter(|r| r.lineup.contains(&b)).collect();
            StrategyWinRate {
                parameter_id: id.clone(),
                games: with.len() as u64,
                wins: with.iter().filter(|r| r.won).count() as f64,
            }
        })
        .collect();
    let mut excluded_strategies = Vec::new();
    for (e, id) in sim.excluded().iter().enumerate() {
        log(opts, format!("{id} games"));
        let strategy = nbots + e;
        let wins = run_homogeneous(sim, strategy, opts.excluded_games, opts.threads);
        let rate = StrategyWinRate {
            parameter_id: id.clone(),
            games: opts.excluded_games,
            wins: wins as f64,
        };
        if rate.wins / (rate.games as f64) < 0.01 {
            excluded_strategies.push(id.clone());
        }
        win_rates.push(rate);
    }

    // 4. Live-path probe: the strongest non-anchor bot plays as a new human.
    log(opts, "probe games");
    let (probe, probe_setup) = probe(sim, &spec, &final_fit, opts);

    // 5. Synthetic recovery on the pooled design.
    let synthetic_recovery = recovery(&spec, &final_fit, &pooled, nbots, opts.recovery_seed);

    // 6. Golden: a fixed-seed 500-game run, twice.
    log(opts, "golden runs");
    let golden = || golden_hash(sim, &spec, opts);
    let golden_sha256 = golden();
    let repeated_golden_sha256 = golden();

    let seed_spreads = (0..nbots)
        .map(|b| SeedSpread {
            parameter_id: bot_ids[b].clone(),
            estimates: seed_fits.iter().map(|f| f.estimates[b].latent).collect(),
        })
        .collect();

    let file = CalibrationFile {
        format_version: 1,
        algo_version: game_ratings::ALGORITHM_VERSION.into(),
        pool: POOL.into(),
        engine_build: opts.engine_build.clone(),
        rules_version: opts.rules_version.clone(),
        fitting_games: pooled.len() as u64,
        held_out_games: held_out.len() as u64,
        seeds: opts.seeds.clone(),
        held_out_seed: opts.held_out_seed,
        spec: spec.clone(),
        fit: final_fit,
        excluded_strategies,
        win_rates,
        acceptance: Acceptance {
            held_out_cells,
            held_out_log_loss,
            equal_strength_log_loss,
            probe,
            synthetic_recovery,
            golden_games: opts.golden_games,
            golden_sha256,
            repeated_golden_sha256,
            seed_spreads,
        },
    };
    let import_check = calibrate::validate_import(&file, &opts.engine_build, &opts.rules_version)
        .map_err(|e| e.to_string());
    let setup_stats = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut st = SetupStats {
                id: s.id(),
                by_mix: vec![[0, 0]; s.players + 1],
                ..Default::default()
            };
            for r in pooled.iter().filter(|r| r.setup == i) {
                st.games += 1;
                st.wins += u64::from(r.won);
                let k = r.lineup.iter().filter(|b| **b != 0).count();
                st.by_mix[k][0] += 1;
                st.by_mix[k][1] += u64::from(r.won);
            }
            st
        })
        .collect();
    let summary = Summary {
        passes,
        games_per_seed: games,
        setup_stats,
        probe_setup,
        seed_fits,
        import_check,
    };
    (file, summary)
}

fn spread_of(values: impl Iterator<Item = f64> + Clone) -> f64 {
    let max = values.clone().fold(f64::NEG_INFINITY, f64::max);
    let min = values.fold(f64::INFINITY, f64::min);
    max - min
}

fn run_homogeneous(sim: &dyn Simulator, strategy: usize, games: u64, threads: usize) -> u64 {
    let all = setups();
    let next = AtomicUsize::new(0);
    let wins = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed) as u64;
                    if i >= games {
                        break;
                    }
                    let setup = all[(i as usize) % all.len()];
                    let seed = SeededLineups::new(0xE7C1_0DED ^ i).next_u64();
                    if sim.play(setup, &vec![strategy; setup.players], seed) {
                        wins.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    wins.into_inner() as u64
}

/// Held-out cells: each configuration, each (difficulty, team kind), each
/// player count, and the whole set. A cell is scored only from 200 games.
fn cells(spec: &FitSpec, fit: &Fit, games: &[GameRecord], nbots: usize) -> Vec<HeldOutCell> {
    let all = setups();
    let mut acc: BTreeMap<String, (u64, f64, f64)> = BTreeMap::new();
    for r in games {
        let p = calibrate::predicted_score(spec, fit, &observation(nbots, r)).expect("prediction");
        let s = all[r.setup];
        let kind = if r.lineup.iter().all(|b| *b == 0) {
            format!("all-{}", spec.parameters[0].id)
        } else if nbots > 1 && r.lineup.iter().all(|b| *b == r.lineup[0]) {
            format!("all-{}", spec.parameters[r.lineup[0]].id)
        } else {
            "mixed".to_string()
        };
        for key in [
            format!("setup:{}", s.id()),
            format!("team:{}:{kind}", difficulty_label(s.difficulty)),
            format!("players:{}", s.players),
            "all".to_string(),
        ] {
            let e = acc.entry(key).or_default();
            e.0 += 1;
            e.1 += f64::from(u8::from(r.won));
            e.2 += p;
        }
    }
    acc.into_iter()
        .map(|(id, (games, wins, predicted))| HeldOutCell {
            id,
            games,
            observed: wins / games as f64,
            predicted: predicted / games as f64,
        })
        .collect()
}

fn fixed(estimate: &Estimate) -> GlickoRating {
    GlickoRating {
        r: estimate.latent,
        rd: estimate.fixed_uncertainty,
        ..GlickoRating::default()
    }
}

/// §7.6 test 4. The probe bot sits with one anchor bot in the two-player
/// configuration whose outcome is least certain, and its rating starts at
/// the new-human prior and moves through the live `update_pandemic`.
fn probe(sim: &dyn Simulator, spec: &FitSpec, fit: &Fit, opts: &Options) -> (Probe, String) {
    let nbots = sim.bots().len();
    let probe_bot = if nbots > 1 {
        (1..nbots)
            .max_by(|a, b| {
                fit.estimates[*a]
                    .latent
                    .total_cmp(&fit.estimates[*b].latent)
            })
            .unwrap()
    } else {
        0
    };
    let all = setups();
    let team_mean = (fit.estimates[probe_bot].latent + fit.estimates[0].latent) / 2.0;
    let (setup_index, _) = all
        .iter()
        .enumerate()
        .filter(|(_, s)| s.players == 2)
        .map(|(i, _)| {
            let p = glicko_expectation(team_mean - fit.estimates[nbots + i].latent);
            (i, p * (1.0 - p))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let setup = all[setup_index];
    let opponent = fixed(&fit.estimates[nbots + setup_index]);
    let anchor = fixed(&fit.estimates[0]);
    let results = run_probe_games(sim, setup, probe_bot, opts);
    let mut rating = GlickoRating::default();
    for (i, won) in results.into_iter().enumerate() {
        let probe_seat = i % 2;
        let mut team = [
            TeamPlayer {
                rating: anchor,
                fixed: true,
            },
            TeamPlayer {
                rating: anchor,
                fixed: true,
            },
        ];
        team[probe_seat] = TeamPlayer {
            rating,
            fixed: false,
        };
        rating = update_pandemic(&team, opponent, won, 1_700_000_000 + 60 * i as i64)
            .expect("live update")[probe_seat];
    }
    let fitted = &fit.estimates[probe_bot];
    let scale = spec.model.display_scale();
    (
        Probe {
            parameter_id: fitted.id.clone(),
            games: opts.probe_games,
            final_display: rating.r,
            fitted_display: 1500.0 + (fitted.latent - spec.model.prior()) * scale,
            final_rd: rating.rd,
        },
        setup.id(),
    )
}

fn run_probe_games(
    sim: &dyn Simulator,
    setup: Setup,
    probe_bot: usize,
    opts: &Options,
) -> Vec<bool> {
    let n = opts.probe_games as usize;
    let next = AtomicUsize::new(0);
    let out = Mutex::new(vec![false; n]);
    std::thread::scope(|scope| {
        for _ in 0..opts.threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let mut lineup = vec![0, 0];
                    lineup[i % 2] = probe_bot;
                    let seed = SeededLineups::new(opts.probe_seed ^ ((i as u64) << 8)).next_u64();
                    let won = sim.play(setup, &lineup, seed);
                    out.lock().unwrap()[i] = won;
                }
            });
        }
    });
    out.into_inner().unwrap()
}

/// §7.6 test 5: outcomes drawn from the fitted values are fitted back.
fn recovery(
    spec: &FitSpec,
    fit_: &Fit,
    design: &[GameRecord],
    nbots: usize,
    seed: u64,
) -> Vec<Recovery> {
    let mut rng = SeededLineups::new(seed);
    let synthetic: Vec<GameRecord> = design
        .iter()
        .map(|r| {
            let p = calibrate::predicted_score(spec, fit_, &observation(nbots, r)).unwrap();
            let u = (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
            GameRecord {
                won: u < p,
                ..r.clone()
            }
        })
        .collect();
    let refit = fit(spec, &synthetic).expect("synthetic fit converges");
    fit_.estimates
        .iter()
        .zip(&refit.estimates)
        .map(|(truth, got)| Recovery {
            parameter_id: truth.id.clone(),
            truth: truth.latent,
            fitted: got.latent,
            standard_error: got.standard_error,
        })
        .collect()
}

/// §7.6 test 6: hash of a fixed-seed run's games and fit.
pub fn golden_hash(sim: &dyn Simulator, spec: &FitSpec, opts: &Options) -> String {
    let games = run_games(
        sim,
        opts.golden_seed,
        0..opts.golden_games,
        opts.threads,
        "",
    );
    let fit = fit(spec, &games).expect("golden fit converges");
    let bytes = serde_json::to_vec(&(&games, &fit)).expect("serializable");
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A rating rounded for display.
pub fn display(latent: f64) -> i64 {
    latent.round() as i64
}

/// Markdown report of a run.
pub fn report(file: &CalibrationFile, summary: &Summary) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let est = &file.fit.estimates;
    let bots: Vec<&Estimate> = est
        .iter()
        .filter(|e| e.kind == ParameterKind::Bot)
        .collect();
    let _ = writeln!(s, "# `pandemic:coop` calibration report\n");
    let _ = writeln!(
        s,
        "Generated by `pandemic-calibrate run`; do not edit. Engine build `{}`, rules version {}, algorithm `{}`.\n",
        file.engine_build, file.rules_version, file.algo_version
    );
    let _ = writeln!(
        s,
        "{} fitting games ({} seeds × {} games, {} pass{}), {} held-out games. Import self-check: **{}**.\n",
        file.fitting_games,
        file.seeds.len(),
        summary.games_per_seed,
        summary.passes,
        if summary.passes == 1 { "" } else { "es" },
        file.held_out_games,
        match &summary.import_check {
            Ok(()) => "passed".to_string(),
            Err(e) => format!("FAILED ({e})"),
        }
    );
    let _ = writeln!(s, "## Bots\n");
    let _ = writeln!(
        s,
        "| Bot | Rating | Std. error | 95 % interval | Fixed RD | Games with it | Team win rate |"
    );
    let _ = writeln!(s, "|---|---:|---:|---|---:|---:|---:|");
    for b in &bots {
        let wr = file.win_rates.iter().find(|w| w.parameter_id == b.id);
        let _ = writeln!(
            s,
            "| {}{} | {} | {:.1} | {}–{} | {:.0} | {} | {} |",
            b.id,
            if b.id == file.spec.parameters[file.spec.anchor].id {
                " (anchor)"
            } else {
                ""
            },
            display(b.latent),
            b.standard_error,
            display(b.interval_95[0]),
            display(b.interval_95[1]),
            b.fixed_uncertainty,
            wr.map_or(0, |w| w.games),
            wr.map_or("–".into(), |w| pct(w.wins / w.games as f64)),
        );
    }
    for id in &file.excluded_strategies {
        if let Some(w) = file.win_rates.iter().find(|w| &w.parameter_id == id) {
            let _ = writeln!(
                s,
                "| {id} (excluded, below 1 %) | – | – | – | – | {} | {} |",
                w.games,
                pct(w.wins / w.games as f64)
            );
        }
    }
    let _ = writeln!(s, "\n## Virtual opponents (rating ± standard error)\n");
    let _ = writeln!(
        s,
        "| Difficulty | 2 players | 3 players | 4 players | 5 players | 6 players |"
    );
    let _ = writeln!(s, "|---|---:|---:|---:|---:|---:|");
    for d in DIFFICULTIES {
        let mut row = format!("| {} |", difficulty_label(d));
        for p in MIN_PLAYERS..=MAX_PLAYERS {
            let id = Setup {
                difficulty: d,
                players: p,
            }
            .id();
            let e = est.iter().find(|e| e.id == id).unwrap();
            let _ = write!(row, " {} ± {:.0} |", display(e.latent), e.standard_error);
        }
        let _ = writeln!(s, "{row}");
    }
    let _ = writeln!(s, "\n## Observed win rates in the fitting games\n");
    let _ = writeln!(
        s,
        "Per configuration, by how many seats a challenger bot ({}) held; the rest were `{}`.\n",
        if bots.len() > 1 {
            bots[1..]
                .iter()
                .map(|b| format!("`{}`", b.id))
                .collect::<Vec<_>>()
                .join(" or ")
        } else {
            "-".to_string()
        },
        bots[0].id
    );
    let _ = writeln!(
        s,
        "| Configuration | Games | Won | 0 | 1 | 2 | 3 | 4 | 5 | 6 |"
    );
    let _ = writeln!(s, "|---|---:|---:|---|---|---|---|---|---|---|");
    let mut warnings = Vec::new();
    for st in &summary.setup_stats {
        let rate = st.wins as f64 / st.games.max(1) as f64;
        if st.games > 0 && !(0.01..=0.99).contains(&rate) {
            let e = est.iter().find(|e| e.id == st.id).unwrap();
            warnings.push(format!(
                "`{}` was won {} of the time by every lineup, so its rating is mostly the prior's pull: {} (95 % interval {}–{}).",
                st.id,
                pct(rate),
                display(e.latent),
                display(e.interval_95[0]),
                display(e.interval_95[1])
            ));
        }
        let mut row = format!("| {} | {} | {} |", st.id, st.games, pct(rate));
        for k in 0..=MAX_PLAYERS {
            match st.by_mix.get(k) {
                Some([g, w]) if *g > 0 => {
                    let _ = write!(row, " {} |", pct(*w as f64 / *g as f64));
                }
                Some(_) => row.push_str(" – |"),
                None => row.push_str("  |"),
            }
        }
        let _ = writeln!(s, "{row}");
    }
    if !warnings.is_empty() {
        let _ = writeln!(s, "\n### Warnings\n");
        for w in warnings {
            let _ = writeln!(s, "- {w}");
        }
    }
    let a = &file.acceptance;
    let _ = writeln!(s, "\n## Acceptance tests (§7.6)\n");
    let failed: Vec<&HeldOutCell> = a.held_out_cells.iter().filter(|c| !c.passes()).collect();
    let scored = a.held_out_cells.iter().filter(|c| c.games >= 200).count();
    let _ = writeln!(
        s,
        "1. **Held-out expected outcomes:** {} cells, {} with at least 200 games; {} failed.",
        a.held_out_cells.len(),
        scored,
        failed.len()
    );
    let _ = writeln!(
        s,
        "2. **Better than no model:** held-out log-loss {:.4} vs {:.4} for all-equal strengths.",
        a.held_out_log_loss, a.equal_strength_log_loss
    );
    let _ = writeln!(
        s,
        "3. **Anchor exact:** `{}` = {}.",
        bots[0].id, bots[0].latent
    );
    let _ = writeln!(
        s,
        "4. **Live-path probe:** `{}` from the new-player prior, {} games at `{}` beside a fixed `{}`: final {:.0} (RD {:.0}) vs fitted {:.0}; allowed gap {:.0}.",
        a.probe.parameter_id,
        a.probe.games,
        summary.probe_setup,
        bots[0].id,
        a.probe.final_display,
        a.probe.final_rd,
        a.probe.fitted_display,
        2.0 * a.probe.final_rd
    );
    let worst = a
        .synthetic_recovery
        .iter()
        .filter(|r| r.standard_error > 0.0)
        .map(|r| (r.fitted - r.truth).abs() / r.standard_error)
        .fold(0.0, f64::max);
    let _ = writeln!(
        s,
        "5. **Synthetic recovery:** every parameter within {worst:.2} standard errors (limit 3)."
    );
    let _ = writeln!(
        s,
        "6. **Golden:** {} games, SHA-256 `{}`, repeated run {}.",
        a.golden_games,
        &a.golden_sha256[..16],
        if a.golden_sha256 == a.repeated_golden_sha256 {
            "identical"
        } else {
            "DIFFERENT"
        }
    );
    let _ = writeln!(s, "\n### Seed spread (limit {MAX_SPREAD} points)\n");
    let _ = writeln!(s, "| Bot | Estimates by seed | Spread |");
    let _ = writeln!(s, "|---|---|---:|");
    for sp in &a.seed_spreads {
        let _ = writeln!(
            s,
            "| {} | {} | {:.1} |",
            sp.parameter_id,
            sp.estimates
                .iter()
                .map(|e| format!("{e:.0}"))
                .collect::<Vec<_>>()
                .join(", "),
            spread_of(sp.estimates.iter().copied())
        );
    }
    let _ = writeln!(s, "\n### Held-out cells\n");
    let _ = writeln!(s, "| Cell | Games | Observed | Predicted | Pass |");
    let _ = writeln!(s, "|---|---:|---:|---:|---|");
    for c in &a.held_out_cells {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} |",
            c.id,
            c.games,
            pct(c.observed),
            pct(c.predicted),
            if c.games < 200 {
                "n/a (< 200)"
            } else if c.passes() {
                "yes"
            } else {
                "**no**"
            }
        );
    }
    s
}

fn pct(x: f64) -> String {
    format!("{:.1} %", 100.0 * x)
}
