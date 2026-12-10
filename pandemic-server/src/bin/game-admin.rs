//! `game-admin`, the deploy tool shipped in the backend image (design doc
//! §8.5, §13.1).
//!
//! Talking to the running server's loopback admin listener
//! (`PANDEMIC_ADMIN_ADDR`, default 127.0.0.1:9090):
//!
//! - `quiesce [TTL_SECS]` / `release`: the write barrier around a restart.
//! - `drain on|off`: stop new rooms and games while current ones finish.
//!
//! Offline, against a snapshot of `STATE_DIR/game.db` (the live file is only
//! read, so these are safe while the server runs). Meant to run from the
//! *candidate* image with the live state directory mounted:
//!
//! - `check-compat [--state-dir DIR] [--json]`: can this build resume every
//!   active game? Exits 1 if not.
//! - `export-replays OUT_DIR [--state-dir DIR]`: write every replay bundle
//!   as `OUT_DIR/<game_id>.json`, for the frontend `replay-check`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pandemic_server::compat;
use pandemic_server::store::{self, Store};

const USAGE: &str = "usage: game-admin quiesce [TTL_SECS] | release | drain on|off
       game-admin check-compat [--state-dir DIR] [--json]
       game-admin export-replays OUT_DIR [--state-dir DIR]";

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        return usage();
    };
    let rest = &args[1..];
    match command.as_str() {
        "quiesce" if rest.len() <= 1 => {
            let ttl = match rest.first().map(|s| s.parse::<u64>()) {
                None => None,
                Some(Ok(ttl)) => Some(ttl),
                Some(Err(_)) => return usage(),
            };
            post("quiesce", serde_json::json!({ "ttl_secs": ttl })).await
        }
        "release" if rest.is_empty() => post("release", serde_json::json!({})).await,
        "drain" if rest.len() == 1 => match rest[0].as_str() {
            "on" => post("drain", serde_json::json!({ "on": true })).await,
            "off" => post("drain", serde_json::json!({ "on": false })).await,
            _ => usage(),
        },
        "check-compat" => {
            let Some(opts) = Offline::parse(rest, 0) else {
                return usage();
            };
            check_compat(opts).await
        }
        "export-replays" => {
            let Some(opts) = Offline::parse(rest, 1) else {
                return usage();
            };
            export_replays(opts).await
        }
        _ => usage(),
    }
}

async fn post(path: &str, body: serde_json::Value) -> ExitCode {
    let addr = std::env::var("PANDEMIC_ADMIN_ADDR")
        .ok()
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| pandemic_server::admin::DEFAULT_ADDR.to_string());
    let url = format!("http://{addr}/admin/{path}");
    match reqwest::Client::new().post(&url).json(&body).send().await {
        Ok(resp) if resp.status().is_success() => {
            println!("{}", resp.text().await.unwrap_or_default());
            ExitCode::SUCCESS
        }
        Ok(resp) => {
            eprintln!("{url}: {}", resp.status());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("{url}: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Offline {
    state_dir: PathBuf,
    json: bool,
    positional: Vec<String>,
}

impl Offline {
    fn parse(args: &[String], positional: usize) -> Option<Self> {
        let mut state_dir = std::env::var("STATE_DIR")
            .ok()
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/data"));
        let mut json = false;
        let mut rest = Vec::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--state-dir" => state_dir = PathBuf::from(it.next()?),
                "--json" => json = true,
                s if s.starts_with("--") => return None,
                s => rest.push(s.to_string()),
            }
        }
        (rest.len() == positional).then_some(Self {
            state_dir,
            json,
            positional: rest,
        })
    }
}

/// An opened copy of the live log. Fields drop in order: the store closes
/// before its scratch directory is removed.
struct Snapshot {
    store: Store,
    _dir: TempDir,
}

/// Snapshot the live log into a scratch directory and open the copy.
async fn open_snapshot(state_dir: &Path) -> Result<Snapshot, String> {
    let scratch = TempDir::new()?;
    store::snapshot(state_dir, &scratch.0)
        .await
        .map_err(|e| format!("snapshot of {}: {e}", state_dir.display()))?;
    let store = Store::open(&scratch.0).map_err(|e| format!("opening the snapshot: {e}"))?;
    Ok(Snapshot {
        store,
        _dir: scratch,
    })
}

async fn check_compat(opts: Offline) -> ExitCode {
    let snapshot = match open_snapshot(&opts.state_dir).await {
        Ok(opened) => opened,
        Err(e) => {
            eprintln!("check-compat: {e}");
            return ExitCode::from(3);
        }
    };
    let games = match compat::check_compat(&snapshot.store) {
        Ok(games) => games,
        Err(e) => {
            eprintln!("check-compat: {e}");
            return ExitCode::from(3);
        }
    };
    let bad = games.iter().filter(|g| !g.compatible).count();
    if opts.json {
        println!(
            "{}",
            serde_json::json!({ "games": games, "incompatible": bad })
        );
    } else {
        for g in games.iter().filter(|g| !g.compatible) {
            println!(
                "incompatible {} (room {}, {} actions): {}",
                g.game_id,
                g.room_code,
                g.actions,
                g.reason.as_deref().unwrap_or("")
            );
        }
        println!("{} active games, {bad} incompatible", games.len());
    }
    if bad == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

async fn export_replays(opts: Offline) -> ExitCode {
    let out = PathBuf::from(&opts.positional[0]);
    let snapshot = match open_snapshot(&opts.state_dir).await {
        Ok(opened) => opened,
        Err(e) => {
            eprintln!("export-replays: {e}");
            return ExitCode::from(3);
        }
    };
    match compat::export_replays(&snapshot.store, &out) {
        Ok(report) => {
            for (id, reason) in &report.failed {
                eprintln!("could not build the replay of {id}: {reason}");
            }
            println!(
                "wrote {} stored and {} rebuilt bundles to {}",
                report.stored,
                report.rebuilt,
                out.display()
            );
            if report.failed.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("export-replays: {e}");
            ExitCode::from(3)
        }
    }
}

/// A scratch directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("game-admin-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
