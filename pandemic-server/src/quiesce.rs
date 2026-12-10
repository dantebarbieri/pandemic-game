//! The deploy barrier (design doc §8.5): while quiesced, no game action
//! commits, no room is created and no reap timer runs. It lives in memory
//! only, so a new process always starts unpaused, and it lifts by itself once
//! its TTL runs out.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Longest quiesce a deploy script may ask for.
pub const MAX_TTL: Duration = Duration::from_secs(120);

#[derive(Debug, Default)]
pub struct Quiesce {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// When the current quiesce began and when it lapses.
    active: Option<(Instant, Instant)>,
    /// Bumped by every quiesce, so an old TTL timer cannot end a newer one.
    generation: u64,
}

impl Quiesce {
    /// Pause until `ttl` from now (capped at [`MAX_TTL`]). Returns the
    /// generation for [`Quiesce::expire`]. A repeated quiesce extends the
    /// current one rather than starting a new interval.
    pub fn set(&self, ttl: Duration) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let started = match state.active {
            Some((started, until)) if until > now => started,
            _ => now,
        };
        state.active = Some((started, now + ttl.min(MAX_TTL)));
        state.generation += 1;
        state.generation
    }

    /// Lift the pause. Returns how long it lasted, if it was active.
    pub fn release(&self) -> Option<Duration> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (started, until) = state.active.take()?;
        let end = until.min(Instant::now());
        Some(end.saturating_duration_since(started))
    }

    /// The TTL timer of `generation` ran out: lift that quiesce unless a
    /// newer one replaced it.
    pub fn expire(&self, generation: u64) -> Option<Duration> {
        let current = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .generation;
        if current == generation {
            self.release()
        } else {
            None
        }
    }

    /// Time left while paused.
    pub fn remaining(&self) -> Option<Duration> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (_, until) = state.active?;
        let now = Instant::now();
        (until > now).then(|| until - now)
    }

    pub fn active(&self) -> bool {
        self.remaining().is_some()
    }

    /// How long a client should wait before resending, in milliseconds.
    pub fn retry_after_ms(&self) -> Option<u64> {
        self.remaining()
            .map(|d| (d.as_millis() as u64).clamp(250, 5_000))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiesce_caps_its_ttl_and_releases() {
        let q = Quiesce::default();
        assert!(!q.active());
        q.set(Duration::from_secs(3600));
        assert!(q.remaining().unwrap() <= MAX_TTL);
        assert!(q.release().is_some());
        assert!(!q.active());
        assert!(q.release().is_none());
    }

    #[test]
    fn a_stale_ttl_timer_does_not_end_a_newer_quiesce() {
        let q = Quiesce::default();
        let first = q.set(Duration::from_secs(60));
        let second = q.set(Duration::from_secs(60));
        assert!(q.expire(first).is_none());
        assert!(q.active());
        assert!(q.expire(second).is_some());
        assert!(!q.active());
    }

    #[test]
    fn retry_after_is_bounded() {
        let q = Quiesce::default();
        assert_eq!(q.retry_after_ms(), None);
        q.set(Duration::from_secs(100));
        assert_eq!(q.retry_after_ms(), Some(5_000));
    }
}
