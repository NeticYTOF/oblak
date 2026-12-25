//! Owning the sidecar process: when to spawn it again, and how long to wait.
//!
//! The loop used to treat a dead sidecar as the end of the story: it said so and stopped.
//! This is the other half - a dead sidecar is spawned again, after a wait that grows, and a
//! sidecar that keeps dying stops being retried so the screen says what is wrong instead of
//! flickering.
//!
//! The waits are the same numbers the sidecar uses for its own socket: 1, 2, 4, 8, 16, then
//! 30 seconds and no further.

// Nothing calls these yet: the respawn needs `run` to own the connection, and today it is
// handed a borrow, so the loop cannot replace a dead sidecar with a fresh one. The waits are
// written and tested first because they are the part with numbers in them, and a wrong number
// here is a client that spins or one that looks hung.
#![allow(dead_code)]

use std::time::Duration;

/// How many spawns without a good start before the client stops trying. A broken install
/// that respawns forever hides its own cause.
pub const MAX_SPAWNS: u32 = 5;

/// The wait before spawn number `attempt` (1 for the first retry).
pub fn backoff(attempt: u32) -> Duration {
    match attempt {
        0 | 1 => Duration::from_secs(1),
        2 => Duration::from_secs(2),
        3 => Duration::from_secs(4),
        4 => Duration::from_secs(8),
        5 => Duration::from_secs(16),
        _ => Duration::from_secs(30),
    }
}

/// What the status line says while waiting, and what it says when it has given up.
pub fn waiting(attempt: u32) -> String {
    if attempt > MAX_SPAWNS {
        return "sidecar keeps stopping; restart oblak".to_string();
    }
    format!("sidecar stopped, retrying in {}s", backoff(attempt).as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The table, including the cap and the first attempt: a retry that waits zero seconds is
    // a spin, and one that waits a minute is a client that looks hung.
    #[test]
    fn the_wait_grows_and_then_stops_growing() {
        let secs: Vec<u64> = (1..=8).map(|a| backoff(a).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(backoff(0).as_secs(), 1, "the first attempt waits like the first retry");
        assert_eq!(backoff(99).as_secs(), 30, "no attempt waits longer than the cap");
    }

    // After the last attempt it says so, and it says what the person can do about it.
    #[test]
    fn giving_up_is_said_out_loud() {
        assert_eq!(waiting(1), "sidecar stopped, retrying in 1s");
        assert_eq!(waiting(5), "sidecar stopped, retrying in 16s");
        assert!(waiting(MAX_SPAWNS + 1).contains("keeps stopping"));
    }
}
