//! The line protocol, over a child process's stdin and stdout.
//!
//! Bounded on purpose: the queue is a fixed-size channel, and a line over
//! MAX_LINE_BYTES is fatal. See docs/memory.md rules 6 and 7.

use oblak_protocol::{Line, MAX_LINE_BYTES};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, SyncSender};
use std::thread;

pub const QUEUE_DEPTH: usize = 4096;

/// Everything that can happen, in one queue. A sidecar's lines carry its number.
pub enum Input {
    Term(ratatui::crossterm::event::Event),
    Line(u64, Line),
    /// The sidecar is no more, and what it said last.
    Gone(u64, String),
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

/// One line, however long somebody makes it: past the limit it is not read on.
fn next_line(from: &mut impl BufRead, into: &mut Vec<u8>) -> std::io::Result<usize> {
    into.clear();
    from.take(MAX_LINE_BYTES as u64 + 1).read_until(b'\n', into)
}

pub struct Ipc {
    child: Child,
    lines: Sender<String>,
    next_id: u64,
}

impl Ipc {
    pub fn spawn(path: &str, demo: bool, turn: u64, tx: SyncSender<Input>) -> std::io::Result<Self> {
        let mut child = Command::new(path)
            .args(demo.then_some("demo"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // what it complains about would land in the middle of the screen
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");

        // a full pipe holds up a thread and never the interface
        let (lines, waiting) = std::sync::mpsc::channel::<String>();
        thread::spawn(move || {
            for line in waiting {
                if stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()).is_err() {
                    return;
                }
            }
        });
        let complaints = thread::spawn(move || {
            let mut last = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                last = line;
            }
            last
        });
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            let mut why = String::new();
            // the queue is bounded, and a sidecar that is ahead of it waits
            while let Ok(1..) = next_line(&mut reader, &mut buf) {
                match parse_line(String::from_utf8_lossy(&buf).trim_end()) {
                    Ok(line) => {
                        if tx.send(Input::Line(turn, line)).is_err() {
                            return;
                        }
                    }
                    Err(IpcError::BadJson(_)) => {}
                    Err(wrong @ IpcError::FrameTooLarge(_)) => {
                        why = wrong.to_string();
                        break;
                    }
                }
            }
            drop(reader);
            if why.is_empty() {
                why = complaints.join().unwrap_or_default();
            }
            let why = if why.is_empty() { why } else { format!(": {why}") };
            let _ = tx.send(Input::Gone(turn, why));
        });
        Ok(Self { child, lines, next_id: 1 })
    }

    /// Ask for something. The answer has the number this gives back.
    pub fn send(&mut self, cmd: &str, args: &serde_json::Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let line = Line::Cmd(oblak_protocol::Command { id, cmd: cmd.to_string(), args: args.clone() });
        if let Ok(mut text) = serde_json::to_string(&line) {
            text.push('\n');
            // when it is gone there is an Input::Gone on its way
            let _ = self.lines.send(text);
        }
        id
    }
}

impl Drop for Ipc {
    fn drop(&mut self) {
        // it leaves by itself when its input closes, and is not waited for long
        let (closed, _) = std::sync::mpsc::channel();
        self.lines = closed;
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(15));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let big = format!(r#"{{"kind":"event","seq":1,"event":"x","data":"{}"}}"#, "a".repeat(MAX_LINE_BYTES));
        match parse_line(&big) {
            Err(IpcError::FrameTooLarge(_)) => {}
            _ => panic!("expected a frame limit error"),
        }
    }

    #[test]
    fn a_line_with_no_end_is_not_read_for_ever() {
        let mut from = std::io::BufReader::new(std::io::repeat(b'x'));
        let mut buf = Vec::new();
        assert_eq!(next_line(&mut from, &mut buf).unwrap(), MAX_LINE_BYTES + 1);
        assert!(matches!(parse_line(std::str::from_utf8(&buf).unwrap()), Err(IpcError::FrameTooLarge(_))));
    }
}
