//! The wire format between the UI and the sidecar.
//!
//! Newline-delimited JSON, one object per line, both directions. See
//! docs/protocol.md. This crate is the only place that knows the shape of a
//! line; the UI and the sidecar both depend on it, and nothing else does.

use serde::{Deserialize, Serialize};

/// Bumped when a line's meaning changes. Adding a field is not a bump.
pub const PROTOCOL_VERSION: u32 = 1;

/// A line over this size is a fatal protocol error on both sides.
pub const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;

/// History page sizes. The sidecar refuses anything larger.
pub const PAGE_DEFAULT: usize = 50;
pub const PAGE_MAX: usize = 200;

/// Anything the UI sends.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Line {
    Cmd(Command),
    Reply(Reply),
    Event(Event),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Command {
    pub id: u64,
    pub cmd: String,
    #[serde(default)]
    pub args: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<WireError>,
    /// The workspace the command named. Empty on an answer about the process, and on every answer of
    /// a sidecar from before review-log 719.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub team_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after: Option<u64>,
    #[serde(default)]
    pub fatal: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub event: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

impl Reply {
    pub fn ok(id: u64, data: serde_json::Value) -> Self {
        Self {
            id,
            ok: true,
            data: Some(data),
            error: None,
            team_id: String::new(),
        }
    }

    pub fn err(id: u64, code: &str, message: &str) -> Self {
        Self {
            id,
            ok: false,
            data: None,
            error: Some(WireError {
                code: code.to_string(),
                message: message.to_string(),
                retry_after: None,
                fatal: false,
            }),
            team_id: String::new(),
        }
    }
}

/// Session state as the sidecar reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Connecting,
    Live,
    Reconnecting,
    /// The network's side rather than Slack's: a DNS lookup, a dial, a refused connection or a
    /// deadline reaching Slack. 6's offline row says a person reading "no network" needs it to
    /// mean their side, so a Slack 5xx stays `Reconnecting` (review-log 519).
    Offline,
    Expired,
    Dead,
}

/// One workspace we hold a session for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub team_id: String,
    pub team_name: String,
    pub team_domain: String,
    pub api_base: String,
    pub user_id: String,
    pub user_name: String,
    pub state: SessionState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_round_trips() {
        let line = Line::Cmd(Command {
            id: 7,
            cmd: "history".into(),
            args: serde_json::json!({"channel_id": "C1", "limit": 50}),
        });
        let text = serde_json::to_string(&line).unwrap();
        assert!(text.contains("\"kind\":\"cmd\""));
        let back: Line = serde_json::from_str(&text).unwrap();
        match back {
            Line::Cmd(c) => {
                assert_eq!(c.id, 7);
                assert_eq!(c.cmd, "history");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn an_unknown_field_does_not_break_a_reply() {
        let text = r#"{"kind":"reply","id":1,"ok":true,"data":{},"something_new":true}"#;
        let back: Line = serde_json::from_str(text).unwrap();
        match back {
            Line::Reply(r) => assert!(r.ok),
            _ => panic!("wrong variant"),
        }
    }
}
