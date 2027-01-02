//! Everything the UI draws comes from here.
//!
//! The store is the only source of truth for the screen: a redraw reads the
//! store, never the network. It holds a bounded window per channel (see
//! docs/memory.md, rule 1) and nothing else grows.

pub mod message;
pub mod ui_state;
pub mod window;

pub use message::{Card, FileRef, Message, Reaction, Sending};
pub use ui_state::UiState;
pub use window::{cap_rows, ChannelWindow, DEFAULT_CAP, HARD_CAP};

use std::collections::{HashMap, VecDeque};

/// How many channels the store keeps. Beyond this the least recently written channel is
/// dropped, oldest first: memory is the point of the store, and a channel that is dropped costs
/// one page request when it is opened again - which the sidecar's own page cache usually answers.
/// docs/memory.md records the number and the reason.
pub const MAX_HELD_CHANNELS: usize = 8;

/// The whole client-side store. One per process, owned by the UI.
pub struct Store {
    channels: HashMap<String, ChannelWindow>,
    /// Channels in the order they were last written, oldest at the front. Bounded by
    /// `MAX_HELD_CHANNELS`, so the bookkeeping cannot grow while the windows stay capped.
    order: VecDeque<String>,
    cap: usize,
    /// The values that outlive the process: what the settings list changes.
    ui: UiState,
}

impl Default for Store {
    fn default() -> Self {
        Self::new(DEFAULT_CAP)
    }
}

impl Store {
    pub fn new(cap: usize) -> Self {
        Self {
            channels: HashMap::new(),
            order: VecDeque::new(),
            cap: cap.clamp(1, HARD_CAP),
            ui: UiState::new(),
        }
    }

    /// The values the settings list changes, read-only.
    pub fn ui(&self) -> &UiState {
        &self.ui
    }

    /// The same values, to change them. The caller saves when it is ready: a settings
    /// file written on every keypress is a disk write per keystroke.
    pub fn ui_mut(&mut self) -> &mut UiState {
        &mut self.ui
    }

    pub fn channel(&self, id: &str) -> Option<&ChannelWindow> {
        self.channels.get(id)
    }

    pub fn channel_mut(&mut self, id: &str) -> &mut ChannelWindow {
        let cap = self.cap;
        // A channel new to the store takes the place of the least recently written one. The
        // channel being written now is never the one dropped.
        if !self.channels.contains_key(id) {
            while self.channels.len() >= MAX_HELD_CHANNELS {
                match self.order.pop_front() {
                    Some(oldest) if oldest != id => {
                        self.channels.remove(&oldest);
                    }
                    Some(_) => continue,
                    None => break,
                }
            }
        }
        self.order.retain(|held| held != id);
        self.order.push_back(id.to_string());
        self.channels
            .entry(id.to_string())
            .or_insert_with(|| ChannelWindow::new(cap))
    }

    /// Move the window every channel is held to, and trim what is already held.
    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap.clamp(1, HARD_CAP);
        for window in self.channels.values_mut() {
            window.set_cap(self.cap);
        }
    }

    /// Channels currently held. Used by the diagnostics screen and by tests.
    pub fn held_channels(&self) -> usize {
        self.channels.len()
    }

    /// Drop a channel's window entirely, e.g. after leaving it.
    pub fn forget(&mut self, id: &str) {
        self.channels.remove(id);
        self.order.retain(|held| held != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_clamps_its_cap() {
        let s = Store::new(999_999);
        assert_eq!(s.cap, HARD_CAP);
        let s = Store::new(0);
        assert_eq!(s.cap, 1);
    }

    #[test]
    fn forgetting_a_channel_releases_it() {
        let mut s = Store::new(10);
        s.channel_mut("C1")
            .insert(Message::text("C1", "1.0", "U1", "hi"));
        assert_eq!(s.held_channels(), 1);
        s.forget("C1");
        assert_eq!(s.held_channels(), 0);
    }
}
