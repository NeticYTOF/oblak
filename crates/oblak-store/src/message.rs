//! One message, as the UI needs it. A subset of protocol.md's Message: the
//! fields that are drawn. The rest arrive when a screen needs them.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    pub channel_id: String,
    /// Slack's ts. The identity of a message inside its channel.
    pub ts: String,
    pub thread_ts: Option<String>,
    pub user_id: Option<String>,
    pub bot_name: Option<String>,
    pub text: String,
    pub reply_count: u32,
    pub reply_users: Vec<String>,
    pub reactions: Vec<Reaction>,
    pub files: Vec<FileRef>,
    pub is_deleted: bool,
    pub is_system: bool,
    pub edited_ts: Option<String>,
    pub pinned: bool,
    /// A reply that was sent to the channel as well.
    pub is_broadcast: bool,
    /// The name a message of ours went out under, before it had a ts.
    pub client_id: Option<String>,
    #[serde(skip)]
    pub sending: Sending,
}

/// How far a message of ours has got.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Sending {
    #[default]
    Done,
    Going,
    /// It did not get there, and why.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reaction {
    pub name: String,
    pub count: u32,
    /// Who, as far as Slack says: it can leave some out of a long list.
    pub users: Vec<String>,
}

/// What a file is, never what is in it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileRef {
    pub id: String,
    pub name: String,
    pub bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mimetype: String,
    /// Where a small version of a picture is. Only the sidecar can fetch it.
    pub thumb: Option<String>,
}

impl Message {
    /// A reply that shows in its thread and nowhere else.
    pub fn is_reply(&self) -> bool {
        self.thread_ts.as_ref().is_some_and(|root| *root != self.ts)
    }

    /// Somebody's reaction, put on or taken off. Twice is the same as once.
    pub fn react(&mut self, name: &str, user: &str, on: bool) {
        let at = self.reactions.iter().position(|had| had.name == name);
        match (at, on) {
            (None, true) => self.reactions.push(Reaction { name: name.into(), count: 1, users: vec![user.into()] }),
            (Some(at), true) => {
                let had = &mut self.reactions[at];
                if !had.users.iter().any(|had| had == user) {
                    had.users.push(user.into());
                    had.count += 1;
                }
            }
            (Some(at), false) => {
                let had = &mut self.reactions[at];
                if let Some(who) = had.users.iter().position(|had| had == user) {
                    had.users.remove(who);
                    had.count = had.count.saturating_sub(1);
                }
                if had.count == 0 {
                    self.reactions.remove(at);
                }
            }
            (None, false) => {}
        }
    }

    pub fn text(channel_id: &str, ts: &str, user_id: &str, text: &str) -> Self {
        Self {
            channel_id: channel_id.to_string(),
            ts: ts.to_string(),
            user_id: Some(user_id.to_string()),
            text: text.to_string(),
            ..Self::default()
        }
    }

    /// Sort key. Slack ts is "seconds.micros", which sorts as a decimal string
    /// only because the integer part is fixed width for any date we care about.
    pub fn order_key(&self) -> f64 {
        self.ts.parse().unwrap_or(0.0)
    }

    /// When it was sent, in whole epoch seconds.
    pub fn seconds(&self) -> i64 {
        self.ts.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reaction_counts_each_person_once_and_goes_with_the_last_of_them() {
        let mut m = Message::text("C1", "1.0", "U1", "x");
        m.react("tada", "U1", true);
        m.react("tada", "U1", true);
        m.react("tada", "U2", true);
        assert_eq!(m.reactions[0].count, 2);
        m.react("tada", "U3", false);
        assert_eq!(m.reactions[0].count, 2);
        m.react("tada", "U1", false);
        m.react("tada", "U2", false);
        m.react("tada", "U2", false);
        assert!(m.reactions.is_empty());
    }
}
