use std::sync::Arc;
use std::time::Duration;

use axum::http::HeaderValue;
use clap::Parser;
use pandemic_server::lobby::Lobby;
use pandemic_server::{AppStateInner, build_app};
use tracing_subscriber::EnvFilter;

const MAX_ROOMS: usize = 100;
const CLEANUP_INTERVAL: Duration = Duration::from_secs(60);
const FINISHED_ROOM_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const ABANDONED_ROOM_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Parser, Debug)]
#[command(name = "pandemic-server", about = "Online Pandemic multiplayer server")]
struct Args {
    /// Port to listen on
    #[arg(long, env = "PANDEMIC_PORT", default_value_t = 8080)]
    port: u16,

    /// Origin allowed by CORS; empty or "none" disables the CORS layer
    #[arg(
        long,
        env = "PANDEMIC_CORS_ORIGIN",
        default_value = "http://localhost:5173"
    )]
    cors_origin: String,
}

fn parse_cors_origin(raw: &str) -> Result<Option<HeaderValue>, String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    raw.parse::<HeaderValue>()
        .map(Some)
        .map_err(|e| format!("invalid CORS origin {raw:?}: {e}"))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("pandemic_server=info,tower_http=info")),
        )
        .init();

    let args = Args::parse();
    let cors_origin = match parse_cors_origin(&args.cors_origin) {
        Ok(origin) => origin,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };

    let state = Arc::new(AppStateInner {
        lobby: Lobby::new(MAX_ROOMS),
    });

    let cleanup_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(CLEANUP_INTERVAL);
        loop {
            interval.tick().await;
            cleanup_state
                .lobby
                .cleanup_stale_rooms(FINISHED_ROOM_TIMEOUT, ABANDONED_ROOM_TIMEOUT);
        }
    });

    let app = build_app(state, cors_origin);
    let addr = format!("0.0.0.0:{}", args.port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("failed to bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    tracing::info!("pandemic-server listening on {addr}");
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("server error: {e}");
        std::process::exit(1);
    }
}
