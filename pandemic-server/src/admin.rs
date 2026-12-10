//! Loopback-only admin listener for deploys (design doc §8.5, §13.1).
//!
//! `POST /admin/quiesce {"ttl_secs": N}` stops accepting new work, waits for
//! every accepted action to be on disk and then answers; the deploy may then
//! stop the container. The barrier lifts itself after the TTL (at most
//! [`MAX_TTL`]) so a deploy that dies half-way cannot wedge the server.
//! `POST /admin/release` lifts it early. Either way, the paused time is
//! credited back to every room's timers.
//!
//! `POST /admin/drain {"on": bool}` turns drain mode on or off: games in
//! progress carry on, but no room can be created and no game started.

use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::quiesce::MAX_TTL;

/// Default address; never publish this port.
pub const DEFAULT_ADDR: &str = "127.0.0.1:9090";

#[derive(Debug, Default, Deserialize)]
pub struct QuiesceRequest {
    #[serde(default)]
    pub ttl_secs: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AdminResponse {
    pub quiesced: bool,
    /// Seconds until the barrier lifts by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_secs: Option<u64>,
    /// Milliseconds the barrier was held, on release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_ms: Option<u64>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/admin/quiesce", post(quiesce))
        .route("/admin/release", post(release))
        .route("/admin/drain", post(drain))
        .with_state(state)
}

async fn quiesce(
    State(state): State<AppState>,
    body: Option<Json<QuiesceRequest>>,
) -> Json<AdminResponse> {
    let ttl = body
        .and_then(|Json(b)| b.ttl_secs)
        .map(Duration::from_secs)
        .unwrap_or(MAX_TTL)
        .min(MAX_TTL);
    let quiesce = state.lobby.services.quiesce.clone();
    let generation = quiesce.set(ttl);
    tracing::info!("quiesced for up to {}s", ttl.as_secs());
    let expiry_state = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(ttl).await;
        if let Some(paused) = expiry_state.lobby.services.quiesce.expire(generation) {
            tracing::warn!("quiesce expired after {}s; resuming", paused.as_secs());
            expiry_state.lobby.credit_pause(paused).await;
        }
    });
    if let Some(store) = &state.lobby.store {
        store.barrier().await;
    }
    Json(AdminResponse {
        quiesced: true,
        ttl_secs: quiesce.remaining().map(|d| d.as_secs()),
        paused_ms: None,
    })
}

async fn release(State(state): State<AppState>) -> Json<AdminResponse> {
    let paused = state.lobby.services.quiesce.release();
    if let Some(paused) = paused {
        tracing::info!("released after {}ms", paused.as_millis());
        state.lobby.credit_pause(paused).await;
    }
    Json(AdminResponse {
        quiesced: false,
        ttl_secs: None,
        paused_ms: paused.map(|d| d.as_millis() as u64),
    })
}

#[derive(Debug, Deserialize)]
pub struct DrainRequest {
    pub on: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DrainResponse {
    pub draining: bool,
    /// Games still being played.
    pub games_in_progress: usize,
}

async fn drain(
    State(state): State<AppState>,
    Json(req): Json<DrainRequest>,
) -> Json<DrainResponse> {
    state.lobby.services.drain.store(req.on, Ordering::Relaxed);
    tracing::info!("drain {}", if req.on { "on" } else { "off" });
    Json(DrainResponse {
        draining: req.on,
        games_in_progress: state.lobby.games_in_progress().await,
    })
}

/// Serve the admin router on `addr` until the process exits.
pub async fn serve(state: AppState, addr: &str) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("admin listener on {addr}");
    let app = router(state);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("admin listener failed: {e}");
        }
    });
    Ok(())
}
