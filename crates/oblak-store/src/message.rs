//! One message, as the UI needs it. A subset of protocol.md's Message: the
//! fields the skeleton draws. The rest arrive with the sidecar.

use serde::{Deserialize, Serialize};

/// One file on a message: the id `save_file` saves by, the name the row draws, the size
/// a person weighs before saving, and the mimetype a preview decides on. The bytes are
/// never here, and a size of zero means the sidecar did not say rather than an empty file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mimetype: String,
    /// A picture's pixel size, when the sidecar knows it: 10.7's card prints `1920x1080` beside
    /// the weight, and zero means it did not say rather than a zero-sized picture.
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

/// One reaction on a message: the shortcode, how many people used it, and whether one of them
/// is the reader. The third is what lets the row draw our own in `accent` (ui-spec 10.3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub name: String,
    pub count: u32,
    pub mine: bool,
    /// Who reacted, as Slack's `users` on a reaction (`sidecar/client.go:51`). The row does not
    /// draw them, but `mine` is worked out from this list, so dropping it here meant decoding the
    /// list, using it once and throwing it away (`apply.rs:2348`).
    #[serde(default)]
    pub users: Vec<String>,
}

/// One card on a message: a link preview or a bot's own attachment, already flattened by the
/// sidecar (`wireCard`, `runtime.go:154`). `link` is where it points, `service` who made it, and
/// `image` is dropped here because a terminal cannot fetch a picture nobody asked to download.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub service: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    pub channel_id: String,
    /// Slack's ts. The identity of a message inside its channel.
    pub ts: String,
    pub thread_ts: Option<String>,
    pub user_id: Option<String>,
    pub text: String,
    pub reply_count: u32,
    pub is_deleted: bool,
    pub is_system: bool,
    pub edited_ts: Option<String>,
    /// Reactions as the sidecar sends them: name, count, and whether one of the people who
    /// reacted is the reader, which the row draws differently. Empty is the common case, and a
    /// row with none draws nothing extra.
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    /// Files on the message: what the row draws and what `save_file` needs. The bytes
    /// are never here.
    #[serde(default)]
    pub files: Vec<FileRef>,
    /// How many of the message's blocks are interactive - a button, a select, an actions row. A
    /// terminal cannot press one, so the row says so in a line of its own instead of drawing a
    /// button that does nothing. The blocks themselves are not here: the sidecar drops them rather
    /// than shipping GUI furniture a terminal cannot use (review-log 393).
    #[serde(default)]
    pub blocks: u32,
    /// Link previews and bot cards, in the order Slack sent them. A message with none carries no
    /// field on the wire and draws nothing extra (ui-spec 10.22).
    #[serde(default)]
    pub cards: Vec<Card>,
    /// Whether Slack reports the message pinned.
    pub pinned: bool,
    /// A reply that was sent to the channel as well.
    pub is_broadcast: bool,
    /// The name a message of ours went out under, before it had a ts.
    pub client_id: Option<String>,
    /// The name a bot said it under, when it was not a person.
    pub bot_name: Option<String>,
    /// How far a message of ours has got. Never on the wire: it is what this client knows
    /// about its own message, so it is skipped in both directions.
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

impl Message {
    pub fn text(channel_id: &str, ts: &str, user_id: &str, text: &str) -> Self {
        Self {
            channel_id: channel_id.to_string(),
            ts: ts.to_string(),
            thread_ts: None,
            user_id: Some(user_id.to_string()),
            text: text.to_string(),
            reply_count: 0,
            is_deleted: false,
            is_system: false,
            edited_ts: None,
            reactions: Vec::new(),
            files: Vec::new(),
            blocks: 0,
            cards: Vec::new(),
            pinned: false,
            is_broadcast: false,
            client_id: None,
            bot_name: None,
            sending: Sending::Done,
        }
    }

    /// A reply that shows in its thread and nowhere else.
    pub fn is_reply(&self) -> bool {
        self.thread_ts.as_ref().is_some_and(|root| *root != self.ts)
    }

    /// Somebody's reaction, put on or taken off. Twice is the same as once.
    ///
    /// main keeps the list of who reacted. This branch keeps a count and whether one of them is
    /// the reader, because those are the two things a row draws and a list of every reactor would
    /// grow with the workspace. So the only reactor this can model is the reader, which is what
    /// the one caller in the interface passes: our own reaction, added or taken off. A reaction
    /// that arrives from Slack goes through apply.rs's own function instead, because the event
    /// says who made it and this shape cannot carry that.
    pub fn react(&mut self, name: &str, user: &str, on: bool) {
        let ours = !user.is_empty();
        match self.reactions.iter_mut().find(|had| had.name == name) {
            Some(had) => {
                if on {
                    had.count += 1;
                    had.mine = ours;
                } else if had.count > 1 {
                    had.count -= 1;
                    had.mine = false;
                } else {
                    self.reactions.retain(|had| had.name != name);
                }
            }
            None => {
                if on {
                    self.reactions.push(Reaction { name: name.to_string(), count: 1, mine: ours, users: Vec::new() });
                }
            }
        }
    }

    /// Sort key. Slack ts is "seconds.micros", which sorts as a decimal string
    /// only because the integer part is fixed width for any date we care about.
    /// The ts as whole seconds, which is what `when::ago` takes. Slack writes a ts as
    /// "<seconds>.<micros>"; a ts that does not parse reads as zero, which draws no time
    /// rather than a wrong one. The UI asked for this and the store is where the ts lives.
    pub fn seconds(&self) -> i64 {
        self.ts
            .split('.')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    pub fn order_key(&self) -> f64 {
        self.ts.parse().unwrap_or(0.0)
    }
}
