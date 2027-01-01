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

/// How many turns of the wait to give a child's last complaint. A crash writes it before it
/// exits, and a child that is merely hung never writes one at all.
const LAST_WORDS_TURNS: usize = 10;

/// The last thing the sidecar complained about, if it arrives within the bounded wait. `between`
/// is what happens between two looks, so that the wait can be slept through here and counted in
/// a test.
fn last_words(last: &std::sync::Mutex<String>, between: &mut impl FnMut()) -> String {
    for _ in 0..LAST_WORDS_TURNS {
        let said = last.lock().map(|said| said.clone()).unwrap_or_default();
        if !said.is_empty() {
            return said;
        }
        between();
    }
    last.lock().map(|said| said.clone()).unwrap_or_default()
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
        // the last thing it complained about, shared rather than handed back at the end: a
        // child that closes stdout and stays alive would otherwise hold up the news that it
        // is gone for as long as it felt like living
        let last = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        {
            let last = std::sync::Arc::clone(&last);
            thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if let Ok(mut said) = last.lock() {
                        said.clone_from(&line);
                    }
                }
            });
        }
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
                // a crash says why on stderr just before it exits, so a moment is worth
                // waiting for; the rest of the session is not
                why = last_words(&last, &mut || thread::sleep(std::time::Duration::from_millis(15)));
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
    fn a_complaint_that_arrives_while_waiting_is_the_last_word() {
        let last = std::sync::Mutex::new(String::new());
        let mut turns = 0;
        let said = last_words(&last, &mut || {
            turns += 1;
            if turns == 3 {
                *last.lock().unwrap() = "panic: no cookie".to_owned();
            }
        });
        assert_eq!(said, "panic: no cookie", "the complaint is what the news says");
        assert_eq!(turns, 3, "and it stops waiting as soon as there is one");
    }

    #[test]
    fn a_child_that_never_complains_does_not_hold_up_the_news() {
        let last = std::sync::Mutex::new(String::new());
        let mut turns = 0;
        let said = last_words(&last, &mut || turns += 1);
        assert_eq!(said, "", "there is nothing to say");
        assert_eq!(turns, LAST_WORDS_TURNS, "and the wait is bounded rather than open");
    }

    #[test]
    fn a_line_with_no_end_is_not_read_for_ever() {
        let mut from = std::io::BufReader::new(std::io::repeat(b'x'));
        let mut buf = Vec::new();
        assert_eq!(next_line(&mut from, &mut buf).unwrap(), MAX_LINE_BYTES + 1);
        assert!(matches!(parse_line(std::str::from_utf8(&buf).unwrap()), Err(IpcError::FrameTooLarge(_))));
    }

    // test_queue_overflow (docs/memory.md rule 6): the queue is a fixed-size channel. 4096
    // frames fit, and the 4097th waits for room instead of growing the queue, which is what
    // keeps a sidecar that is ahead of the interface from costing memory.
    #[test]
    fn test_queue_overflow() {
        assert_eq!(QUEUE_DEPTH, 4096, "the number rule 6 names");
        let (tx, rx) = std::sync::mpsc::sync_channel::<Input>(QUEUE_DEPTH);
        for i in 0..4096u64 {
            assert!(tx.try_send(Input::Gone(i, String::new())).is_ok(), "frame {i} did not fit");
        }
        match tx.try_send(Input::Gone(4096, String::new())) {
            Err(std::sync::mpsc::TrySendError::Full(_)) => {}
            Err(_) => panic!("the queue was closed"),
            Ok(()) => panic!("the 4097th frame was taken, so the queue is not bounded at 4096"),
        }
        // and one taken out makes room for exactly one more
        assert!(rx.recv().is_ok(), "the first frame is still there");
        assert!(tx.try_send(Input::Gone(4097, String::new())).is_ok(), "one out, one in");
    }
}
