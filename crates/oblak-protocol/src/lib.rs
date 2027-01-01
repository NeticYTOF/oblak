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
    /// Not something the sidecar says. The UI's own word for "there is nobody to
    /// ask any more", set when the pipe itself is gone (`App::cut_off`).
    Dead,
}

/// One workspace we hold a session for, as the sidecar sends it (`session.public`).
///
/// The five fields here are the five the sidecar sends. The API base and the team
/// domain stay on that side of the pipe: the UI has never needed them, and a field
/// this struct requires and the wire does not carry is a parse failure waiting for
/// the first person to deserialise it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub team_id: String,
    pub team_name: String,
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

    // The three below are written as the sidecar writes them (sidecar/ipc.go,
    // conn.reply and conn.fail), so the seam between the two languages is held
    // from this side as well as from that one.

    #[test]
    fn a_reply_from_the_sidecar_parses_here() {
        let text = r#"{"kind":"reply","id":7,"ok":true,"data":{"protocol":1,"sidecar":"0.1.0"}}"#;
        match serde_json::from_str::<Line>(text).unwrap() {
            Line::Reply(r) => {
                assert_eq!(r.id, 7);
                assert!(r.ok);
                assert!(r.error.is_none());
                assert_eq!(r.data.unwrap()["protocol"].as_u64(), Some(1));
            }
            _ => panic!("not a reply"),
        }
    }

    #[test]
    fn a_failure_from_the_sidecar_parses_here() {
        let text = r#"{"kind":"reply","id":9,"ok":false,"error":{"code":"ratelimited","message":"slow down","retry_after":3,"fatal":true}}"#;
        match serde_json::from_str::<Line>(text).unwrap() {
            Line::Reply(r) => {
                assert!(!r.ok);
                assert!(r.data.is_none());
                let e = r.error.unwrap();
                assert_eq!(e.code, "ratelimited");
                assert_eq!(e.message, "slow down");
                assert_eq!(e.retry_after, Some(3));
                assert!(e.fatal);
            }
            _ => panic!("not a reply"),
        }
    }

    #[test]
    fn an_event_from_the_sidecar_parses_here() {
        let text = r#"{"kind":"event","seq":2,"event":"message_new","data":{"channel_id":"C01"}}"#;
        match serde_json::from_str::<Line>(text).unwrap() {
            Line::Event(e) => {
                assert_eq!(e.seq, 2);
                assert_eq!(e.event, "message_new");
                assert_eq!(e.data["channel_id"].as_str(), Some("C01"));
            }
            _ => panic!("not an event"),
        }
    }

    #[test]
    fn an_ok_reply_has_no_error_and_a_failure_has_no_data() {
        let ok = serde_json::to_string(&Line::Reply(Reply::ok(1, serde_json::json!({})))).unwrap();
        assert!(ok.contains("\"ok\":true"));
        assert!(!ok.contains("error"));

        let bad = serde_json::to_string(&Line::Reply(Reply::err(
            2,
            "no_session",
            "there is no workspace open",
        )))
        .unwrap();
        assert!(bad.contains("\"ok\":false"));
        assert!(!bad.contains("\"data\""));
        assert!(bad.contains("\"code\":\"no_session\""));
    }

    #[test]
    fn a_command_with_no_args_parses() {
        let text = r#"{"kind":"cmd","id":1,"cmd":"sidebar"}"#;
        match serde_json::from_str::<Line>(text).unwrap() {
            Line::Cmd(c) => {
                assert_eq!(c.id, 1);
                assert_eq!(c.cmd, "sidebar");
                assert!(c.args.is_null());
            }
            _ => panic!("not a command"),
        }
    }

    #[test]
    fn the_session_states_are_the_words_the_client_reads() {
        for (state, word) in [
            (SessionState::Connecting, "connecting"),
            (SessionState::Live, "live"),
            (SessionState::Reconnecting, "reconnecting"),
            (SessionState::Expired, "expired"),
            (SessionState::Dead, "dead"),
        ] {
            let text = serde_json::to_string(&state).unwrap();
            assert_eq!(text, format!("\"{word}\""));
            assert_eq!(serde_json::from_str::<SessionState>(&text).unwrap(), state);
        }
    }

    // The fourth seam test, written as the sidecar writes it (sidecar/wire.go,
    // session.public), like the three reply tests above.
    #[test]
    fn a_session_from_the_sidecar_parses_here() {
        let text = r#"{"kind":"event","seq":4,"event":"session","data":
            {"team_id":"T1","team_name":"acme","user_id":"U1","user_name":"aarav","state":"live"}}"#;
        match serde_json::from_str::<Line>(text).unwrap() {
            Line::Event(e) => {
                assert_eq!(e.event, "session");
                let s: Session = serde_json::from_value(e.data).unwrap();
                assert_eq!(s.team_id, "T1");
                assert_eq!(s.user_id, "U1");
                assert_eq!(s.state, SessionState::Live);
            }
            _ => panic!("not an event"),
        }
    }

    #[test]
    fn the_bounds_the_pages_quote_are_these() {
        assert_eq!(PROTOCOL_VERSION, 1);
        assert_eq!(MAX_LINE_BYTES, 8 * 1024 * 1024);
        assert_eq!(PAGE_DEFAULT, 50);
        assert_eq!(PAGE_MAX, 200);
    }
}
