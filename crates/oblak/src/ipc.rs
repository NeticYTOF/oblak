//! The line protocol, over a child process's stdin and stdout.
//!
//! Bounded on purpose: the queue is a fixed-size channel, and a line over
//! MAX_LINE_BYTES is fatal. See docs/memory.md rules 6 and 7.

use oblak_protocol::{Line, MAX_LINE_BYTES};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender};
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
    Closed,
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IpcError::FrameTooLarge(n) => write!(f, "frame of {} bytes is over the limit", n),
            IpcError::BadJson(e) => write!(f, "bad json: {}", e),
            IpcError::Closed => write!(f, "sidecar closed"),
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

pub struct Ipc {
    /// None when there is no process behind the connection, which is how a test gets a
    /// transport without depending on what cargo has built.
    child: Option<Child>,
    stdin: Box<dyn Write + Send>,
    pub rx: Receiver<Line>,
    next_id: u64,
}

impl Ipc {
    pub fn spawn(path: &str) -> std::io::Result<Self> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let (tx, rx): (SyncSender<Line>, Receiver<Line>) =
            std::sync::mpsc::sync_channel(QUEUE_DEPTH);

        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = String::new();
            loop {
                buf.clear();
                match reader.read_line(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => match parse_line(buf.trim_end()) {
                        Ok(line) => {
                            // A full queue means the UI is behind. Dropping the
                            // line is the documented behaviour; the sidecar
                            // coalesces and the channel is marked stale.
                            if tx.try_send(line).is_err() {
                                // dropped
                            }
                        }
                        Err(_) => break,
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
        })
    }

    /// One line, nothing, or the end: the three answers the loop has to tell apart.
    pub fn next(&mut self) -> Drain {
        classify(self.rx.try_recv())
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
        self.stdin.write_all(text.as_bytes())?;
        self.stdin.flush()?;
        Ok(id)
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
            },
            tx,
            written,
        )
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
