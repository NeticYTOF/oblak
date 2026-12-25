//! One message, as the UI needs it. A subset of protocol.md's Message: the
//! fields the skeleton draws. The rest arrive with the sidecar.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Reactions as the sidecar sends them: name and count, names already resolved.
    /// Empty is the common case, and a row with none draws nothing extra.
    #[serde(default)]
    pub reactions: Vec<(String, u32)>,
    /// Files on the message: id and name, which is what the row draws and what
    /// `save_file` needs. The bytes are never here.
    #[serde(default)]
    pub files: Vec<(String, String)>,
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
        }
    }

    /// Sort key. Slack ts is "seconds.micros", which sorts as a decimal string
    /// only because the integer part is fixed width for any date we care about.
    pub fn order_key(&self) -> f64 {
        self.ts.parse().unwrap_or(0.0)
    }
}
