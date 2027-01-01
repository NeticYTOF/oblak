//! Cloud drafts: the drafts that live in the account rather than only in `state.json`.
//!
//! The sidecar has five commands for them (`drafts`, `draft`, `save_draft`, `edit_draft`,
//! `delete_draft`). This is the interface's half: the asks, and the shape the answer lands in.
//! What the drafts card draws from `cloud_drafts` is a decision for whoever owns that card.

use serde::Deserialize;
use serde_json::json;

use crate::app::App;

/// One draft as the sidecar answers it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct CloudDraft {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub thread_ts: String,
    #[serde(default)]
    pub text: String,
}

impl App {
    /// Ask for the account's drafts. One call; the answer fills `cloud_drafts`.
    pub fn ask_cloud_drafts(&mut self) {
        self.ask("drafts", json!({}));
    }

    /// Write a draft to the account. An empty one is not asked for: a draft with no words is
    /// a draft that was just deleted, and asking would make one.
    pub fn save_cloud_draft(&mut self, channel: &str, text: &str, thread: &str) {
        if channel.is_empty() || text.trim().is_empty() {
            return;
        }
        self.ask("save_draft", json!({"channel_id": channel, "text": text, "thread_ts": thread}));
    }

    /// Change one. The sidecar writes the new words first and deletes the old draft after
    /// them, so a failure costs a copy rather than the words.
    pub fn edit_cloud_draft(&mut self, id: &str, channel: &str, text: &str, thread: &str, ts: &str) {
        if id.is_empty() || channel.is_empty() || text.trim().is_empty() {
            return;
        }
        self.ask(
            "edit_draft",
            json!({"draft_id": id, "channel_id": channel, "text": text, "thread_ts": thread, "ts": ts}),
        );
    }

    /// Throw one away. The timestamp it was last seen at goes with it, so a draft somebody
    /// changed on another device is not deleted out from under them.
    pub fn delete_cloud_draft(&mut self, id: &str, ts: &str) {
        if id.is_empty() {
            return;
        }
        self.ask("delete_draft", json!({"draft_id": id, "ts": ts}));
    }
}

#[cfg(test)]
mod tests {
    use crate::fixture;

    #[test]
    fn a_draft_goes_to_the_sidecar_with_the_channel_and_the_words() {
        let mut app = fixture::app();
        app.save_cloud_draft("C2", "half a thought", "");
        let ask = app.outbox.pop().expect("an ask");
        assert_eq!(ask.cmd, "save_draft");
        assert_eq!(ask.args["channel_id"], "C2");
        assert_eq!(ask.args["text"], "half a thought");
        assert_eq!(ask.args["thread_ts"], "", "no thread, and nothing invented for one");
    }

    #[test]
    fn a_draft_with_no_words_is_not_asked_for() {
        let mut app = fixture::app();
        app.save_cloud_draft("C2", "   ", "");
        app.save_cloud_draft("", "words", "");
        assert!(app.outbox.is_empty(), "an empty draft would make one rather than delete one");
    }

    #[test]
    fn an_edit_carries_the_id_and_the_timestamp_it_was_last_seen_at() {
        let mut app = fixture::app();
        app.edit_cloud_draft("D1", "C2", "the new words", "", "1700000000.5");
        let ask = app.outbox.pop().expect("an ask");
        assert_eq!(ask.cmd, "edit_draft");
        assert_eq!(ask.args["draft_id"], "D1");
        assert_eq!(ask.args["ts"], "1700000000.5", "the ts the sidecar pads to microseconds");
    }

    #[test]
    fn deleting_needs_an_id_and_nothing_else() {
        let mut app = fixture::app();
        app.delete_cloud_draft("D1", "1700000000.5");
        app.delete_cloud_draft("", "");
        assert_eq!(app.outbox.len(), 1, "one ask, and the empty id asked for nothing");
        assert_eq!(app.outbox[0].cmd, "delete_draft");
    }
}
