//! `pandemic-calibrate`: fit and check the `pandemic:coop` calibration.
//!
//! ```text
//! pandemic-calibrate engine-build
//! pandemic-calibrate run [--out DIR] [--games-per-seed N] [--held-out N] [--threads N] [--allow-dirty]
//! pandemic-calibrate check FILE [--engine-build ID]
//! ```
//!
//! Build with `--profile calibrate`: the release profile optimises for size.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use game_ratings::calibrate::{CalibrationFile, import_json};
use pandemic_calibrate::{EngineSimulator, Options, calibrate, report};
use pandemic_core::GameHistory;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("engine-build") => engine_build(false).map(|id| println!("{id}")),
        Some("run") => run(&args[1..]),
        Some("check") => check(&args[1..]),
        _ => Err(
            "usage: pandemic-calibrate engine-build | run [--out DIR] [--games-per-seed N] \
             [--held-out N] [--threads N] [--allow-dirty] | check FILE [--engine-build ID]"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pandemic-calibrate: {e}");
            ExitCode::FAILURE
        }
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn number<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match flag(args, name) {
        Some(v) => v.parse().map_err(|_| format!("{name}: not a number: {v}")),
        None => Ok(default),
    }
}

fn git(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The calibration's engine build: the git tree of `pandemic-core/src`, which
/// holds the rules and every bot. It changes exactly when the engine or a bot
/// changes, so a stale calibration is detected and unrelated commits (tests,
/// server, frontend, docs) do not invalidate it.
fn engine_build(allow_dirty: bool) -> Result<String, String> {
    let root = git(&["rev-parse", "--show-toplevel"])?;
    let core = Path::new(&root).join("pandemic-core").join("src");
    let core = core.to_str().ok_or("non-UTF-8 path")?;
    if !allow_dirty && !git(&["status", "--porcelain", "--", core])?.is_empty() {
        return Err("pandemic-core/src has uncommitted changes; commit them first".into());
    }
    let tree = git(&["rev-parse", "HEAD:pandemic-core/src"])?;
    Ok(format!("pandemic-core-src:{tree}"))
}

fn run(args: &[String]) -> Result<(), String> {
    let out = PathBuf::from(flag(args, "--out").unwrap_or_else(|| "calibration".into()));
    let threads = number(
        args,
        "--threads",
        std::thread::available_parallelism().map_or(1, |n| n.get()),
    )?;
    let build = engine_build(args.iter().any(|a| a == "--allow-dirty"))?;
    let mut opts = Options::standard(build, GameHistory::RULES_REV.to_string(), threads);
    opts.games_per_seed = number(args, "--games-per-seed", opts.games_per_seed)?;
    opts.held_out_games = number(args, "--held-out", opts.held_out_games)?;
    opts.max_passes = number(args, "--passes", opts.max_passes)?;
    eprintln!(
        "calibrating {} on {} threads: {} games per seed, seeds {:?}",
        opts.engine_build, threads, opts.games_per_seed, opts.seeds
    );
    let started = std::time::Instant::now();
    let (file, summary) = calibrate(&EngineSimulator::default(), &opts);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())? + "\n";
    std::fs::write(out.join("pandemic-coop.json"), json).map_err(|e| e.to_string())?;
    std::fs::write(out.join("report.md"), report(&file, &summary)).map_err(|e| e.to_string())?;
    eprintln!(
        "wrote {} in {:.0} s; import check: {:?}",
        out.display(),
        started.elapsed().as_secs_f64(),
        summary.import_check
    );
    summary.import_check
}

/// Validates a committed file as `calibration import` would.
fn check(args: &[String]) -> Result<(), String> {
    let path = args.first().ok_or("check FILE")?;
    let json = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let build = match flag(args, "--engine-build") {
        Some(b) => b,
        None => engine_build(true)?,
    };
    let rules = GameHistory::RULES_REV.to_string();
    let file: CalibrationFile = import_json(&json, &build, &rules).map_err(|e| {
        let recorded = serde_json::from_str::<serde_json::Value>(&json)
            .ok()
            .and_then(|v| v["engine_build"].as_str().map(str::to_string))
            .unwrap_or_default();
        if recorded != build {
            format!(
                "{e}: calibrated on {recorded}, current engine is {build}; rerun the calibration"
            )
        } else {
            e.to_string()
        }
    })?;
    println!(
        "{path}: valid for {build}, rules {rules} ({} fitting games)",
        file.fitting_games
    );
    Ok(())
}
