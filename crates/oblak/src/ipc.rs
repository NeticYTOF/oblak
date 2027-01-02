//! The line protocol, over a child process's stdin and stdout.
//!
//! Bounded on purpose: the queue is a fixed-size channel, and a line over
//! MAX_LINE_BYTES is fatal. See docs/memory.md rules 6 and 7.

use oblak_protocol::{Line, MAX_LINE_BYTES};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::Arc;
use std::thread;

pub const QUEUE_DEPTH: usize = 4096;

/// What one look at the reply channel found. The difference between `Empty` and `Closed` is
/// the whole reason this exists: `try_recv().ok()` turned both into `None`, so a sidecar that
/// died left the UI quiet forever instead of saying so.
#[derive(Debug)]
pub enum Drain {
    Line(Line),
    Empty,
    Closed,
}

#[derive(Debug)]
pub enum IpcError {
    FrameTooLarge(usize),
    BadJson(String),
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IpcError::FrameTooLarge(n) => write!(f, "frame of {} bytes is over the limit", n),
            IpcError::BadJson(e) => write!(f, "bad json: {}", e),
        }
    }
}

/// Parse one line. Kept separate from the process so it can be tested.
pub fn parse_line(line: &str) -> Result<Line, IpcError> {
    if line.len() > MAX_LINE_BYTES {
        return Err(IpcError::FrameTooLarge(line.len()));
    }
    serde_json::from_str(line).map_err(|e| IpcError::BadJson(e.to_string()))
}

/// What the reader does with one line. Pulled out of the thread so the three cases can be tested
/// without a process: framing is by newline, so a line that is not JSON costs that line and the
/// stream is still sound - but a line over the limit means the writer has broken the contract,
/// and continuing would mean guessing where the next frame starts.
#[derive(Debug)]
pub enum Step {
    Deliver(Line),
    Skip,
    Fatal,
}

pub fn reader_step(line: &str) -> Step {
    match parse_line(line) {
        Ok(line) => Step::Deliver(line),
        Err(IpcError::FrameTooLarge(_)) => Step::Fatal,
        Err(_) => Step::Skip,
    }
}

pub struct Ipc {
    /// None when there is no process behind the connection, which is how a test gets a
    /// transport without depending on what cargo has built.
    child: Option<Child>,
    stdin: Box<dyn Write + Send>,
    pub rx: Receiver<Line>,
    next_id: u64,
    /// The name of the last command whose send failed, so the status line can say which one
    /// rather than "a command".
    last_failed_cmd: Option<String>,
    /// How many sends have failed. A write into a closed pipe returns an error that the 57
    /// call sites in the loop throw away; counting them here is what lets the loop say so
    /// once, from one place, instead of every caller growing a branch.
    failed: u64,
    /// Lines the reader thread had to drop because the queue was full. Dropping is right - the
    /// alternative is a reader that blocks and a sidecar that stalls behind it - but a dropped
    /// line can be a reply the loop is waiting for, and silence there is a pane that never fills.
    /// The count is shared with the reader thread and taken once a frame by the loop.
    dropped: Arc<AtomicU64>,
    /// Lines that arrived and could not be read. Counted rather than fatal: the frame boundary is
    /// the newline, so one unreadable line costs itself and the stream after it is still sound.
    skipped: Arc<AtomicU64>,
    /// Requests sent and not yet answered, with the moment they went out. A sidecar that stops
    /// answering without dying is the one failure no event can report, so the loop asks here.
    inflight: Vec<(u64, String, std::time::Instant)>,
}

/// The commands that move bytes. They take as long as they take - the sidecar exempts them from its
/// own timeout (`commands.go:37`) - so they are never waited on here. A transfer that runs past the
/// overdue limit is working, and saying it has stopped answering would be a false alarm on the one
/// screen where somebody is watching it happen.
const SLOW: [&str; 2] = ["upload", "save_file"];

/// How many unanswered requests are remembered. A sidecar that stops answering without dying is the
/// case `overdue` exists for, and the loop keeps sending typing frames into it: without a cap the
/// list grows by one every four seconds for as long as somebody keeps typing.
const INFLIGHT_MAX: usize = 256;

/// A line for the loop. A full queue means the UI is behind: the line is dropped and counted,
/// never waited on. This is the one place that decides it, so a test can hold it to that.
fn deliver(tx: &SyncSender<Line>, line: Line, drops: &AtomicU64) {
    if tx.try_send(line).is_err() {
        drops.fetch_add(1, Ordering::Relaxed);
    }
}

impl Ipc {
    pub fn spawn(path: &str) -> std::io::Result<Self> {
        Self::spawn_with(path, &[])
    }

    /// The same, with arguments. A test needs a process that exits or prints a known line, and
    /// `cmd /c` is the only one every Windows box has; the real sidecar is spawned with no args.
    pub fn spawn_with(path: &str, args: &[&str]) -> std::io::Result<Self> {
        let mut child = Command::new(path);
        let mut child = child
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let (tx, rx): (SyncSender<Line>, Receiver<Line>) =
            std::sync::mpsc::sync_channel(QUEUE_DEPTH);
        let dropped = Arc::new(AtomicU64::new(0));
        let drops = Arc::clone(&dropped);
        let skipped = Arc::new(AtomicU64::new(0));
        let skips = Arc::clone(&skipped);

        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = String::new();
            loop {
                buf.clear();
                match reader.read_line(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => match reader_step(buf.trim_end()) {
                        Step::Fatal => break,
                        Step::Skip => {
                            skips.fetch_add(1, Ordering::Relaxed);
                        }
                        Step::Deliver(line) => deliver(&tx, line, &drops),
                    },
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            child: Some(child),
            stdin: Box::new(stdin),
            rx,
            next_id: 1,
            last_failed_cmd: None,
            failed: 0,
            dropped,
            skipped,
            inflight: Vec::new(),
        })
    }

    /// Lines the reader had to drop since the last call, and reset. The loop asks once a frame
    /// and says so on the status line; the number is reset so a quiet frame says nothing.
    pub fn take_dropped(&self) -> u64 {
        self.dropped.swap(0, Ordering::Relaxed)
    }

    /// Lines that could not be read since the last call, and reset.
    pub fn take_skipped(&self) -> u64 {
        self.skipped.swap(0, Ordering::Relaxed)
    }

    /// One line, nothing, or the end: the three answers the loop has to tell apart.
    pub fn next(&mut self) -> Drain {
        let drain = classify(self.rx.try_recv());
        // An answer, however it reads, is an answer: the request stops waiting here.
        if let Drain::Line(Line::Reply(reply)) = &drain {
            self.inflight.retain(|(waiting, _, _)| *waiting != reply.id);
        }
        drain
    }

    /// The oldest request that has waited longer than this, taken out so it is said once. The
    /// command comes back with it, because "the sidecar has not answered" names nothing a person
    /// can act on.
    pub fn overdue(&mut self, after: std::time::Duration) -> Option<String> {
        let now = std::time::Instant::now();
        let at = self
            .inflight
            .iter()
            .position(|(_, _, sent)| now.duration_since(*sent) > after)?;
        let (_, cmd, _) = self.inflight.remove(at);
        Some(cmd)
    }

    pub fn send(&mut self, cmd: &str, args: serde_json::Value) -> std::io::Result<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let line = Line::Cmd(oblak_protocol::Command {
            id,
            cmd: cmd.to_string(),
            args,
        });
        let mut text = serde_json::to_string(&line).map_err(std::io::Error::other)?;
        text.push('\n');
        // Every failure path counts, including the two that would otherwise be silent.
        let written = self
            .stdin
            .write_all(text.as_bytes())
            .and_then(|_| self.stdin.flush());
        match written {
            Ok(()) => {
                // A transfer is not waited on, and the list of what is waiting is capped: both are
                // about the one failure no event reports, a sidecar that is alive and silent.
                if !SLOW.contains(&cmd) {
                    if self.inflight.len() >= INFLIGHT_MAX {
                        self.inflight.remove(0);
                    }
                    self.inflight.push((id, cmd.to_string(), std::time::Instant::now()));
                }
                Ok(id)
            }
            Err(e) => {
                self.failed += 1;
                self.last_failed_cmd = Some(cmd.to_string());
                Err(e)
            }
        }
    }

    /// Take the last failure, if there is one. Taking it is what makes the loop's job a single
    /// `if let` with no count to compare - and a count is exactly what goes wrong across a
    /// respawn, where a fresh connection starts again at zero and a comparison with the old
    /// count would stay quiet.
    pub fn take_failure(&mut self) -> Option<String> {
        self.last_failed_cmd.take()
    }

    #[allow(dead_code)]
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// A connection with no process behind it: what the client writes lands in a buffer the test
    /// can read, and what the test sends comes back through the same queue the reader thread
    /// fills. This is the transport exercised without a second binary, so no test depends on what
    /// cargo has already built - which is what made the process version of this test go red in a
    /// tree where the fake sidecar had never been compiled.
    #[cfg(test)]
    pub fn without_a_process() -> (
        Self,
        SyncSender<Line>,
        std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    ) {
        let (tx, rx): (SyncSender<Line>, Receiver<Line>) =
            std::sync::mpsc::sync_channel(QUEUE_DEPTH);
        let written = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        struct Tee(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl Write for Tee {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().expect("the buffer").extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        (
            Self {
                child: None,
                stdin: Box::new(Tee(written.clone())),
                rx,
                next_id: 1,
                last_failed_cmd: None,
                failed: 0,
                dropped: Arc::new(AtomicU64::new(0)),
                skipped: Arc::new(AtomicU64::new(0)),
                inflight: Vec::new(),
            },
            tx,
            written,
        )
    }
}

#[cfg(test)]
impl Ipc {
    /// A connection whose pipe is closed: every send fails the way a real closed pipe does.
    pub fn with_a_closed_pipe() -> Self {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "the pipe is closed",
                ))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (_tx, rx) = std::sync::mpsc::sync_channel(QUEUE_DEPTH);
        Self {
            child: None,
            stdin: Box::new(Closed),
            rx,
            next_id: 1,
            last_failed_cmd: None,
            failed: 0,
            dropped: Arc::new(AtomicU64::new(0)),
            skipped: Arc::new(AtomicU64::new(0)),
            inflight: Vec::new(),
        }
    }
}

#[cfg(test)]
mod real_process_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Read until the pipe says it is closed, or give up after two seconds. A test that hangs is
    /// worse than a test that fails. This waits on the channel directly rather than polling
    /// `next`, because a poll loop needs a sleep and `test_no_timers` counts every sleep outside
    /// the four the client is allowed.
    fn drain_until_closed(c: &mut Ipc) -> Vec<Line> {
        let mut got = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            match c.rx.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => got.push(line),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return got,
            }
        }
        panic!(
            "the pipe never said it was closed: {} lines in two seconds",
            got.len()
        );
    }

    // The one thing a fake transport cannot show: a real process that exits closes the pipe, and
    // the loop is told so rather than left waiting on a channel that will never speak again.
    #[test]
    fn a_process_that_exits_is_seen_as_closed() {
        let mut c = Ipc::spawn_with("cmd", &["/c", "exit 3"]).expect("spawn");
        assert!(drain_until_closed(&mut c).is_empty());
    }

    // And the lines a process wrote before it died are still delivered, with the unreadable one
    // between them costing only itself - the reader thread and `reader_step` together, on a real
    // pipe, which is the pair a fake cannot exercise.
    #[test]
    fn lines_before_an_exit_arrive_and_a_bad_one_between_them_is_skipped() {
        // The three lines go through a file and `type`, because a JSON line nested inside a
        // `cmd /c` argument does not survive cmd re-parsing it. `type` writes the file to stdout
        // line for line, which is exactly the shape a pipe has.
        let script = std::env::temp_dir().join("oblak-ipc-lines.txt");
        std::fs::write(
            &script,
            "{\"kind\":\"reply\",\"id\":1,\"ok\":true}\r\nnot json\r\n{\"kind\":\"reply\",\"id\":2,\"ok\":true}\r\n",
        )
        .expect("write the lines");
        let mut c = Ipc::spawn_with("cmd", &["/c", "type", script.to_str().expect("a path")])
            .expect("spawn");
        let got = drain_until_closed(&mut c);
        let skipped = c.take_skipped();
        let _ = std::fs::remove_file(&script);
        assert_eq!(got.len(), 2, "two readable lines out of three");
        assert_eq!(skipped, 1, "the unreadable one was counted, not fatal");
    }
}

#[cfg(test)]
mod reader_step_tests {
    use super::*;

    // A line that is not JSON costs that line: the stream after it is still sound, and closing
    // the pipe over one bad line turns a cosmetic problem into a respawn. A line over the limit
    // is different - the writer has broken the contract, and the next frame's start is a guess.
    #[test]
    fn a_bad_line_is_skipped_and_an_oversized_one_is_fatal() {
        assert!(matches!(
            reader_step(r#"{"kind":"reply","id":1,"ok":true}"#),
            Step::Deliver(_)
        ));
        assert!(matches!(reader_step("not json at all"), Step::Skip));
        assert!(matches!(
            reader_step(r#"{"kind":"reply","id":}"#),
            Step::Skip
        ));
        assert!(matches!(reader_step(""), Step::Skip));
        let huge = "x".repeat(oblak_protocol::MAX_LINE_BYTES + 1);
        assert!(
            matches!(reader_step(&huge), Step::Fatal),
            "a line over the limit means the writer broke the contract"
        );
    }
}

#[cfg(test)]
impl Ipc {
    /// Record a drop the way the reader thread does, so the counting can be tested without a
    /// flood: the reader's own path is one `fetch_add` and one `try_send` and cannot be reached
    /// from a test without a process that writes faster than the loop reads.
    pub fn note_dropped(&self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// The same for a line that could not be read.
    pub fn note_skipped(&self) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod failed_send_tests {
    use super::*;

    // A dropped line is counted, and the count is taken once: the loop reads it a frame later,
    // and a count that is not reset would say the same thing every frame for the rest of the run.
    #[test]
    fn dropped_lines_are_counted_and_taken_once() {
        let (c, _tx, _written) = Ipc::without_a_process();
        c.note_dropped();
        c.note_dropped();
        assert_eq!(c.take_dropped(), 2, "two lines dropped");
        assert_eq!(c.take_dropped(), 0, "and taking them resets the count");
        c.note_skipped();
        assert_eq!(c.take_skipped(), 1, "an unreadable line is counted too");
        assert_eq!(c.take_skipped(), 0, "and taken once");
    }

    // A closed pipe is a send that fails, and the count is what the loop reads to say so.
    // Without it the failure is thrown away at every call site and the client looks like it
    // is working while every keystroke goes nowhere.
    #[test]
    fn a_closed_pipe_counts_its_failed_sends() {
        let mut c = Ipc::with_a_closed_pipe();
        assert_eq!(c.failed, 0, "nothing has failed yet");
        assert!(
            c.send("sidebar", serde_json::json!({})).is_err(),
            "the send fails"
        );
        assert_eq!(c.failed, 1);
        assert_eq!(
            c.take_failure().as_deref(),
            Some("sidebar"),
            "the sentence the loop puts up names the command"
        );
        assert_eq!(
            c.take_failure(),
            None,
            "and taking it clears it, so it is said once"
        );
        assert!(c.send("history", serde_json::json!({})).is_err());
        assert_eq!(c.failed, 2, "every failure counts, not just the first");
        // A transport that works counts nothing.
        let (mut ok, _tx, _written) = Ipc::without_a_process();
        assert!(ok.send("sidebar", serde_json::json!({})).is_ok());
        assert_eq!(ok.failed, 0);
    }
}

/// The mapping from a channel result to what the loop acts on, split out so it can be
/// tested without a process: a closed channel is the one answer that must not look like
/// silence.
fn classify(result: Result<Line, std::sync::mpsc::TryRecvError>) -> Drain {
    match result {
        Ok(line) => Drain::Line(line),
        Err(std::sync::mpsc::TryRecvError::Empty) => Drain::Empty,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => Drain::Closed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The three answers are different: a line, silence, and the end. The end used to be
    // `None`, which is why a dead sidecar looked exactly like a quiet one.
    #[test]
    fn a_closed_channel_is_not_silence() {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Line>(4);
        let l = parse_line(r#"{"kind":"event","seq":1,"event":"hello","data":{}}"#).unwrap();
        tx.try_send(l).unwrap();
        assert!(matches!(classify(rx.try_recv()), Drain::Line(_)));
        assert!(matches!(classify(rx.try_recv()), Drain::Empty));
        drop(tx);
        assert!(matches!(classify(rx.try_recv()), Drain::Closed));
    }

    #[test]
    fn a_good_line_parses() {
        let l = parse_line(r#"{"kind":"event","seq":1,"event":"hello","data":{}}"#).unwrap();
        match l {
            Line::Event(e) => assert_eq!(e.event, "hello"),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_frame_limit() {
        let big = format!(
            r#"{{"kind":"event","seq":1,"event":"x","data":"{}"}}"#,
            "a".repeat(MAX_LINE_BYTES)
        );
        match parse_line(&big) {
            Err(IpcError::FrameTooLarge(_)) => {}
            _ => panic!("expected a frame limit error"),
        }
    }
} 
/// The client's channel is bounded and the reader never waits on it. That claim was written in a
/// comment and in `docs/memory.md` for weeks with no test behind it (audits 21).
#[cfg(test)]
mod queue_tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    use std::sync::mpsc::sync_channel;

    fn a_line() -> Line {
        serde_json::from_str(r#"{"kind":"event","seq":1,"event":"presence_changed","data":{}}"#)
            .expect("a line")
    }

    #[test]
    fn a_full_queue_drops_the_line_and_never_waits() {
        let (tx, rx) = sync_channel::<Line>(2);
        let drops = AtomicU64::new(0);
        deliver(&tx, a_line(), &drops);
        deliver(&tx, a_line(), &drops);
        assert_eq!(drops.load(Ordering::Relaxed), 0, "two fit in a queue of two");

        // The third is the one that would have to wait for the loop, and the loop is what it is
        // waiting on. It runs in a thread so a blocking send is a failure and not a hung suite.
        let (done, waited) = std::sync::mpsc::channel();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            deliver(&tx2, a_line(), &AtomicU64::new(0));
            let _ = done.send(());
        });
        waited
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("a full queue must not be waited on");

        assert_eq!(rx.try_iter().count(), 2, "the two that fit are still there");
    }

    // docs/memory.md rule 6 names this test by name: the queue is QUEUE_DEPTH and the frame
    // after the last one is refused rather than the queue growing.
    #[test]
    fn test_queue_overflow() {
        let (tx, rx) = sync_channel::<Line>(QUEUE_DEPTH);
        let drops = AtomicU64::new(0);
        for _ in 0..QUEUE_DEPTH {
            deliver(&tx, a_line(), &drops);
        }
        assert_eq!(drops.load(Ordering::Relaxed), 0, "a queue of QUEUE_DEPTH holds QUEUE_DEPTH");
        deliver(&tx, a_line(), &drops);
        assert_eq!(drops.load(Ordering::Relaxed), 1, "the one after the last is refused, not held");
        assert_eq!(rx.try_iter().count(), QUEUE_DEPTH, "and the queue did not grow to take it");
    }
    #[test]
    fn what_a_full_queue_dropped_is_counted_once() {
        let (tx, rx) = sync_channel::<Line>(1);
        let drops = AtomicU64::new(0);
        deliver(&tx, a_line(), &drops);
        deliver(&tx, a_line(), &drops);
        deliver(&tx, a_line(), &drops);
        assert_eq!(drops.swap(0, Ordering::Relaxed), 2, "two did not fit, and both are counted");
        assert_eq!(drops.load(Ordering::Relaxed), 0, "and reading it clears it, so a quiet frame says nothing");
        assert_eq!(rx.try_iter().count(), 1);
    }
} 
