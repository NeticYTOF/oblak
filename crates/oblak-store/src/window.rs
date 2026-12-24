//! The bounded per-channel window.
//!
//! docs/memory.md rule 1: 200 messages by default, 2000 hard cap, oldest
//! evicted first. Nothing in the UI may hold a longer history than this, and
//! `Window::insert` is the only way in.

use crate::Message;
use std::collections::VecDeque;

pub const DEFAULT_CAP: usize = 200;
pub const HARD_CAP: usize = 2000;

pub struct ChannelWindow {
    rows: VecDeque<Message>,
    cap: usize,
}

impl ChannelWindow {
    pub fn new(cap: usize) -> Self {
        Self {
            rows: VecDeque::new(),
            cap: cap.clamp(1, HARD_CAP),
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn cap(&self) -> usize {
        self.cap
    }

    /// Insert a message in ts order. A message with a ts we already hold is
    /// replaced in place, which is how edits and reactions land without
    /// duplicating a row.
    pub fn insert(&mut self, msg: Message) {
        if let Some(pos) = self.rows.iter().position(|m| m.ts == msg.ts) {
            self.rows[pos] = msg;
            return;
        }
        let at = self
            .rows
            .iter()
            .position(|m| m.order_key() > msg.order_key())
            .unwrap_or(self.rows.len());
        self.rows.insert(at, msg);
        while self.rows.len() > self.cap {
            self.rows.pop_front();
        }
    }

    /// Insert a page of history that is older than what we hold.
    pub fn insert_older(&mut self, page: impl IntoIterator<Item = Message>) {
        for msg in page {
            self.insert(msg);
        }
    }

    /// Rows in display order, oldest first. The paint path uses this with a
    /// visible range; it never clones.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Message> {
        self.rows.iter()
    }

    pub fn newest_ts(&self) -> Option<&str> {
        self.rows.back().map(|m| m.ts.as_str())
    }

    pub fn oldest_ts(&self) -> Option<&str> {
        self.rows.front().map(|m| m.ts.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(ts: &str) -> Message {
        Message::text("C1", ts, "U1", "x")
    }

    #[test]
    fn test_window_cap_keeps_the_newest_and_drops_the_oldest() {
        let mut w = ChannelWindow::new(DEFAULT_CAP);
        for i in 0..5000 {
            w.insert(msg(&format!("{}.000001", 1_700_000_000 + i)));
        }
        assert_eq!(w.len(), DEFAULT_CAP);
        assert_eq!(
            w.newest_ts().unwrap(),
            format!("{}.000001", 1_700_000_000 + 4999)
        );
        assert_eq!(
            w.oldest_ts().unwrap(),
            format!("{}.000001", 1_700_000_000 + 5000 - DEFAULT_CAP as i64)
        );
    }

    #[test]
    fn inserting_a_known_ts_replaces_in_place() {
        let mut w = ChannelWindow::new(10);
        w.insert(msg("1.1"));
        w.insert(msg("2.1"));
        let mut edited = msg("1.1");
        edited.text = "changed".into();
        w.insert(edited);
        assert_eq!(w.len(), 2);
        assert_eq!(w.iter().next().unwrap().text, "changed");
    }

    #[test]
    fn out_of_order_inserts_land_in_ts_order() {
        let mut w = ChannelWindow::new(10);
        w.insert(msg("3.1"));
        w.insert(msg("1.1"));
        w.insert(msg("2.1"));
        let ts: Vec<_> = w.iter().map(|m| m.ts.as_str()).collect();
        assert_eq!(ts, vec!["1.1", "2.1", "3.1"]);
    }

    #[test]
    fn a_cap_of_zero_is_one() {
        let w = ChannelWindow::new(0);
        assert_eq!(w.cap(), 1);
    }
}
