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
    /// The stamp this draft was last seen at. The delete that follows an edit is guarded
    /// with it, so a draft somebody changed on another device is not thrown away by this
    /// one. Empty when the answer carried no time at all, and then there is no guard.
    #[serde(default)]
    pub ts: String,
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

    /// Throw one away. A timestamp goes with it when the caller has one, and the sidecar sends
    /// it, so a draft somebody changed on another device is not deleted out from under them -
    /// but the sync path has no timestamp to give, so on that path the guard is not in force.
    /// Carrying the ts on `CloudDraft` is the fix, and it is written down in docs/audits.md
    /// rather than half-done here.
    pub fn delete_cloud_draft(&mut self, id: &str, ts: &str) {
        if id.is_empty() {
            return;
        }
        self.ask("delete_draft", json!({"draft_id": id, "ts": ts}));
    }
}


impl App {
    /// Put what is being written into the account, when it is not already there.
    ///
    /// The rule is the one that keeps this from writing the same draft on every focus loss:
    /// ask only when the words differ from the last ones asked for. An existing cloud draft for
    /// this channel is edited rather than written again, so the account holds one draft per
    /// channel instead of a pile of them.
    pub fn sync_cloud_draft(&mut self) {
        if !self.live {
            return;
        }
        let Some(key) = self.draft_key(None) else { return };
        let text = self.draft.text().to_owned();
        if text.trim().is_empty() {
            return;
        }
        if self.sent_drafts.get(&key).is_some_and(|sent| *sent == text) {
            return;
        }
        let Some(channel) = self.open_id().map(str::to_owned) else { return };
        let existing = self
            .cloud_drafts
            .iter()
            .find(|draft| draft.channel_id == channel && draft.thread_ts.is_empty())
            .map(|draft| (draft.id.clone(), draft.ts.clone()));
        match existing {
            Some((id, ts)) => self.edit_cloud_draft(&id, &channel, &text, "", &ts),
            None => self.save_cloud_draft(&channel, &text, ""),
        }
        self.sent_drafts.insert(key, text);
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

    #[test]
    fn the_same_words_are_asked_for_once() {
        let mut app = fixture::app();
        app.live = true;
        app.draft.push_str("half a thought");

        app.keep_drafts();
        app.keep_drafts();

        let asked: Vec<&str> = app.outbox.iter().map(|ask| ask.cmd).collect();
        assert_eq!(asked, ["save_draft"], "a second keep with the same words asks for nothing: {asked:?}");

        app.draft.push_str(" and more");
        app.keep_drafts();
        assert_eq!(app.outbox.len(), 2, "different words are a second ask");
        assert_eq!(app.outbox[1].args["text"], "half a thought and more");
    }

    #[test]
    fn an_existing_cloud_draft_is_edited_rather_than_written_again() {
        let mut app = fixture::app();
        app.live = true;
        let channel = app.open_id().expect("a channel is open").to_owned();
        app.cloud_drafts = vec![crate::cloud::CloudDraft {
            id: "D7".into(),
            channel_id: channel,
            thread_ts: String::new(),
            text: "older words".into(),
            ts: "1700000000".into(),
        }];
        app.draft.push_str("newer words");

        app.keep_drafts();

        let ask = app.outbox.pop().expect("an ask");
        assert_eq!(ask.cmd, "edit_draft", "one draft per channel, so this one is changed");
        assert_eq!(ask.args["draft_id"], "D7");
        assert_eq!(ask.args["text"], "newer words");
        assert_eq!(
            ask.args["ts"], "1700000000",
            "the stamp the draft was last seen at goes with the delete"
        );
    }

    #[test]
    fn nothing_is_asked_for_before_the_session_is_live() {
        let mut app = fixture::app();
        app.live = false;
        app.draft.push_str("half a thought");

        app.keep_drafts();

        assert!(app.outbox.is_empty(), "a draft is not written to an account that is not connected");
    }
}
