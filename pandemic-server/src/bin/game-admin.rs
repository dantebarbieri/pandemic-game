//! `game-admin quiesce [TTL_SECS] | release`: talks to the loopback admin
//! listener of a running pandemic-server (`PANDEMIC_ADMIN_ADDR`, default
//! 127.0.0.1:9090). Meant for `docker exec pandemic-backend game-admin ...`.

use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!("usage: game-admin quiesce [TTL_SECS] | release");
    ExitCode::from(2)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (path, body) = match args.first().map(String::as_str) {
        Some("quiesce") if args.len() <= 2 => {
            let ttl = match args.get(1).map(|s| s.parse::<u64>()) {
                None => None,
                Some(Ok(ttl)) => Some(ttl),
                Some(Err(_)) => return usage(),
            };
            ("quiesce", serde_json::json!({ "ttl_secs": ttl }))
        }
        Some("release") if args.len() == 1 => ("release", serde_json::json!({})),
        _ => return usage(),
    };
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
