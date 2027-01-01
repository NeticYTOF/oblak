//! The bounded per-channel window.
//!
//! docs/memory.md rule 1: 200 messages by default, 2000 hard cap, oldest
//! evicted first. Nothing in the UI may hold a longer history than this, and
//! `Window::insert` is the only way in.

use crate::Message;

pub const DEFAULT_CAP: usize = 200;
pub const HARD_CAP: usize = 2000;

pub struct ChannelWindow {
    // A Vec rather than a VecDeque: the client hands a `&[Message]` to the paint path, and a
    // VecDeque cannot give one out. The cap is 2000, so evicting the front costs a memmove of
    // 2000 rows, which is nothing next to a frame (review-log 351).
    rows: Vec<Message>,
    cap: usize,
}

impl ChannelWindow {
    pub fn new(cap: usize) -> Self {
        Self {
            rows: Vec::new(),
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

    /// Change the cap and drop what no longer fits, newest kept: the settings row over the store's
    /// window has to move the windows in hand, not only the next one created (review-log 591).
    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap.clamp(1, HARD_CAP);
        while self.rows.len() > self.cap {
            self.rows.remove(0);
        }
    }

    /// Insert a message in ts order. A message with a ts we already hold is
    /// replaced in place, which is how edits and reactions land without
    /// duplicating a row.
    pub fn insert(&mut self, msg: Message) {
        self.place(msg);
        while self.rows.len() > self.cap {
            self.rows.remove(0);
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
            self.rows.pop();
        }
    }

    /// Rows in display order, oldest first. The paint path uses this with a
    /// visible range; it never clones.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Message> {
        self.rows.iter()
    }

    /// The rows as one slice, oldest first. This is what the pane draws and what `App::messages`
    /// will answer once the store is the source (review-log 351).
    pub fn rows(&self) -> &[Message] {
        &self.rows
    }

    /// The rows as one mutable slice. Only a test sets a row up this way; production changes a row
    /// through `edit`, which is keyed by ts (review-log 352).
    pub fn rows_mut(&mut self) -> &mut [Message] {
        &mut self.rows
    }

    /// Rewrite the row with this ts in place and answer whether it was there. An edit changes the
    /// words and a delete marks the row: both keep their place, because the shape of the
    /// conversation must not jump under the reader. This is the one mutator the store needs for the
    /// two sites in the client that used to reach into the Vec (review-log 350).
    pub fn edit(&mut self, ts: &str, f: impl FnOnce(&mut Message)) -> bool {
        for msg in self.rows.iter_mut() {
            if msg.ts == ts {
                f(msg);
                return true;
            }
        }
        false
    }

    pub fn newest_ts(&self) -> Option<&str> {
        self.rows.last().map(|m| m.ts.as_str())
    }

    pub fn oldest_ts(&self) -> Option<&str> {
        self.rows.first().map(|m| m.ts.as_str())
    }
}

/// Cap a pane's rows the way a window does, and answer where the cursor landed.
///
/// The direction is the caller's: paging back drops the NEWEST rows, because the reader is going
/// up, and a live message drops the OLDEST, because it is going down. The row under the cursor is
/// kept whenever the cap allows it, which is the rule the pane had inline before this moved here
/// (review-log 335).
pub fn cap_rows(
    rows: Vec<Message>,
    cap: usize,
    cursor: usize,
    older: bool,
) -> (Vec<Message>, usize) {
    let cap = cap.clamp(1, HARD_CAP);
    if rows.len() <= cap {
        let last = rows.len().saturating_sub(1);
        return (rows, cursor.min(last));
    }
    if older {
        // Keep the top: the reader is going up, so the newest rows are the ones they are furthest
        // from.
        let mut rows = rows;
        rows.truncate(cap);
        let last = rows.len().saturating_sub(1);
        (rows, cursor.min(last))
    } else {
        // Keep the bottom: a live message arrived, so the oldest rows are the far end.
        let drop = rows.len() - cap;
        let rows: Vec<Message> = rows.into_iter().skip(drop).collect();
        let last = rows.len().saturating_sub(1);
        (rows, cursor.saturating_sub(drop).min(last))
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
    // The pane's cap, tested where the rule lives: paging back keeps the top and drops the newest,
    // a live message keeps the bottom and drops the oldest, and the cursor lands on a row that
    // exists either way.
    #[test]
    fn cap_rows_keeps_the_end_the_reader_is_going_towards() {
        let rows: Vec<Message> = (0..10)
            .map(|i| msg(&format!("{}.000001", 1_700_000_000 + i)))
            .collect();
        let (older, at) = cap_rows(rows.clone(), 4, 1, true);
        assert_eq!(older.len(), 4, "paging back keeps the cap");
        assert_eq!(older[0].ts, "1700000000.000001", "the oldest row stays");
        assert_eq!(older[3].ts, "1700000003.000001");
        assert_eq!(at, 1, "and the cursor is where it was");
        let (newer, at) = cap_rows(rows.clone(), 4, 9, false);
        assert_eq!(newer.len(), 4, "a live message keeps the cap");
        assert_eq!(newer[3].ts, "1700000009.000001", "the newest row stays");
        assert_eq!(at, 3, "and the cursor follows its row down");
        let (same, at) = cap_rows(rows.clone(), 40, 5, true);
        assert_eq!(same.len(), 10, "under the cap nothing moves");
        assert_eq!(at, 5);
        let (_kept, at) = cap_rows(rows, 4, 9, true);
        assert_eq!(at, 3, "a cursor past the cap lands on the last kept row");
    }

    // The window hands the paint path one slice, oldest first: a VecDeque could not, which is why
    // the storage moved (review-log 351).
    #[test]
    fn the_window_hands_out_one_slice() {
        let mut w = ChannelWindow::new(3);
        w.insert(msg("1700000002.000001"));
        w.insert(msg("1700000000.000001"));
        w.insert(msg("1700000001.000001"));
        let rows: &[Message] = w.rows();
        let ts: Vec<&str> = rows.iter().map(|m| m.ts.as_str()).collect();
        assert_eq!(
            ts,
            vec![
                "1700000000.000001",
                "1700000001.000001",
                "1700000002.000001"
            ],
            "one slice, in display order"
        );
    }

    // An edit rewrites the row in place and a delete marks it: both keep their place, because the
    // shape of the conversation must not jump under the reader (review-log 350).
    #[test]
    fn edit_rewrites_a_row_where_it_sits() {
        let mut w = ChannelWindow::new(4);
        for i in 0..3 {
            w.insert(msg(&format!("{}.000001", 1_700_000_000 + i)));
        }
        let before: Vec<String> = w.iter().map(|m| m.ts.clone()).collect();
        assert!(w.edit("1700000001.000001", |m| m.text = "changed".to_string()));
        let after: Vec<String> = w.iter().map(|m| m.ts.clone()).collect();
        assert_eq!(before, after, "the row keeps its place");
        let text: Vec<&str> = w.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(text, vec!["x", "changed", "x"], "and changes what it says");
        assert!(
            !w.edit("no such ts", |m| m.text = "x".to_string()),
            "a miss says so"
        );
    }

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
