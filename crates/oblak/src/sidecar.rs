//! Owning the sidecar process: when to spawn it again, and how long to wait.
//!
//! The loop used to treat a dead sidecar as the end of the story: it said so and stopped.
//! This is the other half - a dead sidecar is spawned again, after a wait that grows, and a
//! sidecar that keeps dying stops being retried so the screen says what is wrong instead of
//! flickering.
//!
//! The waits are the same numbers the sidecar uses for its own socket: 1, 2, 4, 8, 16, then
//! 30 seconds and no further.

use std::time::{Duration, Instant};

use crate::boot;
use crate::ipc::Ipc;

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
    format!(
        "sidecar stopped, retrying in {}s",
        backoff(attempt).as_secs()
    )
}

/// The sidecar, as the loop sees it: a process it owns, and the state that decides when a
/// dead one is spawned again.
///
/// Owning it is the whole point. The loop used to be handed `Option<&mut Ipc>`, a borrow, so
/// when the sidecar died there was nothing it could put in its place. It now owns this, and
/// the process can be replaced from inside the loop that noticed it was gone.
pub struct Sidecar {
    path: String,
    ipc: Option<Ipc>,
    /// Spawns since the last time a sidecar went live, which is what the wait is computed from.
    attempts: u32,
    retry_at: Option<Instant>,
    /// The ids the boot questions went out under, and the commands they were. `hello` and
    /// `session` take no arguments and are asked the moment a process exists, which is before
    /// the loop can record them - so the sidecar keeps them and the loop takes them. Without
    /// this the `hello` arm in `apply.rs` could never be answered.
    boot: Vec<(&'static str, u64)>,
}

impl Sidecar {
    pub fn new(path: String) -> Self {
        Self {
            path,
            ipc: None,
            attempts: 0,
            retry_at: None,
            boot: Vec::new(),
        }
    }

    /// Spawn the process and ask it the questions every process has to be asked. A fresh
    /// sidecar knows nothing about the team, the sidebar or the open channel.
    pub fn start(&mut self) -> std::io::Result<()> {
        let mut c = Ipc::spawn(&self.path)?;
        for cmd in boot::BOOT {
            if let Ok(id) = c.send(cmd, serde_json::json!({})) {
                self.boot.push((cmd, id));
            }
        }
        self.ipc = Some(c);
        self.retry_at = None;
        Ok(())
    }

    /// The boot questions this process was asked, and the ids they went out under. Taken once
    /// by the loop, which keeps each ask under its id the way it does for every other ask.
    ///
    /// No test covers this. The fake sidecar in this module's tests is a `.cmd` that says one
    /// line and exits, so the second boot write is not guaranteed to land and an assertion on
    /// both ids would be flaky rather than wrong. What covers it is the first build of this
    /// code at 04:00, and the first live session after it.
    pub fn take_boot(&mut self) -> Vec<(&'static str, u64)> {
        std::mem::take(&mut self.boot)
    }

    /// The same shape the loop already used: `Some` when there is a process to talk to.
    pub fn ipc(&mut self) -> Option<&mut Ipc> {
        self.ipc.as_mut()
    }

    /// The channel closed, so the process is gone. The wait starts now.
    pub fn died(&mut self) -> String {
        self.ipc = None;
        self.attempts += 1;
        self.retry_at = Some(Instant::now() + backoff(self.attempts));
        waiting(self.attempts)
    }

    /// A sidecar that has gone live is a sidecar that started, so the count starts again.
    /// Start again now, because something asked for it rather than because the pipe closed. The
    /// wait is skipped - a person pressing restart is not a network that has to be waited out -
    /// and the attempt count is left alone, so a restart that keeps failing still backs off.
    pub fn restart(&mut self) -> String {
        self.ipc = None;
        self.retry_at = Some(Instant::now());
        waiting(self.attempts)
    }

    pub fn live(&mut self) {
        self.attempts = 0;
    }

    /// Spawn again if the wait is over. Returns what the status line should say, or nothing
    /// when there is nothing to say.
    pub fn tick(&mut self) -> Option<String> {
        if self.ipc.is_some() {
            return None;
        }
        let at = self.retry_at?;
        if Instant::now() < at {
            return None;
        }
        if self.attempts > MAX_SPAWNS {
            return None;
        }
        match self.start() {
            Ok(()) => Some("waiting for the sidecar".to_string()),
            Err(e) => {
                self.attempts += 1;
                self.retry_at = Some(Instant::now() + backoff(self.attempts));
                Some(format!("no sidecar at {}: {}", self.path, e))
            }
        }
    }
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
        assert_eq!(
            backoff(0).as_secs(),
            1,
            "the first attempt waits like the first retry"
        );
        assert_eq!(
            backoff(99).as_secs(),
            30,
            "no attempt waits longer than the cap"
        );
    }

    // A sidecar that dies is noticed as a closed pipe, its wait starts, and it is spawned
    // again when the wait is over. The "sidecar" here is a .cmd that says one line and exits,
    // so the real spawn path runs - no mock, no terminal, and the process really is gone.
    #[test]
    fn a_dead_sidecar_is_spawned_again() {
        // The name carries the clock as well as the pid. A pid is reused, and a leftover run of this
        // same test removing the file this run had just written is one way it failed with cmd.exe
        // saying the script "is not recognized" - the file was gone between the write and the spawn
        // (review-log 492).
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let script = std::env::temp_dir().join(format!(
            "oblak-fake-sidecar-{}-{}.cmd",
            std::process::id(),
            nanos
        ));
        std::fs::write(
            &script,
            "@echo off\r\necho {\"kind\":\"event\",\"seq\":1,\"event\":\"hello\",\"data\":{}}\r\n",
        )
        .expect("write the fake sidecar");
        // It is there before it is run: if this ever fails, the write is what broke, and the failure
        // says so instead of looking like a spawn that could not find its script.
        assert!(
            script.exists(),
            "the fake sidecar is on disk: {}",
            script.display()
        );
        let mut side = Sidecar::new(script.to_string_lossy().into_owned());
        side.start().expect("the fake sidecar starts");
        assert!(side.ipc().is_some());
        // The script really ran: its one line is on the pipe before the process exits. Without this
        // assertion the test passed on a spawn that never executed the script, because a process
        // that refuses the script and a process that runs it and exits look the same from here
        // (review-log 650).
        assert!(
            reads_hello(&mut side),
            "the fake sidecar's own line arrived, so the script was run: {}",
            script.display()
        );
        let mut closed = false;
        for _ in 0..100 {
            if let Some(c) = side.ipc() {
                if matches!(c.next(), crate::ipc::Drain::Closed) {
                    closed = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            closed,
            "the fake sidecar's pipe closes when the process exits"
        );
        assert_eq!(side.died(), "sidecar stopped, retrying in 1s");
        assert!(side.ipc().is_none());
        // nothing happens before the wait is over
        assert_eq!(side.tick(), None);
        std::thread::sleep(Duration::from_millis(1100));
        assert!(
            side.tick().is_some(),
            "the wait ended, so it is spawned again"
        );
        assert!(side.ipc().is_some());
        // The respawned sidecar runs the script too, and its line is read before the script is
        // removed. Removing it first is what made cmd say the file "is not recognized": the second
        // child had not opened it yet, and nothing read that child, so the suite stayed green while
        // one of the two spawns did nothing (review-log 650).
        assert!(
            reads_hello(&mut side),
            "the respawned sidecar ran the script as well"
        );
        let _ = std::fs::remove_file(&script);
    }

    /// Read until the fake sidecar's own line arrives. A spawn that never ran the script closes the
    /// pipe without one, which is what this has to tell apart from a sidecar that ran and died.
    fn reads_hello(side: &mut Sidecar) -> bool {
        for _ in 0..50 {
            let Some(c) = side.ipc() else { return false };
            match c.next() {
                crate::ipc::Drain::Line(line) => {
                    if matches!(&line, oblak_protocol::Line::Event(e) if e.event == "hello") {
                        return true;
                    }
                }
                crate::ipc::Drain::Empty => std::thread::sleep(Duration::from_millis(20)),
                crate::ipc::Drain::Closed => return false,
            }
        }
        false
    }

    // After the last attempt it says so, and it says what the person can do about it.
    #[test]
    fn giving_up_is_said_out_loud() {
        assert_eq!(waiting(1), "sidecar stopped, retrying in 1s");
        assert_eq!(waiting(5), "sidecar stopped, retrying in 16s");
        assert!(waiting(MAX_SPAWNS + 1).contains("keeps stopping"));
    }
}
