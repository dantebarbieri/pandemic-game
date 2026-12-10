//! Plays the bot seats of a room: one task per room while bots are on the move.

use pandemic_core::bot::{self, Strategy};

use crate::room::{BotJob, Room, SharedRoom};

/// Consecutive failed moves before the driver gives up on a room.
const MAX_FAILURES: u32 = 3;

/// Start the room's bot driver if a bot is due and none is running.
/// Call with the room locked after anything that can change whose move it is.
pub fn kick(shared: &SharedRoom, room: &mut Room) {
    if room.bot_driver_active || room.next_bot_job().is_none() {
        return;
    }
    room.bot_driver_active = true;
    tokio::spawn(drive(shared.clone()));
}

async fn drive(shared: SharedRoom) {
    let mut failures = 0;
    loop {
        let (job, delay) = {
            let mut room = shared.lock().await;
            match room.next_bot_job() {
                Some(job) => (job, room.timings.bot_delay),
                None => {
                    room.bot_driver_active = false;
                    return;
                }
            }
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let BotJob {
            rev,
            state,
            mut ctx,
        } = job;
        // After a failure, fall back to a random legal move so the game cannot stall.
        if failures > 0 {
            ctx.strategy = Strategy::Random;
        }
        let seat = ctx.seat;
        let decision = tokio::task::spawn_blocking(move || bot::decide(&state, &ctx))
            .await
            .ok()
            .flatten();
        let mut room = shared.lock().await;
        let result = match decision {
            Some(decision) => room.apply_bot(rev, seat, decision),
            None => Err(crate::room::RoomError::new(
                "BotStuck",
                "The bot found no move",
            )),
        };
        match result {
            Ok(()) => failures = 0,
            // Deploy pause: wait it out without counting a failure.
            Err(e) if e.code == "paused" => {
                drop(room);
                let wait = e.retry_after_ms.unwrap_or(1000);
                tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
            }
            Err(e) => {
                failures += 1;
                tracing::warn!("room {}: bot in seat {seat} failed: {e}", room.code);
                if failures >= MAX_FAILURES {
                    room.bot_driver_active = false;
                    return;
                }
            }
        }
    }
}
