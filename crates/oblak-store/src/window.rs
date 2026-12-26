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
        self.place(msg);
        while self.rows.len() > self.cap {
            self.rows.pop_front();
        }
    }

    /// Put one message in its place and do not evict. Both callers evict, in opposite directions,
    /// and evicting here would take the row that was just placed before the caller could choose.
    fn place(&mut self, msg: Message) {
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
    }

    /// Insert a page of history that is older than what we hold. When the window is full the
    /// NEWEST rows go, not the oldest: a person paging back is reading upward, and dropping the
    /// page they just asked for is the one thing this must not do. `insert` keeps the newest and
    /// drops the oldest, which is right for live messages and wrong here (review-log 334).
    pub fn insert_older(&mut self, page: impl IntoIterator<Item = Message>) {
        for msg in page {
            self.place(msg);
        }
        while self.rows.len() > self.cap {
            self.rows.pop_back();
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

    // A page of older history pushes the newest rows out, because the reader is going up. Before
    // this, `insert_older` evicted the oldest - the page it had just been given.
    #[test]
    fn an_older_page_pushes_the_newest_rows_out() {
        let mut w = ChannelWindow::new(4);
        for i in 10..14 {
            w.insert(msg(&format!("{}.000001", 1_700_000_000 + i)));
        }
        assert_eq!(w.len(), 4);
        w.insert_older((0..2).map(|i| msg(&format!("{}.000001", 1_700_000_000 + i))));
        assert_eq!(w.len(), 4, "still capped");
        let ts: Vec<&str> = w.iter().map(|m| m.ts.as_str()).collect();
        assert_eq!(
            ts,
            vec![
                "1700000000.000001",
                "1700000001.000001",
                "1700000010.000001",
                "1700000011.000001"
            ],
            "the two older rows are in, and the two newest went"
        );
        assert_eq!(w.oldest_ts(), Some("1700000000.000001"));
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
